//! The huge file is cut while it is indexed, and loaded again. Spec M5-2,
//! AC-3.
//!
//! In a file of its own: macOS takes some 20 seconds to cut 16 TiB off a
//! file, and other tests that use files wait meanwhile.

mod follow_support;

use std::thread;

use follow_support::*;
use skylog_core::source::LineSource;

#[test]
fn ac3_a_cut_while_the_file_is_indexed_is_a_cut_like_any_other() {
    let huge = huge_file();
    let following = follow(&huge.path, by_hand(None));
    let before = wait_for_601(&following);
    assert_eq!(before.generation(), 0);
    assert_not_caught_up(&following);

    let len = huge.starts[SECOND_GAP as usize] + MIB / 2;
    cut(&huge.path, len);
    // The indexing runs into the new end before anybody looks.
    thread::sleep(A_SECOND);
    assert_eq!(following.error(), None, "after the cut");
    assert_eq!(following.check().expect("look at the file"), len);
    assert_eq!(following.error(), None, "after check()");
    assert_eq!(following.progress().total, len);

    poll_until("601 lines of the second load", || {
        assert_eq!(following.error(), None, "while it is loaded again");
        let snapshot = following.snapshot();
        assert_eq!(snapshot.generation(), 1);
        snapshot.line_count() >= SECOND_GAP
    });
    let snapshot = following.snapshot();
    assert_eq!(snapshot.generation(), 1);
    for index in readable(snapshot.line_count()) {
        assert_eq!(snapshot.line(index), Some(huge_line(index)), "line {index}");
    }
    wait_until_caught_up(&following);
    let snapshot = following.snapshot();
    // The rest of the gap is an open line.
    assert_eq!(snapshot.line_count(), SECOND_GAP + 1);
    assert_eq!(snapshot.complete_lines(), SECOND_GAP);
    assert_eq!(following.error(), None, "at the end");
}
