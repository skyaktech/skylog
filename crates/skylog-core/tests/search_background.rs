//! A search while it runs, at its end, cancelled, and on logs that change or
//! cannot be read. Spec M4-1, AC-16 to AC-26.
//!
//! Tests that need a search to be still running search the endless log,
//! `SyntheticLog::new(u64::MAX)`, for a text that no line has. Each of them
//! cancels or drops its search. Waiting is guarded by 60 seconds. That is a
//! guard, not a speed limit. No test asserts that the search of a file is
//! still running.

mod search_support;

use std::fmt::Debug;
use std::fs::{self, File, OpenOptions};
use std::io::{Seek, SeekFrom, Write};
use std::ops::Range;
use std::os::unix::fs::MetadataExt;
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::thread;
use std::time::{Duration, Instant};

use search_support::*;
use skylog_core::file::FileLog;
use skylog_core::filter::{Case, Matches, Pattern, Scan, ScanError};
use skylog_core::search::{Direction, Hit, Search};
use skylog_core::selection::TextPosition;
use skylog_core::source::{LineSource, SyntheticLog};
use tempfile::TempDir;

use Direction::{Backward, Forward};

/// The small chunk size for the file of some MB.
const SMALL_CHUNK: usize = 1024;

/// A line in the middle of the endless log.
const MIDDLE: u64 = u64::MAX / 2;

/// A text that no line has.
fn nowhere() -> What {
    text("no such text")
}

fn endless() -> Log {
    Log::lines(SyntheticLog::new(u64::MAX))
}

/// A search that never ends.
fn start_endless(direction: Direction) -> Search {
    endless().start(&nowhere().pattern(), at(MIDDLE, 0), direction, None)
}

/// Lines of the file of some MB.
const COUNT: u64 = 80_000;

fn some_mb() -> Vec<u8> {
    let bytes = content(COUNT as usize);
    assert!(bytes.len() > 2 * 1024 * 1024);
    bytes
}

#[test]
fn the_types_have_the_traits_of_the_interface() {
    fn direction<T: Clone + Copy + Debug + PartialEq + Eq>() {}
    fn hit<T: Clone + Debug + PartialEq + Eq>() {}
    fn search<T: Debug + Send + Sync>() {}
    direction::<Direction>();
    hit::<Hit>();
    search::<Search>();
}

// AC-16

#[test]
fn ac16_starting_a_search_returns_while_it_runs() {
    for direction in BOTH {
        let search = start_endless(direction);
        assert!(!search.is_finished());
        assert_eq!(search.result(), None);
        search.cancel();
    }
}

// AC-17

/// The hits of `INFO` in some lines of the endless log.
fn endless_hits(lines: Range<u64>) -> Vec<Found> {
    let source = SyntheticLog::new(u64::MAX);
    let lines = lines.map(|line| (line, source.line(line).expect("the line exists")));
    hits_of(lines, text("INFO"))
}

#[test]
fn ac17_a_search_of_the_endless_log_ends_at_its_first_hit() {
    // Each place with the lines near it that must have the hit.
    let rows = [
        (at(0, 0), Forward, 0..1_000, false),
        (at(MIDDLE, 0), Forward, MIDDLE..MIDDLE + 1_000, false),
        (at(MIDDLE, 90), Forward, MIDDLE..MIDDLE + 1_000, false),
        (at(MIDDLE, 0), Backward, MIDDLE - 1_000..MIDDLE + 1, false),
        (at(MIDDLE, 90), Backward, MIDDLE - 1_000..MIDDLE + 1, false),
        (at(0, 0), Backward, u64::MAX - 1_000..u64::MAX, true),
    ];
    let pattern = text("INFO").pattern();
    for (from, direction, near, wrapped) in rows {
        let expected = rule(&endless_hits(near), from, direction).expect("INFO is common");
        assert_eq!(expected.wrapped, wrapped, "the lines near {from:?}");
        assert_eq!(
            endless().find(&pattern, from, direction, None),
            Some(expected),
            "{direction:?} from {from:?}"
        );
    }
}

// AC-18

/// Polls until the search has ended, then checks everything it tells.
#[track_caller]
fn check_ended(search: Search, expected: Result<Option<Hit>, ScanError>) {
    wait_until_finished(&search);
    for _ in 0..3 {
        assert!(search.is_finished());
        assert_eq!(search.result(), Some(expected.clone()));
    }
    assert_eq!(wait(search), expected);
}

#[test]
fn ac18_the_result_after_the_end_stays_the_same() {
    let dir = temp_dir();
    let error = any_case("error");
    let hits = hits_of_lines(&TABLE, error);
    let from = at(4, 7);
    for log in every_log(&dir, &TABLE, &[Some(4), None]) {
        for direction in BOTH {
            check_ended(
                log.start(&error.pattern(), from, direction, None),
                Ok(rule(&hits, from, direction)),
            );
            check_ended(
                log.start(&nowhere().pattern(), from, direction, None),
                Ok(None),
            );
        }
    }
}

#[test]
fn ac18_the_result_of_a_cancelled_and_of_a_failed_search_stays_the_same() {
    let search = start_endless(Forward);
    search.cancel();
    check_ended(search, Err(ScanError::Cancelled));

    let search = Log::lines(Holey).start(&text("ERROR").pattern(), at(45, 0), Forward, None);
    check_ended(search, Err(ScanError::Unreadable));
}

// AC-19

#[test]
fn ac19_searched_grows_on_the_endless_log() {
    for direction in BOTH {
        let search = start_endless(direction);
        let mut last = 0;
        for _ in 0..200 {
            let searched = search.searched();
            assert!(
                searched >= last,
                "searched() went down from {last} to {searched}"
            );
            last = searched;
        }
        poll_until("searched() to grow", || search.searched() > last);
        let last = search.searched();
        poll_until("searched() to grow again", || search.searched() > last);
        assert!(!search.is_finished());
        search.cancel();
    }
}

/// Asks `searched()` in a loop until the search has ended. Returns the last.
#[track_caller]
fn searched_to_the_end(search: &Search, line_count: u64) -> u64 {
    let start = Instant::now();
    let mut last = 0;
    loop {
        let done = search.is_finished();
        let searched = search.searched();
        assert!(
            searched >= last,
            "searched() went down from {last} to {searched}"
        );
        assert!(
            searched <= line_count,
            "searched() is {searched} of {line_count} lines"
        );
        last = searched;
        if done {
            return last;
        }
        assert!(start.elapsed() < GUARD, "waited {GUARD:?} for the end");
    }
}

#[test]
fn ac19_searched_of_a_file_never_goes_down_and_ends_at_the_line_count() {
    let dir = temp_dir();
    let path = write_file(&dir, "a.log", &some_mb());
    let log = Log::File(open(&path, Some(SMALL_CHUNK)));
    let sets = [
        None,
        Some(Matches::new((0..COUNT).step_by(3), COUNT)),
        Some(Matches::new([COUNT / 4], COUNT / 2)),
        Some(Matches::new([], COUNT)),
        Some(Matches::new([5, COUNT + 5], COUNT + 10)),
    ];
    for direction in BOTH {
        for among in &sets {
            let from = at(COUNT / 2, 4);
            let search = log.start(&nowhere().pattern(), from, direction, among.as_ref());
            assert_eq!(
                searched_to_the_end(&search, COUNT),
                COUNT,
                "{direction:?} among {among:?}"
            );
            assert_eq!(wait(search), Ok(None));
        }
    }
}

#[test]
fn ac19_searched_of_a_file_with_the_hit_at_the_very_end_of_the_search() {
    let dir = temp_dir();
    let path = write_file(&dir, "a.log", &some_mb());
    let log = Log::File(open(&path, Some(SMALL_CHUNK)));
    let middle = COUNT / 2;
    // The last line looked at before the search is back where it started.
    for (direction, line) in [(Forward, middle - 1), (Backward, middle + 1)] {
        let number = Pattern::text(&format!("{line:06}"), Case::Sensitive).expect("a valid text");
        let search = log.start(&number, at(middle, 0), direction, None);
        searched_to_the_end(&search, COUNT);
        let expected = Hit {
            line,
            columns: 0..6,
            wrapped: true,
        };
        assert_eq!(wait(search), Ok(Some(expected)), "{direction:?}");
    }
}

#[test]
fn ac19_searched_of_any_log_ends_at_the_line_count() {
    let log = Log::lines(SyntheticLog::new(20_000));
    let sets = [
        None,
        Some(Matches::new((0..20_000).step_by(11), 20_000)),
        Some(Matches::new([], 0)),
    ];
    for direction in BOTH {
        for among in &sets {
            let from = at(7_000, 3);
            let search = log.start(&nowhere().pattern(), from, direction, among.as_ref());
            assert_eq!(
                searched_to_the_end(&search, 20_000),
                20_000,
                "{direction:?} among {among:?}"
            );
            assert_eq!(wait(search), Ok(None));
        }
    }
}

// AC-20

#[test]
fn ac20_other_work_goes_on_next_to_searches_that_never_end() {
    let forward = start_endless(Forward);
    let backward = start_endless(Backward);
    poll_until("the searches to run", || {
        forward.searched() > 0 && backward.searched() > 0
    });

    assert_eq!(
        endless().find(&text("INFO").pattern(), at(0, 0), Forward, None),
        rule(&endless_hits(0..1_000), at(0, 0), Forward)
    );

    let bytes = some_mb();
    let error = text("ERROR");
    let matching = hits_of_file(&bytes, error)
        .into_iter()
        .map(|(line, _)| line);
    let expected = Matches::new(matching, COUNT);
    let dir = temp_dir();
    let path = write_file(&dir, "a.log", &bytes);
    let indexing = guarded("open_in_background", move || {
        FileLog::open_in_background(path)
    })
    .expect("open the file in the background");
    let log = guarded("indexing", move || indexing.wait()).expect("indexing completes");
    assert_eq!(log.line_count(), COUNT);

    let scan = Scan::file(&log, &error.pattern());
    let found = guarded("the scan", move || scan.wait()).expect("the scan completes");
    assert_eq!(found, expected);

    assert!(!forward.is_finished());
    assert!(!backward.is_finished());
    forward.cancel();
    backward.cancel();
}

// AC-21

#[test]
fn ac21_cancel_right_after_the_start() {
    for direction in BOTH {
        let search = start_endless(direction);
        search.cancel();
        wait_until_finished(&search);
        assert_eq!(wait(search), Err(ScanError::Cancelled));

        // `wait` without polling first.
        let search = start_endless(direction);
        search.cancel();
        assert_eq!(wait(search), Err(ScanError::Cancelled));
    }
}

#[test]
fn ac21_cancel_once_some_lines_were_searched() {
    for direction in BOTH {
        for poll_first in [true, false] {
            let search = start_endless(direction);
            poll_until("searched() above 0", || search.searched() > 0);
            search.cancel();
            if poll_first {
                wait_until_finished(&search);
            }
            assert_eq!(wait(search), Err(ScanError::Cancelled));
        }
    }
}

/// Three lines. The one in the middle has 4 MB in which `LONG` has many
/// matches, each looked for up to the end of the line: a search that visits
/// all of them takes minutes, more than the guard.
struct Long {
    line: String,
    /// Whether the long line was read.
    read: AtomicBool,
}

const LONG_LINE: u64 = 1;
const LONG: [&str; 2] = [
    r"user=\d+( .*timeout)?",
    // Every match is empty.
    r"( .*timeout)?",
];

impl Long {
    fn new() -> Self {
        Self {
            line: "... user=70205 took 4496ms ".repeat(150_000),
            read: AtomicBool::new(false),
        }
    }
}

impl LineSource for Long {
    fn line_count(&self) -> u64 {
        3
    }

    fn line(&self, index: u64) -> Option<String> {
        if index != LONG_LINE {
            return (index < 3).then(|| format!("line {index}"));
        }
        self.read.store(true, Ordering::SeqCst);
        Some(self.line.clone())
    }
}

/// From where a search looks at each match of the long line: back from behind
/// it, and forward from far right in it.
const AROUND_LONG: [(TextPosition, Direction); 2] = [
    (
        TextPosition {
            line: LONG_LINE + 1,
            column: 0,
        },
        Backward,
    ),
    (
        TextPosition {
            line: LONG_LINE,
            column: u64::MAX,
        },
        Forward,
    ),
];

#[test]
fn ac21_cancel_within_a_very_long_line() {
    for pattern in LONG {
        let pattern = regex(pattern).pattern();
        for (from, direction) in AROUND_LONG {
            let source = Arc::new(Long::new());
            let search = Log::Lines(source.clone()).start(&pattern, from, direction, None);
            poll_until("the long line to be read", || {
                source.read.load(Ordering::SeqCst)
            });
            search.cancel();
            assert_eq!(
                wait(search),
                Err(ScanError::Cancelled),
                "{pattern:?}, {direction:?}"
            );
        }
    }
}

#[test]
fn ac23_dropping_a_search_within_a_very_long_line_lets_go_of_the_source() {
    for (from, direction) in AROUND_LONG {
        let source = Arc::new(Long::new());
        let search =
            Log::Lines(source.clone()).start(&regex(LONG[0]).pattern(), from, direction, None);
        poll_until("the long line to be read", || {
            source.read.load(Ordering::SeqCst)
        });
        drop(search);
        poll_until("the source to be let go", || {
            Arc::strong_count(&source) == 1
        });
    }
}

#[test]
fn ac21_cancel_within_a_very_long_line_of_a_file() {
    let dir = temp_dir();
    let long = Long::new().line;
    let bytes = joined(&["first", &long, "last"]);
    let log = Log::File(open(&write_file(&dir, "long.log", &bytes), None));
    for (from, direction) in AROUND_LONG {
        let search = log.start(&regex(LONG[0]).pattern(), from, direction, None);
        // Nothing tells when it has got into the line. If it has not, the
        // test shows less, but does not fail.
        thread::sleep(Duration::from_millis(200));
        search.cancel();
        assert_eq!(wait(search), Err(ScanError::Cancelled), "{direction:?}");
    }
}

// AC-22

#[test]
fn ac22_cancel_after_the_end_changes_nothing() {
    let dir = temp_dir();
    let found = Hit {
        line: 3,
        columns: 5..9,
        wrapped: false,
    };
    for log in every_log(&dir, &TABLE, &[Some(4), None]) {
        for (what, expected) in [(text("slow"), Some(found.clone())), (nowhere(), None)] {
            let search = log.start(&what.pattern(), at(0, 0), Forward, None);
            wait_until_finished(&search);
            search.cancel();
            check_ended(search, Ok(expected));
        }
    }
}

// AC-23

#[test]
fn ac23_dropping_a_search_lets_go_of_the_source() {
    let source = Arc::new(SyntheticLog::new(u64::MAX));
    let start = || {
        let shared: Arc<dyn LineSource + Send + Sync> = source.clone();
        Log::Lines(shared).start(&nowhere().pattern(), at(MIDDLE, 0), Forward, None)
    };
    let let_go = || {
        poll_until("the source to be let go", || {
            Arc::strong_count(&source) == 1
        });
    };
    let search = start();
    poll_until("searched() above 0", || search.searched() > 0);
    drop(search);
    let_go();

    // Dropped right after the start.
    drop(start());
    let_go();
}

/// A log of few lines that each take long to read: all of them take minutes
/// on one thread, more than the guard.
struct Slow {
    reads: AtomicU64,
    /// Set when the test ends: then lines are read at once.
    hurry: Arc<AtomicBool>,
}

const SLOW_LINES: u64 = 60_000;

impl LineSource for Slow {
    fn line_count(&self) -> u64 {
        SLOW_LINES
    }

    fn line(&self, index: u64) -> Option<String> {
        if index >= SLOW_LINES {
            return None;
        }
        if !self.hurry.load(Ordering::SeqCst) {
            thread::sleep(Duration::from_millis(5));
        }
        self.reads.fetch_add(1, Ordering::SeqCst);
        Some(format!("slow line {index}"))
    }
}

/// Makes the slow source fast when the test ends, also when it fails, so
/// that a search left behind does not hold a thread of the pool for minutes.
struct Hurry(Arc<AtomicBool>);

impl Drop for Hurry {
    fn drop(&mut self) {
        self.0.store(true, Ordering::SeqCst);
    }
}

#[test]
fn ac23_dropping_a_search_of_few_slow_lines_lets_go_of_the_source() {
    let hurry = Hurry(Arc::new(AtomicBool::new(false)));
    let source = Arc::new(Slow {
        reads: AtomicU64::new(0),
        hurry: Arc::clone(&hurry.0),
    });
    let shared: Arc<dyn LineSource + Send + Sync> = source.clone();
    let search = Log::Lines(shared).start(&nowhere().pattern(), at(0, 0), Forward, None);
    poll_until("lines to be read", || {
        source.reads.load(Ordering::SeqCst) >= 100
    });
    drop(search);
    poll_until("the slow source to be let go", || {
        Arc::strong_count(&source) == 1
    });
    let read = source.reads.load(Ordering::SeqCst);
    assert!(
        read < SLOW_LINES / 2,
        "{read} of {SLOW_LINES} lines were read after the drop"
    );
}

/// Whether this process has the file `(ino, len)` open, through any entry
/// of `/dev/fd`. On macOS an entry of `/dev/fd` has the inode of its file but
/// the device of `/dev`, so the length tells the file apart instead.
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

#[test]
fn ac23_dropping_a_search_and_every_file_log_closes_the_file() {
    let dir = temp_dir();
    let path = dir.path().join("gap.log");
    let mut file = File::create(&path).expect("create the sparse file");
    file.write_all(b"first\n").unwrap();
    file.seek(SeekFrom::Current(5 * GIB as i64)).unwrap();
    file.write_all(b"\nlast\n").unwrap();
    drop(file);
    let metadata = fs::metadata(&path).expect("stat the test file");
    let id = (metadata.ino(), metadata.len());
    let closed = || poll_until("the file to be closed", || is_open(id) == Some(false));

    let log = open(&path, None);
    let copy = log.clone();
    let search = Search::file(&copy, &nowhere().pattern(), at(0, 0), Forward, None);
    assert!(surely_open(id), "the file is not open while it is searched");
    drop(search);
    drop(log);
    assert!(
        surely_open(id),
        "the file is closed while a FileLog of it is left"
    );
    drop(copy);
    closed();

    // The log dropped first.
    let log = open(&path, None);
    let search = Search::file(&log, &nowhere().pattern(), at(3, 0), Backward, None);
    drop(log);
    drop(search);
    closed();
}

// AC-24

/// Changes a file after it was opened, then searches it from every place.
fn check_changed(change: impl Fn(&TempDir, &Path)) {
    const BEFORE: &[u8] = b"needle 0\nother\nneedle 2\r\nlast";
    let places = every_place(&split_lines(BEFORE));
    for chunk_size in [Some(4), None] {
        let dir = temp_dir();
        let path = write_file(&dir, "a.log", BEFORE);
        let log = Log::File(open(&path, chunk_size));
        change(&dir, &path);
        check(&log, text("needle"), &[(0, 0..6), (2, 0..6)], &places);
        check(&log, regex("last$"), &[(3, 0..4)], &places);
        check(&log, text("more"), &[], &places);
    }
}

#[test]
fn ac24_bytes_appended_later_are_never_found() {
    check_changed(|_, path| {
        let mut file = OpenOptions::new().append(true).open(path).unwrap();
        file.write_all(b" needle\nneedle\nneedle more\n").unwrap();
    });
}

#[test]
fn ac24_the_search_finds_the_same_after_the_file_is_deleted() {
    check_changed(|_, path| fs::remove_file(path).unwrap());
}

#[test]
fn ac24_the_search_finds_the_same_after_another_file_is_renamed_over_the_path() {
    check_changed(|dir, path| {
        let other = write_file(dir, "other.log", b"more\nneedle\nneedle\nneedle\nneedle\n");
        fs::rename(&other, path).unwrap();
    });
}

// AC-25

/// 100 lines with hits only in lines 40 and 60. Line 50 cannot be read.
struct Holey;

impl LineSource for Holey {
    fn line_count(&self) -> u64 {
        100
    }

    fn line(&self, index: u64) -> Option<String> {
        match index {
            50 => None,
            40 | 60 => Some(format!("line {index} ERROR")),
            0..100 => Some(format!("line {index}")),
            _ => None,
        }
    }
}

#[test]
fn ac25_a_line_that_cannot_be_read_counts_only_before_the_hit() {
    let hit = |line, wrapped| {
        Ok(Some(Hit {
            line,
            columns: 8..13,
            wrapped,
        }))
    };
    let but_50 = Matches::new((0..100).filter(|&line| line != 50), 100);
    let rows = [
        (at(30, 0), Forward, None, hit(40, false)),
        (at(45, 0), Forward, None, Err(ScanError::Unreadable)),
        (at(61, 0), Forward, None, hit(40, true)),
        (at(70, 0), Backward, None, hit(60, false)),
        (at(55, 0), Backward, None, Err(ScanError::Unreadable)),
        (at(39, 0), Backward, None, hit(60, true)),
        (at(45, 0), Forward, Some(&but_50), hit(60, false)),
    ];
    let log = Log::lines(Holey);
    let pattern = text("ERROR").pattern();
    for (from, direction, among, expected) in rows {
        // More than once: threads may read the lines in any order.
        for _ in 0..20 {
            assert_eq!(
                wait(log.start(&pattern, from, direction, among)),
                expected,
                "{direction:?} from {from:?}"
            );
        }
    }
}

// AC-26

/// Opens a file, cuts it at byte `end`, then searches it. Accepts both
/// outcomes of AC-26.
fn check_cut(bytes: &[u8], end: usize, chunk_size: Option<usize>, places: &[TextPosition]) {
    let dir = temp_dir();
    let path = write_file(&dir, "a.log", bytes);
    let log = Log::File(open(&path, chunk_size));
    cut(&path, end as u64);
    for what in [text("ERROR"), regex("^000007"), nowhere()] {
        let hits = hits_of_file(bytes, what);
        let pattern = what.pattern();
        for &from in places {
            for direction in BOTH {
                let search = log.start(&pattern, from, direction, None);
                wait_until_finished(&search);
                let result = wait(search);
                let before = Ok(rule(&hits, from, direction));
                assert!(
                    result == Err(ScanError::Unreadable) || result == before,
                    "{what:?}, {direction:?} from {from:?}, cut at {end}, \
                     chunk {chunk_size:?}: {result:?}, before the cut {before:?}"
                );
            }
        }
    }
}

/// Where the text of line `index` starts.
fn line_start(bytes: &[u8], index: usize) -> usize {
    bytes
        .split_inclusive(|&byte| byte == b'\n')
        .take(index)
        .map(<[u8]>::len)
        .sum()
}

#[test]
fn ac26_a_file_cut_in_the_middle_of_a_line() {
    let bytes = content(3_000);
    let end = line_start(&bytes, 1_500) + 4;
    let places = [
        at(0, 0),
        at(1_499, 0),
        at(1_500, 2),
        at(1_500, 5),
        at(1_501, 0),
        at(2_900, 3),
        at(3_000, 0),
    ];
    for chunk_size in [Some(64), None] {
        check_cut(&bytes, end, chunk_size, &places);
    }
}

#[test]
fn ac26_a_file_of_some_mb_cut_in_the_middle_of_a_line() {
    let bytes = some_mb();
    let end = line_start(&bytes, 40_000) + 4;
    let places = [at(20_000, 0), at(60_000, 0), at(COUNT, 0)];
    for chunk_size in [Some(SMALL_CHUNK), None] {
        check_cut(&bytes, end, chunk_size, &places);
    }
}

#[test]
fn ac26_a_file_cut_to_0_bytes() {
    let bytes = content(3_000);
    let places = [at(0, 0), at(1_500, 5), at(3_000, 0)];
    for chunk_size in [Some(64), None] {
        check_cut(&bytes, 0, chunk_size, &places);
    }
}
