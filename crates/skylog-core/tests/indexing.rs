//! Opening a log in the background: reading lines while it is indexed, the
//! progress, and cancelling. Spec M1-2.
//!
//! Tests that need indexing to be still running use the huge sparse file of
//! the test plan, which takes more than 10 minutes to index. Each of them
//! cancels or drops its `Indexing`. Waiting is guarded by 60 seconds, so that
//! a hang or a full read fails the test. That is a guard, not a speed limit.

use std::error::Error;
use std::fmt::Debug;
use std::fs::{self, File, OpenOptions};
use std::io::{BufWriter, ErrorKind, Seek, SeekFrom, Write};
use std::num::NonZeroUsize;
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::mpsc::{self, RecvTimeoutError};
use std::thread;
use std::time::{Duration, Instant};

use proptest::prelude::*;
use skylog_core::file::{FileLog, IndexError, Indexing, OpenError, Progress};
use skylog_core::source::LineSource;
use tempfile::TempDir;

const KIB: u64 = 1024;
const MIB: u64 = 1024 * KIB;
const GIB: u64 = 1024 * MIB;
const TIB: u64 = 1024 * GIB;

/// A guard against a hang or a full read of the huge file, not a speed limit.
const GUARD: Duration = Duration::from_secs(60);

/// The small chunk size for the file of some MB.
const SMALL_CHUNK: usize = 1024;

fn temp_dir() -> TempDir {
    tempfile::tempdir().expect("make a temporary folder")
}

fn write_file(dir: &TempDir, name: &str, bytes: &[u8]) -> PathBuf {
    let path = dir.path().join(name);
    fs::write(&path, bytes).expect("write the test file");
    path
}

fn chunk(size: usize) -> NonZeroUsize {
    NonZeroUsize::new(size).expect("chunk size is not 0")
}

fn append(path: &Path, bytes: &[u8]) {
    let mut file = OpenOptions::new().append(true).open(path).unwrap();
    file.write_all(bytes).unwrap();
}

fn cut(path: &Path, len: u64) {
    OpenOptions::new()
        .write(true)
        .open(path)
        .unwrap()
        .set_len(len)
        .unwrap();
}

/// The naive reference of AC-7 of spec M1-1.
fn reference(bytes: &[u8]) -> Vec<String> {
    let bytes = bytes.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(bytes);
    bytes
        .split_inclusive(|&byte| byte == b'\n')
        .map(|line| {
            let text = match line.strip_suffix(b"\n") {
                Some(text) => text.strip_suffix(b"\r").unwrap_or(text),
                None => line,
            };
            String::from_utf8_lossy(text).into_owned()
        })
        .collect()
}

/// SplitMix64, for repeatable random orders.
fn mix(state: &mut u64) -> u64 {
    *state = state.wrapping_add(0x9e37_79b9_7f4a_7c15);
    let mut z = *state;
    z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    z ^ (z >> 31)
}

fn shuffled(items: impl IntoIterator<Item = u64>, seed: u64) -> Vec<u64> {
    let mut order: Vec<u64> = items.into_iter().collect();
    let mut state = seed;
    for i in (1..order.len()).rev() {
        let j = (mix(&mut state) % (i as u64 + 1)) as usize;
        order.swap(i, j);
    }
    order
}

/// Lines of different lengths, with multi-byte characters, `\r\n` and lone `\r`.
fn varied_content(lines: usize) -> Vec<u8> {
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

/// The file of some MB of AC-6, read with `SMALL_CHUNK`.
fn some_mb() -> Vec<u8> {
    let bytes = varied_content(80_000);
    assert!(bytes.len() as u64 > 2 * MIB);
    bytes
}

/// Runs `work` on its own thread and returns what it returns. Fails the test
/// if that takes longer than the guard.
fn guarded<T: Send + 'static>(what: &str, work: impl FnOnce() -> T + Send + 'static) -> T {
    let (sender, receiver) = mpsc::channel();
    thread::spawn(move || {
        let _ = sender.send(work());
    });
    match receiver.recv_timeout(GUARD) {
        Ok(value) => value,
        Err(RecvTimeoutError::Timeout) => panic!("{what} did not return within {GUARD:?}"),
        Err(RecvTimeoutError::Disconnected) => panic!("{what} panicked"),
    }
}

/// Polls `done` until it is true. Fails the test after the guard.
fn poll_until(what: &str, mut done: impl FnMut() -> bool) {
    let start = Instant::now();
    while !done() {
        assert!(start.elapsed() < GUARD, "waited {GUARD:?} for {what}");
        thread::sleep(Duration::from_millis(1));
    }
}

fn open_background(path: &Path) -> Indexing {
    let path = path.to_owned();
    guarded("open_in_background", move || {
        FileLog::open_in_background(&path)
    })
    .expect("open the test file in the background")
}

fn open_background_chunked(path: &Path, size: usize) -> Indexing {
    let path = path.to_owned();
    guarded("open_in_background_with_chunk_size", move || {
        FileLog::open_in_background_with_chunk_size(&path, chunk(size))
    })
    .expect("open the test file in the background")
}

fn wait(indexing: Indexing) -> Result<FileLog, IndexError> {
    guarded("wait", move || indexing.wait())
}

fn wait_until_finished(indexing: &Indexing) {
    poll_until("is_finished()", || indexing.is_finished());
}

/// The first snapshot that has any lines.
fn first_lines(indexing: &Indexing) -> FileLog {
    let mut found = None;
    poll_until("the first lines", || {
        let snapshot = indexing.snapshot();
        let has_lines = snapshot.line_count() > 0;
        if has_lines {
            found = Some(snapshot);
        }
        has_lines
    });
    found.expect("polled until found")
}

fn assert_cancelled(result: Result<FileLog, IndexError>) {
    match result {
        Err(error @ IndexError::Cancelled) => {
            let error: &dyn Error = &error;
            assert!(!error.to_string().is_empty(), "Cancelled has no message");
        }
        other => panic!("expected IndexError::Cancelled, got {other:?}"),
    }
}

/// Checks the count and every line against the reference.
fn assert_matches_reference(log: &FileLog, expected: &[String]) {
    assert_eq!(log.line_count(), expected.len() as u64, "line count");
    for (index, text) in expected.iter().enumerate() {
        assert!(
            log.line(index as u64).as_ref() == Some(text),
            "line {index} differs"
        );
    }
    assert_eq!(log.line(expected.len() as u64), None, "past the last line");
}

// The huge file

/// Line 300 is the gap of 1 GiB, line 601 the gap of 16 TiB.
const FIRST_GAP: u64 = 300;
const SECOND_GAP: u64 = 601;
/// Of the second group, only lines from here up are read.
const SECOND_GROUP_READ: u64 = 431;

struct HugeFile {
    _dir: TempDir,
    path: PathBuf,
    /// Where each of the 603 lines starts.
    starts: Vec<u64>,
    len: u64,
}

impl HugeFile {
    /// Where line `index` ends, its line ending included.
    fn end(&self, index: u64) -> u64 {
        self.starts
            .get(index as usize + 1)
            .copied()
            .unwrap_or(self.len)
    }
}

/// 300 short lines, a gap of 1 GiB, `\n`, 300 short lines, a gap of 16 TiB,
/// `\nend\n`. Sparse: the gaps are made by seeking.
fn huge_file() -> HugeFile {
    let dir = temp_dir();
    let path = dir.path().join("huge.log");
    let mut starts = Vec::with_capacity(603);
    let mut offset = 0;
    {
        let mut file = File::create(&path).expect("create the huge file");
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
    }
    assert_eq!(starts.len(), 603);
    assert_eq!(fs::metadata(&path).unwrap().len(), offset);
    HugeFile {
        _dir: dir,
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
fn huge_line(index: u64) -> String {
    match index {
        0..FIRST_GAP => format!("first {index}"),
        FIRST_GAP | SECOND_GAP.. => panic!("line {index} is not in a group"),
        _ => format!("second {}", index - FIRST_GAP - 1),
    }
}

/// The lines below `count` that a test may read: never a gap, and of the
/// second group only lines from 431 up.
fn readable(count: u64) -> impl Iterator<Item = u64> {
    (0..count.min(SECOND_GAP)).filter(|index| !(FIRST_GAP..SECOND_GROUP_READ).contains(index))
}

fn assert_huge_lines(log: &FileLog) {
    let count = log.line_count();
    assert!(count <= SECOND_GAP, "{count} lines while indexing runs");
    for index in readable(count) {
        assert_eq!(log.line(index), Some(huge_line(index)), "line {index}");
    }
}

/// Polls until a snapshot has 601 lines. Every count on the way is at most 601.
fn wait_for_601(indexing: &Indexing) -> FileLog {
    let mut found = None;
    poll_until("601 lines", || {
        let snapshot = indexing.snapshot();
        let count = snapshot.line_count();
        assert!(
            count <= SECOND_GAP,
            "{count} lines before the second gap ends"
        );
        if count == SECOND_GAP {
            found = Some(snapshot);
        }
        count == SECOND_GAP
    });
    found.expect("polled until found")
}

/// What a snapshot of the huge file read: its count and the readable lines.
fn huge_texts(log: &FileLog) -> (u64, Vec<Option<String>>) {
    let count = log.line_count();
    (
        count,
        readable(count).map(|index| log.line(index)).collect(),
    )
}

// The file with one gap of 5 GiB

const GAP_FILE_LINES: u64 = 302;

/// `first\n`, a gap of 5 GiB, `\n`, then 300 lines, the last one with or
/// without `\n`.
fn gap_file(final_newline: bool) -> (TempDir, PathBuf, u64) {
    let dir = temp_dir();
    let path = dir.path().join("gap.log");
    let mut file = File::create(&path).expect("create the sparse file");
    file.write_all(b"first\n").unwrap();
    file.seek(SeekFrom::Current(5 * GIB as i64)).unwrap();
    file.write_all(b"\n").unwrap();
    let lines: Vec<String> = (0..300).map(|i| format!("line {i}")).collect();
    file.write_all(lines.join("\n").as_bytes()).unwrap();
    if final_newline {
        file.write_all(b"\n").unwrap();
    }
    drop(file);
    let len = fs::metadata(&path).unwrap().len();
    (dir, path, len)
}

/// The lines of `gap_file`, never the gap.
fn assert_gap_lines(log: &FileLog) {
    assert_eq!(log.line_count(), GAP_FILE_LINES, "line count");
    assert_eq!(log.line(0).as_deref(), Some("first"));
    for index in 130..GAP_FILE_LINES {
        assert_eq!(
            log.line(index),
            Some(format!("line {}", index - 2)),
            "line {index}"
        );
    }
    assert_eq!(log.line(GAP_FILE_LINES), None, "past the last line");
}

// Opening

#[test]
fn ac1_open_in_background_returns_while_the_file_is_indexed() {
    let huge = huge_file();
    let indexing = open_background(&huge.path);
    assert!(!indexing.is_finished());
    let chunked = open_background_chunked(&huge.path, FileLog::DEFAULT_CHUNK_SIZE);
    assert!(!chunked.is_finished());
}

fn background_results(path: &Path) -> [Result<Indexing, OpenError>; 2] {
    [
        FileLog::open_in_background(path),
        FileLog::open_in_background_with_chunk_size(path, chunk(16)),
    ]
}

#[test]
fn ac2_a_folder_is_not_a_file() {
    let dir = temp_dir();
    assert!(matches!(
        FileLog::open(dir.path()),
        Err(OpenError::NotAFile)
    ));
    for result in background_results(dir.path()) {
        assert!(
            matches!(result, Err(OpenError::NotAFile)),
            "expected NotAFile, got {result:?}"
        );
    }
}

#[test]
fn ac2_a_named_pipe_is_not_a_file_and_open_in_background_returns() {
    let dir = temp_dir();
    let path = dir.path().join("pipe");
    let status = Command::new("mkfifo")
        .arg(&path)
        .status()
        .expect("run mkfifo");
    assert!(status.success(), "mkfifo failed");

    let pipe = path.clone();
    let refused = guarded("open_in_background of a named pipe", move || {
        matches!(FileLog::open_in_background(&pipe), Err(OpenError::NotAFile))
    });
    assert!(refused, "open_in_background did not refuse with NotAFile");

    let refused = guarded(
        "open_in_background_with_chunk_size of a named pipe",
        move || {
            matches!(
                FileLog::open_in_background_with_chunk_size(&path, chunk(16)),
                Err(OpenError::NotAFile)
            )
        },
    );
    assert!(
        refused,
        "open_in_background_with_chunk_size did not refuse with NotAFile"
    );
}

#[test]
fn ac2_utf16_byte_order_marks_are_refused() {
    let dir = temp_dir();
    let cases: [(&str, &[u8]); 4] = [
        ("le.log", b"\xFF\xFEa\x00\n\x00"),
        ("be.log", b"\xFE\xFF\x00a\x00\n"),
        ("le-only.log", b"\xFF\xFE"),
        ("be-only.log", b"\xFE\xFF"),
    ];
    for (name, bytes) in cases {
        let path = write_file(&dir, name, bytes);
        assert!(matches!(FileLog::open(&path), Err(OpenError::Utf16)));
        for result in background_results(&path) {
            assert!(
                matches!(result, Err(OpenError::Utf16)),
                "{name}: expected Utf16, got {result:?}"
            );
        }
    }
}

#[test]
fn ac2_a_missing_file_is_not_found() {
    let dir = temp_dir();
    let path = dir.path().join("missing.log");
    for result in background_results(&path) {
        match result {
            Err(OpenError::Io(error)) => assert_eq!(error.kind(), ErrorKind::NotFound),
            other => panic!("expected OpenError::Io(NotFound), got {other:?}"),
        }
    }
}

#[test]
fn ac2_a_file_without_read_permission_is_denied() {
    use std::os::unix::fs::PermissionsExt;

    let dir = temp_dir();
    let path = write_file(&dir, "secret.log", b"a\nb\n");
    fs::set_permissions(&path, fs::Permissions::from_mode(0o000)).unwrap();
    let results = background_results(&path);
    fs::set_permissions(&path, fs::Permissions::from_mode(0o644)).unwrap();
    for result in results {
        match result {
            Err(OpenError::Io(error)) => assert_eq!(error.kind(), ErrorKind::PermissionDenied),
            other => panic!("expected OpenError::Io(PermissionDenied), got {other:?}"),
        }
    }
}

// While indexing runs

#[test]
fn ac3_lines_of_both_groups_are_read_while_indexing_runs() {
    let huge = huge_file();
    let indexing = open_background(&huge.path);
    let snapshot = wait_for_601(&indexing);
    assert_huge_lines(&snapshot);
    assert_eq!(snapshot.line(0).as_deref(), Some("first 0"));
    assert_eq!(snapshot.line(600).as_deref(), Some("second 299"));
    assert_huge_lines(&indexing.snapshot());
    assert!(!indexing.is_finished());
}

#[test]
fn ac4_the_second_gap_is_no_line_while_it_is_read() {
    let huge = huge_file();
    let indexing = open_background(&huge.path);
    // Every count on the way is at most 601.
    let snapshot = wait_for_601(&indexing);
    assert_eq!(snapshot.line(SECOND_GAP), None);

    // Well into the second gap, still 601.
    let into_gap = huge.starts[SECOND_GAP as usize] + 256 * MIB;
    poll_until("indexing 256 MiB into the second gap", || {
        assert!(indexing.snapshot().line_count() <= SECOND_GAP);
        indexing.progress().indexed > into_gap
    });
    let later = indexing.snapshot();
    assert_eq!(later.line_count(), SECOND_GAP);
    assert_eq!(later.line(SECOND_GAP), None);
    assert_eq!(later.line(SECOND_GAP + 1), None);
    assert_eq!(later.line(u64::MAX), None);
    assert!(!indexing.is_finished());
}

#[test]
fn ac4_a_last_line_without_newline_counts_only_when_whole() {
    let last = "the last line has no newline at all";
    let bytes = format!("a\n{last}");
    let dir = temp_dir();
    let path = write_file(&dir, "a.log", bytes.as_bytes());
    let indexing = open_background_chunked(&path, 1);
    let start = Instant::now();
    loop {
        let finished = indexing.is_finished();
        let snapshot = indexing.snapshot();
        let count = snapshot.line_count();
        assert!(count <= 2, "{count} lines");
        if count >= 1 {
            assert_eq!(snapshot.line(0).as_deref(), Some("a"));
        }
        if count == 2 {
            assert_eq!(snapshot.line(1).as_deref(), Some(last));
        }
        if finished {
            assert_eq!(count, 2);
            break;
        }
        assert!(start.elapsed() < GUARD, "indexing did not end");
    }
    let log = wait(indexing).expect("indexing completes");
    assert_eq!(log.line_count(), 2);
    assert_eq!(log.line(1).as_deref(), Some(last));
}

#[test]
fn ac5_a_snapshot_of_the_huge_file_never_changes() {
    let huge = huge_file();
    let indexing = open_background(&huge.path);
    let first = first_lines(&indexing);
    let first_seen = huge_texts(&first);
    assert_huge_lines(&first);

    let later = wait_for_601(&indexing);
    let later_seen = huge_texts(&later);
    assert_huge_lines(&later);
    assert_eq!(huge_texts(&first), first_seen, "after 601 lines were found");

    indexing.cancel();
    wait_until_finished(&indexing);
    assert_eq!(huge_texts(&first), first_seen, "after the cancel");
    assert_eq!(huge_texts(&later), later_seen, "after the cancel");

    assert_cancelled(wait(indexing));
    assert_eq!(huge_texts(&first), first_seen, "after wait");
    assert_eq!(huge_texts(&later), later_seen, "after wait");
    assert_eq!(first.line(first_seen.0), None);
    assert_eq!(later.line(SECOND_GAP), None);
}

/// A snapshot with its count and the text of some of its lines, read when it
/// was taken.
struct Kept {
    log: FileLog,
    count: u64,
    lines: Vec<(u64, Option<String>)>,
}

impl Kept {
    fn new(log: FileLog, all: bool) -> Self {
        let count = log.line_count();
        let step = if all { 1 } else { 97 };
        let mut indexes: Vec<u64> = (0..count).step_by(step).collect();
        indexes.extend(count.checked_sub(1));
        let lines = indexes
            .into_iter()
            .map(|index| (index, log.line(index)))
            .collect();
        Self { log, count, lines }
    }

    fn assert_unchanged(&self, when: &str) {
        assert_eq!(self.log.line_count(), self.count, "count {when}");
        for (index, text) in &self.lines {
            assert!(
                self.log.line(*index) == *text,
                "line {index} of a snapshot of {} lines changed {when}",
                self.count
            );
        }
        assert_eq!(self.log.line(self.count), None, "past the end {when}");
    }
}

#[test]
fn ac5_snapshots_of_a_file_of_some_mb_never_change_after_the_end() {
    let bytes = some_mb();
    let expected = reference(&bytes);
    let dir = temp_dir();
    let path = write_file(&dir, "a.log", &bytes);
    let indexing = open_background_chunked(&path, SMALL_CHUNK);

    // The first snapshot with lines, read whole, and up to 7 more.
    let first = Kept::new(first_lines(&indexing), true);
    let mut kept = vec![first];
    let start = Instant::now();
    while !indexing.is_finished() {
        let snapshot = indexing.snapshot();
        if kept.len() < 8 && snapshot.line_count() > kept[kept.len() - 1].count {
            kept.push(Kept::new(snapshot, false));
        }
        assert!(start.elapsed() < GUARD, "indexing did not end");
    }
    kept.push(Kept::new(indexing.snapshot(), false));
    for snapshot in &kept {
        snapshot.assert_unchanged("after the end");
    }

    let log = wait(indexing).expect("indexing completes");
    for snapshot in &kept {
        snapshot.assert_unchanged("after wait");
        for (index, text) in &snapshot.lines {
            assert!(
                text.as_ref() == Some(&expected[*index as usize]),
                "line {index} differs from the reference"
            );
        }
    }
    assert_matches_reference(&log, &expected);
}

#[test]
fn ac6_later_snapshots_grow_and_keep_the_text_of_earlier_ones() {
    let bytes = some_mb();
    let expected = reference(&bytes);
    let dir = temp_dir();
    let path = write_file(&dir, "a.log", &bytes);
    let indexing = open_background_chunked(&path, SMALL_CHUNK);

    let start = Instant::now();
    let mut previous = 0;
    let mut round = 0;
    loop {
        let finished = indexing.is_finished();
        let snapshot = indexing.snapshot();
        let count = snapshot.line_count();
        assert!(
            count >= previous,
            "{count} lines after a snapshot of {previous}"
        );
        assert!(count <= expected.len() as u64, "{count} lines");
        // The new lines all, the earlier ones a different sample each round.
        let old = (round % 61..previous).step_by(61);
        for index in old.chain(previous..count) {
            assert!(
                snapshot.line(index).as_ref() == Some(&expected[index as usize]),
                "line {index} of a snapshot of {count} lines"
            );
        }
        assert_eq!(snapshot.line(count), None);
        previous = count;
        round += 1;
        if finished {
            assert_matches_reference(&snapshot, &expected);
            break;
        }
        assert!(start.elapsed() < GUARD, "indexing did not end");
    }
    drop(indexing);
}

#[test]
fn ac7_progress_of_a_file_of_some_mb() {
    fn assert_traits<T: Debug + Clone + Copy + PartialEq + Eq>() {}
    assert_traits::<Progress>();

    let bytes = some_mb();
    let len = bytes.len() as u64;
    let dir = temp_dir();
    let path = write_file(&dir, "a.log", &bytes);
    let indexing = open_background_chunked(&path, SMALL_CHUNK);

    let start = Instant::now();
    let mut previous = 0;
    loop {
        let finished = indexing.is_finished();
        let progress = indexing.progress();
        assert_eq!(progress.total, len, "total");
        assert!(
            progress.indexed >= previous,
            "indexed went down from {previous} to {}",
            progress.indexed
        );
        assert!(progress.indexed <= len, "{progress:?}");
        previous = progress.indexed;
        if finished {
            break;
        }
        assert!(start.elapsed() < GUARD, "indexing did not end");
    }
    assert_eq!(
        indexing.progress(),
        Progress {
            indexed: len,
            total: len
        }
    );
    wait(indexing).expect("indexing completes");
}

#[test]
fn ac7_progress_of_the_huge_file() {
    let huge = huge_file();
    let indexing = open_background(&huge.path);
    let mut previous = 0;
    let mut check = |indexing: &Indexing| {
        let progress = indexing.progress();
        assert_eq!(progress.total, huge.len, "total");
        assert!(
            progress.indexed >= previous,
            "indexed went down from {previous} to {}",
            progress.indexed
        );
        assert!(progress.indexed <= huge.len, "{progress:?}");
        previous = progress.indexed;
    };
    check(&indexing);
    poll_until("601 lines", || {
        check(&indexing);
        indexing.snapshot().line_count() == SECOND_GAP
    });
    indexing.cancel();
    poll_until("is_finished()", || {
        check(&indexing);
        indexing.is_finished()
    });
    check(&indexing);
}

#[test]
fn ac7_progress_of_an_empty_file_is_0_of_0() {
    let dir = temp_dir();
    let path = write_file(&dir, "empty.log", b"");
    let none = Progress {
        indexed: 0,
        total: 0,
    };
    for indexing in [open_background(&path), open_background_chunked(&path, 1)] {
        assert_eq!(indexing.progress(), none);
        wait_until_finished(&indexing);
        assert_eq!(indexing.progress(), none);
        assert_eq!(wait(indexing).expect("indexing completes").line_count(), 0);
    }
}

#[test]
fn ac7_a_utf8_byte_order_mark_counts_in_both_numbers() {
    let dir = temp_dir();
    for (name, bytes, lines) in [
        ("bom.log", &b"\xEF\xBB\xBFa\nb\n"[..], 2),
        ("bom-only.log", b"\xEF\xBB\xBF", 0),
    ] {
        let path = write_file(&dir, name, bytes);
        let len = bytes.len() as u64;
        for indexing in [open_background(&path), open_background_chunked(&path, 2)] {
            assert_eq!(indexing.progress().total, len, "{name}");
            wait_until_finished(&indexing);
            assert_eq!(
                indexing.progress(),
                Progress {
                    indexed: len,
                    total: len
                },
                "{name}"
            );
            let log = wait(indexing).expect("indexing completes");
            assert_eq!(log.line_count(), lines, "{name}");
        }
    }
}

#[test]
fn ac8_many_threads_read_the_huge_file_while_it_is_indexed() {
    fn assert_traits<T: Debug + Send + Sync>() {}
    assert_traits::<Indexing>();

    let huge = huge_file();
    let indexing = open_background(&huge.path);
    let indexing = &indexing;
    thread::scope(|scope| {
        let threads: Vec<_> = (0..8u64)
            .map(|seed| {
                scope.spawn(move || {
                    let start = Instant::now();
                    let mut round = 0;
                    loop {
                        let snapshot = indexing.snapshot();
                        let count = snapshot.line_count();
                        assert!(count <= SECOND_GAP, "{count} lines");
                        for index in shuffled(readable(count), seed * 1_000 + round) {
                            assert_eq!(snapshot.line(index), Some(huge_line(index)));
                        }
                        if count == SECOND_GAP {
                            break;
                        }
                        round += 1;
                        assert!(start.elapsed() < GUARD, "601 lines not found");
                    }
                })
            })
            .collect();
        for (number, thread) in threads.into_iter().enumerate() {
            assert!(thread.join().is_ok(), "reading thread {number} failed");
        }
    });
    assert!(!indexing.is_finished());
}

#[test]
fn ac8_many_threads_read_a_file_of_some_mb_while_it_is_indexed() {
    let bytes = some_mb();
    let expected = reference(&bytes);
    let dir = temp_dir();
    let path = write_file(&dir, "a.log", &bytes);
    let indexing = open_background_chunked(&path, SMALL_CHUNK);
    let (indexing, expected) = (&indexing, &expected);
    thread::scope(|scope| {
        let threads: Vec<_> = (0..8u64)
            .map(|seed| {
                scope.spawn(move || {
                    let start = Instant::now();
                    let mut state = seed;
                    loop {
                        let finished = indexing.is_finished();
                        let snapshot = indexing.snapshot();
                        let count = snapshot.line_count();
                        if finished {
                            assert_eq!(count, expected.len() as u64);
                            for index in shuffled(0..count, seed) {
                                assert!(
                                    snapshot.line(index).as_ref()
                                        == Some(&expected[index as usize]),
                                    "line {index}"
                                );
                            }
                            break;
                        }
                        for _ in 0..count.min(200) {
                            let index = mix(&mut state) % count;
                            assert!(
                                snapshot.line(index).as_ref() == Some(&expected[index as usize]),
                                "line {index} of a snapshot of {count} lines"
                            );
                        }
                        assert!(start.elapsed() < GUARD, "indexing did not end");
                    }
                })
            })
            .collect();
        for (number, thread) in threads.into_iter().enumerate() {
            assert!(thread.join().is_ok(), "reading thread {number} failed");
        }
    });
}

#[test]
fn ac9_another_log_opens_while_a_huge_one_is_indexed() {
    let huge = huge_file();
    let indexing = open_background(&huge.path);
    first_lines(&indexing);

    // More than 64 MiB, so that it has many chunks.
    const LINES: u64 = 5_000_000;
    let dir = temp_dir();
    let other = dir.path().join("other.log");
    {
        let mut file = BufWriter::new(File::create(&other).unwrap());
        for i in 0..LINES {
            writeln!(file, "line {i:08}").unwrap();
        }
        file.flush().unwrap();
    }
    assert!(fs::metadata(&other).unwrap().len() > 64 * MIB);
    let check = |log: &FileLog| {
        assert_eq!(log.line_count(), LINES);
        let mut state = 9;
        let samples = (0..1_000).map(|_| mix(&mut state) % LINES);
        for index in samples.chain([0, 1, LINES / 2, LINES - 1]) {
            assert_eq!(log.line(index), Some(format!("line {index:08}")));
        }
        assert_eq!(log.line(LINES), None);
    };

    let path = other.clone();
    let log = guarded("open", move || FileLog::open(&path)).expect("open the other file");
    assert!(!indexing.is_finished());
    check(&log);

    let other_indexing = open_background(&other);
    wait_until_finished(&other_indexing);
    assert!(!indexing.is_finished());
    let log = wait(other_indexing).expect("the other file is indexed");
    check(&log);
    assert!(!indexing.is_finished());
}

// The end

fn fragment() -> impl Strategy<Value = Vec<u8>> {
    prop_oneof![
        5 => Just(b"\n".to_vec()),
        2 => Just(b"\r".to_vec()),
        3 => Just(b"\r\n".to_vec()),
        3 => "[a-z0-9 ]{1,6}".prop_map(String::into_bytes),
        2 => prop::sample::select(vec!["é", "€", "😀", "\u{FEFF}"])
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
fn content() -> impl Strategy<Value = Vec<u8>> {
    prop_oneof![
        1 => Just(Vec::new()),
        8 => prop::collection::vec(fragment(), 0..40),
        8 => prop::collection::vec(fragment(), 900..2_000),
    ]
    .prop_map(|fragments| fragments.concat())
    .prop_filter("starts like UTF-16", |bytes| {
        !bytes.starts_with(b"\xFF\xFE") && !bytes.starts_with(b"\xFE\xFF")
    })
}

/// Content with a chunk size from 1 byte to larger than the file. `None` is
/// the default chunk size.
fn content_and_chunk() -> impl Strategy<Value = (Vec<u8>, Option<usize>)> {
    content().prop_flat_map(|bytes| {
        let len = bytes.len();
        let chunk = prop_oneof![
            1 => Just(None),
            3 => (1..=8usize).prop_map(Some),
            3 => (1..=len + 1).prop_map(Some),
            3 => (len + 1..=2 * len + 2).prop_map(Some),
        ];
        (Just(bytes), chunk)
    })
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(256))]

    #[test]
    fn ac10_wait_matches_open_and_the_reference(
        (bytes, chunk_size) in content_and_chunk(),
    ) {
        let dir = temp_dir();
        let path = write_file(&dir, "a.log", &bytes);
        let expected = reference(&bytes);
        let count = expected.len() as u64;
        let (indexing, opened) = match chunk_size {
            None => (open_background(&path), FileLog::open(&path)),
            Some(size) => (
                open_background_chunked(&path, size),
                FileLog::open_with_chunk_size(&path, chunk(size)),
            ),
        };
        let opened = opened.expect("open the test file");
        let log = wait(indexing).expect("indexing completes");
        prop_assert_eq!(log.line_count(), count);
        prop_assert_eq!(opened.line_count(), count);
        for (index, text) in expected.iter().enumerate() {
            let index = index as u64;
            prop_assert_eq!(log.line(index), Some(text.clone()), "line {}", index);
            prop_assert_eq!(opened.line(index), Some(text.clone()), "line {}", index);
        }
        prop_assert_eq!(log.line(count), None);
    }
}

#[test]
fn ac10_an_empty_file_has_no_lines() {
    let dir = temp_dir();
    let path = write_file(&dir, "empty.log", b"");
    for indexing in [
        open_background(&path),
        open_background_chunked(&path, 1),
        open_background_chunked(&path, 16),
    ] {
        let log = wait(indexing).expect("indexing completes");
        assert_eq!(log.line_count(), 0);
        assert_eq!(log.line(0), None);
    }
}

#[test]
fn ac10_several_chunks_of_the_default_size() {
    let bytes = varied_content(300_000);
    assert!(bytes.len() > 2 * FileLog::DEFAULT_CHUNK_SIZE);
    let expected = reference(&bytes);
    let dir = temp_dir();
    let path = write_file(&dir, "a.log", &bytes);
    let log = wait(open_background(&path)).expect("indexing completes");
    assert_matches_reference(&log, &expected);
    let opened = FileLog::open(&path).expect("open the test file");
    assert_eq!(opened.line_count(), log.line_count());
}

#[test]
fn ac11_once_finished_a_snapshot_has_all_lines() {
    let dir = temp_dir();
    let cases: [(&str, Vec<u8>, usize); 3] = [
        ("varied.log", varied_content(5_000), 64),
        (
            "open-end.log",
            b"a\nb\r\nthe last line, no newline".to_vec(),
            3,
        ),
        ("some-mb.log", some_mb(), SMALL_CHUNK),
    ];
    for (name, bytes, chunk_size) in cases {
        let path = write_file(&dir, name, &bytes);
        let indexing = open_background_chunked(&path, chunk_size);
        wait_until_finished(&indexing);
        assert!(indexing.is_finished(), "{name}");
        assert_matches_reference(&indexing.snapshot(), &reference(&bytes));
    }
}

// Cancelling

#[test]
fn ac12_cancel_right_after_opening() {
    let huge = huge_file();

    let indexing = open_background(&huge.path);
    indexing.cancel();
    wait_until_finished(&indexing);
    assert_cancelled(wait(indexing));

    // `wait` without polling first.
    let indexing = open_background(&huge.path);
    indexing.cancel();
    assert_cancelled(wait(indexing));
}

#[test]
fn ac12_cancel_after_601_lines_were_found() {
    let huge = huge_file();

    let indexing = open_background(&huge.path);
    wait_for_601(&indexing);
    indexing.cancel();
    wait_until_finished(&indexing);
    assert_cancelled(wait(indexing));

    // `wait` without polling first.
    let indexing = open_background(&huge.path);
    wait_for_601(&indexing);
    indexing.cancel();
    assert_cancelled(wait(indexing));
}

#[test]
fn ac13_lines_found_before_a_cancel_can_still_be_read() {
    let huge = huge_file();
    let indexing = open_background(&huge.path);
    let early = first_lines(&indexing);
    let early_seen = huge_texts(&early);
    let later = wait_for_601(&indexing);
    indexing.cancel();
    wait_until_finished(&indexing);

    assert_eq!(huge_texts(&early), early_seen);
    assert_huge_lines(&early);
    assert_eq!(later.line_count(), SECOND_GAP);
    assert_huge_lines(&later);
    let fresh = indexing.snapshot();
    assert_eq!(fresh.line_count(), SECOND_GAP);
    assert_huge_lines(&fresh);
    assert_eq!(fresh.line(SECOND_GAP), None);

    assert_cancelled(wait(indexing));
    assert_huge_lines(&early);
    assert_huge_lines(&later);
    assert_eq!(fresh.line_count(), SECOND_GAP);
    assert_huge_lines(&fresh);
}

#[test]
fn ac14_cancel_after_the_end_changes_nothing() {
    let bytes = varied_content(5_000);
    let expected = reference(&bytes);
    let len = bytes.len() as u64;
    let dir = temp_dir();
    let path = write_file(&dir, "a.log", &bytes);
    for indexing in [open_background(&path), open_background_chunked(&path, 64)] {
        wait_until_finished(&indexing);
        indexing.cancel();
        assert!(indexing.is_finished());
        assert_eq!(
            indexing.progress(),
            Progress {
                indexed: len,
                total: len
            }
        );
        assert_matches_reference(&indexing.snapshot(), &expected);
        let log = wait(indexing).expect("the complete log, not a cancel");
        assert_matches_reference(&log, &expected);
    }
}

/// Whether this process has the file `(ino, len)` open, through any entry
/// of `/dev/fd`. Opens no handle to the file itself. On macOS an entry of
/// `/dev/fd` has the inode of its file but the device of `/dev`, so the
/// length tells the file apart instead.
///
/// `None` if an entry could not be read, which happens now and then while
/// other threads open and close files: the file may hide behind it.
fn is_open((ino, len): (u64, u64)) -> Option<bool> {
    let mut conclusive = true;
    for entry in fs::read_dir("/dev/fd").expect("list /dev/fd") {
        match entry.and_then(|entry| fs::metadata(entry.path())) {
            Ok(metadata) => {
                if metadata.is_file() && metadata.ino() == ino && metadata.len() == len {
                    return Some(true);
                }
            }
            Err(_) => conclusive = false,
        }
    }
    conclusive.then_some(false)
}

/// Polls `is_open` until it is sure.
fn surely_open(id: (u64, u64)) -> bool {
    let mut open = None;
    poll_until("a complete look at /dev/fd", || {
        open = is_open(id);
        open.is_some()
    });
    open.expect("polled until known")
}

fn file_id(path: &Path) -> (u64, u64) {
    let metadata = fs::metadata(path).expect("stat the test file");
    (metadata.ino(), metadata.len())
}

#[test]
fn ac15_dropping_indexing_cancels_and_snapshots_still_read() {
    let huge = huge_file();
    let id = file_id(&huge.path);
    assert!(!surely_open(id), "open before the test opened it");

    let indexing = open_background(&huge.path);
    let early = first_lines(&indexing);
    let early_seen = huge_texts(&early);
    let later = wait_for_601(&indexing);
    assert!(surely_open(id), "the file is not open while it is indexed");

    drop(indexing);
    assert_eq!(huge_texts(&early), early_seen);
    assert_huge_lines(&early);
    assert_eq!(later.line_count(), SECOND_GAP);
    assert_huge_lines(&later);

    drop(early);
    drop(later);
    poll_until("the file to be closed", || is_open(id) == Some(false));
}

#[test]
fn ac15_dropping_indexing_without_snapshots_closes_the_file() {
    let huge = huge_file();
    let id = file_id(&huge.path);

    let indexing = open_background(&huge.path);
    wait_for_601(&indexing);
    assert!(surely_open(id), "the file is not open while it is indexed");
    drop(indexing);
    poll_until("the file to be closed", || is_open(id) == Some(false));

    // Dropped right after opening.
    drop(open_background(&huge.path));
    poll_until("the file to be closed", || is_open(id) == Some(false));
}

// Files that change while they are being indexed

fn check_appended(final_newline: bool) {
    let (_dir, path, len) = gap_file(final_newline);
    let indexing = open_background(&path);
    append(&path, b"appended\nmore\nand no newline");
    assert_eq!(indexing.progress().total, len);
    wait_until_finished(&indexing);
    assert_eq!(
        indexing.progress(),
        Progress {
            indexed: len,
            total: len
        }
    );
    assert_gap_lines(&indexing.snapshot());
    let log = wait(indexing).expect("indexing completes");
    assert_gap_lines(&log);
}

#[test]
fn ac16_appended_bytes_are_not_part_of_a_log_with_final_newline() {
    check_appended(true);
}

#[test]
fn ac16_appended_bytes_are_not_part_of_a_log_without_final_newline() {
    check_appended(false);
}

#[test]
fn ac17_indexing_goes_on_after_the_file_is_deleted() {
    let (_dir, path, _) = gap_file(true);
    let indexing = open_background(&path);
    fs::remove_file(&path).unwrap();
    let log = wait(indexing).expect("indexing completes");
    assert_gap_lines(&log);
}

#[test]
fn ac17_indexing_goes_on_after_another_file_is_renamed_over_the_path() {
    let (dir, path, _) = gap_file(false);
    let indexing = open_background(&path);
    let other = write_file(&dir, "other.log", b"something else\nentirely\n");
    fs::rename(&other, &path).unwrap();
    let log = wait(indexing).expect("indexing completes");
    assert_gap_lines(&log);
}

/// Cuts the huge file at `at` after 601 lines were found, then checks AC-18
/// on the lines of every snapshot, through them and through the final log.
fn check_huge_cut(huge: &HugeFile, at: u64) {
    let indexing = open_background(&huge.path);
    let early = first_lines(&indexing);
    let later = wait_for_601(&indexing);
    let snapshots = [early, later];
    let seen: Vec<_> = snapshots.iter().map(huge_texts).collect();

    cut(&huge.path, at);
    let log = wait(indexing).expect("a log after the cut");
    for (snapshot, (count, _)) in snapshots.iter().zip(&seen) {
        assert!(
            log.line_count() >= *count,
            "{} lines after the cut, a snapshot had {count}",
            log.line_count()
        );
        for index in readable(*count) {
            let original = huge_line(index);
            for (source, line) in [("snapshot", snapshot.line(index)), ("log", log.line(index))] {
                if huge.end(index) <= at {
                    assert_eq!(
                        line.as_ref(),
                        Some(&original),
                        "{source}: line {index} before the cut"
                    );
                } else {
                    assert!(
                        line.is_none() || line.as_ref() == Some(&original),
                        "{source}: line {index} after the cut reads {line:?}"
                    );
                }
            }
        }
    }
}

#[test]
fn ac18_cut_in_the_middle_of_a_line_of_the_first_group() {
    let huge = huge_file();
    let at = huge.starts[150] + 3;
    assert!(huge.end(150) > at);
    check_huge_cut(&huge, at);
}

#[test]
fn ac18_cut_in_the_first_mib_of_the_second_gap() {
    let huge = huge_file();
    let at = huge.starts[SECOND_GAP as usize] + MIB / 2;
    check_huge_cut(&huge, at);
}
