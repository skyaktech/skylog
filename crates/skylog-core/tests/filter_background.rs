//! A scan while it runs, at its end, cancelled, on files that change, and
//! carried on over more lines. Spec M3-1, AC-13 to AC-29.
//!
//! Tests that need a scan to be still running use `Scan::lines` on the
//! endless log, `SyntheticLog::new(u64::MAX)`, which never ends. Each of them
//! cancels or drops its scan. Snapshots of it are compared with the first
//! and the last lines they cover, not with all of them. Waiting is guarded
//! by 60 seconds, so that a hang or a full scan fails the test. That is a
//! guard, not a speed limit. No test asserts that the scan of a file is
//! still running.

use std::error::Error;
use std::fmt::{Debug, Display};
use std::fs::{self, File, OpenOptions};
use std::io::{Seek, SeekFrom, Write};
use std::num::NonZeroUsize;
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{self, RecvTimeoutError};
use std::thread;
use std::time::{Duration, Instant};

use skylog_core::file::{FileLog, Indexing};
use skylog_core::filter::{Case, Matches, Pattern, Role, Scan, ScanError, combine};
use skylog_core::source::{LineSource, SyntheticLog};
use tempfile::TempDir;

const GIB: u64 = 1024 * 1024 * 1024;

/// A guard against a hang or a full scan, not a speed limit.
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

/// Opens with this chunk size, or the default for `None`.
fn open(path: &Path, chunk_size: Option<usize>) -> FileLog {
    match chunk_size {
        None => FileLog::open(path),
        Some(size) => FileLog::open_with_chunk_size(path, chunk(size)),
    }
    .expect("open the test file")
}

fn cut(path: &Path, len: u64) {
    OpenOptions::new()
        .write(true)
        .open(path)
        .unwrap()
        .set_len(len)
        .unwrap();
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

fn wait(scan: Scan) -> Result<Matches, ScanError> {
    guarded("wait", move || scan.wait())
}

fn wait_until_finished(scan: &Scan) {
    poll_until("is_finished()", || scan.is_finished());
}

fn assert_cancelled(result: Result<Matches, ScanError>) {
    match result {
        Err(error @ ScanError::Cancelled) => {
            assert!(!error.to_string().is_empty(), "Cancelled has no message");
        }
        other => panic!("expected ScanError::Cancelled, got {other:?}"),
    }
}

fn assert_unreadable(result: Result<Matches, ScanError>) {
    match result {
        Err(error @ ScanError::Unreadable) => {
            assert!(!error.to_string().is_empty(), "Unreadable has no message");
        }
        other => panic!("expected ScanError::Unreadable, got {other:?}"),
    }
}

/// The lines of `matches`, in rising order, through `nth`.
fn lines_of(matches: &Matches) -> Vec<u64> {
    (0..matches.len())
        .map(|n| matches.nth(n).expect("nth below len"))
        .collect()
}

fn info() -> Pattern {
    Pattern::text("INFO", Case::Sensitive).expect("a valid text")
}

/// SplitMix64, for repeatable content.
fn mix(state: &mut u64) -> u64 {
    *state = state.wrapping_add(0x9e37_79b9_7f4a_7c15);
    let mut z = *state;
    z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    z ^ (z >> 31)
}

/// The lines of AC-7 of spec M1-1, as bytes.
fn split_lines(bytes: &[u8]) -> Vec<&[u8]> {
    let bytes = bytes.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(bytes);
    bytes
        .split_inclusive(|&byte| byte == b'\n')
        .map(|line| match line.strip_suffix(b"\n") {
            Some(text) => text.strip_suffix(b"\r").unwrap_or(text),
            None => line,
        })
        .collect()
}

fn has_info(text: &[u8]) -> bool {
    text.windows(4).any(|window| window == b"INFO")
}

/// The lines of a file that have `INFO`, by the reference.
fn info_lines(bytes: &[u8]) -> Vec<u64> {
    split_lines(bytes)
        .iter()
        .enumerate()
        .filter(|(_, text)| has_info(text))
        .map(|(index, _)| index as u64)
        .collect()
}

/// Lines of different lengths, about a third with `INFO`, some in other
/// cases, with `\r\n` and lone `\r`.
fn content(lines: usize) -> Vec<u8> {
    const LEVELS: [&str; 6] = ["INFO", "DEBUG", "WARN", "info", "ERROR", "INFO"];
    let mut state = 7;
    let mut bytes = Vec::new();
    for i in 0..lines {
        let noise = mix(&mut state);
        let level = LEVELS[(noise % 6) as usize];
        let text = match i % 4 {
            0 => format!(
                "{i:06} {level} worker-{:02} took {}ms",
                noise % 64,
                noise % 5_000
            ),
            1 => format!("{i:06} {level} é€😀 {}", "x".repeat(i % 37)),
            2 => format!("{i:06} {level}\rwith a lone carriage return"),
            _ => format!("{i:06} {level} {}", "long ".repeat(i % 23)),
        };
        bytes.extend_from_slice(text.as_bytes());
        bytes.extend_from_slice(if i % 3 == 0 { b"\r\n" } else { b"\n" });
    }
    bytes
}

/// The file of some MB.
fn some_mb() -> Vec<u8> {
    let bytes = content(80_000);
    assert!(bytes.len() > 2 * 1024 * 1024);
    bytes
}

/// AC-14 for a snapshot of a file whose matching lines are `expected`.
fn assert_file_snapshot(matches: &Matches, expected: &[u64], line_count: u64) {
    let scanned = matches.scanned();
    assert!(
        scanned <= line_count,
        "a snapshot covers {scanned} of {line_count} lines"
    );
    let below = expected.partition_point(|&line| line < scanned);
    assert_eq!(
        lines_of(matches),
        &expected[..below],
        "a snapshot that covers {scanned} lines"
    );
    assert_eq!(matches.nth(matches.len()), None);
    assert_eq!(matches.rank(u64::MAX), matches.len());
}

// The endless log

const HEAD: u64 = 20_000;
const TAIL: u64 = 2_000;

fn endless() -> Arc<dyn LineSource + Send + Sync> {
    Arc::new(SyntheticLog::new(u64::MAX))
}

fn start_lines(source: Arc<dyn LineSource + Send + Sync>, pattern: &Pattern) -> Scan {
    let pattern = pattern.clone();
    guarded("Scan::lines", move || Scan::lines(source, &pattern))
}

fn start_endless() -> Scan {
    start_lines(endless(), &info())
}

/// Whether line `index` of the endless log has `INFO`.
fn endless_match(index: u64) -> bool {
    SyntheticLog::new(u64::MAX)
        .line(index)
        .expect("the endless log has every line")
        .contains("INFO")
}

/// The matching lines among the first `HEAD` lines of the endless log.
fn endless_head() -> Vec<u64> {
    (0..HEAD).filter(|&index| endless_match(index)).collect()
}

/// AC-14 for a snapshot of the endless log: its first and its last lines
/// are those that match, and no line from `scanned()` on is in it.
fn assert_endless_snapshot(matches: &Matches, head: &[u64]) {
    let scanned = matches.scanned();
    let len = matches.len();
    let upto = scanned.min(HEAD);
    let below = head.partition_point(|&line| line < upto);
    assert_eq!(matches.rank(upto), below as u64, "matches below {upto}");
    for (n, &line) in head[..below].iter().enumerate() {
        assert_eq!(matches.nth(n as u64), Some(line), "nth({n})");
    }
    for index in scanned.saturating_sub(TAIL)..scanned {
        assert_eq!(
            matches.contains(index),
            endless_match(index),
            "line {index} of a snapshot that covers {scanned}"
        );
    }
    for index in scanned..scanned + 100 {
        assert!(
            !matches.contains(index),
            "line {index} is past the {scanned} lines covered"
        );
    }
    assert_eq!(matches.rank(scanned), len, "matches from {scanned} on");
    assert_eq!(matches.rank(u64::MAX), len);
    assert!(!matches.contains(u64::MAX));
    if len > 0 {
        let last = matches.nth(len - 1).expect("nth below len");
        assert!(last < scanned, "match {last} past {scanned} lines covered");
    }
    assert_eq!(matches.nth(len), None);
}

/// What a snapshot showed: its numbers and the lines at some positions.
#[derive(Debug, PartialEq, Eq)]
struct Seen {
    scanned: u64,
    len: u64,
    at: Vec<(u64, Option<u64>)>,
}

impl Seen {
    fn of(matches: &Matches) -> Self {
        let len = matches.len();
        let positions = (0..len.min(1_000)).chain(len.saturating_sub(1_000)..len);
        Self {
            scanned: matches.scanned(),
            len,
            at: positions.map(|n| (n, matches.nth(n))).collect(),
        }
    }

    /// AC-15: `later` covers at least as much and has the same match at
    /// each position seen here.
    fn assert_grown_into(&self, later: &Matches) {
        assert!(
            later.scanned() >= self.scanned,
            "a later snapshot covers {} lines, an earlier one {}",
            later.scanned(),
            self.scanned
        );
        assert!(
            later.len() >= self.len,
            "a later snapshot has fewer matches"
        );
        for &(n, line) in &self.at {
            assert_eq!(later.nth(n), line, "position {n} changed");
        }
        assert_eq!(later.rank(self.scanned), self.len, "a match was inserted");
    }
}

#[test]
fn the_types_have_the_traits_of_the_interface() {
    fn scan<T: Debug + Send + Sync>() {}
    fn error<T: Debug + Display + Error>() {}
    fn file_log<T: Clone>() {}
    scan::<Scan>();
    error::<ScanError>();
    file_log::<FileLog>();
}

// AC-13

#[test]
fn ac13_scan_lines_returns_while_it_runs() {
    let scan = start_endless();
    assert!(!scan.is_finished());
    scan.cancel();
}

// AC-14

#[test]
fn ac14_snapshots_of_the_endless_log_while_it_runs_and_after_a_cancel() {
    let head = endless_head();
    let scan = start_endless();
    let mut taken = Vec::new();
    for _ in 0..20 {
        let matches = scan.matches();
        assert_endless_snapshot(&matches, &head);
        taken.push(matches);
        thread::sleep(Duration::from_millis(5));
    }
    poll_until("a snapshot past the head", || {
        scan.matches().scanned() > HEAD
    });
    let running = scan.matches();
    assert_endless_snapshot(&running, &head);

    scan.cancel();
    let cancelled = scan.matches();
    assert_endless_snapshot(&cancelled, &head);
    wait_until_finished(&scan);
    let finished = scan.matches();
    assert_endless_snapshot(&finished, &head);
    for matches in taken.iter().chain([&running, &cancelled]) {
        assert_endless_snapshot(matches, &head);
    }
    assert_cancelled(wait(scan));
    assert_endless_snapshot(&finished, &head);
}

#[test]
fn ac14_snapshots_of_a_file_in_a_loop_until_the_end() {
    let bytes = some_mb();
    let expected = info_lines(&bytes);
    let dir = temp_dir();
    let path = write_file(&dir, "a.log", &bytes);
    let log = open(&path, Some(SMALL_CHUNK));
    let count = log.line_count();
    let scan = Scan::file(&log, &info());
    let start = Instant::now();
    let mut taken = Vec::new();
    loop {
        let done = scan.is_finished();
        let matches = scan.matches();
        assert_file_snapshot(&matches, &expected, count);
        if done {
            assert_eq!(matches.scanned(), count, "a snapshot after the end");
            break;
        }
        if taken.len() < 50 {
            taken.push(matches);
        }
        assert!(start.elapsed() < GUARD, "waited {GUARD:?} for the end");
    }
    for matches in &taken {
        assert_file_snapshot(matches, &expected, count);
    }
    let result = wait(scan).expect("the scan completes");
    assert_eq!(result, Matches::new(expected, count));
}

// AC-15

#[test]
fn ac15_snapshots_of_the_endless_log_never_change_and_grow_at_the_end() {
    let scan = start_endless();
    let mut taken: Vec<(Matches, Seen)> = Vec::new();
    for _ in 0..20 {
        let matches = scan.matches();
        let seen = Seen::of(&matches);
        if let Some((_, earlier)) = taken.last() {
            earlier.assert_grown_into(&matches);
        }
        taken.push((matches, seen));
        thread::sleep(Duration::from_millis(5));
    }
    poll_until("more lines", || {
        scan.matches().scanned() > taken.last().unwrap().1.scanned
    });
    let later = scan.matches();
    for (matches, seen) in &taken {
        assert_eq!(&Seen::of(matches), seen, "a snapshot changed");
        seen.assert_grown_into(&later);
    }
    scan.cancel();
    wait_until_finished(&scan);
    for (matches, seen) in &taken {
        assert_eq!(
            &Seen::of(matches),
            seen,
            "a snapshot changed after the cancel"
        );
    }
    drop(scan);
    for (matches, seen) in &taken {
        assert_eq!(
            &Seen::of(matches),
            seen,
            "a snapshot changed after the drop"
        );
    }
}

#[test]
fn ac15_snapshots_of_a_file_never_change_and_grow_at_the_end() {
    let bytes = some_mb();
    let dir = temp_dir();
    let path = write_file(&dir, "a.log", &bytes);
    let log = open(&path, Some(SMALL_CHUNK));
    let scan = Scan::file(&log, &info());
    let mut taken: Vec<(Matches, Vec<u64>)> = Vec::new();
    let start = Instant::now();
    loop {
        let done = scan.is_finished();
        let matches = scan.matches();
        let lines = lines_of(&matches);
        if let Some((earlier, earlier_lines)) = taken.last() {
            assert!(matches.scanned() >= earlier.scanned());
            assert!(
                lines.starts_with(earlier_lines),
                "matches were not added at the end"
            );
        }
        if taken.len() < 50 || done {
            taken.push((matches, lines));
        }
        if done {
            break;
        }
        assert!(start.elapsed() < GUARD, "waited {GUARD:?} for the end");
    }
    let result = wait(scan).expect("the scan completes");
    for (matches, lines) in &taken {
        assert_eq!(&lines_of(matches), lines, "a snapshot changed");
        assert!(lines_of(&result).starts_with(lines));
    }
}

// AC-16

#[test]
fn ac16_matches_can_be_read_before_the_scan_ends() {
    let head = endless_head();
    let scan = start_endless();
    let mut found = None;
    poll_until("100 matches", || {
        let matches = scan.matches();
        let enough = matches.len() >= 100;
        if enough {
            found = Some(matches);
        }
        enough
    });
    assert!(!scan.is_finished());
    let matches = found.expect("polled until found");
    assert_endless_snapshot(&matches, &head);
    let first: Vec<u64> = (0..100).map(|n| matches.nth(n).unwrap()).collect();
    assert_eq!(first, head[..100]);
    drop(scan);
}

// AC-17

#[test]
fn ac17_scanned_of_the_endless_log_never_goes_down() {
    let scan = start_endless();
    let mut last = 0;
    for _ in 0..200 {
        let matches = scan.matches();
        let scanned = scan.scanned();
        assert!(
            scanned >= matches.scanned(),
            "scanned() {scanned} below a snapshot taken before, {}",
            matches.scanned()
        );
        assert!(
            scanned >= last,
            "scanned() went down from {last} to {scanned}"
        );
        last = scanned;
    }
    poll_until("scanned() to grow", || scan.scanned() > last);
    scan.cancel();
    let matches = scan.matches();
    wait_until_finished(&scan);
    assert!(scan.scanned() >= matches.scanned());
    assert!(scan.scanned() > last);
}

#[test]
fn ac17_scanned_of_a_file_never_goes_down_and_ends_at_the_line_count() {
    let bytes = some_mb();
    let dir = temp_dir();
    let path = write_file(&dir, "a.log", &bytes);
    let log = open(&path, Some(SMALL_CHUNK));
    let count = log.line_count();
    let scan = Scan::file(&log, &info());
    let mut last = 0;
    let start = Instant::now();
    loop {
        let done = scan.is_finished();
        let matches = scan.matches();
        let scanned = scan.scanned();
        assert!(scanned >= matches.scanned());
        assert!(
            scanned >= last,
            "scanned() went down from {last} to {scanned}"
        );
        assert!(scanned <= count, "scanned() {scanned} of {count} lines");
        last = scanned;
        if done {
            break;
        }
        assert!(start.elapsed() < GUARD, "waited {GUARD:?} for the end");
    }
    assert_eq!(scan.scanned(), count);
    wait(scan).expect("the scan completes");
}

// AC-18

#[test]
fn ac18_many_threads_take_snapshots_while_the_scan_runs() {
    let head = Arc::new(endless_head());
    let scan = Arc::new(start_endless());
    let threads: Vec<_> = (0..8)
        .map(|_| {
            let scan = Arc::clone(&scan);
            let head = Arc::clone(&head);
            thread::spawn(move || {
                let mut earlier: Option<Seen> = None;
                for _ in 0..30 {
                    let matches = scan.matches();
                    assert_endless_snapshot(&matches, &head);
                    if let Some(seen) = &earlier {
                        seen.assert_grown_into(&matches);
                    }
                    earlier = Some(Seen::of(&matches));
                    thread::sleep(Duration::from_millis(2));
                }
            })
        })
        .collect();
    guarded("the threads", move || {
        for thread in threads {
            thread.join().expect("a thread failed");
        }
    });
    assert!(!scan.is_finished());
    scan.cancel();
}

// AC-19

#[test]
fn ac19_other_work_goes_on_next_to_long_scans() {
    let first = start_endless();
    poll_until("matches of the first scan", || !first.matches().is_empty());
    let second = start_lines(endless(), &Pattern::text("ERROR", Case::Sensitive).unwrap());
    poll_until("matches of the second scan", || {
        !second.matches().is_empty()
    });
    assert!(!first.is_finished());

    let bytes = some_mb();
    let expected = info_lines(&bytes);
    let dir = temp_dir();
    let path = write_file(&dir, "a.log", &bytes);
    let log = open(&path, None);
    let count = log.line_count();
    let result = wait(Scan::file(&log, &info())).expect("the scan of the file completes");
    assert_eq!(result, Matches::new(expected, count));

    let indexing: Indexing = {
        let path = path.clone();
        guarded("open_in_background", move || {
            FileLog::open_in_background(&path)
        })
        .expect("open the file in the background")
    };
    let indexed = guarded("indexing", move || indexing.wait()).expect("indexing completes");
    assert_eq!(indexed.line_count(), count);
    assert_eq!(indexed.line(count - 1), log.line(count - 1));

    assert!(!first.is_finished());
    assert!(!second.is_finished());
    drop(first);
    drop(second);
}

// AC-20

#[test]
fn ac20_wait_returns_the_complete_matches_and_a_snapshot_at_the_end_equals_them() {
    let bytes = content(5_000);
    let expected = info_lines(&bytes);
    let dir = temp_dir();
    let path = write_file(&dir, "a.log", &bytes);
    for chunk_size in [Some(64), None] {
        let log = open(&path, chunk_size);
        let count = log.line_count();
        let scan = Scan::file(&log, &info());
        wait_until_finished(&scan);
        assert!(scan.is_finished());
        let snapshot = scan.matches();
        let result = wait(scan).expect("the scan completes");
        assert_eq!(snapshot, result);
        assert_eq!(result, Matches::new(expected.iter().copied(), count));
    }

    let log = SyntheticLog::new(50_000);
    let expected: Vec<u64> = (0..50_000)
        .filter(|&index| log.line(index).unwrap().contains("INFO"))
        .collect();
    let scan = start_lines(Arc::new(log), &info());
    wait_until_finished(&scan);
    let snapshot = scan.matches();
    let result = wait(scan).expect("the scan completes");
    assert_eq!(snapshot, result);
    assert_eq!(result, Matches::new(expected, 50_000));
}

// AC-21

#[test]
fn ac21_cancel_right_after_the_start() {
    let head = endless_head();
    let scan = start_endless();
    scan.cancel();
    wait_until_finished(&scan);
    assert_endless_snapshot(&scan.matches(), &head);
    assert_cancelled(wait(scan));

    // `wait` without polling first.
    let scan = start_endless();
    let before = scan.matches();
    scan.cancel();
    assert_cancelled(wait(scan));
    assert_endless_snapshot(&before, &head);
}

#[test]
fn ac21_cancel_after_100_matches_were_found() {
    let head = endless_head();
    for poll_first in [true, false] {
        let scan = start_endless();
        poll_until("100 matches", || scan.matches().len() >= 100);
        let before = scan.matches();
        scan.cancel();
        let after = scan.matches();
        if poll_first {
            wait_until_finished(&scan);
            assert!(scan.is_finished());
            let finished = scan.matches();
            assert_endless_snapshot(&finished, &head);
            assert!(finished.len() >= 100);
        }
        assert_cancelled(wait(scan));
        assert_endless_snapshot(&before, &head);
        assert_endless_snapshot(&after, &head);
        assert!(after.len() >= 100);
    }
}

// AC-22

#[test]
fn ac22_cancel_after_the_end_changes_nothing() {
    let bytes = content(2_000);
    let expected = info_lines(&bytes);
    let dir = temp_dir();
    let path = write_file(&dir, "a.log", &bytes);
    for chunk_size in [Some(64), None] {
        let log = open(&path, chunk_size);
        let scan = Scan::file(&log, &info());
        wait_until_finished(&scan);
        scan.cancel();
        assert!(scan.is_finished());
        let complete = Matches::new(expected.iter().copied(), log.line_count());
        assert_eq!(scan.matches(), complete);
        assert_eq!(wait(scan).expect("the complete matches"), complete);
    }
}

// AC-23

#[test]
fn ac23_dropping_a_scan_lets_go_of_the_source() {
    let head = endless_head();
    let source = Arc::new(SyntheticLog::new(u64::MAX));
    let shared: Arc<dyn LineSource + Send + Sync> = source.clone();
    let scan = start_lines(shared, &info());
    poll_until("100 matches", || scan.matches().len() >= 100);
    let early = scan.matches();
    let seen = Seen::of(&early);
    drop(scan);
    assert_eq!(Seen::of(&early), seen);
    assert_endless_snapshot(&early, &head);
    drop(early);
    poll_until("the source to be let go", || {
        Arc::strong_count(&source) == 1
    });

    // Dropped right after the start.
    let shared: Arc<dyn LineSource + Send + Sync> = source.clone();
    drop(start_lines(shared, &info()));
    poll_until("the source to be let go", || {
        Arc::strong_count(&source) == 1
    });
}

// A source of few, slow lines: AC-16, AC-21 and AC-23 for a log whose lines
// are not many, but each takes long to read, as a `FileLog` of long lines.

/// Lines of the slow source, every one with `INFO`.
const SLOW_LINES: u64 = 60_000;

/// What reading one line of the slow source takes. All of them take minutes
/// on one thread, more than the guard.
const SLOW_DELAY: Duration = Duration::from_millis(5);

struct Slow {
    /// Lines read so far.
    reads: AtomicU64,
    /// Set when the test ends: then lines are read at once.
    hurry: Arc<AtomicBool>,
}

impl Slow {
    fn reads(&self) -> u64 {
        self.reads.load(Ordering::SeqCst)
    }
}

impl LineSource for Slow {
    fn line_count(&self) -> u64 {
        SLOW_LINES
    }

    fn line(&self, index: u64) -> Option<String> {
        if index >= SLOW_LINES {
            return None;
        }
        if !self.hurry.load(Ordering::SeqCst) {
            thread::sleep(SLOW_DELAY);
        }
        self.reads.fetch_add(1, Ordering::SeqCst);
        Some(format!("slow line {index} INFO"))
    }
}

/// Makes the slow source fast when the test ends, also when it fails, so
/// that a scan left behind does not hold a thread of the pool for minutes.
struct Hurry(Arc<AtomicBool>);

impl Drop for Hurry {
    fn drop(&mut self) {
        self.0.store(true, Ordering::SeqCst);
    }
}

fn slow() -> (Arc<Slow>, Hurry) {
    let hurry = Arc::new(AtomicBool::new(false));
    let source = Arc::new(Slow {
        reads: AtomicU64::new(0),
        hurry: Arc::clone(&hurry),
    });
    (source, Hurry(hurry))
}

fn start_slow(source: &Arc<Slow>) -> Scan {
    let shared: Arc<dyn LineSource + Send + Sync> = source.clone();
    start_lines(shared, &info())
}

/// AC-14 for a snapshot of the slow source: it holds every line it covers.
fn assert_slow_snapshot(matches: &Matches) {
    let scanned = matches.scanned();
    assert!(
        scanned <= SLOW_LINES,
        "a snapshot covers {scanned} of {SLOW_LINES} lines"
    );
    assert_eq!(matches.len(), scanned, "every line covered matches");
    for n in (0..scanned.min(1_000)).chain(scanned.saturating_sub(1_000)..scanned) {
        assert_eq!(matches.nth(n), Some(n), "nth({n})");
    }
    assert_eq!(matches.nth(scanned), None);
    assert!(!matches.contains(scanned));
}

/// Fails unless far fewer lines than the whole source were read.
fn assert_not_all_read(source: &Slow, after: &str) {
    let read = source.reads();
    assert!(
        read < SLOW_LINES / 2,
        "{read} of {SLOW_LINES} lines were read after {after}"
    );
}

#[test]
fn ac16_matches_of_a_source_of_few_slow_lines_before_the_end() {
    let (source, _hurry) = slow();
    let scan = start_slow(&source);
    let mut found = None;
    poll_until("100 matches of the slow source", || {
        let matches = scan.matches();
        let enough = matches.len() >= 100;
        if enough {
            found = Some(matches);
        }
        enough
    });
    let matches = found.expect("polled until found");
    assert!(
        matches.scanned() < SLOW_LINES,
        "the first snapshot with 100 matches covers the whole source"
    );
    assert!(!scan.is_finished());
    assert_slow_snapshot(&matches);
    drop(scan);
}

#[test]
fn ac21_cancel_a_scan_of_few_slow_lines() {
    let (source, _hurry) = slow();
    let scan = start_slow(&source);
    poll_until("lines to be read", || source.reads() >= 100);
    let before = scan.matches();
    scan.cancel();
    wait_until_finished(&scan);
    let after = scan.matches();
    assert_cancelled(wait(scan));
    assert_not_all_read(&source, "the cancel");
    assert_slow_snapshot(&before);
    assert_slow_snapshot(&after);
}

#[test]
fn ac23_dropping_a_scan_of_few_slow_lines_lets_go_of_the_source() {
    let (source, _hurry) = slow();
    let scan = start_slow(&source);
    poll_until("lines to be read", || source.reads() >= 100);
    let early = scan.matches();
    let seen = Seen::of(&early);
    drop(scan);
    assert_eq!(Seen::of(&early), seen);
    assert_slow_snapshot(&early);
    drop(early);
    poll_until("the slow source to be let go", || {
        Arc::strong_count(&source) == 1
    });
    assert_not_all_read(&source, "the drop");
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

/// `first\n`, a gap of 5 GiB, `\n`, then 300 lines. Sparse.
fn gap_file() -> (TempDir, PathBuf) {
    let dir = temp_dir();
    let path = dir.path().join("gap.log");
    let mut file = File::create(&path).expect("create the sparse file");
    file.write_all(b"first\n").unwrap();
    file.seek(SeekFrom::Current(5 * GIB as i64)).unwrap();
    file.write_all(b"\n").unwrap();
    for i in 0..300 {
        file.write_all(format!("line {i}\n").as_bytes()).unwrap();
    }
    drop(file);
    (dir, path)
}

/// The matching lines of `gap_file` for `GAP_REGEX`: `first`, the gap, and
/// the lines that start with `line 1`.
const GAP_REGEX: &str = r"^(?:first|\x00|line 1)";

fn gap_expected() -> Matches {
    let tail = (0..300u64)
        .filter(|i| format!("line {i}").starts_with("line 1"))
        .map(|i| i + 2);
    Matches::new([0, 1].into_iter().chain(tail), 302)
}

#[test]
fn ac23_dropping_a_scan_and_every_file_log_closes_the_file() {
    let (_dir, path) = gap_file();
    let id = file_id(&path);
    let pattern = Pattern::regex(GAP_REGEX, Case::Sensitive).unwrap();

    let log = open(&path, None);
    let copy = log.clone();
    let scan = Scan::file(&copy, &pattern);
    let early = scan.matches();
    assert!(surely_open(id), "the file is not open while it is scanned");
    drop(scan);
    drop(log);
    assert!(early.len() <= 113);
    assert!(
        surely_open(id),
        "the file is closed while a FileLog of it is left"
    );
    drop(copy);
    drop(early);
    poll_until("the file to be closed", || is_open(id) == Some(false));

    // Dropped right after the start, the log first.
    let log = open(&path, None);
    let scan = Scan::file(&log, &pattern);
    drop(log);
    drop(scan);
    poll_until("the file to be closed", || is_open(id) == Some(false));
}

// AC-24

const CHANGED: &[u8] = b"needle 0\nother\nneedle 2\r\nlast";
const CHANGED_FOUND: [u64; 2] = [0, 2];

fn needle() -> Pattern {
    Pattern::text("needle", Case::Sensitive).unwrap()
}

fn check_changed(change: impl Fn(&TempDir, &Path)) {
    for chunk_size in [Some(4), None] {
        let dir = temp_dir();
        let path = write_file(&dir, "a.log", CHANGED);
        let log = open(&path, chunk_size);
        change(&dir, &path);
        let result = wait(Scan::file(&log, &needle())).expect("the scan completes");
        assert_eq!(
            result,
            Matches::new(CHANGED_FOUND, 4),
            "chunk {chunk_size:?}"
        );
    }
}

#[test]
fn ac24_bytes_appended_later_are_never_matched() {
    check_changed(|_, path| {
        let mut file = OpenOptions::new().append(true).open(path).unwrap();
        file.write_all(b" needle\nneedle\nneedle more\n").unwrap();
    });
}

#[test]
fn ac24_the_scan_goes_on_after_the_file_is_deleted() {
    check_changed(|_, path| fs::remove_file(path).unwrap());
}

#[test]
fn ac24_the_scan_goes_on_after_another_file_is_renamed_over_the_path() {
    check_changed(|dir, path| {
        let other = write_file(
            dir,
            "other.log",
            b"needle\nneedle\nneedle\nneedle\nneedle\n",
        );
        fs::rename(&other, path).unwrap();
    });
}

// AC-25

/// Opens the file to its end, cuts it at `at`, in the middle of the text of
/// a line, then scans it. Accepts both outcomes of AC-25.
fn check_cut(bytes: &[u8], at: usize, chunk_size: Option<usize>) {
    let expected = info_lines(bytes);
    // The line whose text the cut splits: it and every line after it can
    // no longer be read.
    let mut start = 0;
    let mut first_unreadable = None;
    for (index, line) in bytes.split_inclusive(|&byte| byte == b'\n').enumerate() {
        let text = split_lines(line)[0];
        if start < at && at < start + text.len() {
            first_unreadable = Some(index as u64);
        }
        start += line.len();
    }
    let first_unreadable = first_unreadable.expect("the cut is inside the text of a line");

    let dir = temp_dir();
    let path = write_file(&dir, "a.log", bytes);
    let log = open(&path, chunk_size);
    let count = log.line_count();
    cut(&path, at as u64);

    let scan = Scan::file(&log, &info());
    wait_until_finished(&scan);
    let snapshot = scan.matches();
    assert_file_snapshot(&snapshot, &expected, count);
    let scanned = scan.scanned();
    match wait(scan) {
        Ok(result) => {
            assert_eq!(
                result,
                Matches::new(expected, count),
                "chunk {chunk_size:?}"
            );
            assert_eq!(snapshot, result);
        }
        Err(ScanError::Unreadable) => {
            assert!(
                snapshot.scanned() <= first_unreadable,
                "a snapshot covers {} lines, line {first_unreadable} cannot be read",
                snapshot.scanned()
            );
            assert!(
                scanned <= first_unreadable,
                "scanned() is {scanned}, line {first_unreadable} cannot be read"
            );
        }
        Err(ScanError::Cancelled) => panic!("the scan was cancelled, chunk {chunk_size:?}"),
    }
}

/// Where the text of line `index` starts, for content without a byte order mark.
fn line_start(bytes: &[u8], index: usize) -> usize {
    bytes
        .split_inclusive(|&byte| byte == b'\n')
        .take(index)
        .map(<[u8]>::len)
        .sum()
}

#[test]
fn ac25_cut_in_the_middle_of_a_line_with_a_small_chunk_size() {
    let bytes = content(3_000);
    let at = line_start(&bytes, 1_500) + 4;
    check_cut(&bytes, at, Some(64));
}

#[test]
fn ac25_cut_in_the_middle_of_a_line_of_a_file_of_some_mb() {
    let bytes = some_mb();
    let at = line_start(&bytes, 40_000) + 4;
    check_cut(&bytes, at, None);
    let at = line_start(&bytes, 79_000) + 4;
    check_cut(&bytes, at, Some(SMALL_CHUNK));
}

// AC-26

/// 100 lines, every second with `INFO`. Line 50 cannot be read.
struct Holey;

impl LineSource for Holey {
    fn line_count(&self) -> u64 {
        100
    }

    fn line(&self, index: u64) -> Option<String> {
        match index {
            50 => None,
            0..100 if index.is_multiple_of(2) => Some(format!("line {index} INFO")),
            0..100 => Some(format!("line {index}")),
            _ => None,
        }
    }
}

#[test]
fn ac26_a_line_that_cannot_be_read_ends_scan_lines_as_unreadable() {
    let expected: Vec<u64> = (0..100).filter(|i| i % 2 == 0 && *i != 50).collect();
    let scan = start_lines(Arc::new(Holey), &info());
    wait_until_finished(&scan);
    let snapshot = scan.matches();
    let scanned = scan.scanned();
    assert!(
        scanned <= 50,
        "scanned() is {scanned}, line 50 cannot be read"
    );
    assert!(snapshot.scanned() <= 50);
    assert_file_snapshot(&snapshot, &expected, 100);
    assert_unreadable(wait(scan));
}

// AC-27

#[test]
fn ac27_file_after_takes_the_lines_of_earlier_as_they_are() {
    let bytes = some_mb();
    let expected = info_lines(&bytes);
    let lines = split_lines(&bytes);
    let count = lines.len() as u64;
    let half = count / 2;
    // Lines that do not match, as if they did, and none of those that do.
    let taken: Vec<u64> = (0..half)
        .filter(|&index| !has_info(lines[index as usize]))
        .step_by(7)
        .collect();
    assert!(taken.len() > 1_000);
    let earlier = Matches::new(taken.iter().copied(), half);
    let combined: Vec<u64> = taken
        .iter()
        .copied()
        .chain(expected.iter().copied().filter(|&line| line >= half))
        .collect();

    let dir = temp_dir();
    let path = write_file(&dir, "a.log", &bytes);
    for chunk_size in [Some(SMALL_CHUNK), None] {
        let log = open(&path, chunk_size);
        assert_eq!(log.line_count(), count);
        let scan = Scan::file_after(&log, &info(), &earlier);
        let first = scan.matches();
        assert!(
            first.scanned() >= half,
            "the first snapshot covers {}",
            first.scanned()
        );
        assert!(scan.scanned() >= half);
        assert_file_snapshot(&first, &combined, count);
        assert_eq!(first.rank(half), earlier.len());
        let start = Instant::now();
        loop {
            let done = scan.is_finished();
            let matches = scan.matches();
            assert!(matches.scanned() >= half);
            assert_file_snapshot(&matches, &combined, count);
            if done {
                break;
            }
            assert!(start.elapsed() < GUARD, "waited {GUARD:?} for the end");
        }
        let result = wait(scan).expect("the scan completes");
        assert_eq!(result.scanned(), count);
        assert_eq!(lines_of(&result), combined, "chunk {chunk_size:?}");
    }
}

// AC-28

/// Scans the first snapshot with lines, then carries the scan on with
/// `file_after` over each later snapshot, up to the complete log.
fn scan_while_indexing(indexing: &Indexing, pattern: &Pattern) -> (FileLog, Matches) {
    let mut log = None;
    poll_until("the first lines", || {
        let snapshot = indexing.snapshot();
        let has_lines = snapshot.line_count() > 0;
        if has_lines {
            log = Some(snapshot);
        }
        has_lines
    });
    let mut log = log.expect("polled until found");
    let mut matches = wait(Scan::file(&log, pattern)).expect("the first scan completes");
    assert_eq!(matches.scanned(), log.line_count());
    let start = Instant::now();
    loop {
        let done = indexing.is_finished();
        let next = indexing.snapshot();
        if next.line_count() > log.line_count() {
            matches = wait(Scan::file_after(&next, pattern, &matches))
                .expect("a scan of more lines completes");
            assert_eq!(matches.scanned(), next.line_count());
            log = next;
        }
        if done {
            return (log, matches);
        }
        assert!(start.elapsed() < GUARD, "waited {GUARD:?} for the indexing");
        thread::sleep(Duration::from_millis(1));
    }
}

#[test]
fn ac28_scans_carried_on_while_a_sparse_file_is_indexed() {
    let (_dir, path) = gap_file();
    let indexing = {
        let path = path.clone();
        guarded("open_in_background", move || {
            FileLog::open_in_background(&path)
        })
        .expect("open in the background")
    };
    let pattern = Pattern::regex(GAP_REGEX, Case::Sensitive).unwrap();
    let (log, matches) = scan_while_indexing(&indexing, &pattern);
    assert_eq!(log.line_count(), 302);
    assert_eq!(matches, gap_expected());
    assert_eq!(matches.len(), 113);
}

#[test]
fn ac28_scans_carried_on_while_a_file_of_some_mb_is_indexed() {
    let bytes = some_mb();
    let expected = info_lines(&bytes);
    let dir = temp_dir();
    let path = write_file(&dir, "a.log", &bytes);
    let indexing = {
        let path = path.clone();
        guarded("open_in_background_with_chunk_size", move || {
            FileLog::open_in_background_with_chunk_size(&path, chunk(SMALL_CHUNK))
        })
        .expect("open in the background")
    };
    let (log, matches) = scan_while_indexing(&indexing, &info());
    let count = log.line_count();
    assert_eq!(count, split_lines(&bytes).len() as u64);
    assert_eq!(matches, Matches::new(expected, count));
}

// AC-29

#[test]
fn ac29_earlier_that_covers_the_whole_log_ends_the_scan_at_once() {
    let mut bytes = Vec::new();
    for i in 0..100 {
        bytes.extend_from_slice(format!("plain {i} INFO\n").as_bytes());
    }
    let dir = temp_dir();
    let path = write_file(&dir, "a.log", &bytes);
    for chunk_size in [Some(16), None] {
        let log = open(&path, chunk_size);
        assert_eq!(log.line_count(), 100);

        let exact = Matches::new([0, 3, 99], 100);
        let scan = Scan::file_after(&log, &info(), &exact);
        wait_until_finished(&scan);
        assert_eq!(scan.scanned(), 100);
        assert_eq!(scan.matches(), exact);
        assert_eq!(wait(scan).expect("the matches of earlier"), exact);

        let more = Matches::new([0, 3, 99, 100, 102], 105);
        let scan = Scan::file_after(&log, &info(), &more);
        wait_until_finished(&scan);
        assert_eq!(scan.scanned(), 100);
        let result = wait(scan).expect("the matches of earlier");
        assert_eq!(result, Matches::new([0, 3, 99], 100));
        assert_eq!(result.scanned(), 100);
    }
}

// AC-34, for sets that a scan made while it ran

/// The rule of AC-32 and AC-33, line by line.
fn combine_by_line(sets: &[(Role, &Matches)], lines: u64) -> Matches {
    let scanned = sets
        .iter()
        .map(|(_, set)| set.scanned())
        .fold(lines, u64::min);
    let any_include = sets.iter().any(|(role, _)| *role == Role::Include);
    let kept = (0..scanned).filter(|&line| {
        let included = !any_include
            || sets
                .iter()
                .any(|(role, set)| *role == Role::Include && set.contains(line));
        let excluded = sets
            .iter()
            .any(|(role, set)| *role == Role::Exclude && set.contains(line));
        included && !excluded
    });
    Matches::new(kept.collect::<Vec<_>>(), scanned)
}

#[test]
fn ac34_combine_of_snapshots_of_a_running_scan_is_the_rule_applied_line_by_line() {
    let scan = start_endless();
    poll_until("a snapshot of many lines", || {
        scan.matches().scanned() > 300_000
    });
    let early = scan.matches();
    poll_until("a later snapshot", || {
        scan.matches().scanned() > early.scanned() + 100_000
    });
    let later = scan.matches();
    scan.cancel();
    assert_cancelled(wait(scan));

    let covered = later.scanned();
    let every_third = Matches::new((0..covered + 10).step_by(3), covered + 10);
    let few = Matches::new([1, 7, early.scanned() - 1, covered - 1], covered);
    use Role::{Exclude, Include};
    let cases: [Vec<(Role, &Matches)>; 7] = [
        vec![(Include, &later)],
        vec![(Exclude, &later)],
        vec![(Include, &early), (Include, &few)],
        vec![(Include, &every_third), (Exclude, &later)],
        vec![(Include, &later), (Exclude, &early)],
        vec![(Exclude, &early), (Exclude, &few)],
        vec![
            (Include, &every_third),
            (Include, &early),
            (Exclude, &later),
            (Exclude, &few),
        ],
    ];
    for sets in &cases {
        for lines in [covered + 1_000, covered, early.scanned() - 12_345, 1_000] {
            let result = combine(sets, lines);
            let expected = combine_by_line(sets, lines);
            let what = format!(
                "{} sets, lines {lines}, snapshots of {} and {covered} lines",
                sets.len(),
                early.scanned()
            );
            assert_eq!(result.scanned(), expected.scanned(), "{what}");
            assert_eq!(result.len(), expected.len(), "{what}");
            assert_eq!(result, expected, "{what}");
        }
    }
}
