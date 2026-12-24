//! A followed file that is rewritten in place, and one that only grows. Spec
//! M5-2, AC-4, AC-5 and AC-12. By hand.

mod follow_load_support;
mod follow_support;

use std::thread;
use std::time::{Duration, SystemTime};

use follow_load_support::*;
use follow_support::*;
use proptest::prelude::*;
use skylog_core::file::{Progress, Status};

const SIZES: [Option<usize>; 2] = [Some(16), None];

/// Follows a file, writes over it, and checks that one look loads it again.
fn check_rewrite(opened: &[u8], write: impl Fn(&mut Writer), what: &str) {
    for size in SIZES {
        let what = format!("{what}, chunk size {size:?}");
        let (_dir, path, mut writer) = new_file(opened);
        let following = follow(&path, by_hand(size));
        check_settled(&following, &writer, size, 0, Status::Followed, &what);
        write(&mut writer);
        assert!(!writer.bytes.starts_with(opened), "nothing is rewritten");
        check_settled(&following, &writer, size, 1, Status::Followed, &what);
        // Compared with what it holds now, it is not rewritten.
        check_settled(&following, &writer, size, 1, Status::Followed, &what);
        writer.append(b"more\n");
        check_settled(&following, &writer, size, 1, Status::Followed, &what);
    }
}

// AC-4

#[test]
fn ac4_the_table() {
    let small = b"aaa\nbbb\n";
    let rows: [(usize, &[u8], &[&str]); 3] = [
        (1, b"X", &["aXa", "bbb"]),
        (7, b"X", &["aaa", "bbbX"]),
        (0, b"ccc\nddd\neee\n", &["ccc", "ddd", "eee"]),
    ];
    for (at, bytes, lines) in rows {
        for size in SIZES {
            let (_dir, path, mut writer) = new_file(small);
            let following = follow(&path, by_hand(size));
            settle(&following);
            writer.write_at(at, bytes);
            let what = format!("{bytes:?} at {at}, chunk size {size:?}");
            let snapshot = check_settled(&following, &writer, size, 1, Status::Followed, &what);
            let found: Vec<_> = lines_of(&snapshot).into_iter().flatten().collect();
            assert_eq!(found, lines, "{what}");
        }
    }
}

#[test]
fn ac4_the_last_byte_is_rewritten_and_lines_are_appended_before_one_look() {
    let bytes = varied_content(5_000);
    let last = bytes.len() - 1;
    let write = |writer: &mut Writer| {
        writer.write_at(last, b"X");
        for i in 0..5 {
            writer.append(format!("appended {i}\n").as_bytes());
        }
    };
    check_rewrite(&bytes, write, "5,000 lines");
}

#[test]
fn ac4_the_ends_of_both_places_of_a_file_of_5000_bytes() {
    let bytes = &varied_content(1_000)[..5_000];
    for at in [0, 1_023, 5_000 - 1_024, 4_999] {
        let write = |writer: &mut Writer| writer.write_at(at, b"X");
        check_rewrite(bytes, write, &format!("byte {at}"));
    }
}

#[test]
fn ac4_every_byte_of_a_file_of_100_bytes() {
    let bytes = &varied_content(20)[..100];
    for at in 0..100 {
        let write = |writer: &mut Writer| writer.write_at(at, b"X");
        check_rewrite(bytes, write, &format!("byte {at}"));
    }
}

#[test]
fn ac4_the_last_place_moves_with_what_is_appended() {
    let bytes = varied_content(1_000);
    for size in SIZES {
        // The two ends of the last 1,024 bytes after the appends.
        for at in [8_000 - 1_024, 7_999] {
            let (_dir, path, mut writer) = new_file(&bytes[..5_000]);
            let following = follow(&path, by_hand(size));
            settle(&following);
            for piece in bytes[5_000..8_000].chunks(700) {
                writer.append(piece);
                settle(&following);
            }
            let what = format!("byte {at}, chunk size {size:?}");
            check_settled(&following, &writer, size, 0, Status::Followed, &what);
            writer.write_at(at, b"X");
            check_settled(&following, &writer, size, 1, Status::Followed, &what);
        }
    }
}

// AC-5

fn check_appends(pieces: &[Vec<u8>], size: Option<usize>) {
    let (_dir, path, mut writer) = new_file(&pieces[0]);
    let following = follow(&path, by_hand(size));
    for (step, piece) in pieces.iter().enumerate() {
        if step > 0 {
            writer.append(piece);
        }
        // Also before it has caught up.
        following.check().expect("look at the file");
        assert_eq!(following.snapshot().generation(), 0, "step {step}");
        let what = format!("step {step}, chunk size {size:?}");
        check_settled(&following, &writer, size, 0, Status::Followed, &what);
    }
}

proptest! {
    #![proptest_config(small_cases())]

    #[test]
    fn ac5_no_append_loads_the_file_again((pieces, size) in pieces_and_chunk()) {
        check_appends(&pieces, size);
    }
}

#[test]
fn ac5_200_appends_with_a_look_after_each() {
    for bytes in [b"0123456789".to_vec(), varied_content(5_000)] {
        for size in SIZES {
            for settled in [true, false] {
                let (_dir, path, mut writer) = new_file(&bytes);
                let following = follow(&path, by_hand(size));
                for i in 0..200 {
                    writer.append(format!("appended {i}\n").as_bytes());
                    if settled {
                        settle(&following);
                    } else {
                        following.check().expect("look at the file");
                    }
                    assert_eq!(following.snapshot().generation(), 0, "append {i}");
                }
                let what = format!("{} bytes, chunk size {size:?}", bytes.len());
                check_settled(&following, &writer, size, 0, Status::Followed, &what);
            }
        }
    }
}

#[test]
fn ac5_setting_the_times_changes_nothing_and_calls_nobody() {
    guarded("AC-5", || {
        let (_dir, path, writer) = new_file(b"a\nb\n");
        let (following, calls) = follow_noted(&path, by_hand(None));
        settle(&following);
        let count = calls.wait_until_quiet();
        for hours in [1, 2] {
            writer.set_modified(SystemTime::now() - Duration::from_secs(3_600 * hours));
            assert_eq!(following.check().expect("look at the file"), 4);
        }
        thread::sleep(A_SECOND);
        assert_eq!(calls.count(), count, "calls while nothing changed");
        check_settled(&following, &writer, None, 0, Status::Followed, "at the end");
    });
}

// AC-12

#[test]
fn ac12_a_byte_order_mark_is_left_out_in_every_load() {
    const MARK: &[u8] = b"\xEF\xBB\xBF";
    for size in [Some(1), Some(2), None] {
        let what = format!("chunk size {size:?}");
        let (_dir, path, mut writer) = new_file(b"a\n");
        let following = follow(&path, by_hand(size));
        settle(&following);

        writer.write_at(0, &[MARK, b"b\n"].concat());
        let snapshot = check_settled(&following, &writer, size, 1, Status::Followed, &what);
        assert_eq!(lines_of(&snapshot), [Some("b".to_owned())]);
        let all = Progress {
            indexed: 5,
            total: 5,
        };
        assert_eq!(following.progress(), all);

        // Cut after the first letter, to the mark alone, and to a part of it.
        for (generation, len) in [(2, 4), (3, 3), (4, 2)] {
            writer.cut(len);
            check_settled(
                &following,
                &writer,
                size,
                generation,
                Status::Followed,
                &what,
            );
        }
        // And in another file.
        writer = Writer::rename_over(&path, &[MARK, b"c\nd"].concat());
        check_settled(&following, &writer, size, 5, Status::Followed, &what);
    }
}

#[test]
fn ac12_utf16_is_not_refused_when_the_same_file_is_loaded_again() {
    // Longer and shorter than what is written.
    for opened in [&b"line 0\nline 1\n"[..], b"a\n"] {
        for bytes in [b"\xFF\xFEa\x00\n\x00", b"\xFE\xFF\x00a\x00\n"] {
            for size in [Some(1), Some(16), None] {
                let (_dir, path, mut writer) = new_file(opened);
                let following = follow(&path, by_hand(size));
                settle(&following);
                writer.cut(0);
                writer.append(bytes);
                assert_eq!(settle(&following), 6);
                assert_eq!(following.status(), Status::Followed);
                let snapshot = following.snapshot();
                assert_eq!(snapshot.generation(), 1);
                assert_holds(&snapshot, bytes, "the bytes as they are");
                read_scan_and_search(&snapshot);
            }
        }
    }
}
