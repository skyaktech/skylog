//! What the tests of spec M5-2 share: files that are cut, rewritten and
//! replaced, what a `Following` shows of them, series of such steps, and the
//! open handles of a file.
//!
//! Not part of `follow_support`, because it needs the interface of that spec.

// Each test binary uses a part of it.
#![allow(dead_code)]

use std::fs::{self, File, Metadata, OpenOptions};
use std::io::Write;
use std::os::unix::fs::{FileExt, MetadataExt};
use std::path::{Path, PathBuf};
use std::thread;
use std::time::{Duration, Instant};

use proptest::prelude::*;
use skylog_core::file::{FileLog, Following, Progress, Status};
use skylog_core::filter::{Case, Pattern, Scan, ScanError};
use skylog_core::search::{Direction, Search};
use skylog_core::selection::TextPosition;
use skylog_core::source::LineSource;
use tempfile::TempDir;

use crate::follow_support::*;

// Files

/// A file with the handles through which a test writes to it. They stay with
/// the file when it is renamed or deleted.
pub struct Writer {
    append: File,
    /// Opened without `append` and without `truncate`.
    in_place: File,
    /// What the file holds.
    pub bytes: Vec<u8>,
}

impl Writer {
    /// Writes a new file at the path, where none is.
    pub fn create(path: &Path, bytes: &[u8]) -> Self {
        let mut file = OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(path)
            .expect("create the test file");
        file.write_all(bytes).expect("write the test file");
        Self {
            append: append_handle(path),
            in_place: OpenOptions::new()
                .read(true)
                .write(true)
                .open(path)
                .expect("open the test file to write in place"),
            bytes: bytes.to_vec(),
        }
    }

    /// Writes another file beside the path and renames it over the path.
    pub fn rename_over(path: &Path, bytes: &[u8]) -> Self {
        let beside = path.with_file_name("beside.log");
        let writer = Self::create(&beside, bytes);
        fs::rename(&beside, path).expect("rename the other file over the path");
        writer
    }

    pub fn append(&mut self, bytes: &[u8]) {
        self.append.write_all(bytes).expect("append");
        self.bytes.extend_from_slice(bytes);
    }

    pub fn cut(&mut self, len: usize) {
        assert!(len <= self.bytes.len(), "a cut makes no file longer");
        self.in_place.set_len(len as u64).expect("cut");
        self.bytes.truncate(len);
    }

    /// Writes over what is there, and past the end if `bytes` go on.
    pub fn write_at(&mut self, at: usize, bytes: &[u8]) {
        self.in_place
            .write_all_at(bytes, at as u64)
            .expect("write in place");
        let end = at + bytes.len();
        if self.bytes.len() < end {
            self.bytes.resize(end, 0);
        }
        self.bytes[at..end].copy_from_slice(bytes);
    }

    pub fn len(&self) -> u64 {
        self.bytes.len() as u64
    }

    pub fn metadata(&self) -> Metadata {
        self.in_place.metadata().expect("stat the test file")
    }

    pub fn set_modified(&self, time: std::time::SystemTime) {
        self.in_place.set_modified(time).expect("set the time");
    }

    /// A fresh load. Of a copy, because the file may be at no path.
    pub fn fresh(&self, size: Option<usize>) -> FileLog {
        let mut held = vec![0; self.metadata().len() as usize];
        self.in_place
            .read_exact_at(&mut held, 0)
            .expect("read the test file");
        assert!(held == self.bytes, "the test lost track of its file");
        // The folder may go: the log reads through its open handle.
        let dir = temp_dir();
        fresh_load(&write_file(&dir, "copy.log", &self.bytes), size)
    }
}

/// A new folder with `app.log` in it.
pub fn new_file(bytes: &[u8]) -> (TempDir, PathBuf, Writer) {
    let dir = temp_dir();
    let path = dir.path().join("app.log");
    let writer = Writer::create(&path, bytes);
    (dir, path, writer)
}

// What a `Following` shows

pub fn lines_of(log: &FileLog) -> Vec<Option<String>> {
    (0..log.line_count()).map(|index| log.line(index)).collect()
}

/// What a caller sees.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Shown {
    pub generation: u64,
    pub status: Status,
    pub lines: Vec<Option<String>>,
}

impl Shown {
    pub fn of(following: &Following) -> Self {
        let snapshot = following.snapshot();
        Self {
            generation: snapshot.generation(),
            status: following.status(),
            lines: lines_of(&snapshot),
        }
    }

    /// The lines of a file with these bytes.
    pub fn new(generation: u64, status: Status, bytes: &[u8]) -> Self {
        Self {
            generation,
            status,
            lines: reference(bytes).into_iter().map(Some).collect(),
        }
    }
}

/// Waits until all of this is shown together, without `check()`.
#[track_caller]
pub fn wait_for_shown(following: &Following, expected: &Shown, what: &str) {
    let start = Instant::now();
    loop {
        let shown = Shown::of(following);
        if shown == *expected {
            return;
        }
        assert!(
            start.elapsed() < GUARD,
            "waited {GUARD:?} for {what}: generation {}, {:?}, {} lines, not {}, {:?}, {}",
            shown.generation,
            shown.status,
            shown.lines.len(),
            expected.generation,
            expected.status,
            expected.lines.len()
        );
        thread::sleep(Duration::from_micros(200));
    }
}

/// Settles, and checks that everything is that of the file of `writer`, in
/// its load `generation`. Returns the snapshot.
#[track_caller]
pub fn check_settled(
    following: &Following,
    writer: &Writer,
    size: Option<usize>,
    generation: u64,
    status: Status,
    what: &str,
) -> FileLog {
    let len = writer.len();
    assert_eq!(settle(following), len, "{what}: length");
    let progress = Progress {
        indexed: len,
        total: len,
    };
    assert_eq!(following.progress(), progress, "{what}");
    assert_eq!(following.status(), status, "{what}");
    let snapshot = following.snapshot();
    assert_eq!(snapshot.generation(), generation, "{what}: generation");
    assert_eq!(snapshot.file_len(), len, "{what}: file_len");
    assert_holds(&snapshot, &writer.bytes, what);
    assert_equal(&snapshot, &writer.fresh(size), what);
    snapshot
}

// Reading whatever is there

/// Reads, scans and searches a snapshot whose file may hold anything by now.
#[track_caller]
pub fn read_scan_and_search(log: &FileLog) {
    let _ = (log.complete_lines(), log.file_len(), log.generation());
    for index in 0..=log.line_count() {
        let _ = log.line(index);
        let _ = log.part(index, 0..80);
        let _ = log.characters(index, 0..80);
    }
    let pattern = Pattern::text("line", Case::Insensitive).expect("a valid text");
    let scan = Scan::file(log, &pattern);
    let result = guarded("a scan of any snapshot", move || scan.wait());
    assert!(
        matches!(result, Ok(_) | Err(ScanError::Unreadable)),
        "{result:?}"
    );
    for direction in [Direction::Forward, Direction::Backward] {
        let from = TextPosition { line: 0, column: 0 };
        let search = Search::file(log, &pattern, from, direction, None);
        let result = guarded("a search of any snapshot", move || search.wait());
        assert!(
            matches!(result, Ok(_) | Err(ScanError::Unreadable)),
            "{result:?}"
        );
    }
}

// Series of steps

/// A step of AC-22.
#[derive(Clone, Debug)]
pub enum Step {
    Append(Vec<u8>),
    /// To this many bytes, modulo one more than the file has.
    Cut(usize),
    /// Writes this byte over the first one, or a `Z` if it is the same.
    First(u8),
    RenameOver(Vec<u8>),
    Delete,
    /// A new file, when none is at the path.
    New(Vec<u8>),
}

/// The followed file, when there is a settle after each step.
pub struct World {
    pub dir: TempDir,
    pub path: PathBuf,
    pub writer: Writer,
    at_path: bool,
    /// How many loads there were after the first.
    pub loads: u64,
}

impl World {
    pub fn new(bytes: &[u8]) -> Self {
        let (dir, path, writer) = new_file(bytes);
        Self {
            dir,
            path,
            writer,
            at_path: true,
            loads: 0,
        }
    }

    pub fn status(&self) -> Status {
        if self.at_path {
            Status::Followed
        } else {
            Status::Missing
        }
    }

    /// Does the step, if it changes anything.
    pub fn apply(&mut self, step: &Step) {
        match step {
            Step::Append(bytes) => self.writer.append(bytes),
            Step::Cut(to) => {
                let len = self.writer.bytes.len();
                let to = to % (len + 1);
                if to < len {
                    self.writer.cut(to);
                    self.loads += 1;
                }
            }
            Step::First(byte) => {
                if let Some(&first) = self.writer.bytes.first() {
                    let byte = if first == *byte { b'Z' } else { *byte };
                    self.writer.write_at(0, &[byte]);
                    self.loads += 1;
                }
            }
            Step::RenameOver(bytes) => {
                self.writer = Writer::rename_over(&self.path, bytes);
                self.at_path = true;
                self.loads += 1;
            }
            Step::Delete => {
                if self.at_path {
                    fs::remove_file(&self.path).expect("delete the file");
                    self.at_path = false;
                }
            }
            Step::New(bytes) => {
                if !self.at_path {
                    self.writer = Writer::create(&self.path, bytes);
                    self.at_path = true;
                    self.loads += 1;
                }
            }
        }
    }
}

/// 64 cases. Making a failure smaller ends after a minute: if a load never
/// ends, each try waits for the guard.
pub fn small_cases() -> ProptestConfig {
    ProptestConfig {
        max_shrink_time: 60_000,
        ..ProptestConfig::with_cases(64)
    }
}

/// Content whose first byte is not that of a byte order mark.
pub fn unmarked_content() -> impl Strategy<Value = Vec<u8>> {
    content().prop_filter("starts like a byte order mark", |bytes| {
        !matches!(bytes.first(), Some(0xEF | 0xFE | 0xFF))
    })
}

pub fn some_step() -> impl Strategy<Value = Step> {
    prop_oneof![
        3 => unmarked_content().prop_map(Step::Append),
        3 => any::<u16>().prop_map(|to| Step::Cut(to.into())),
        2 => prop::sample::select(b"ab\n\r \x80".to_vec()).prop_map(Step::First),
        2 => unmarked_content().prop_map(Step::RenameOver),
        2 => Just(Step::Delete),
        3 => unmarked_content().prop_map(Step::New),
    ]
}

// Handles, as in `follow_end.rs`

/// How often an entry of `/dev/fd` is tried before it counts as no file.
const TRIES: usize = 20;

/// The metadata of every entry of `/dev/fd` that is a file. An entry that
/// cannot be read is none: the kqueue of a watcher is one. `None` if the
/// entries could not be listed to their end.
fn open_files() -> Option<Vec<Metadata>> {
    let mut files = Vec::new();
    for entry in fs::read_dir("/dev/fd").expect("list /dev/fd") {
        let path = entry.ok()?.path();
        // Reading an open file fails now and then while other threads open
        // and close files, so one failure tells nothing.
        let metadata = (0..TRIES).find_map(|attempt| {
            if attempt > 0 {
                thread::sleep(Duration::from_millis(1));
            }
            fs::metadata(&path).ok()
        });
        files.extend(metadata.filter(Metadata::is_file));
    }
    Some(files)
}

/// How many files the process has open.
pub fn count_open_files() -> usize {
    surely(open_files).len()
}

/// How many handles of this file are open, those of the test included. On
/// macOS an entry of `/dev/fd` has the inode of its file but not the device,
/// so the length tells the file apart instead.
pub fn handles(file: &Metadata) -> usize {
    surely(open_files)
        .iter()
        .filter(|entry| entry.ino() == file.ino() && entry.len() == file.len())
        .count()
}

fn surely<T>(mut look: impl FnMut() -> Option<T>) -> T {
    let mut found = None;
    poll_until("a complete look at /dev/fd", || {
        found = look();
        found.is_some()
    });
    found.expect("polled until known")
}
