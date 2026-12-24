//! What the tests of spec M5-1 share: files that grow, the options, waiting
//! with a guard, comparing snapshots, a callback that notes its calls, and
//! the huge sparse file of spec M1-2.

// Each test binary uses a part of it.
#![allow(dead_code)]

use std::collections::HashSet;
use std::fs::{self, File, OpenOptions};
use std::io::{Seek, SeekFrom, Write};
use std::num::NonZeroUsize;
use std::ops::Range;
use std::panic;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, RecvTimeoutError};
use std::sync::{Arc, Mutex, Once, OnceLock, Weak};
use std::thread::{self, ThreadId};
use std::time::{Duration, Instant};

use proptest::prelude::*;
use skylog_core::file::{FileLog, FollowOptions, Following, Progress};
use skylog_core::source::LineSource;
use tempfile::TempDir;

pub const MIB: u64 = 1024 * 1024;
pub const GIB: u64 = 1024 * MIB;
pub const TIB: u64 = 1024 * GIB;

/// A guard against a hang, not a speed limit.
pub const GUARD: Duration = Duration::from_secs(60);

/// How long a test waits where a criterion says that nothing happens.
pub const A_SECOND: Duration = Duration::from_secs(1);

/// The small chunk size for files of some MB.
pub const SMALL_CHUNK: usize = 1024;

// Files

pub fn temp_dir() -> TempDir {
    tempfile::tempdir().expect("make a temporary folder")
}

pub fn write_file(dir: &TempDir, name: &str, bytes: &[u8]) -> PathBuf {
    let path = dir.path().join(name);
    fs::write(&path, bytes).expect("write the test file");
    path
}

/// The one handle through which a test appends.
pub fn append_handle(path: &Path) -> File {
    OpenOptions::new()
        .append(true)
        .open(path)
        .expect("open the test file to append")
}

pub fn cut(path: &Path, len: u64) {
    OpenOptions::new()
        .write(true)
        .open(path)
        .expect("open the test file to cut it")
        .set_len(len)
        .expect("cut the test file");
}

/// A file that a test appends to, through one handle that stays open, as a
/// program that logs does.
pub struct Growing {
    pub dir: TempDir,
    pub path: PathBuf,
    pub file: File,
    /// Everything written so far.
    pub bytes: Vec<u8>,
}

impl Growing {
    pub fn new(bytes: &[u8]) -> Self {
        let dir = temp_dir();
        let path = write_file(&dir, "a.log", bytes);
        let file = append_handle(&path);
        Self {
            dir,
            path,
            file,
            bytes: bytes.to_vec(),
        }
    }

    pub fn append(&mut self, bytes: &[u8]) {
        self.file.write_all(bytes).expect("append to the test file");
        self.bytes.extend_from_slice(bytes);
    }

    pub fn len(&self) -> u64 {
        self.bytes.len() as u64
    }
}

// Opening

/// A chunk size, the default for `None`.
pub fn chunk(size: Option<usize>) -> NonZeroUsize {
    NonZeroUsize::new(size.unwrap_or(FileLog::DEFAULT_CHUNK_SIZE)).expect("chunk size is not 0")
}

/// The file is looked at only when it is opened and in `check()`.
pub fn by_hand(size: Option<usize>) -> FollowOptions {
    FollowOptions {
        chunk_size: chunk(size),
        events: false,
        poll: None,
    }
}

pub fn events_only(size: Option<usize>) -> FollowOptions {
    FollowOptions {
        chunk_size: chunk(size),
        events: true,
        poll: None,
    }
}

pub fn polling_only(size: Option<usize>, every: Duration) -> FollowOptions {
    FollowOptions {
        chunk_size: chunk(size),
        events: false,
        poll: Some(every),
    }
}

/// Events, and a poll of 10 ms.
pub fn events_and_polls(size: Option<usize>) -> FollowOptions {
    FollowOptions {
        chunk_size: chunk(size),
        events: true,
        poll: Some(Duration::from_millis(10)),
    }
}

/// Follows a file, with a callback that does nothing.
#[track_caller]
pub fn follow(path: &Path, options: FollowOptions) -> Following {
    follow_with(path, options, || ())
}

#[track_caller]
pub fn follow_with(
    path: &Path,
    options: FollowOptions,
    on_change: impl Fn() + Send + Sync + 'static,
) -> Following {
    let path = path.to_owned();
    guarded("follow", move || FileLog::follow(&path, options, on_change))
        .expect("follow the test file")
}

/// `FileLog::open_with_chunk_size` of the file as it is now.
pub fn fresh_load(path: &Path, size: Option<usize>) -> FileLog {
    FileLog::open_with_chunk_size(path, chunk(size)).expect("open the test file")
}

// Waiting

/// Runs `work` on its own thread and returns what it returns. Fails the test
/// if that takes longer than the guard.
#[track_caller]
pub fn guarded<T: Send + 'static>(what: &str, work: impl FnOnce() -> T + Send + 'static) -> T {
    let (sender, receiver) = mpsc::channel();
    thread::Builder::new()
        .name("guarded".to_owned())
        .spawn(move || {
            let _ = sender.send(work());
        })
        .expect("start a thread");
    match receiver.recv_timeout(GUARD) {
        Ok(value) => value,
        Err(RecvTimeoutError::Timeout) => panic!("{what} did not return within {GUARD:?}"),
        Err(RecvTimeoutError::Disconnected) => panic!("{what} panicked"),
    }
}

/// Polls `done` until it is true. Fails the test after the guard.
#[track_caller]
pub fn poll_until(what: &str, mut done: impl FnMut() -> bool) {
    let start = Instant::now();
    while !done() {
        assert!(start.elapsed() < GUARD, "waited {GUARD:?} for {what}");
        thread::sleep(Duration::from_micros(200));
    }
}

/// Waits until everything seen of the file is indexed.
#[track_caller]
pub fn wait_until_caught_up(following: &Following) {
    poll_until("the file to be indexed", || {
        assert_eq!(following.error(), None, "following has ended");
        let progress = following.progress();
        progress.indexed == progress.total
    });
}

/// Looks at the file and waits until all of it is indexed. Returns its
/// length.
#[track_caller]
pub fn settle(following: &Following) -> u64 {
    let len = following.check().expect("read the length of the file");
    poll_until("what was appended to be indexed", || {
        assert_eq!(following.error(), None, "following has ended");
        following.progress().indexed == len
    });
    len
}

// Panics

/// Panics on threads that are not of the tests, which no test would see.
static PANICS: Mutex<Vec<String>> = Mutex::new(Vec::new());

pub fn watch_for_panics() {
    static ONCE: Once = Once::new();
    ONCE.call_once(|| {
        let before = panic::take_hook();
        panic::set_hook(Box::new(move |info| {
            let thread = thread::current();
            let name = thread.name().unwrap_or("unnamed");
            let of_the_tests = ["ac", "guarded", "main"]
                .iter()
                .any(|start| name.starts_with(start));
            if !of_the_tests {
                PANICS.lock().unwrap().push(format!("{name}: {info}"));
            }
            before(info);
        }));
    });
}

#[track_caller]
pub fn assert_no_panics() {
    let panics = PANICS.lock().unwrap();
    assert!(panics.is_empty(), "panics in the background: {panics:?}");
}

// Lines

/// The naive reference of AC-7 of spec M1-1.
pub fn reference(bytes: &[u8]) -> Vec<String> {
    split_lines(bytes)
        .into_iter()
        .map(|text| String::from_utf8_lossy(text).into_owned())
        .collect()
}

/// The lines of the reference, as bytes.
pub fn split_lines(bytes: &[u8]) -> Vec<&[u8]> {
    let bytes = bytes.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(bytes);
    bytes
        .split_inclusive(|&byte| byte == b'\n')
        .map(|line| match line.strip_suffix(b"\n") {
            Some(text) => text.strip_suffix(b"\r").unwrap_or(text),
            None => line,
        })
        .collect()
}

/// How many lines of these bytes have their line ending.
pub fn complete_lines(bytes: &[u8]) -> u64 {
    bytes.iter().filter(|&&byte| byte == b'\n').count() as u64
}

/// Columns to compare lines in.
const COLUMNS: [Range<u64>; 4] = [0..u64::MAX, 0..3, 2..9, 40..70];

/// Checks that two logs are equal: the counts, and every line, its parts and
/// its characters.
#[track_caller]
pub fn assert_equal(log: &FileLog, fresh: &FileLog, what: &str) {
    assert_equal_every(log, fresh, 1, what);
}

/// Like `assert_equal`, with the parts and the characters of only every
/// `step`-th line, and of the last one.
#[track_caller]
pub fn assert_equal_every(log: &FileLog, fresh: &FileLog, step: u64, what: &str) {
    let count = fresh.line_count();
    assert_eq!(log.line_count(), count, "{what}: line count");
    assert_eq!(
        log.complete_lines(),
        fresh.complete_lines(),
        "{what}: complete lines"
    );
    for index in 0..count {
        let (line, expected) = (log.line(index), fresh.line(index));
        assert!(expected.is_some(), "{what}: line {index} of the fresh load");
        assert!(line == expected, "{what}: line {index} differs");
        if index % step != 0 && index + 1 != count {
            continue;
        }
        for columns in COLUMNS {
            assert!(
                log.part(index, columns.clone()) == fresh.part(index, columns.clone()),
                "{what}: part {columns:?} of line {index} differs"
            );
            assert!(
                log.characters(index, columns.clone()) == fresh.characters(index, columns.clone()),
                "{what}: characters {columns:?} of line {index} differ"
            );
        }
    }
    for index in [count, count + 1, u64::MAX] {
        assert_eq!(log.line(index), None, "{what}: line {index}, past the end");
        assert_eq!(log.part(index, 0..9), None, "{what}: part of line {index}");
    }
}

/// Checks the counts and every line against the bytes of the file.
#[track_caller]
pub fn assert_holds(log: &FileLog, bytes: &[u8], what: &str) {
    let expected = reference(bytes);
    assert_eq!(log.line_count(), expected.len() as u64, "{what}: count");
    assert_eq!(
        log.complete_lines(),
        complete_lines(bytes),
        "{what}: complete lines"
    );
    for (index, text) in expected.iter().enumerate() {
        assert!(
            log.line(index as u64).as_ref() == Some(text),
            "{what}: line {index} is not that of the reference"
        );
    }
    assert_eq!(
        log.line(expected.len() as u64),
        None,
        "{what}: past the end"
    );
}

/// A snapshot with everything it told when it was taken.
pub struct Kept {
    pub log: FileLog,
    count: u64,
    complete: u64,
    file_len: u64,
    lines: Vec<String>,
}

impl Kept {
    #[track_caller]
    pub fn new(log: FileLog) -> Self {
        let lines = (0..log.line_count())
            .map(|index| log.line(index).expect("a line of a new snapshot"))
            .collect();
        Self {
            count: log.line_count(),
            complete: log.complete_lines(),
            file_len: log.file_len(),
            lines,
            log,
        }
    }

    /// AC-7.
    #[track_caller]
    pub fn assert_unchanged(&self, when: &str) {
        let what = format!("a snapshot of {} lines, {when}", self.count);
        assert_eq!(self.log.line_count(), self.count, "{what}: count");
        assert_eq!(
            self.log.complete_lines(),
            self.complete,
            "{what}: complete lines"
        );
        assert_eq!(self.log.file_len(), self.file_len, "{what}: file_len");
        for (index, text) in self.lines.iter().enumerate() {
            assert!(
                self.log.line(index as u64).as_ref() == Some(text),
                "{what}: line {index} changed"
            );
        }
        assert_eq!(self.log.line(self.count), None, "{what}: past the end");
    }

    /// AC-8.
    #[track_caller]
    pub fn assert_goes_on_from(&self, earlier: &Self) {
        assert!(self.count >= earlier.count, "fewer lines than before");
        assert!(
            self.complete >= earlier.complete,
            "fewer complete lines than before"
        );
        let complete = earlier.complete as usize;
        assert!(
            self.lines[..complete] == earlier.lines[..complete],
            "a complete line has another text than before"
        );
    }
}

// The callback

/// What a call of the callback saw.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Note {
    pub lines: u64,
    pub progress: Progress,
}

#[derive(Default)]
struct Noted {
    count: u64,
    threads: HashSet<ThreadId>,
    last: Option<Note>,
}

/// The calls of a callback. It knows its `Following` only weakly.
#[derive(Default)]
pub struct Calls {
    /// Held during a call, so that the last note is that of the last call.
    calling: Mutex<()>,
    noted: Mutex<Noted>,
    following: OnceLock<Weak<Following>>,
}

impl Calls {
    fn call(&self) {
        let _calling = self.calling.lock().unwrap();
        {
            let mut noted = self.noted.lock().unwrap();
            noted.count += 1;
            noted.threads.insert(thread::current().id());
        }
        // Without the lock of the notes: if this never returns, the test
        // fails after the guard and does not hang.
        if let Some(following) = self.following.get().and_then(Weak::upgrade) {
            let note = Note {
                lines: following.snapshot().line_count(),
                progress: following.progress(),
            };
            self.noted.lock().unwrap().last = Some(note);
        }
    }

    pub fn count(&self) -> u64 {
        self.noted.lock().unwrap().count
    }

    pub fn threads(&self) -> HashSet<ThreadId> {
        self.noted.lock().unwrap().threads.clone()
    }

    /// What the last call saw. `None` before the first call after `follow`
    /// returned.
    pub fn last(&self) -> Option<Note> {
        self.noted.lock().unwrap().last
    }

    /// Waits until the last call saw this many lines, and a file of `len`
    /// bytes, all indexed.
    #[track_caller]
    pub fn wait_for(&self, lines: u64, len: u64) {
        let expected = Note {
            lines,
            progress: Progress {
                indexed: len,
                total: len,
            },
        };
        poll_until("a call that sees everything", || {
            self.last() == Some(expected)
        });
    }

    /// Waits until no more calls come for what has happened, and returns how
    /// many there were.
    pub fn wait_until_quiet(&self) -> u64 {
        let mut before = self.count();
        poll_until("the calls to end", || {
            thread::sleep(Duration::from_millis(500));
            let now = self.count();
            std::mem::replace(&mut before, now) == now
        });
        before
    }
}

/// Follows a file with a callback that notes its calls.
#[track_caller]
pub fn follow_noted(path: &Path, options: FollowOptions) -> (Arc<Following>, Arc<Calls>) {
    let calls = Arc::new(Calls::default());
    let callback = Arc::clone(&calls);
    let following = Arc::new(follow_with(path, options, move || callback.call()));
    calls
        .following
        .set(Arc::downgrade(&following))
        .expect("set once");
    (following, calls)
}

// Content

/// Lines of different lengths, with multi-byte characters, `\r\n` and lone `\r`.
pub fn varied_content(lines: usize) -> Vec<u8> {
    let mut bytes = Vec::new();
    for i in 0..lines {
        let text = match i % 5 {
            0 => format!("line {i} plain"),
            1 => format!("line {i} é€😀 {}", "x".repeat(i % 37)),
            2 => format!("line {i}\rwith a lone carriage return"),
            3 => String::new(),
            _ => format!("line {i} {}", "long ".repeat(i % 23)),
        };
        bytes.extend_from_slice(text.as_bytes());
        bytes.extend_from_slice(if i % 3 == 0 { b"\r\n" } else { b"\n" });
    }
    bytes
}

/// The content of a file of some MB, to be read with `SMALL_CHUNK`.
pub fn some_mb() -> Vec<u8> {
    let bytes = varied_content(80_000);
    assert!(bytes.len() as u64 > 2 * MIB);
    bytes
}

/// SplitMix64, for repeatable random numbers.
pub fn mix(state: &mut u64) -> u64 {
    *state = state.wrapping_add(0x9e37_79b9_7f4a_7c15);
    let mut z = *state;
    z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    z ^ (z >> 31)
}

fn fragment() -> impl Strategy<Value = Vec<u8>> {
    prop_oneof![
        5 => Just(b"\n".to_vec()),
        2 => Just(b"\r".to_vec()),
        3 => Just(b"\r\n".to_vec()),
        3 => "[abcABCK09 ]{1,6}".prop_map(String::into_bytes),
        2 => prop::sample::select(vec!["é", "É", "€", "😀", "日", "\t", "\u{212A}", "\u{FEFF}"])
            .prop_map(|text| text.as_bytes().to_vec()),
        1 => prop::sample::select(vec![
            &b"\xC3"[..],
            b"\xE2\x82",
            b"\xF0\x9F\x98",
            b"\xEF\xBB",
        ])
        .prop_map(<[u8]>::to_vec),
        1 => prop::sample::select(vec![0x80u8, 0xBF, 0xC0, 0xF8, 0xFE, 0xFF])
            .prop_map(|byte| vec![byte]),
    ]
}

/// Small files, and files of well over 300 lines. Never starts like UTF-16.
pub fn content() -> impl Strategy<Value = Vec<u8>> {
    prop_oneof![
        1 => Just(Vec::new()),
        12 => prop::collection::vec(fragment(), 0..40),
        4 => prop::collection::vec(fragment(), 900..1_500),
    ]
    .prop_map(|fragments| fragments.concat())
    .prop_filter("starts like UTF-16", |bytes| {
        !bytes.starts_with(b"\xFF\xFE") && !bytes.starts_with(b"\xFE\xFF")
    })
}

/// A chunk size from 1 byte to larger than a file of `len` bytes. `None` is
/// the default.
pub fn chunk_for(len: usize) -> impl Strategy<Value = Option<usize>> {
    prop_oneof![
        1 => Just(None),
        3 => (1..=8usize).prop_map(Some),
        3 => (1..=len + 1).prop_map(Some),
        3 => (len + 1..=2 * len + 2).prop_map(Some),
    ]
}

/// Content in 1 to 8 pieces, cut anywhere, with a chunk size. Its first
/// bytes are never part of a byte order mark.
pub fn pieces_and_chunk() -> impl Strategy<Value = (Vec<Vec<u8>>, Option<usize>)> {
    content()
        .prop_filter("starts like a byte order mark", |bytes| {
            !matches!(bytes.first(), Some(0xEF | 0xFE | 0xFF))
        })
        .prop_flat_map(|bytes| {
            let len = bytes.len();
            let pieces =
                prop::collection::vec(0..=len, 0..=7).prop_map(move |cuts| pieces(&bytes, cuts));
            (pieces, chunk_for(len))
        })
}

/// `bytes` cut at these places.
pub fn pieces(bytes: &[u8], mut cuts: Vec<usize>) -> Vec<Vec<u8>> {
    cuts.sort_unstable();
    cuts.push(bytes.len());
    let mut start = 0;
    cuts.into_iter()
        .map(|end| bytes[std::mem::replace(&mut start, end)..end].to_vec())
        .collect()
}

// The huge file of spec M1-2

/// Line 300 is the gap of 1 GiB, line 601 the gap of 16 TiB. Never read them.
pub const FIRST_GAP: u64 = 300;
pub const SECOND_GAP: u64 = 601;
/// Of the second group, only lines from here up are read.
const SECOND_GROUP_READ: u64 = 431;

pub struct HugeFile {
    pub dir: TempDir,
    pub path: PathBuf,
    /// Where each of the 603 lines starts.
    pub starts: Vec<u64>,
    pub len: u64,
}

/// 300 short lines, a gap of 1 GiB, `\n`, 300 short lines, a gap of 16 TiB,
/// `\nend\n`. Sparse: the gaps are made by seeking.
pub fn huge_file() -> HugeFile {
    let dir = temp_dir();
    let path = dir.path().join("huge.log");
    let mut file = File::create(&path).expect("create the huge file");
    let mut starts = Vec::with_capacity(603);
    let mut offset = 0;
    write_group(&mut file, &mut offset, &mut starts, "first");
    starts.push(offset);
    file.seek(SeekFrom::Current(GIB as i64)).unwrap();
    file.write_all(b"\n").unwrap();
    offset += GIB + 1;
    write_group(&mut file, &mut offset, &mut starts, "second");
    starts.push(offset);
    file.seek(SeekFrom::Current(16 * TIB as i64)).unwrap();
    file.write_all(b"\nend\n").unwrap();
    offset += 16 * TIB + 1;
    starts.push(offset);
    offset += 4;
    drop(file);
    assert_eq!(starts.len(), 603);
    assert_eq!(fs::metadata(&path).unwrap().len(), offset);
    HugeFile {
        dir,
        path,
        starts,
        len: offset,
    }
}

/// 300 short lines at `offset`.
fn write_group(file: &mut File, offset: &mut u64, starts: &mut Vec<u64>, name: &str) {
    let mut bytes = Vec::new();
    for i in 0..300 {
        starts.push(*offset + bytes.len() as u64);
        bytes.extend_from_slice(format!("{name} {i}\n").as_bytes());
    }
    file.write_all(&bytes).unwrap();
    *offset += bytes.len() as u64;
}

/// The text of a line of one of the two groups.
pub fn huge_line(index: u64) -> String {
    match index {
        0..FIRST_GAP => format!("first {index}"),
        FIRST_GAP | SECOND_GAP.. => panic!("line {index} is not in a group"),
        _ => format!("second {}", index - FIRST_GAP - 1),
    }
}

/// The lines below `count` that a test may read.
pub fn readable(count: u64) -> impl Iterator<Item = u64> {
    (0..count.min(SECOND_GAP)).filter(|index| !(FIRST_GAP..SECOND_GROUP_READ).contains(index))
}

#[track_caller]
pub fn assert_huge_lines(log: &FileLog) {
    let count = log.line_count();
    assert!(count <= SECOND_GAP, "{count} lines while indexing runs");
    for index in readable(count) {
        assert_eq!(log.line(index), Some(huge_line(index)), "line {index}");
    }
}

/// The first snapshot that has any lines.
#[track_caller]
pub fn first_lines(following: &Following) -> FileLog {
    poll_until("the first lines", || following.snapshot().line_count() > 0);
    following.snapshot()
}

/// Polls until a snapshot has 601 lines. Every count on the way is at most
/// 601.
#[track_caller]
pub fn wait_for_601(following: &Following) -> FileLog {
    poll_until("601 lines", || {
        let count = following.snapshot().line_count();
        assert!(count <= SECOND_GAP, "{count} lines before the gap ends");
        count == SECOND_GAP
    });
    following.snapshot()
}

#[track_caller]
pub fn assert_not_caught_up(following: &Following) {
    let progress = following.progress();
    assert!(
        progress.indexed < progress.total,
        "the huge file is indexed: {progress:?}"
    );
}
