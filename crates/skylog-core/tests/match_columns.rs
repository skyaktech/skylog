//! The columns of a line that a pattern matches, for coloring them. Spec
//! M3-5, AC-2 to AC-6.
//!
//! Lines are counted from 0 here: line 5 of the spec is index 4.

use std::collections::BTreeSet;
use std::fs::{self, OpenOptions};
use std::ops::Range;
use std::path::PathBuf;

use skylog_core::file::FileLog;
use skylog_core::filter::{Case, Filtered, LINE_LIMIT, MATCH_MARGIN, Matches, Pattern};
use skylog_core::source::{LineSource, SyntheticLog};
use tempfile::TempDir;

/// The file of AC-10 of spec M3-2.
const TABLE: [&str; 6] = [
    "INFO start",
    "ERROR disk a.b",
    "DEBUG axb",
    "WARN slow ERROR",
    "INFO error disk",
    "DEBUG idle",
];

/// A log with the default `matched` of the trait.
struct Lines(Vec<String>);

impl Lines {
    fn new(lines: &[&str]) -> Self {
        Self(lines.iter().map(|line| line.to_string()).collect())
    }
}

impl LineSource for Lines {
    fn line_count(&self) -> u64 {
        self.0.len() as u64
    }

    fn line(&self, index: u64) -> Option<String> {
        self.0.get(usize::try_from(index).ok()?).cloned()
    }
}

fn text(text: &str, case: Case) -> Pattern {
    Pattern::text(text, case).unwrap_or_else(|error| panic!("text {text:?}: {error}"))
}

fn regex(pattern: &str) -> Pattern {
    Pattern::regex(pattern, Case::Sensitive)
        .unwrap_or_else(|error| panic!("regex {pattern:?}: {error}"))
}

fn any_case(what: &str) -> Pattern {
    text(what, Case::Insensitive)
}

fn temp_dir() -> TempDir {
    tempfile::tempdir().expect("make a temporary folder")
}

/// A file of `bytes`, opened and indexed.
fn file_log(dir: &TempDir, name: &str, bytes: &[u8]) -> (PathBuf, FileLog) {
    let path = dir.path().join(name);
    fs::write(&path, bytes).expect("write the test file");
    let log = FileLog::open(&path).unwrap_or_else(|error| panic!("open {path:?}: {error}"));
    (path, log)
}

/// `lines` joined, each with `\n`.
fn joined(lines: &[&str]) -> Vec<u8> {
    lines
        .iter()
        .flat_map(|line| format!("{line}\n").into_bytes())
        .collect()
}

/// The columns of `ranges`, checked to be from left to right, none
/// overlapping and none empty, and within `columns`.
#[track_caller]
fn columns_of(ranges: &[Range<u64>], columns: &Range<u64>) -> BTreeSet<u64> {
    let mut end = 0;
    for range in ranges {
        assert!(range.start < range.end, "an empty range in {ranges:?}");
        assert!(
            range.start >= end,
            "{range:?} overlaps or comes before the one before it in {ranges:?}"
        );
        assert!(
            columns.start <= range.start && range.end <= columns.end,
            "{range:?} is not within {columns:?}"
        );
        end = range.end;
    }
    ranges.iter().flat_map(|range| range.clone()).collect()
}

/// The set of columns `matched` gives for a line that exists.
#[track_caller]
fn matched(
    source: &dyn LineSource,
    index: u64,
    pattern: &Pattern,
    columns: Range<u64>,
) -> BTreeSet<u64> {
    let ranges = source
        .matched(index, pattern, columns.clone())
        .unwrap_or_else(|| panic!("no result for line {index}, columns {columns:?}"));
    columns_of(&ranges, &columns)
}

/// Ranges from pairs of start and end.
fn ranges_of(pairs: &[(u64, u64)]) -> Vec<Range<u64>> {
    pairs.iter().map(|&(start, end)| start..end).collect()
}

/// The columns from pairs of start and end.
fn set(ranges: &[(u64, u64)]) -> BTreeSet<u64> {
    ranges.iter().flat_map(|&(start, end)| start..end).collect()
}

/// What `matched` gives for a line that lies wholly in its near part, from
/// `Pattern::find` on the text of the line and the columns of its
/// characters. For lines that are UTF-8.
fn expected(
    source: &dyn LineSource,
    index: u64,
    pattern: &Pattern,
    columns: Range<u64>,
) -> BTreeSet<u64> {
    let line = source.line(index).expect("the line exists");
    let characters = source
        .characters(index, 0..u64::MAX)
        .expect("the line exists");
    let starts: Vec<(usize, char)> = line.char_indices().collect();
    assert_eq!(
        characters.len(),
        starts.len(),
        "one character for each char of line {index}"
    );
    let mut found = BTreeSet::new();
    for range in pattern.find(line.as_bytes()) {
        for (character, &(start, char)) in characters.iter().zip(&starts) {
            assert_eq!(character.char, char, "the characters of line {index}");
            let end = start + char.len_utf8();
            if start < range.end && range.start < end {
                found.extend(
                    (character.column..character.column + character.width)
                        .filter(|column| columns.contains(column)),
                );
            }
        }
    }
    found
}

// AC-2

#[test]
fn ac2_the_examples() {
    let dir = temp_dir();
    let (_, file) = file_log(&dir, "table.log", &joined(&TABLE));
    let lines = Lines::new(&TABLE);
    let error = any_case("error");
    for source in [&file as &dyn LineSource, &lines] {
        assert_eq!(
            matched(source, 4, &error, 0..400),
            set(&[(5, 10)]),
            "0..400"
        );
        assert_eq!(matched(source, 4, &error, 7..9), set(&[(7, 9)]), "7..9");
        assert_eq!(matched(source, 1, &error, 0..400), set(&[(0, 5)]), "line 2");
        assert_eq!(
            matched(source, 3, &error, 0..400),
            set(&[(10, 15)]),
            "line 4"
        );
        for index in [0, 2, 5] {
            assert_eq!(
                matched(source, index, &error, 0..400),
                set(&[]),
                "line {}",
                index + 1
            );
        }
    }
}

#[test]
fn ac2_the_ranges_for_line_5() {
    let lines = Lines::new(&TABLE);
    let error = any_case("error");
    let ranges = lines.matched(4, &error, 0..400).expect("line 5 exists");
    assert_eq!(ranges, ranges_of(&[(5, 10)]));
    let ranges = lines.matched(4, &error, 7..9).expect("line 5 exists");
    assert_eq!(ranges, ranges_of(&[(7, 9)]));
}

#[test]
fn ac2_two_matches_in_one_line() {
    let lines = Lines::new(&["INFO error disk ERROR", "aaaaa", "error error"]);
    let error = any_case("error");
    assert_eq!(
        matched(&lines, 0, &error, 0..400),
        set(&[(5, 10), (16, 21)])
    );
    assert_eq!(matched(&lines, 2, &error, 0..400), set(&[(0, 5), (6, 11)]));
    let aa = text("aa", Case::Sensitive);
    assert_eq!(
        matched(&lines, 1, &aa, 0..400),
        set(&[(0, 4)]),
        "aa in aaaaa"
    );
    let ranges = lines.matched(0, &error, 0..400).expect("the line exists");
    assert_eq!(
        ranges,
        ranges_of(&[(5, 10), (16, 21)]),
        "two ranges that do not touch"
    );
}

#[test]
fn ac2_columns_that_cut_a_match() {
    let dir = temp_dir();
    let (_, file) = file_log(&dir, "table.log", &joined(&TABLE));
    let lines = Lines::new(&TABLE);
    let error = any_case("error");
    for source in [&file as &dyn LineSource, &lines] {
        assert_eq!(
            matched(source, 4, &error, 3..7),
            set(&[(5, 7)]),
            "cut on the right"
        );
        assert_eq!(
            matched(source, 4, &error, 8..12),
            set(&[(8, 10)]),
            "cut on the left"
        );
        assert_eq!(
            matched(source, 4, &error, 6..9),
            set(&[(6, 9)]),
            "cut on both sides"
        );
        assert_eq!(
            matched(source, 4, &error, 9..10),
            set(&[(9, 10)]),
            "the last column"
        );
    }
}

#[test]
fn ac2_columns_without_a_match() {
    let dir = temp_dir();
    let (_, file) = file_log(&dir, "table.log", &joined(&TABLE));
    let lines = Lines::new(&TABLE);
    let error = any_case("error");
    for source in [&file as &dyn LineSource, &lines] {
        assert_eq!(matched(source, 4, &error, 0..5), set(&[]), "before");
        assert_eq!(matched(source, 4, &error, 10..15), set(&[]), "after");
        assert_eq!(
            matched(source, 4, &error, 15..400),
            set(&[]),
            "past the end"
        );
        assert_eq!(
            matched(source, 4, &error, 100..200),
            set(&[]),
            "far past the end"
        );
    }
}

// AC-3

#[test]
fn ac3_a_tab_in_a_match_gives_all_its_columns() {
    let line = "abc\tdef";
    let lines = Lines::new(&[line]);
    let dir = temp_dir();
    let (_, file) = file_log(&dir, "tab.log", &joined(&[line]));
    for source in [&file as &dyn LineSource, &lines] {
        // The tab at column 3 takes columns 3 to 7.
        let pattern = text("c\td", Case::Sensitive);
        assert_eq!(matched(source, 0, &pattern, 0..400), set(&[(2, 9)]));
        let pattern = text("\t", Case::Sensitive);
        assert_eq!(matched(source, 0, &pattern, 0..400), set(&[(3, 8)]));
        assert_eq!(
            matched(source, 0, &pattern, 5..6),
            set(&[(5, 6)]),
            "within the tab"
        );
        let pattern = text("ef", Case::Sensitive);
        assert_eq!(matched(source, 0, &pattern, 0..400), set(&[(9, 11)]));
    }
}

#[test]
fn ac3_a_character_two_columns_wide_gives_both() {
    let line = "x日本y";
    let lines = Lines::new(&[line]);
    let dir = temp_dir();
    let (_, file) = file_log(&dir, "wide.log", &joined(&[line]));
    for source in [&file as &dyn LineSource, &lines] {
        let both = text("日本", Case::Sensitive);
        assert_eq!(
            matched(source, 0, &both, 0..400),
            set(&[(1, 5)]),
            "as a whole"
        );
        let one = text("本", Case::Sensitive);
        assert_eq!(
            matched(source, 0, &one, 0..400),
            set(&[(3, 5)]),
            "by one character"
        );
        let one = text("日", Case::Sensitive);
        assert_eq!(
            matched(source, 0, &one, 0..400),
            set(&[(1, 3)]),
            "by one character"
        );
        assert_eq!(
            matched(source, 0, &one, 2..3),
            set(&[(2, 3)]),
            "its second column"
        );
        let y = text("y", Case::Sensitive);
        assert_eq!(matched(source, 0, &y, 0..400), set(&[(5, 6)]), "after them");
    }
}

#[test]
fn ac3_a_character_without_a_width_gives_none() {
    let line = "cafe\u{301} x";
    let lines = Lines::new(&[line]);
    let dir = temp_dir();
    let (_, file) = file_log(&dir, "accent.log", &joined(&[line]));
    for source in [&file as &dyn LineSource, &lines] {
        let e = text("e", Case::Sensitive);
        assert_eq!(matched(source, 0, &e, 0..400), set(&[(3, 4)]), "e alone");
        let accented = text("e\u{301}", Case::Sensitive);
        assert_eq!(
            matched(source, 0, &accented, 0..400),
            set(&[(3, 4)]),
            "e with U+0301"
        );
        let accent = text("\u{301}", Case::Sensitive);
        assert_eq!(
            matched(source, 0, &accent, 0..400),
            set(&[]),
            "U+0301 alone"
        );
        let x = text("x", Case::Sensitive);
        assert_eq!(matched(source, 0, &x, 0..400), set(&[(5, 6)]), "after it");
    }
}

#[test]
fn ac3_a_match_of_only_a_zero_width_space_gives_nothing() {
    let line = "a\u{200B}b";
    let lines = Lines::new(&[line]);
    let dir = temp_dir();
    let (_, file) = file_log(&dir, "zwsp.log", &joined(&[line]));
    for source in [&file as &dyn LineSource, &lines] {
        let space = text("\u{200B}", Case::Sensitive);
        let ranges = source.matched(0, &space, 0..400).expect("the line exists");
        assert_eq!(ranges, Vec::<Range<u64>>::new(), "a match without columns");
        let b = text("b", Case::Sensitive);
        assert_eq!(matched(source, 0, &b, 0..400), set(&[(1, 2)]));
        let all = text("a\u{200B}b", Case::Sensitive);
        assert_eq!(matched(source, 0, &all, 0..400), set(&[(0, 2)]));
    }
}

/// 30 KB at column 0, in a long line, of which not every column is kept.
#[test]
fn ac3_a_match_from_characters_without_a_width_at_the_start_of_a_long_line() {
    let line = format!("{}|text", "\u{200B}".repeat(10_000));
    let lines = Lines::new(&[&line]);
    let dir = temp_dir();
    let (_, file) = file_log(&dir, "start.log", &joined(&[&line]));
    for source in [&file as &dyn LineSource, &lines] {
        let start = regex("^\u{200B}+.te");
        assert_eq!(matched(source, 0, &start, 0..400), set(&[(0, 3)]));
        let first = source.first_match(0, &[&start], 0..400);
        assert_eq!(first, Some(0), "whether it matches");
        let after = text("text", Case::Sensitive);
        assert_eq!(matched(source, 0, &after, 0..400), set(&[(1, 5)]));
    }
}

#[test]
fn ac3_bytes_that_are_not_utf8() {
    let dir = temp_dir();
    let (_, file) = file_log(&dir, "bytes.log", b"ab\xFFcd\nab\xE6\x97cd\nx\xFF\xFEy\n");
    // The drawn text has one U+FFFD where the bytes are.
    let drawn = file.characters(0, 0..10).expect("line 0");
    assert_eq!(drawn[2].char, '\u{FFFD}');
    assert_eq!((drawn[3].char, drawn[3].column), ('c', 3));
    let drawn = file.characters(1, 0..10).expect("line 1");
    assert_eq!(drawn[2].char, '\u{FFFD}');
    assert_eq!((drawn[3].char, drawn[3].column), ('c', 3));

    let ff = regex(r"(?-u)\xFF");
    assert_eq!(matched(&file, 0, &ff, 0..400), set(&[(2, 3)]));
    let cd = text("cd", Case::Sensitive);
    assert_eq!(matched(&file, 0, &cd, 0..400), set(&[(3, 5)]));
    // One byte of a character that is cut.
    let second = regex(r"(?-u)\x97");
    assert_eq!(matched(&file, 1, &second, 0..400), set(&[(2, 3)]));
    assert_eq!(matched(&file, 1, &cd, 0..400), set(&[(3, 5)]));
    // Two bytes, two U+FFFD.
    let fe = regex(r"(?-u)\xFE");
    assert_eq!(matched(&file, 2, &fe, 0..400), set(&[(2, 3)]));
    assert_eq!(matched(&file, 2, &ff, 0..400), set(&[(1, 2)]));
    let y = text("y", Case::Sensitive);
    assert_eq!(matched(&file, 2, &y, 0..400), set(&[(3, 4)]));
}

// AC-4

/// A line of `count` digits.
fn digits(count: usize) -> String {
    (0..count)
        .map(|index| char::from(b'0' + (index % 10) as u8))
        .collect()
}

/// A line of `count` `x`, with `word` at column `at`.
fn x_with(count: usize, word: &str, at: usize) -> String {
    let mut line = "x".repeat(count);
    line.replace_range(at..at + word.len(), word);
    line
}

#[test]
fn ac4_the_margin_is_1000_columns() {
    assert_eq!(MATCH_MARGIN, 1000);
}

#[test]
fn ac4_the_digits_example() {
    let line = digits(100_000);
    let lines = Lines(vec![line.clone()]);
    let dir = temp_dir();
    let (_, file) = file_log(&dir, "digits.log", format!("{line}\n").as_bytes());
    let start = regex(r"^\d+");
    for source in [&file as &dyn LineSource, &lines] {
        assert_eq!(
            matched(source, 0, &start, 0..400),
            set(&[(0, 400)]),
            "at the start"
        );
        assert_eq!(
            matched(source, 0, &start, 50_000..50_400),
            set(&[]),
            "in the middle"
        );
    }
}

#[test]
fn ac4_a_text_in_the_middle_of_a_long_line() {
    let line = x_with(100_000, "needle", 50_100);
    let lines = Lines(vec![line.clone()]);
    let dir = temp_dir();
    let (_, file) = file_log(&dir, "needle.log", format!("{line}\n").as_bytes());
    let needle = text("needle", Case::Sensitive);
    for source in [&file as &dyn LineSource, &lines] {
        assert_eq!(
            matched(source, 0, &needle, 50_000..50_400),
            set(&[(50_100, 50_106)])
        );
        assert_eq!(matched(source, 0, &needle, 0..400), set(&[]), "far away");
    }
}

#[test]
fn ac4_a_match_that_starts_in_the_near_part_before_the_columns() {
    // `needlex+` from column 49,500 goes on to the end of the near part.
    let line = x_with(100_000, "needle", 49_500);
    let lines = Lines(vec![line.clone()]);
    let dir = temp_dir();
    let (_, file) = file_log(&dir, "before.log", format!("{line}\n").as_bytes());
    let pattern = regex("needlex+");
    for source in [&file as &dyn LineSource, &lines] {
        assert_eq!(
            matched(source, 0, &pattern, 50_000..50_400),
            set(&[(50_000, 50_400)])
        );
    }
}

#[test]
fn ac4_a_match_that_straddles_the_start_of_the_near_part_is_not_given() {
    // The near part of 50,000..50,400 starts at column 49,000.
    let line = x_with(100_000, "needle", 48_997);
    let lines = Lines(vec![line.clone()]);
    let dir = temp_dir();
    let (_, file) = file_log(&dir, "straddle.log", format!("{line}\n").as_bytes());
    let pattern = regex("needlex+");
    for source in [&file as &dyn LineSource, &lines] {
        assert_eq!(matched(source, 0, &pattern, 50_000..50_400), set(&[]));
        // Seen from nearer, the same match is there.
        assert_eq!(
            matched(source, 0, &pattern, 49_500..49_900),
            set(&[(49_500, 49_900)])
        );
    }
}

#[test]
fn ac4_a_word_boundary_sees_the_line_around_the_near_part() {
    let line = format!("x{}", "ab".repeat(50_000));
    let lines = Lines(vec![line.clone()]);
    let dir = temp_dir();
    let (_, file) = file_log(&dir, "words.log", format!("{line}\n").as_bytes());
    let pattern = regex(r"\bab");
    for source in [&file as &dyn LineSource, &lines] {
        for columns in [0..400, 50_000..50_400, 50_001..50_401, 99_600..100_001] {
            assert_eq!(
                matched(source, 0, &pattern, columns.clone()),
                set(&[]),
                "{columns:?}"
            );
        }
    }
}

#[test]
fn ac4_a_word_boundary_sees_the_text_after_the_near_part() {
    // The near part of 1,500..1,600 is 500..2,600, and an `a` follows it.
    let line = "a".repeat(3_000);
    let lines = Lines(vec![line.clone()]);
    let dir = temp_dir();
    let (_, file) = file_log(&dir, "boundary.log", format!("{line}\n").as_bytes());
    let pattern = regex(r"a+\b");
    for source in [&file as &dyn LineSource, &lines] {
        assert_eq!(
            matched(source, 0, &pattern, 1_500..1_600),
            set(&[]),
            "1500..1600"
        );
        assert_eq!(
            matched(source, 0, &pattern, 0..400),
            set(&[]),
            "0..400, near part 0..1400"
        );
    }
}

#[test]
fn ac4_an_end_anchor_sees_the_text_after_the_near_part() {
    let line = digits(100_000);
    let lines = Lines(vec![line.clone()]);
    let dir = temp_dir();
    let (_, file) = file_log(&dir, "end.log", format!("{line}\n").as_bytes());
    let end = regex(r"\d+$");
    for source in [&file as &dyn LineSource, &lines] {
        assert_eq!(
            matched(source, 0, &end, 50_000..50_400),
            set(&[]),
            "in the middle"
        );
        assert_eq!(
            matched(source, 0, &end, 99_600..100_000),
            set(&[(99_600, 100_000)]),
            "at the end"
        );
    }
}

#[test]
fn ac4_a_word_boundary_in_a_line_that_is_the_whole_near_part() {
    // From columns 0..400 the near part is 0..1,400: the whole line.
    let line = "a".repeat(1_200);
    let lines = Lines(vec![line.clone()]);
    let dir = temp_dir();
    let (_, file) = file_log(&dir, "boundary_short.log", format!("{line}\n").as_bytes());
    let pattern = regex(r"a+\b");
    for source in [&file as &dyn LineSource, &lines] {
        assert_eq!(
            matched(source, 0, &pattern, 0..400),
            set(&[(0, 400)]),
            "0..400"
        );
        assert_eq!(
            matched(source, 0, &pattern, 0..1_200),
            set(&[(0, 1_200)]),
            "0..1200"
        );
    }
}

#[test]
fn ac4_a_line_that_is_the_whole_near_part_is_exact() {
    // Columns 0..500 of 1,500: the near part is the whole line.
    let line = digits(1_500);
    let lines = Lines(vec![line.clone()]);
    let dir = temp_dir();
    let (_, file) = file_log(&dir, "short.log", format!("{line}\n").as_bytes());
    let whole = regex(r"^\d+$");
    let end = regex(r"\d{3}$");
    for source in [&file as &dyn LineSource, &lines] {
        assert_eq!(
            matched(source, 0, &whole, 0..500),
            set(&[(0, 500)]),
            "^ and $"
        );
        assert_eq!(
            matched(source, 0, &whole, 1_000..1_500),
            set(&[(1_000, 1_500)])
        );
        assert_eq!(
            matched(source, 0, &end, 1_000..1_500),
            set(&[(1_497, 1_500)])
        );
        // From column 0 to 400 the near part ends at 1,400, before the end
        // of the line, where `$` does not match.
        assert_eq!(
            matched(source, 0, &end, 0..400),
            set(&[]),
            "$ before the end"
        );
    }
}

#[test]
fn ac4_lines_with_wide_characters_count_columns_not_bytes() {
    // 1,000 characters of two columns, then `needle`: the near part of
    // columns 2,500..2,600 starts at column 1,500, after them.
    let line = format!(
        "{}{}needle{}",
        "日".repeat(1_000),
        "x".repeat(600),
        "x".repeat(2_000)
    );
    let lines = Lines(vec![line.clone()]);
    let dir = temp_dir();
    let (_, file) = file_log(&dir, "cjk.log", format!("{line}\n").as_bytes());
    let needle = text("needle", Case::Sensitive);
    let after = regex("needlex+");
    for source in [&file as &dyn LineSource, &lines] {
        assert_eq!(
            matched(source, 0, &needle, 2_500..2_700),
            set(&[(2_600, 2_606)])
        );
        assert_eq!(
            matched(source, 0, &after, 3_000..3_100),
            set(&[(3_000, 3_100)])
        );
    }
}

// AC-5

#[test]
fn ac5_nothing_after_the_scanned_part_is_matched() {
    let limit = LINE_LIMIT;
    let mut bytes = vec![b'x'; limit + 1_000];
    bytes[limit - 500..limit - 494].copy_from_slice(b"needle");
    bytes[limit - 1] = b'e';
    bytes[limit + 300..limit + 306].copy_from_slice(b"needle");
    bytes.push(b'\n');
    assert!(bytes.len() <= 5 * 1024 * 1024);
    let line = String::from_utf8(bytes[..bytes.len() - 1].to_vec()).unwrap();
    let lines = Lines(vec![line]);
    let dir = temp_dir();
    let (_, file) = file_log(&dir, "long.log", &bytes);

    let limit = limit as u64;
    let around = limit - 600..limit + 600;
    let needle = text("needle", Case::Sensitive);
    let end = regex("e$");
    let x = text("x", Case::Sensitive);
    for source in [&file as &dyn LineSource, &lines] {
        assert_eq!(
            matched(source, 0, &needle, around.clone()),
            set(&[(limit - 500, limit - 494)]),
            "needle before and after the limit"
        );
        assert_eq!(
            matched(source, 0, &needle, limit + 200..limit + 400),
            set(&[]),
            "needle after the limit"
        );
        assert_eq!(
            matched(source, 0, &end, around.clone()),
            set(&[(limit - 1, limit)]),
            "e$ at the end of the scanned part"
        );
        assert_eq!(
            matched(source, 0, &x, limit - 10..limit + 10),
            set(&[(limit - 10, limit - 1)]),
            "x before and after the limit"
        );
    }
}

// AC-6

/// Patterns for the generated lines.
fn three_patterns() -> [Pattern; 3] {
    [
        any_case("info"),
        regex(r"worker-0\d"),
        text("user=", Case::Sensitive),
    ]
}

const SOME_COLUMNS: [Range<u64>; 5] = [0..400, 0..20, 20..60, 30..31, 90..200];

#[test]
fn ac6_every_kind_of_source_gives_the_same() {
    let synthetic = SyntheticLog::new(100);
    let texts: Vec<String> = (0..100)
        .map(|index| synthetic.line(index).unwrap())
        .collect();
    let lines = Lines(texts.clone());
    let bytes: Vec<u8> = texts
        .iter()
        .flat_map(|line| format!("{line}\n").into_bytes())
        .collect();
    let dir = temp_dir();
    let (_, file) = file_log(&dir, "generated.log", &bytes);
    // Every second line of 200 of a log with the same lines twice.
    let doubled = Lines(
        texts
            .iter()
            .flat_map(|line| [line.clone(), "other".into()])
            .collect(),
    );
    let filtered = Filtered::new(doubled, Matches::new((0..200).step_by(2), 200));

    let mut found = 0;
    for pattern in three_patterns() {
        for index in 0..100 {
            for columns in SOME_COLUMNS {
                let wanted = expected(&lines, index, &pattern, columns.clone());
                found += wanted.len();
                for (name, source) in [
                    ("FileLog", &file as &dyn LineSource),
                    ("SyntheticLog", &synthetic),
                    ("the default", &lines),
                    ("Filtered", &filtered),
                ] {
                    assert_eq!(
                        matched(source, index, &pattern, columns.clone()),
                        wanted,
                        "{name}, line {index}, {columns:?}"
                    );
                }
            }
        }
    }
    assert!(found > 1_000, "the patterns found only {found} columns");
}

#[test]
fn ac6_none_past_the_last_line() {
    let synthetic = SyntheticLog::new(100);
    let lines = Lines::new(&TABLE);
    let dir = temp_dir();
    let (_, file) = file_log(&dir, "table.log", &joined(&TABLE));
    let filtered = Filtered::new(SyntheticLog::new(100), Matches::new([1, 5, 7], 100));
    let pattern = any_case("info");
    for (name, source) in [
        ("FileLog", &file as &dyn LineSource),
        ("SyntheticLog", &synthetic),
        ("the default", &lines),
        ("Filtered", &filtered),
    ] {
        let last = source.line_count();
        assert_eq!(source.matched(last, &pattern, 0..400), None, "{name}");
        assert_eq!(source.matched(last + 1, &pattern, 0..400), None, "{name}");
        assert_eq!(source.matched(u64::MAX, &pattern, 0..400), None, "{name}");
        assert!(
            source.matched(last - 1, &pattern, 0..400).is_some(),
            "{name}: the last line"
        );
    }
}

#[test]
fn ac6_none_for_a_line_that_can_no_longer_be_read() {
    let dir = temp_dir();
    let (path, file) = file_log(&dir, "table.log", &joined(&TABLE));
    OpenOptions::new()
        .write(true)
        .open(&path)
        .expect("open the test file to cut it")
        .set_len(0)
        .expect("cut the test file");
    let pattern = any_case("error");
    for index in 0..6 {
        assert_eq!(file.matched(index, &pattern, 0..400), None, "line {index}");
    }
    let filtered = Filtered::new(file, Matches::new([1, 3, 4], 6));
    assert_eq!(filtered.matched(0, &pattern, 0..400), None, "Filtered");
}

#[test]
fn ac6_no_ranges_for_empty_columns() {
    let synthetic = SyntheticLog::new(100);
    let lines = Lines::new(&TABLE);
    let dir = temp_dir();
    let (_, file) = file_log(&dir, "table.log", &joined(&TABLE));
    let filtered = Filtered::new(Lines::new(&TABLE), Matches::new([1, 3, 4], 6));
    // A pattern that matches every line at column 5.
    let pattern = regex(".");
    for (name, source) in [
        ("FileLog", &file as &dyn LineSource),
        ("SyntheticLog", &synthetic),
        ("the default", &lines),
        ("Filtered", &filtered),
    ] {
        for index in 0..3 {
            assert_eq!(
                source.matched(index, &pattern, 5..5),
                Some(vec![]),
                "{name}, line {index}"
            );
            assert_eq!(
                source.matched(index, &pattern, 0..0),
                Some(vec![]),
                "{name}, line {index}"
            );
            assert!(
                !matched(source, index, &pattern, 5..6).is_empty(),
                "{name}, line {index}: column 5 is not matched"
            );
        }
    }
}
