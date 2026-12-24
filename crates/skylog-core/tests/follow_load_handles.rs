//! The open files of the process after many rotations. Spec M5-2, AC-24.
//!
//! In a file of its own: it counts every open file, and other tests open
//! some meanwhile.

mod follow_load_support;
mod follow_support;

use std::fs;

use follow_load_support::*;
use follow_support::*;
use skylog_core::file::Status;

#[test]
fn ac24_files_that_were_rotated_away_are_closed() {
    let dir = temp_dir();
    let path = dir.path().join("app.log");
    let before = count_open_files();

    let mut old = Writer::create(&path, b"a\nb\n");
    let following = follow(&path, by_hand(None));
    let mut rotated = Vec::new();
    for i in 0..50 {
        check_settled(&following, &old, None, i, Status::Followed, "followed");
        let name = path.with_file_name(format!("app.log.{i}"));
        fs::rename(&path, &name).expect("rename the file");
        check_settled(&following, &old, None, i, Status::Missing, "renamed");
        old.append(b"c\n");
        check_settled(&following, &old, None, i, Status::Missing, "appended");
        let mut new = Writer::create(&path, b"d\n");
        check_settled(&following, &new, None, i + 1, Status::Followed, "new");
        old.append(b"e\n");
        new.append(b"f\n");
        check_settled(&following, &new, None, i + 1, Status::Followed, "grown");
        // Closes the handles of the test.
        old = new;
        rotated.push(name);
    }
    drop(old);

    for name in &rotated {
        let file = fs::metadata(name).expect("stat a rotated file");
        poll_until("the rotated files to be closed", || handles(&file) == 0);
    }
    poll_until("no more than 3 files more to be open", || {
        count_open_files() <= before + 3
    });
    // It still follows.
    assert_eq!(following.status(), Status::Followed);
    assert_eq!(following.snapshot().generation(), 50);
}
