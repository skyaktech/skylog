//! What a snapshot holds after bytes were appended. Spec M5-1, AC-4, AC-5,
//! AC-7, AC-8, AC-10, AC-11, AC-19 and AC-20. The file is looked at by hand.

mod follow_support;

use std::fs::{self, File};
use std::io::{Seek, SeekFrom, Write};
use std::path::PathBuf;

use follow_support::*;
use proptest::prelude::*;
use skylog_core::file::{FileLog, Following, Progress};
use skylog_core::source::LineSource;
use tempfile::TempDir;

/// Follows a file of the first piece, appends the others one by one, and
/// checks every snapshot, and all of them again at the end.
fn check_pieces(pieces: &[Vec<u8>], size: Option<usize>) {
    let mut file = Growing::new(&pieces[0]);
    let following = follow(&file.path, by_hand(size));
    let mut kept: Vec<Kept> = Vec::new();
    for (step, piece) in pieces.iter().enumerate() {
        if step > 0 {
            file.append(piece);
        }
        assert_eq!(settle(&following), file.len());
        let what = format!("step {step}, chunk size {size:?}");
        let snapshot = following.snapshot();
        assert_holds(&snapshot, &file.bytes, &what);
        assert_equal(&snapshot, &fresh_load(&file.path, size), &what);
        let snapshot = Kept::new(snapshot);
        if let Some(earlier) = kept.last() {
            snapshot.assert_goes_on_from(earlier);
        }
        kept.push(snapshot);
    }
    for snapshot in &kept {
        snapshot.assert_unchanged("at the end");
    }
}

// AC-4

/// What is appended, and then the lines and how many are complete.
type Step = (&'static [u8], &'static [&'static str], u64);

fn check_row(opened: &[u8], steps: &[Step]) {
    for size in [Some(1), Some(3), None] {
        let mut file = Growing::new(opened);
        let following = follow(&file.path, by_hand(size));
        settle(&following);
        let first = following.snapshot();
        assert_holds(&first, opened, "when opened");
        let mut kept = vec![Kept::new(first)];
        for (number, (piece, lines, complete)) in steps.iter().enumerate() {
            file.append(piece);
            assert_eq!(settle(&following), file.len());
            let what = format!("{opened:?}, append {number}, chunk size {size:?}");
            let snapshot = following.snapshot();
            let found: Vec<_> = (0..snapshot.line_count())
                .map(|index| snapshot.line(index).expect("a line of the snapshot"))
                .collect();
            assert_eq!(found, *lines, "{what}");
            assert_eq!(snapshot.complete_lines(), *complete, "{what}");
            assert_equal(&snapshot, &fresh_load(&file.path, size), &what);
            kept.push(Kept::new(snapshot));
            for snapshot in &kept {
                snapshot.assert_unchanged(&what);
            }
        }
    }
}

#[test]
fn ac4_a_line_after_a_complete_one() {
    check_row(b"a\n", &[(b"b\n", &["a", "b"], 2)]);
}

#[test]
fn ac4_an_open_line_goes_on() {
    check_row(
        b"a\nb",
        &[
            (b"c", &["a", "bc"], 1),
            (b"\n", &["a", "bc"], 2),
            (b"d", &["a", "bc", "d"], 2),
        ],
    );
}

#[test]
fn ac4_an_empty_file_gets_a_line_byte_by_byte() {
    check_row(
        b"",
        &[(b"a", &["a"], 0), (b"\r", &["a\r"], 0), (b"\n", &["a"], 1)],
    );
}

#[test]
fn ac4_a_carriage_return_becomes_part_of_the_line_ending() {
    check_row(b"a\r", &[(b"\nb", &["a", "b"], 1)]);
}

#[test]
fn ac4_nothing_and_then_an_empty_line() {
    check_row(b"a\n", &[(b"", &["a"], 1), (b"\n", &["a", ""], 2)]);
}

#[test]
fn ac4_a_character_is_completed() {
    assert_eq!(reference(b"\xE6\x97"), ["\u{FFFD}"]);
    check_row(b"\xE6\x97", &[(b"\xA5\n", &["日"], 1)]);
}

// AC-5, with AC-7 and AC-8

proptest! {
    #![proptest_config(ProptestConfig::with_cases(96))]

    #[test]
    fn ac5_ac7_ac8_any_content_in_pieces_equals_a_fresh_load(
        (pieces, size) in pieces_and_chunk(),
    ) {
        check_pieces(&pieces, size);
    }
}

#[test]
fn ac5_ac7_ac8_byte_by_byte() {
    let bytes = "a\r\n日\r\n\r\r\n\n\t😀é\rb\nend\r".as_bytes();
    let bytes = [bytes, b"\n\xFFx\xE2\x82\ny"].concat();
    let one_by_one: Vec<_> = bytes.iter().map(|&byte| vec![byte]).collect();
    for size in [Some(1), Some(2), Some(3), Some(5), Some(16), None] {
        check_pieces(&one_by_one, size);
    }
}

#[test]
fn ac5_ac7_ac8_many_lines_in_large_pieces() {
    let bytes = varied_content(1_500);
    let len = bytes.len();
    let cuts = vec![0, len / 7, len / 3, len / 3 + 1, len / 2, len - 1];
    for size in [Some(7), Some(64), Some(len + 1), None] {
        check_pieces(&pieces(&bytes, cuts.clone()), size);
    }
}

#[test]
fn ac5_ac7_ac8_many_small_appends() {
    let bytes = varied_content(900);
    for size in [Some(16), Some(1_000), None] {
        let mut file = Growing::new(b"");
        let following = follow(&file.path, by_hand(size));
        let mut kept: Vec<Kept> = Vec::new();
        // Pieces of 23 bytes, which end anywhere in a line.
        for (step, piece) in bytes.chunks(23).enumerate() {
            file.append(piece);
            settle(&following);
            if step % 100 != 0 && file.bytes.len() != bytes.len() {
                // The block with the end of the file is cached.
                let snapshot = following.snapshot();
                let last = snapshot.line_count() - 1;
                assert_eq!(snapshot.line(last), reference(&file.bytes).pop());
                continue;
            }
            let what = format!("step {step}, chunk size {size:?}");
            let snapshot = following.snapshot();
            assert_holds(&snapshot, &file.bytes, &what);
            assert_equal(&snapshot, &fresh_load(&file.path, size), &what);
            let snapshot = Kept::new(snapshot);
            if let Some(earlier) = kept.last() {
                snapshot.assert_goes_on_from(earlier);
            }
            kept.push(snapshot);
        }
        for snapshot in &kept {
            snapshot.assert_unchanged("at the end");
        }
    }
}

// AC-7

#[test]
fn ac7_the_open_line_of_a_snapshot_stays_as_it_was() {
    for size in [Some(1), Some(3), None] {
        for read_before in [true, false] {
            let mut file = Growing::new(b"a\nb");
            let following = follow(&file.path, by_hand(size));
            settle(&following);
            let first = following.snapshot();
            if read_before {
                assert_eq!(first.line(1).as_deref(), Some("b"));
            }
            file.append(b"c\n");
            settle(&following);
            assert_eq!(following.snapshot().line(1).as_deref(), Some("bc"));

            assert_eq!(first.line_count(), 2);
            assert_eq!(first.complete_lines(), 1);
            assert_eq!(first.file_len(), 3);
            assert_eq!(first.line(0).as_deref(), Some("a"));
            assert_eq!(first.line(1).as_deref(), Some("b"));
            assert_eq!(first.line(2), None);
            let part = first.part(1, 0..10).expect("the open line");
            assert_eq!((part.text.as_str(), part.line_columns), ("b", 1));
            assert_eq!(first.characters(1, 0..10).map(|found| found.len()), Some(1));
        }
    }
}

// AC-10

const BORDER: u64 = FileLog::DEFAULT_CHUNK_SIZE as u64;

/// `first\n`, a gap made by seeking, and `\n`: `len` bytes in all.
fn file_with_gap(len: u64) -> (TempDir, PathBuf) {
    let dir = temp_dir();
    let path = dir.path().join("gap.log");
    let mut file = File::create(&path).expect("create the sparse file");
    file.write_all(b"first\n").unwrap();
    file.seek(SeekFrom::Start(len - 1)).unwrap();
    file.write_all(b"\n").unwrap();
    drop(file);
    assert_eq!(fs::metadata(&path).unwrap().len(), len);
    (dir, path)
}

/// Appends to a file that ends 10 bytes before the border.
fn check_border(appends: &[&[u8]]) {
    let (_dir, path) = file_with_gap(BORDER - 10);
    let mut file = append_handle(&path);
    let following = follow(&path, by_hand(None));
    settle(&following);
    let first = Kept::new(following.snapshot());
    let mut kept = vec![first];
    let mut tail = Vec::new();
    for piece in appends {
        file.write_all(piece).unwrap();
        tail.extend_from_slice(piece);
        let len = BORDER - 10 + tail.len() as u64;
        assert_eq!(settle(&following), len);
        let what = format!("up to {} bytes from the border", len as i64 - BORDER as i64);

        let snapshot = following.snapshot();
        let fresh = fresh_load(&path, None);
        let expected = reference(&tail);
        assert_eq!(snapshot.line_count(), 2 + expected.len() as u64, "{what}");
        assert_eq!(
            snapshot.complete_lines(),
            2 + complete_lines(&tail),
            "{what}"
        );
        assert_eq!(fresh.line_count(), snapshot.line_count(), "{what}");
        assert_eq!(fresh.complete_lines(), snapshot.complete_lines(), "{what}");
        for (index, text) in (2..).zip(&expected) {
            assert_eq!(snapshot.line(index).as_ref(), Some(text), "{what}");
            for columns in [0..100, 1..3] {
                assert_eq!(
                    snapshot.part(index, columns.clone()),
                    fresh.part(index, columns.clone()),
                    "{what}: line {index}"
                );
                assert_eq!(
                    snapshot.characters(index, columns.clone()),
                    fresh.characters(index, columns),
                    "{what}: line {index}"
                );
            }
        }
        assert_eq!(snapshot.line(0).as_deref(), Some("first"));
        assert!(snapshot.line(1) == fresh.line(1), "{what}: the gap");
        kept.push(Kept::new(snapshot));
    }
    for snapshot in &kept {
        snapshot.assert_unchanged("at the end");
    }
}

/// 100 bytes of short lines, the last one open.
fn hundred() -> Vec<u8> {
    let mut bytes = b"0123456\r\n12345\n\r\n".repeat(6)[..99].to_vec();
    bytes.push(b'x');
    bytes
}

#[test]
fn ac10_appends_that_end_before_at_and_after_the_border() {
    check_border(&[b"abcd\n", b"efg\nh", b"\n", &hundred()]);
    check_border(&[b"abcde", b"fghij", b"k", &hundred()]);
}

#[test]
fn ac10_the_border_and_the_end_of_an_append_between_return_and_newline() {
    check_border(&[b"abcd\n", b"efgh\r", b"\n", &hundred()]);
}

#[test]
fn ac10_the_border_between_return_and_newline_of_one_append() {
    check_border(&[b"abcdefghi\r\nklmno\r\npq", b"\n"]);
    check_border(&[b"abcd\n", b"efgh", b"\r\n", &hundred()]);
}

#[test]
fn ac10_a_return_as_the_last_byte_of_an_append() {
    check_border(&[b"abcd\r", b"\nefgh", b"\r", b"\nx\r", b"\n", &hundred()]);
}

// AC-11

#[test]
fn ac11_lines_appended_more_than_4_gib_into_the_file() {
    let start = 5 * GIB + 7;
    let (_dir, path) = file_with_gap(start);
    let mut file = append_handle(&path);
    let following = follow(&path, by_hand(None));
    assert_eq!(settle(&following), start);
    assert_eq!(following.snapshot().line_count(), 2);

    let lines: Vec<String> = (0..300).map(|i| format!("line {i}\n")).collect();
    let text = lines.concat().into_bytes();
    // The first two steps end inside a line.
    let (first, second) = (text.len() / 3, text.len() * 2 / 3 + 1);
    let mut kept = Vec::new();
    for step in [0..first, first..second, second..text.len()] {
        file.write_all(&text[step.clone()]).unwrap();
        assert_eq!(settle(&following), start + step.end as u64);
        let snapshot = following.snapshot();
        let expected = reference(&text[..step.end]);
        let count = 2 + expected.len() as u64;
        assert_eq!(snapshot.line_count(), count);
        assert_eq!(
            snapshot.complete_lines(),
            2 + complete_lines(&text[..step.end])
        );
        // Lines below 130 may be read from the start, through the gap.
        for index in (130..count).chain([count - 1]) {
            let text = expected.get(index as usize - 2);
            assert_eq!(snapshot.line(index).as_ref(), text, "line {index}");
        }
        assert_eq!(snapshot.line(count), None);
        kept.push((snapshot, expected.last().cloned()));
    }
    let last = &kept[2].0;
    assert_eq!(last.line_count(), 302);
    assert_eq!(last.line(301).as_deref(), Some("line 299"));
    let fresh = fresh_load(&path, None);
    assert_eq!(last.complete_lines(), fresh.complete_lines());
    for index in 130..302 {
        assert_eq!(last.line(index), fresh.line(index), "line {index}");
        assert_eq!(last.part(index, 0..20), fresh.part(index, 0..20));
    }
    for (snapshot, text) in &kept {
        assert_eq!(snapshot.line(snapshot.line_count() - 1), *text);
    }
}

// AC-19

/// Checks a `progress()` against the one before.
fn watch(following: &Following, before: &mut Progress) {
    let now = following.progress();
    assert!(now.indexed <= now.total, "{now:?}");
    assert!(now.indexed >= before.indexed, "{now:?} after {before:?}");
    assert!(now.total >= before.total, "{now:?} after {before:?}");
    *before = now;
}

#[test]
fn ac19_progress_never_goes_down_and_ends_at_the_length() {
    let body = varied_content(300);
    let marked = [b"\xEF\xBB\xBF", &body[..]].concat();
    for (bytes, size) in [
        (&body[..], Some(64)),
        (&marked, Some(64)),
        (b"\xEF\xBB\xBF", Some(1)),
        (b"", Some(16)),
        (&marked, None),
    ] {
        let mut file = Growing::new(bytes);
        let following = follow(&file.path, by_hand(size));
        let mut seen = Progress {
            indexed: 0,
            total: file.len(),
        };
        watch(&following, &mut seen);
        for step in 0..=20 {
            if step > 0 {
                // Every third append is too short for a line.
                file.append(if step % 3 == 0 { b"x" } else { &body });
                watch(&following, &mut seen);
            }
            let len = following.check().expect("read the length");
            assert_eq!(len, file.len(), "check(), step {step}");
            poll_until("the append to be indexed", || {
                watch(&following, &mut seen);
                assert_eq!(seen.total, len, "total after check(), step {step}");
                seen.indexed == len
            });
            assert_eq!(following.progress(), seen, "step {step}");
        }
    }
}

// AC-20

#[test]
fn ac20_file_len_is_the_length_when_the_snapshot_was_taken() {
    for start in [&b"a\nb"[..], b"\xEF\xBB\xBFa\n", b""] {
        let mut file = Growing::new(start);
        let following = follow(&file.path, by_hand(Some(4)));
        settle(&following);
        let mut kept = vec![(following.snapshot(), file.len())];
        for piece in [&b"c"[..], b"\n", b"more\nlines\n", b"", b"open"] {
            file.append(piece);
            settle(&following);
            kept.push((following.snapshot(), file.len()));
            for (snapshot, len) in &kept {
                assert_eq!(snapshot.file_len(), *len);
            }
        }
    }
}

#[test]
fn ac20_file_len_is_the_total_while_indexing_runs() {
    let huge = huge_file();
    let following = follow(&huge.path, by_hand(None));
    assert_eq!(following.progress().total, huge.len);
    assert_eq!(wait_for_601(&following).file_len(), huge.len);
    assert_not_caught_up(&following);
}
