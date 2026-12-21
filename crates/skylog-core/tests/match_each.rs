//! The columns that several patterns match in a line, asked for at once.
//! Spec 23-1, AC-4 to AC-6.
//!
//! Lines are counted from 0 here: line 5 of the spec is index 4.

use std::cell::Cell;
use std::fs::{self, OpenOptions};
use std::ops::Range;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use skylog_core::file::FileLog;
use skylog_core::filter::{Case, Filtered, LINE_LIMIT, Matches, Pattern};
use skylog_core::source::{LineSource, SyntheticLog};
use tempfile::TempDir;

/// The file of AC-2 of spec M3-5.
const TABLE: [&str; 6] = [
    "INFO start",
    "ERROR disk a.b",
    "DEBUG axb",
    "WARN slow ERROR",
    "INFO error disk",
    "DEBUG idle",
];

/// The default source: only what the trait asks for. Counts the calls of
/// `line`, together with its clones.
#[derive(Clone)]
struct Lines {
    lines: Rc<[String]>,
    calls: Rc<Cell<usize>>,
}

impl Lines {
    fn new<T: ToString>(lines: &[T]) -> Self {
        Self {
            lines: lines.iter().map(T::to_string).collect(),
            calls: Rc::default(),
        }
    }
}

impl LineSource for Lines {
    fn line_count(&self) -> u64 {
        self.lines.len() as u64
    }

    fn line(&self, index: u64) -> Option<String> {
        self.calls.set(self.calls.get() + 1);
        self.lines.get(usize::try_from(index).ok()?).cloned()
    }
}

fn text(text: &str) -> Pattern {
    Pattern::text(text, Case::Sensitive).unwrap_or_else(|error| panic!("text {text:?}: {error}"))
}

fn any_case(text: &str) -> Pattern {
    Pattern::text(text, Case::Insensitive).unwrap_or_else(|error| panic!("text {text:?}: {error}"))
}

fn regex(pattern: &str) -> Pattern {
    Pattern::regex(pattern, Case::Sensitive)
        .unwrap_or_else(|error| panic!("regex {pattern:?}: {error}"))
}

fn temp_dir() -> TempDir {
    tempfile::tempdir().expect("make a temporary folder")
}

fn write_file(dir: &TempDir, name: &str, bytes: &[u8]) -> PathBuf {
    let path = dir.path().join(name);
    fs::write(&path, bytes).expect("write the test file");
    path
}

fn write_lines<T: ToString>(dir: &TempDir, name: &str, lines: &[T]) -> PathBuf {
    let mut text = String::new();
    for line in lines {
        text.push_str(&line.to_string());
        text.push('\n');
    }
    write_file(dir, name, text.as_bytes())
}

fn open(path: &Path) -> FileLog {
    FileLog::open(path).unwrap_or_else(|error| panic!("open {path:?}: {error}"))
}

/// The lines of a log with another line before each of `lines`.
fn with_others<T: ToString>(lines: &[T]) -> Vec<String> {
    lines
        .iter()
        .flat_map(|line| ["needle other 0123".to_owned(), line.to_string()])
        .collect()
}

/// A log of `with_others` without the other lines.
fn without_others<S: LineSource>(source: S) -> Filtered<S> {
    let count = source.line_count();
    Filtered::new(source, Matches::new((1..count).step_by(2), count))
}

/// Ranges from pairs of start and end.
fn ranges(pairs: &[(u64, u64)]) -> Vec<Range<u64>> {
    pairs.iter().map(|&(start, end)| start..end).collect()
}

/// What `matched` gives for each pattern, one after another.
fn one_by_one(
    source: &dyn LineSource,
    index: u64,
    patterns: &[&Pattern],
    columns: &Range<u64>,
) -> Option<Vec<Vec<Range<u64>>>> {
    patterns
        .iter()
        .map(|pattern| source.matched(index, pattern, columns.clone()))
        .collect()
}

// AC-4

/// Three patterns that match line 5 in different columns, and one that
/// matches nothing.
fn table_patterns() -> [Pattern; 4] {
    [
        any_case("error"),
        regex("^[A-Z]+"),
        text("nothing"),
        text("disk"),
    ]
}

#[test]
fn ac4_the_columns_of_each_pattern_in_their_order() {
    let dir = temp_dir();
    let file = open(&write_lines(&dir, "table.log", &TABLE));
    let lines = Lines::new(&TABLE);
    let [error, level, nothing, disk] = &table_patterns();
    for (name, source) in [
        ("FileLog", &file as &dyn LineSource),
        ("the default", &lines),
    ] {
        assert_eq!(
            source.matched_each(4, &[error, level, nothing, disk], 0..400),
            Some(vec![
                ranges(&[(5, 10)]),
                ranges(&[(0, 4)]),
                vec![],
                ranges(&[(11, 15)]),
            ]),
            "{name}, line 5"
        );
        assert_eq!(
            source.matched_each(4, &[disk, nothing, error], 0..400),
            Some(vec![ranges(&[(11, 15)]), vec![], ranges(&[(5, 10)])]),
            "{name}, line 5, another order"
        );
        assert_eq!(
            source.matched_each(4, &[error, disk, error], 7..13),
            Some(vec![
                ranges(&[(7, 10)]),
                ranges(&[(11, 13)]),
                ranges(&[(7, 10)]),
            ]),
            "{name}, line 5, a pattern twice, columns that cut"
        );
        assert_eq!(
            source.matched_each(5, &[nothing], 0..400),
            Some(vec![vec![]]),
            "{name}, line 6, no match"
        );
    }
}

#[test]
fn ac4_as_matched_gives_it_for_every_line() {
    let dir = temp_dir();
    let file = open(&write_lines(&dir, "table.log", &TABLE));
    let lines = Lines::new(&TABLE);
    let patterns = table_patterns();
    let patterns: Vec<&Pattern> = patterns.iter().collect();
    for (name, source) in [
        ("FileLog", &file as &dyn LineSource),
        ("the default", &lines),
    ] {
        for index in 0..6 {
            for columns in [0..400, 3..7, 8..12, 5..5, 0..0, 100..200] {
                let found = source.matched_each(index, &patterns, columns.clone());
                let expected = one_by_one(source, index, &patterns, &columns);
                assert!(expected.is_some(), "{name}, line {index}");
                assert_eq!(found, expected, "{name}, line {index}, {columns:?}");
            }
        }
    }
}

#[test]
fn ac4_none_past_the_last_line() {
    let dir = temp_dir();
    let file = open(&write_lines(&dir, "table.log", &TABLE));
    let lines = Lines::new(&TABLE);
    let synthetic = SyntheticLog::new(6);
    let filtered = Filtered::new(lines.clone(), Matches::new([1, 4], 6));
    let patterns = table_patterns();
    let patterns: Vec<&Pattern> = patterns.iter().collect();
    for (name, source) in [
        ("FileLog", &file as &dyn LineSource),
        ("the default", &lines),
        ("SyntheticLog", &synthetic),
        ("Filtered", &filtered),
    ] {
        let count = source.line_count();
        for index in [count, count + 1, u64::MAX] {
            assert_eq!(
                source.matched_each(index, &patterns, 0..400),
                None,
                "{name}, line {index} of {count}"
            );
        }
        assert!(
            source.matched_each(count - 1, &patterns, 0..400).is_some(),
            "{name}, the last line"
        );
    }
}

#[test]
fn ac4_none_for_a_line_that_can_no_longer_be_read() {
    let dir = temp_dir();
    let path = write_lines(&dir, "table.log", &TABLE);
    let file = open(&path);
    OpenOptions::new()
        .write(true)
        .open(&path)
        .expect("open the test file to cut it")
        .set_len(0)
        .expect("cut the test file");
    let patterns = table_patterns();
    let patterns: Vec<&Pattern> = patterns.iter().collect();
    for index in 0..6 {
        assert_eq!(
            file.matched_each(index, &patterns, 0..400),
            None,
            "line {index}"
        );
    }
    let filtered = Filtered::new(file, Matches::new([1, 3, 4], 6));
    assert_eq!(filtered.matched_each(0, &patterns, 0..400), None);
}

#[test]
fn ac4_an_empty_list_without_patterns() {
    let dir = temp_dir();
    let long = "x".repeat(100_000);
    let texts = [TABLE[0], &long, TABLE[4]];
    let file = open(&write_lines(&dir, "some.log", &texts));
    let lines = Lines::new(&texts);
    let synthetic = SyntheticLog::new(3);
    let filtered = Filtered::new(lines.clone(), Matches::new([0, 1, 2], 3));
    for (name, source) in [
        ("FileLog", &file as &dyn LineSource),
        ("the default", &lines),
        ("SyntheticLog", &synthetic),
        ("Filtered", &filtered),
    ] {
        for index in 0..3 {
            assert_eq!(
                source.matched_each(index, &[], 0..400),
                Some(vec![]),
                "{name}, line {index}"
            );
        }
    }
}

// AC-5

#[test]
fn ac5_every_kind_of_source_on_the_lines_of_a_generated_log() {
    let synthetic = SyntheticLog::new(100);
    let texts: Vec<String> = (0..100)
        .map(|index| synthetic.line(index).expect("the line exists"))
        .collect();
    let dir = temp_dir();
    let file = open(&write_lines(&dir, "generated.log", &texts));
    let lines = Lines::new(&texts);
    let filtered = without_others(Lines::new(&with_others(&texts)));
    let patterns = [
        any_case("info"),
        regex(r"worker-0\d"),
        text("no such text"),
        text("user="),
    ];
    let patterns: Vec<&Pattern> = patterns.iter().collect();
    let mut found = 0;
    for index in 0..100 {
        for columns in [0..400, 0..20, 20..60, 30..31, 90..200] {
            let expected = one_by_one(&lines, index, &patterns, &columns);
            assert!(expected.is_some(), "line {index}");
            found += expected.iter().flatten().flatten().count();
            for (name, source) in [
                ("FileLog", &file as &dyn LineSource),
                ("SyntheticLog", &synthetic),
                ("the default", &lines),
                ("Filtered", &filtered),
            ] {
                assert_eq!(
                    source.matched_each(index, &patterns, columns.clone()),
                    expected,
                    "{name}, line {index}, {columns:?}"
                );
            }
        }
    }
    assert!(found > 100, "the patterns found only {found} ranges");
}

/// `len` bytes of digits, with `needle` at 100, at the end, and at 50,100
/// if there is room.
fn digits(len: usize) -> String {
    let mut line: String = (0..len)
        .map(|index| char::from(b'0' + (index % 10) as u8))
        .collect();
    for at in [100, 50_100, len - 6] {
        if at + 6 <= len {
            line.replace_range(at..at + 6, "needle");
        }
    }
    line
}

#[test]
fn ac5_short_and_long_lines() {
    // Lines around 16 KB, one of 100,000 columns, and one with tabs and wide
    // characters.
    let texts = [
        "0123 needle".to_owned(),
        digits(2_000),
        digits(16 * 1024 - 1),
        digits(16 * 1024),
        digits(16 * 1024 + 1),
        digits(100_000),
        "日本\tneedle é ".repeat(5_000),
    ];
    let dir = temp_dir();
    let path = write_lines(&dir, "long.log", &texts);
    let others_path = write_lines(&dir, "others.log", &with_others(&texts));
    let lines = Lines::new(&texts);
    let over_lines = without_others(Lines::new(&with_others(&texts)));
    let patterns = [
        text("needle"),
        regex(r"^\d+"),
        text("no such text"),
        any_case("NEEDLE"),
        regex(r"needle$"),
        regex(r"0123\b|\t"),
    ];
    let patterns: Vec<&Pattern> = patterns.iter().collect();
    let places = [0..400, 50_000..50_400, 16_000..16_400, 99_800..100_200];
    // Each time, the first question to a log just opened is another one.
    for first in 0..places.len() {
        let mut places = places.clone();
        places.rotate_left(first);
        let file = open(&path);
        let over_file = without_others(open(&others_path));
        for index in 0..texts.len() as u64 {
            for columns in &places {
                let expected = one_by_one(&lines, index, &patterns, columns);
                assert!(expected.is_some(), "line {index}");
                for (name, source) in [
                    ("FileLog", &file as &dyn LineSource),
                    ("the default", &lines),
                    ("Filtered over the default", &over_lines),
                    ("Filtered over a FileLog", &over_file),
                ] {
                    assert_eq!(
                        source.matched_each(index, &patterns, columns.clone()),
                        expected,
                        "{name}, line {index}, {columns:?}"
                    );
                }
            }
        }
    }
}

#[test]
fn ac5_a_line_of_100_000_columns() {
    let line = digits(100_000);
    let dir = temp_dir();
    let path = write_lines(&dir, "long.log", &[&line]);
    let lines = Lines::new(&[&line]);
    let patterns = [&text("needle"), &regex(r"^\d+"), &text("no such text")];
    let at_start = Some(vec![ranges(&[(100, 106)]), ranges(&[(0, 100)]), vec![]]);
    let in_the_middle = Some(vec![ranges(&[(50_100, 50_106)]), vec![], vec![]]);
    let file = open(&path);
    let filtered = Filtered::new(open(&path), Matches::new([0], 1));
    for (name, source) in [
        ("FileLog", &file as &dyn LineSource),
        ("the default", &lines),
        ("Filtered", &filtered),
    ] {
        assert_eq!(
            source.matched_each(0, &patterns, 0..400),
            at_start,
            "{name}, at the start"
        );
        assert_eq!(
            source.matched_each(0, &patterns, 50_000..50_400),
            in_the_middle,
            "{name}, in the middle"
        );
    }
}

#[test]
fn ac5_bytes_of_a_file_that_are_not_utf8() {
    // A short line, and a long one with the bytes at 50,000.
    let mut bytes = b"ab\xFFcd\n".to_vec();
    bytes.extend([b'x'; 50_000]);
    bytes.extend(b"\xFFcd\n");
    let dir = temp_dir();
    let file = open(&write_file(&dir, "bytes.log", &bytes));
    let patterns = [&text("cd"), &regex(r"(?-u)\xFF")];
    assert_eq!(
        file.matched_each(0, &patterns, 0..400),
        Some(vec![ranges(&[(3, 5)]), ranges(&[(2, 3)])])
    );
    assert_eq!(
        file.matched_each(1, &patterns, 49_900..50_300),
        Some(vec![
            ranges(&[(50_001, 50_003)]),
            ranges(&[(50_000, 50_001)])
        ])
    );
}

#[test]
fn ac5_a_line_longer_than_the_limit() {
    // `needle` before and after the limit, `e` as the last byte before it.
    let limit = LINE_LIMIT;
    let mut line = "x".repeat(limit + 1_000);
    line.replace_range(limit - 500..limit - 494, "needle");
    line.replace_range(limit - 1..limit, "e");
    line.replace_range(limit + 300..limit + 306, "needle");
    let dir = temp_dir();
    let file = open(&write_lines(&dir, "limit.log", &[&line]));
    let lines = Lines::new(&[line]);
    let filtered = Filtered::new(file.clone(), Matches::new([0], 1));

    let limit = limit as u64;
    let patterns = [&text("needle"), &text("no such text"), &regex("e$")];
    for (name, source) in [
        ("FileLog", &file as &dyn LineSource),
        ("the default", &lines),
        ("Filtered", &filtered),
    ] {
        assert_eq!(
            source.matched_each(0, &patterns, limit - 600..limit + 600),
            Some(vec![
                ranges(&[(limit - 500, limit - 494)]),
                vec![],
                ranges(&[(limit - 1, limit)]),
            ]),
            "{name}, around the limit"
        );
        assert_eq!(
            source.matched_each(0, &patterns, limit + 200..limit + 400),
            Some(vec![vec![], vec![], vec![]]),
            "{name}, after the limit"
        );
        assert_eq!(
            source.matched_each(0, &patterns, 0..400),
            Some(vec![vec![], vec![], vec![]]),
            "{name}, at the start"
        );
    }
}

// AC-6

/// Eight patterns, all different, texts and regexes.
fn eight_patterns() -> [Pattern; 8] {
    [
        text("INFO"),
        any_case("ERROR"),
        regex(r"d\w+k"),
        text("disk"),
        regex("^INFO"),
        any_case("info e"),
        text("nothing"),
        regex("k$"),
    ]
}

#[test]
fn ac6_the_default_reads_the_line_once() {
    let lines = Lines::new(&TABLE);
    let patterns = eight_patterns();
    let patterns: Vec<&Pattern> = patterns.iter().collect();
    let found = lines.matched_each(4, &patterns, 0..400);
    assert_eq!(lines.calls.get(), 1, "calls of `line`");
    assert!(found.is_some());
    assert_eq!(found, one_by_one(&lines, 4, &patterns, &(0..400)));
}

#[test]
fn ac6_a_filtered_log_over_the_default_reads_the_line_once() {
    let lines = Lines::new(&TABLE);
    let filtered = Filtered::new(lines.clone(), Matches::new([1, 4], 6));
    let patterns = eight_patterns();
    let patterns: Vec<&Pattern> = patterns.iter().collect();
    let found = filtered.matched_each(1, &patterns, 0..400);
    assert_eq!(lines.calls.get(), 1, "calls of `line`");
    assert!(found.is_some());
    assert_eq!(found, one_by_one(&lines, 4, &patterns, &(0..400)));
}
