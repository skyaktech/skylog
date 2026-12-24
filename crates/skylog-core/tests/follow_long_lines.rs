//! A line longer than 16 KiB that grows. Spec M5-1, AC-9. The file is looked
//! at by hand.

mod follow_support;

use std::ops::Range;

use follow_support::*;
use skylog_core::file::FileLog;
use skylog_core::filter::{Case, Pattern};
use skylog_core::source::{Character, LinePart, LineSource};

/// The line that grows. Line 0 is a short one.
const LINE: u64 = 1;

/// What a log gives for some columns of the line.
#[derive(PartialEq)]
struct Seen {
    part: Option<LinePart>,
    characters: Option<Vec<Character>>,
    matched: Vec<Option<Vec<Range<u64>>>>,
}

fn look(log: &FileLog, columns: &Range<u64>, patterns: &[Pattern]) -> Seen {
    Seen {
        part: log.part(LINE, columns.clone()),
        characters: log.characters(LINE, columns.clone()),
        matched: patterns
            .iter()
            .map(|pattern| log.matched(LINE, pattern, columns.clone()))
            .collect(),
    }
}

fn width(log: &FileLog) -> u64 {
    log.part(LINE, 0..1).expect("the line").line_columns
}

/// Near the start, the middle and the end of a line of this many columns,
/// and past its end.
fn places(width: u64) -> [Range<u64>; 5] {
    [
        0..200,
        width / 2..width / 2 + 200,
        width.saturating_sub(200)..width + 100,
        width.saturating_sub(3)..width + 1,
        width..width + 60_000,
    ]
}

/// A snapshot with what it gave near the places of its time.
struct Taken {
    kept: Kept,
    seen: Vec<(Range<u64>, Seen)>,
}

impl Taken {
    fn assert_unchanged(&self, patterns: &[Pattern], when: &str) {
        self.kept.assert_unchanged(when);
        for (columns, seen) in &self.seen {
            assert!(
                look(&self.kept.log, columns, patterns) == *seen,
                "columns {columns:?} of an earlier snapshot changed {when}"
            );
        }
    }
}

/// Follows a file of `short\n` and `line`, and appends the pieces. Compares
/// each snapshot with a fresh load, and then all earlier ones with what they
/// gave before.
fn check(line: &[u8], pieces: &[&[u8]], patterns: &[Pattern]) {
    for size in [Some(100), Some(1_024), None] {
        let mut file = Growing::new(&[b"short\n", line].concat());
        let following = follow(&file.path, by_hand(size));
        let mut taken: Vec<Taken> = Vec::new();
        for step in 0..=pieces.len() {
            if step > 0 {
                file.append(pieces[step - 1]);
            }
            assert_eq!(settle(&following), file.len());
            let what = format!("after append {step}, chunk size {size:?}");
            let snapshot = following.snapshot();
            let fresh = fresh_load(&file.path, size);
            assert_holds(&snapshot, &file.bytes, &what);
            let seen: Vec<_> = places(width(&fresh))
                .into_iter()
                .map(|columns| {
                    // The end first: nothing of the line was read in columns.
                    let seen = look(&snapshot, &columns, patterns);
                    assert!(
                        seen == look(&fresh, &columns, patterns),
                        "columns {columns:?} differ from a fresh load {what}"
                    );
                    (columns, seen)
                })
                .collect();
            let near_end = &seen[2].1.matched[0];
            assert!(
                near_end.as_ref().is_some_and(|found| !found.is_empty()),
                "the test finds nothing near the end {what}"
            );
            for earlier in &taken {
                earlier.assert_unchanged(patterns, &what);
            }
            // Again, now that shorter ones of the same line were read.
            for (columns, seen) in &seen {
                assert!(
                    look(&snapshot, columns, patterns) == *seen,
                    "columns {columns:?} changed {what}"
                );
            }
            taken.push(Taken {
                kept: Kept::new(snapshot),
                seen,
            });
        }
        for earlier in &taken {
            earlier.assert_unchanged(patterns, "at the end");
        }
    }
}

fn text(source: &str) -> Pattern {
    Pattern::text(source, Case::Sensitive).expect("a valid text")
}

fn regex(source: &str) -> Pattern {
    Pattern::regex(source, Case::Sensitive).expect("a valid regex")
}

/// Characters of 3 bytes and 2 columns. Every 50th is the same one, the
/// others tell where they are.
fn wide(count: u32) -> Vec<u8> {
    (0..count)
        .map(|i| {
            let code = if i % 50 == 7 {
                0x9000
            } else {
                0x4E00 + i % 997
            };
            char::from_u32(code).expect("a character")
        })
        .collect::<String>()
        .into_bytes()
}

#[test]
fn ac9_an_open_line_that_is_long_already_grows() {
    let line = wide(60_000);
    assert_eq!(line.len(), 180_000);
    let (start, rest) = line.split_at(30_000);
    // Each piece but the last ends inside a character.
    let ends = [80_000, 130_000, 179_999];
    assert!(ends.iter().all(|end| end % 3 != 0));
    let pieces: [&[u8]; 6] = [
        &rest[..50_000],
        &rest[50_000..100_000],
        &rest[100_000..149_999],
        &rest[149_999..],
        b"\n",
        b"next\n",
    ];
    check(start, &pieces, &[text("\u{9000}"), regex(".$")]);
}

/// ASCII that tells where it is.
fn numbers(from: usize, len: usize) -> Vec<u8> {
    let mut bytes = Vec::with_capacity(len + 8);
    while bytes.len() < len {
        bytes.extend_from_slice(format!("{:06} ", from + bytes.len()).as_bytes());
    }
    bytes.truncate(len);
    bytes
}

#[test]
fn ac9_a_short_open_line_gets_long() {
    let (first, second) = (numbers(100, 20_000), numbers(20_100, 20_000));
    let pieces: [&[u8]; 5] = [&first, &second, b"\r", b"\n", b"next"];
    let patterns = [text("0"), regex(r"\d+\s*$")];
    check(&numbers(0, 100), &pieces, &patterns);
}

#[test]
fn ac9_a_long_line_gets_its_line_ending_with_an_append() {
    let start = numbers(0, 100);
    let grown = [&numbers(100, 20_000)[..], b"\r\nnext\n"].concat();
    let patterns = [text("0"), regex(r"\d+\s*$")];
    check(&start, &[&grown], &patterns);
}
