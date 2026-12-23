//! The huge file is cut shorter while it is indexed. Spec M5-1, AC-29.
//!
//! In a file of its own: macOS takes some 20 seconds to cut 16 TiB off a
//! file, and other tests that use files wait meanwhile.

mod follow_support;

use std::io::Write;
use std::thread;

use follow_support::*;
use skylog_core::file::{FileLog, FollowOptions, Following};
use skylog_core::source::LineSource;

/// Checks the lines of snapshots taken before the cut at `at`: as before if
/// they lie before it, or else as before or `None`.
#[track_caller]
fn assert_lines(huge: &HugeFile, snapshots: &[(FileLog, u64)], at: u64, when: &str) {
    for (snapshot, count) in snapshots {
        assert_eq!(snapshot.line_count(), *count, "{when}");
        for index in readable(*count) {
            let line = snapshot.line(index);
            let end = huge.starts[index as usize + 1];
            assert!(
                line == Some(huge_line(index)) || (line.is_none() && end > at),
                "line {index} reads {line:?} {when}"
            );
        }
    }
}

/// Reads what may be read of a snapshot, whatever it is.
fn read(log: &FileLog) {
    let _ = (log.complete_lines(), log.file_len());
    for index in readable(log.line_count()) {
        let _ = log.line(index);
    }
}

fn read_new(following: &Following) {
    let _ = (following.progress(), following.error());
    read(&following.snapshot());
}

/// Cuts the file at `place` after 601 lines were found.
fn check_cut(options: FollowOptions, place: impl Fn(&HugeFile) -> u64) {
    watch_for_panics();
    let huge = huge_file();
    let at = place(&huge);
    let mut file = append_handle(&huge.path);
    let following = follow(&huge.path, options);
    let snapshots = [first_lines(&following), wait_for_601(&following)]
        .map(|snapshot| (snapshot.clone(), snapshot.line_count()));

    cut(&huge.path, at);
    guarded("what follows the cut", move || {
        assert_lines(&huge, &snapshots, at, "after the cut");
        let _ = following.check();
        assert_lines(&huge, &snapshots, at, "after the cut and check()");
        read_new(&following);

        file.write_all(b" goes on\nand on\n").expect("append");
        let _ = following.check();
        thread::sleep(A_SECOND);
        read_new(&following);
        // Other bytes are now where the lines after the cut were.
        for (snapshot, _) in &snapshots {
            read(snapshot);
        }
        drop(following);
    });
    assert_no_panics();
}

#[test]
fn ac29_the_huge_file_is_cut_in_the_middle_of_a_line_of_the_first_group() {
    check_cut(by_hand(None), |huge| huge.starts[150] + 3);
}

#[test]
fn ac29_the_huge_file_is_cut_in_the_first_mib_of_the_second_gap() {
    check_cut(events_and_polls(None), |huge| {
        huge.starts[SECOND_GAP as usize] + MIB / 2
    });
}
