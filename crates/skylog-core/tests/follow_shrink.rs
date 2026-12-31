//! A followed file that gets shorter, and the numbers that start anew with
//! each load. Spec M5-2, AC-1, AC-2, AC-17 and AC-18. By hand. Then a file
//! that ends before its length, and one that was empty only for a moment, as
//! when a program saves it in place.

mod follow_load_support;
mod follow_support;

use std::fs;
use std::path::Path;
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::thread;

use follow_load_support::*;
use follow_support::*;
use skylog_core::file::{FileLog, Following, Progress, Status};
use skylog_core::filter::{Case, Pattern, Scan, ScanError};
use skylog_core::source::LineSource;

const SIZES: [Option<usize>; 3] = [Some(1), Some(3), None];

enum Then {
    Cut(usize),
    Append(&'static [u8]),
}

/// The rows of AC-1: what is done, the lines, how many are complete and the
/// generation.
const ROWS: [(Then, &[&str], u64, u64); 5] = [
    (Then::Cut(3), &["a", "b"], 1, 1),
    (Then::Append(b"x\n"), &["a", "bx"], 2, 1),
    (Then::Cut(4), &["a", "bx"], 1, 2),
    (Then::Cut(0), &[], 0, 3),
    (Then::Append(b"d\n"), &["d"], 1, 3),
];

/// Goes through the rows, and gives the snapshot after each to `look`, the
/// first one included.
fn go_through_rows(size: Option<usize>, mut look: impl FnMut(FileLog, Progress)) {
    let (_dir, path, mut writer) = new_file(b"a\nb\nc\n");
    let following = follow(&path, by_hand(size));
    let first = check_settled(&following, &writer, size, 0, Status::Followed, "at first");
    look(first, following.progress());
    for (row, (then, lines, complete, generation)) in ROWS.iter().enumerate() {
        match then {
            Then::Cut(len) => writer.cut(*len),
            Then::Append(bytes) => writer.append(bytes),
        }
        let what = format!("row {row}, chunk size {size:?}");
        let status = Status::Followed;
        let snapshot = check_settled(&following, &writer, size, *generation, status, &what);
        let found: Vec<_> = lines_of(&snapshot).into_iter().flatten().collect();
        assert_eq!(found, *lines, "{what}");
        assert_eq!(snapshot.complete_lines(), *complete, "{what}");
        look(snapshot, following.progress());
    }
}

/// Holds up the indexing of a file in a call of the callback.
#[derive(Default)]
struct Gate(Mutex<Option<(Sender<()>, Receiver<()>)>>);

impl Gate {
    /// The next call waits until it may go on.
    fn close(&self) -> Hold {
        let (called, call) = mpsc::channel();
        let (go_on, wait) = mpsc::channel();
        *self.0.lock().unwrap() = Some((called, wait));
        Hold { call, go_on }
    }

    fn pass(&self) {
        let closed = self.0.lock().unwrap().take();
        if let Some((called, wait)) = closed {
            let _ = called.send(());
            let _ = wait.recv();
        }
    }
}

struct Hold {
    call: Receiver<()>,
    go_on: Sender<()>,
}

impl Hold {
    fn wait_for_the_call(&self) {
        self.call.recv_timeout(GUARD).expect("a call");
    }

    fn go_on(self) {
        self.go_on.send(()).expect("the callback waits");
    }
}

/// Follows a file by hand. Its indexing is held up in the first call, once
/// the first chunks are indexed and those that are read ahead, 4 for each
/// core, are read.
fn follow_held(path: &Path, size: usize) -> (Following, Hold) {
    let gate = Gate::default();
    let hold = gate.close();
    let following = follow_with(path, by_hand(Some(size)), move || gate.pass());
    hold.wait_for_the_call();
    thread::sleep(A_SECOND);
    (following, hold)
}

/// Looks at the file until it was loaded again.
#[track_caller]
fn wait_for_a_load(following: &Following) {
    poll_until("another load", || {
        settle(following);
        following.snapshot().generation() == 1
    });
}

// AC-1

#[test]
fn ac1_the_table() {
    for size in SIZES {
        go_through_rows(size, |_, _| ());
    }
}

#[test]
fn ac1_a_file_of_300_lines_is_cut() {
    let bytes = varied_content(300);
    let start = bytes
        .windows(9)
        .position(|window| window == b"line 151 ")
        .expect("the line is there");
    for size in [Some(1), Some(3), Some(64), None] {
        for (place, len) in [
            ("in the middle of a line", start + 6),
            ("at the end of a line", start),
            ("by one byte", bytes.len() - 1),
        ] {
            let what = format!("cut {place}, chunk size {size:?}");
            let (_dir, path, mut writer) = new_file(&bytes);
            let following = follow(&path, by_hand(size));
            check_settled(&following, &writer, size, 0, Status::Followed, &what);
            writer.cut(len);
            check_settled(&following, &writer, size, 1, Status::Followed, &what);
            // It goes on as a file that grows.
            writer.append(b" goes on\nand on\n");
            check_settled(&following, &writer, size, 1, Status::Followed, &what);
        }
    }
}

// AC-2

#[test]
fn ac2_cut_and_written_again_before_the_look() {
    // The last one holds the same as before, only less of it.
    for again in [&b"z\n"[..], b"vw\nxy", b"a\nb\nc"] {
        for size in SIZES {
            let (_dir, path, mut writer) = new_file(b"a\nb\nc\n");
            let following = follow(&path, by_hand(size));
            settle(&following);
            writer.cut(0);
            writer.append(again);
            let what = format!("{again:?}, chunk size {size:?}");
            check_settled(&following, &writer, size, 1, Status::Followed, &what);
        }
    }
}

// A file that ends before its length while it is indexed

/// Indexing runs into the new end, and when the file is looked at next, it is
/// as long as when it was opened.
#[test]
fn a_file_cut_while_it_is_indexed_and_written_again_before_the_look_is_loaded() {
    let bytes = varied_content(20_000);
    let (_dir, path, mut writer) = new_file(&bytes);
    let (following, hold) = follow_held(&path, 256);
    writer.cut(1_100);
    hold.go_on();
    // Until the indexing has ended at the cut.
    thread::sleep(A_SECOND);
    writer.append(&bytes[1_100..]);
    settle(&following);
    assert_holds(&following.snapshot(), &bytes, "after the look");
}

/// The first 1,024 bytes stay, and when the file is looked at next, the last
/// ones that are indexed are those of the new text. Before them are lines of
/// both.
#[test]
fn a_file_cut_while_it_is_indexed_and_written_longer_before_the_look_is_loaded() {
    let lines = |name: &str| -> Vec<u8> {
        (0..40_000)
            .flat_map(|i| format!("{name} {i}\n").into_bytes())
            .collect()
    };
    let (_dir, path, mut writer) = new_file(&lines("old"));
    let (following, hold) = follow_held(&path, 256);
    writer.cut(1_100);
    writer.append(b"\n");
    writer.append(&lines("a longer new line"));
    hold.go_on();
    wait_for_a_load(&following);
    check_settled(&following, &writer, Some(256), 1, Status::Followed, "after");
}

/// The same after a look, before what it found is indexed.
#[test]
fn a_file_cut_after_the_look_and_written_longer_before_it_is_indexed_is_loaded() {
    let (_dir, path, mut writer) = new_file(&varied_content(300));
    let gate = Arc::new(Gate::default());
    let passed = Arc::clone(&gate);
    let following = follow_with(&path, by_hand(None), move || passed.pass());
    settle(&following);
    let hold = gate.close();
    // More than the bytes that a look compares.
    writer.append(&varied_content(100));
    // Its status changes too, which is told before the lines are indexed.
    fs::remove_file(&path).expect("delete the file");
    assert_eq!(following.check().expect("look"), writer.len());
    hold.wait_for_the_call();
    writer.cut(5_000);
    writer.append(&varied_content(500));
    hold.go_on();
    wait_until_caught_up(&following);
    wait_for_a_load(&following);
    check_settled(&following, &writer, None, 1, Status::Missing, "after");
}

/// What the look found is cut before it is indexed, and written again as it was
/// once the indexing has ended there. All that is indexed is right then, and
/// only what comes after it is missing.
#[test]
fn a_file_whose_end_was_gone_only_while_it_was_indexed_is_loaded() {
    let (first, more) = (varied_content(300), varied_content(100));
    let (_dir, path, mut writer) = new_file(&first);
    let gate = Arc::new(Gate::default());
    let passed = Arc::clone(&gate);
    let following = follow_with(&path, by_hand(None), move || passed.pass());
    settle(&following);
    let hold = gate.close();
    writer.append(&more);
    // Its status changes too, which is told before the lines are indexed.
    fs::remove_file(&path).expect("delete the file");
    assert_eq!(following.check().expect("look"), writer.len());
    hold.wait_for_the_call();
    let left = first.len() + 1_100;
    writer.cut(left);
    hold.go_on();
    poll_until("the indexing to end at the cut", || {
        following.progress().indexed == left as u64
    });
    writer.append(&more[1_100..]);
    poll_until("another load", || {
        following.check().expect("look");
        following.snapshot().generation() == 1
    });
    check_settled(&following, &writer, None, 1, Status::Missing, "after");
}

/// Its length is 4,096, and it has some dozen bytes, which never change. macOS
/// has no such file.
#[cfg(target_os = "linux")]
#[test]
fn a_file_that_is_shorter_than_its_length_tells_is_loaded_once() {
    let path = Path::new("/sys/class/net/lo/uevent");
    let text = fs::read(path).expect("read the file");
    let length = fs::metadata(path).expect("stat the file").len();
    assert!((text.len() as u64) < length, "it has all of its bytes");
    for options in [events_only(None), events_and_polls(None)] {
        let (following, calls) = follow_noted(path, options);
        poll_until("the lines", || following.progress().indexed > 0);
        thread::sleep(A_SECOND);
        let count = calls.count();
        thread::sleep(A_SECOND);
        assert_eq!(calls.count(), count, "calls while nothing changed");
        let snapshot = following.snapshot();
        assert_eq!(snapshot.generation(), 0);
        assert_holds(&snapshot, &text, "the lines");
        assert_eq!(following.error(), None);
    }
}

/// It is caught up with then, and its length is that of what it has.
#[cfg(target_os = "linux")]
#[test]
fn a_file_that_is_shorter_than_its_length_tells_is_indexed_to_its_end() {
    let path = Path::new("/sys/class/net/lo/uevent");
    let len = fs::read(path).expect("read the file").len() as u64;
    let whole = Progress {
        indexed: len,
        total: len,
    };
    for options in [events_only(None), events_and_polls(None)] {
        let following = follow(path, options);
        poll_until("the end", || following.progress() == whole);
        assert_eq!(following.snapshot().progress(), whole);
        assert_eq!(following.snapshot().generation(), 0);
    }
}

// A file that is emptied and written again: as long as before, or longer

/// Line 0 is read while the file is empty. Afterwards it holds what it held
/// before, and then `more`.
#[track_caller]
fn check_read_while_saved(size: Option<usize>, bytes: &[u8], more: &[u8]) {
    let what = format!("{} bytes and {} more, {size:?}", bytes.len(), more.len());
    let (_dir, path, mut writer) = new_file(bytes);
    let following = follow(&path, by_hand(size));
    settle(&following);
    writer.cut(0);
    assert_eq!(following.snapshot().line(0), None, "{what}: while empty");
    writer.append(bytes);
    writer.append(more);
    // Not loaded again: nothing that it held has changed.
    check_settled(&following, &writer, size, 0, Status::Followed, &what);
}

#[test]
fn a_line_read_while_the_file_is_empty_comes_back() {
    let bytes = varied_content(300);
    for size in [Some(3), Some(64), None] {
        check_read_while_saved(size, &bytes, b"");
        check_read_while_saved(size, &bytes, b"one more\n");
    }
}

#[test]
fn a_line_read_while_a_file_of_two_blocks_is_empty_comes_back() {
    let mut bytes = varied_content(300);
    bytes.resize(bytes.len() + 5 * MIB as usize, b'x');
    bytes.push(b'\n');
    check_read_while_saved(None, &bytes, b"one more\n");
}

#[test]
fn a_line_or_a_scan_that_failed_for_a_moment_is_told_of_once() {
    guarded("a file that is saved", || {
        let bytes = varied_content(300);
        let (_dir, path, mut writer) = new_file(&bytes);
        let (following, calls) = follow_noted(&path, by_hand(None));
        settle(&following);
        let log = following.snapshot();
        let pattern = Pattern::text("line", Case::Sensitive).expect("a pattern");
        let mut before = calls.wait_until_quiet();
        for round in 1..=2 {
            writer.cut(0);
            if round == 1 {
                assert_eq!(log.line(0), None, "read while the file is empty");
            } else {
                let failed = Scan::file(&log, &pattern).wait().err();
                assert_eq!(failed, Some(ScanError::Unreadable));
            }
            writer.append(&bytes);
            assert_eq!(log.mended(), round - 1, "before the look");
            // The second look finds nothing new.
            for _ in 0..2 {
                assert_eq!(following.check().expect("look"), writer.len());
                assert_eq!(log.mended(), round, "after the look");
            }
            poll_until("a call", || calls.count() > before);
            let count = calls.wait_until_quiet();
            assert_eq!(count, before + 1, "calls in round {round}");
            before = count;
        }
        let matches = Scan::file(&log, &pattern).wait().expect("scan again");
        assert_eq!(matches.scanned(), log.line_count());
        check_settled(&following, &writer, None, 0, Status::Followed, "at the end");
    });
}

// AC-17

#[test]
fn ac17_the_generation_of_a_snapshot_never_changes_over_cuts() {
    for size in SIZES {
        let mut kept: Vec<(FileLog, u64)> = Vec::new();
        go_through_rows(size, |snapshot, _| {
            let generation = snapshot.generation();
            kept.push((snapshot, generation));
            for (snapshot, generation) in &kept {
                assert_eq!(snapshot.generation(), *generation);
                assert_eq!(snapshot.clone().generation(), *generation);
            }
        });
        let generations: Vec<_> = kept.iter().map(|(log, _)| log.generation()).collect();
        assert_eq!(generations, [0, 1, 1, 2, 3, 3]);
    }
}

#[test]
fn ac17_snapshots_of_one_generation_go_on_from_each_other() {
    let (_dir, path, mut writer) = new_file(&varied_content(100));
    let following = follow(&path, by_hand(Some(16)));
    settle(&following);
    let mut cut_to = writer.bytes.len() / 2;
    for generation in 1..=3 {
        writer.cut(cut_to);
        cut_to /= 2;
        let mut kept: Vec<Kept> = Vec::new();
        for piece in [&b""[..], b"open", b" and closed\n", b"\nopen again"] {
            writer.append(piece);
            settle(&following);
            let snapshot = Kept::new(following.snapshot());
            assert_eq!(snapshot.log.generation(), generation);
            if let Some(earlier) = kept.last() {
                snapshot.assert_goes_on_from(earlier);
            }
            kept.push(snapshot);
        }
        for snapshot in &kept {
            snapshot.assert_unchanged("before the next cut");
        }
    }
}

#[test]
fn ac17_the_generation_is_0_for_every_other_log() {
    let (_dir, path, _writer) = new_file(b"a\nb\n");
    assert_eq!(FileLog::open(&path).expect("open").generation(), 0);
    assert_eq!(fresh_load(&path, Some(1)).generation(), 0);
    let indexing = FileLog::open_in_background(&path).expect("open");
    assert_eq!(indexing.snapshot().generation(), 0);
    let log = guarded("indexing", move || indexing.wait()).expect("index the file");
    assert_eq!(log.generation(), 0);
}

// AC-18

#[test]
fn ac18_progress_starts_anew_with_each_cut() {
    for size in SIZES {
        let mut seen = Vec::new();
        go_through_rows(size, |_, progress| {
            assert_eq!(progress.indexed, progress.total);
            seen.push(progress.total);
        });
        assert_eq!(seen, [6, 3, 5, 4, 0, 2]);
    }
}

#[test]
fn ac18_progress_when_a_file_with_a_mark_is_replaced_by_one_without() {
    for size in SIZES {
        let (_dir, path, mut writer) = new_file(b"\xEF\xBB\xBFa\nb\n");
        let following = follow(&path, by_hand(size));
        let what = format!("chunk size {size:?}");
        check_settled(&following, &writer, size, 0, Status::Followed, &what);
        for (generation, bytes) in [(1, &b"c\n"[..]), (2, b""), (3, b"\xEF\xBB\xBF")] {
            writer = Writer::rename_over(&path, bytes);
            // Compares both numbers with the length.
            check_settled(
                &following,
                &writer,
                size,
                generation,
                Status::Followed,
                &what,
            );
        }
    }
}

#[test]
fn ac18_progress_never_goes_down_within_a_load() {
    let large = some_mb();
    let (_dir, path, _writer) = new_file(&large);
    let following = follow(&path, by_hand(Some(SMALL_CHUNK)));
    settle(&following);
    for part in [2, 3, 1] {
        let bytes = &large[..large.len() / part];
        let other = Writer::rename_over(&path, bytes);
        assert_eq!(following.check().expect("look"), other.len());
        let mut before = following.progress();
        assert_eq!(before.total, other.len(), "right after check()");
        poll_until("the load to end", || {
            let now = following.progress();
            assert_eq!(now.total, other.len());
            assert!(now.indexed <= now.total, "{now:?}");
            assert!(now.indexed >= before.indexed, "{now:?} after {before:?}");
            before = now;
            now.indexed == now.total
        });
    }
}

#[test]
fn ac18_progress_over_a_rotation() {
    let (_dir, path, mut old) = new_file(b"a\nb\n");
    let following = follow(&path, by_hand(None));
    let mut seen = Vec::new();
    let mut note = || {
        settle(&following);
        let progress = following.progress();
        assert_eq!(progress.indexed, progress.total);
        seen.push(progress.total);
    };
    note();
    fs::rename(&path, path.with_file_name("app.log.1")).expect("rename");
    note();
    old.append(b"c\n");
    note();
    let mut new = Writer::create(&path, b"d\n");
    note();
    old.append(b"e\n");
    note();
    new.append(b"f\n");
    note();
    assert_eq!(seen, [4, 4, 6, 2, 2, 4]);
}
