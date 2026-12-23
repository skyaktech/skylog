//! Dropping a `Following`, and files that change in other ways than by
//! growing. Spec M5-1, AC-28 and AC-29. The cuts of the huge file are in
//! `follow_huge_cut.rs`.

mod follow_support;

use std::fs;
use std::os::unix::fs::MetadataExt;
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::thread;
use std::time::Duration;

use follow_support::*;
use skylog_core::file::{FileLog, FollowOptions, Following};
use skylog_core::source::LineSource;

// AC-28

/// How often an entry of `/dev/fd` is tried before it counts as no file.
const TRIES: usize = 20;

/// The metadata of an entry of `/dev/fd`, or `None` if it is no file.
///
/// Reading an open file fails now and then while other threads open and close
/// files, so one failure tells nothing. A descriptor that is no file, as the
/// kqueue of a watcher on macOS, fails each time, and so does a closed one.
fn entry_metadata(entry: &Path) -> Option<fs::Metadata> {
    (0..TRIES).find_map(|attempt| {
        if attempt > 0 {
            thread::sleep(Duration::from_millis(1));
        }
        fs::metadata(entry).ok()
    })
}

/// How many entries of `/dev/fd` are this file. Opens no handle to it. On
/// macOS such an entry has the inode of its file but the device of `/dev`,
/// so the length tells the file apart instead.
///
/// `None` if `/dev/fd` could not be listed to its end: the file may be among
/// the rest.
fn handles(path: &Path) -> Option<usize> {
    let file = fs::metadata(path).expect("stat the test file");
    let mut found = 0;
    for entry in fs::read_dir("/dev/fd").expect("list /dev/fd") {
        let Some(entry) = entry_metadata(&entry.ok()?.path()) else {
            continue;
        };
        if entry.is_file() && entry.ino() == file.ino() && entry.len() == file.len() {
            found += 1;
        }
    }
    Some(found)
}

/// Polls `handles` until it is sure.
fn surely_handles(path: &Path) -> usize {
    let mut found = None;
    poll_until("a complete look at /dev/fd", || {
        found = handles(path);
        found.is_some()
    });
    found.expect("polled until known")
}

/// Follows with a callback that counts its calls in the number returned.
fn follow_counted(path: &Path, options: FollowOptions) -> (Following, Arc<AtomicU64>) {
    let calls = Arc::new(AtomicU64::new(0));
    let callback = Arc::clone(&calls);
    let following = follow_with(path, options, move || {
        callback.fetch_add(1, Ordering::SeqCst);
    });
    (following, calls)
}

fn drop_guarded(following: Following) {
    guarded("dropping a `Following`", move || drop(following));
}

#[test]
fn ac28_dropping_while_the_huge_file_is_indexed() {
    let huge = huge_file();
    for options in [by_hand(None), events_and_polls(None)] {
        assert_eq!(surely_handles(&huge.path), 0, "open before the test");
        let (following, calls) = follow_counted(&huge.path, options);
        let early = first_lines(&following);
        let later = wait_for_601(&following);
        assert_not_caught_up(&following);
        assert!(surely_handles(&huge.path) > 0, "not open while followed");

        drop_guarded(following);
        assert_huge_lines(&early);
        assert_huge_lines(&later);
        assert_eq!(later.line_count(), SECOND_GAP);
        poll_until("the callback to be dropped", || {
            Arc::strong_count(&calls) == 1
        });
        assert_huge_lines(&later);

        drop(early);
        drop(later);
        poll_until("the file to be closed", || handles(&huge.path) == Some(0));
    }
}

#[test]
fn ac28_dropping_right_after_follow_returned() {
    let huge = huge_file();
    for options in [by_hand(None), events_and_polls(None)] {
        let (following, calls) = follow_counted(&huge.path, options);
        drop_guarded(following);
        poll_until("the callback to be dropped", || {
            Arc::strong_count(&calls) == 1
        });
        poll_until("the file to be closed", || handles(&huge.path) == Some(0));
    }
}

#[test]
fn ac28_dropping_after_a_small_file_has_caught_up() {
    let mut file = Growing::new(&varied_content(300));
    // The handle of the test.
    assert_eq!(surely_handles(&file.path), 1);
    let (following, noted) = follow_noted(&file.path, events_and_polls(Some(64)));
    file.append(b"noticed\nopen");
    noted.wait_for(302, file.len());
    let kept = Kept::new(following.snapshot());
    assert!(surely_handles(&file.path) > 1, "not open while followed");
    let count = noted.wait_until_quiet();

    let following = Arc::into_inner(following).expect("no call is running");
    drop_guarded(following);
    for i in 0..20 {
        file.append(format!("after the drop {i}\n").as_bytes());
    }
    thread::sleep(A_SECOND);
    assert_eq!(noted.count(), count, "calls after the drop");
    poll_until("the callback to be dropped", || {
        Arc::strong_count(&noted) == 1
    });
    kept.assert_unchanged("after the drop");

    drop(kept);
    poll_until("the file to be closed", || handles(&file.path) == Some(1));
}

// AC-29

#[derive(Clone, Copy, Debug)]
enum Change {
    Delete,
    Rename,
    Replace,
    /// To this many bytes.
    Cut(u64),
}

impl Change {
    fn apply(self, path: &Path) {
        let other = path.with_file_name("other.log");
        match self {
            Self::Delete => fs::remove_file(path).expect("delete the file"),
            Self::Rename => fs::rename(path, &other).expect("rename the file"),
            Self::Replace => {
                fs::write(&other, b"something else\nentirely\n").expect("write the other file");
                fs::rename(&other, path).expect("rename the other file over it");
            }
            Self::Cut(len) => cut(path, len),
        }
    }

    /// Where the bytes that are still there end.
    fn end(self) -> u64 {
        match self {
            Self::Cut(len) => len,
            _ => u64::MAX,
        }
    }
}

/// Where each line of `bytes` ends, its line ending included.
fn ends(bytes: &[u8]) -> Vec<u64> {
    let mut end = 0;
    bytes
        .split_inclusive(|&byte| byte == b'\n')
        .map(|line| {
            end += line.len() as u64;
            end
        })
        .collect()
}

/// Checks the lines of a snapshot taken before the change: as before if they
/// lie before `end`, or else as before or `None`.
#[track_caller]
fn assert_still_reads(log: &FileLog, bytes: &[u8], end: u64, when: &str) {
    let expected = reference(bytes);
    assert_eq!(log.line_count(), expected.len() as u64, "{when}");
    if end == u64::MAX {
        assert_eq!(log.complete_lines(), complete_lines(bytes), "{when}");
    }
    for ((index, text), line_end) in (0..).zip(&expected).zip(ends(bytes)) {
        let line = log.line(index);
        assert!(
            line.as_ref() == Some(text) || (line.is_none() && line_end > end),
            "line {index} reads {line:?} {when}"
        );
    }
}

/// Reads everything of a snapshot, whatever it is.
fn read_all(log: &FileLog) {
    let _ = (log.complete_lines(), log.file_len());
    for index in 0..=log.line_count() {
        let _ = log.line(index);
        let _ = log.part(index, 0..80);
        let _ = log.characters(index, 0..80);
    }
}

/// Changes a small file that has caught up.
fn check_change(change: Change) {
    watch_for_panics();
    for options in [by_hand(Some(16)), events_and_polls(Some(16))] {
        let when = format!("after {change:?}, {options:?}");
        guarded(&when.clone(), move || {
            let bytes = [varied_content(300), b"the open line".to_vec()].concat();
            let mut file = Growing::new(&bytes);
            let following = follow(&file.path, options);
            settle(&following);
            let snapshot = following.snapshot();
            // Some blocks are cached, others are not.
            for index in (0..snapshot.line_count()).step_by(3) {
                assert!(snapshot.line(index).is_some());
            }

            change.apply(&file.path);
            assert_still_reads(&snapshot, &bytes, change.end(), &when);
            let _ = following.check();
            assert_still_reads(&snapshot, &bytes, change.end(), &when);
            read_all(&following.snapshot());

            file.append(b" goes on\nand on\n");
            let _ = following.check();
            thread::sleep(A_SECOND);
            let _ = (following.progress(), following.error());
            read_all(&following.snapshot());
            if matches!(change, Change::Cut(_)) {
                // Other bytes are now where the lines after the cut were.
                read_all(&snapshot);
            } else {
                assert_still_reads(&snapshot, &bytes, u64::MAX, &when);
            }
            drop(following);
            if !matches!(change, Change::Cut(_)) {
                assert_still_reads(&snapshot, &bytes, u64::MAX, &when);
            }
        });
    }
    assert_no_panics();
}

#[test]
fn ac29_the_file_is_deleted() {
    check_change(Change::Delete);
}

#[test]
fn ac29_the_file_is_renamed() {
    check_change(Change::Rename);
}

#[test]
fn ac29_another_file_is_renamed_over_the_path() {
    check_change(Change::Replace);
}

#[test]
fn ac29_the_file_is_cut_in_the_middle_of_a_line() {
    let bytes = varied_content(300);
    let start = bytes
        .windows(9)
        .position(|window| window == b"line 151 ")
        .expect("the line is there");
    check_change(Change::Cut(start as u64 + 6));
}

#[test]
fn ac29_the_file_is_cut_to_nothing() {
    check_change(Change::Cut(0));
}
