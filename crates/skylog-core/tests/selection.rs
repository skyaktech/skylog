//! The text of a selection, as Cmd-C copies it, and the characters of a line
//! as they are in the file. Spec M2-3.

use std::fs::{self, OpenOptions};
use std::num::NonZeroUsize;
use std::ops::Range;
use std::path::{Path, PathBuf};

use proptest::prelude::*;
use proptest::sample::Index;
use skylog_core::file::FileLog;
use skylog_core::selection::{self, COPY_LIMIT, CopyError, TextPosition};
use skylog_core::source::{Character, LineSource};
use tempfile::TempDir;
use unicode_width::UnicodeWidthChar as _;

/// Every column there is.
const WHOLE: Range<u64> = 0..u64::MAX;

/// Chunk sizes that split every character, some, and none.
const CHUNKS: [usize; 4] = [1, 3, 7, FileLog::DEFAULT_CHUNK_SIZE];

fn temp_dir() -> TempDir {
    tempfile::tempdir().expect("make a temporary folder")
}

fn write_file(dir: &TempDir, name: &str, bytes: &[u8]) -> PathBuf {
    let path = dir.path().join(name);
    fs::write(&path, bytes).expect("write the test file");
    path
}

fn open_chunked(path: &Path, size: usize) -> FileLog {
    let size = NonZeroUsize::new(size).expect("chunk size is not 0");
    FileLog::open_with_chunk_size(path, size).expect("open the test file")
}

fn place(line: u64, column: u64) -> TextPosition {
    TextPosition { line, column }
}

/// A source that has only `line`, so that `part` and `characters` are the
/// defaults.
struct Lines(Vec<String>);

impl LineSource for Lines {
    fn line_count(&self) -> u64 {
        self.0.len() as u64
    }

    fn line(&self, index: u64) -> Option<String> {
        self.0.get(usize::try_from(index).ok()?).cloned()
    }
}

/// The text of each line, as `FileLog::line` gives it.
fn reference_lines(bytes: &[u8]) -> Vec<String> {
    let bytes = bytes.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(bytes);
    bytes
        .split_inclusive(|&byte| byte == b'\n')
        .map(|line| {
            let text = match line.strip_suffix(b"\n") {
                Some(text) => text.strip_suffix(b"\r").unwrap_or(text),
                None => line,
            };
            String::from_utf8_lossy(text).into_owned()
        })
        .collect()
}

/// How many columns a character takes at `column`, by the rules of spec M2-2.
fn width_at(c: char, column: u64) -> u64 {
    match c {
        '\t' => 8 - column % 8,
        '\0'..='\x1f' | '\x7f' | '\u{80}'..='\u{9f}' => 1,
        _ => match c.width() {
            Some(0) => 0,
            Some(1) | None => 1,
            Some(_) => 2,
        },
    }
}

/// A character as it is in the file, with those without a width that follow
/// it: where it starts, how wide it is, and its text. Characters without a
/// width at the start of a line start at column 0.
struct Cell {
    column: u64,
    width: u64,
    text: String,
}

/// A line cut into characters, naively.
fn cells(line: &str) -> Vec<Cell> {
    let mut cells: Vec<Cell> = Vec::new();
    let mut column = 0;
    for c in line.chars() {
        let width = width_at(c, column);
        match cells.last_mut() {
            Some(last) if width == 0 => last.text.push(c),
            _ => cells.push(Cell {
                column,
                width,
                text: c.to_string(),
            }),
        }
        column += width;
    }
    cells
}

fn line_columns(cells: &[Cell]) -> u64 {
    cells.last().map_or(0, |cell| cell.column + cell.width)
}

/// The naive reference of AC-13: the characters that start in the range, the
/// lines joined by `\n`.
fn reference_text(lines: &[Vec<Cell>], range: &Range<TextPosition>) -> String {
    let mut text = String::new();
    for line in range.start.line..=range.end.line {
        if line > range.start.line {
            text.push('\n');
        }
        let from = if line == range.start.line {
            range.start.column
        } else {
            0
        };
        let to = if line == range.end.line {
            range.end.column
        } else {
            u64::MAX
        };
        for cell in &lines[line as usize] {
            if from <= cell.column && cell.column < to {
                text.push_str(&cell.text);
            }
        }
    }
    text
}

/// Each source of `bytes`: `FileLog`s in several chunk sizes, and a source with
/// only `line`.
fn each_source(bytes: &[u8], check: impl Fn(&str, &dyn LineSource)) {
    let dir = temp_dir();
    let path = write_file(&dir, "a.log", bytes);
    for size in CHUNKS {
        check(
            &format!("FileLog with chunk size {size}"),
            &open_chunked(&path, size),
        );
    }
    let lines = reference_lines(bytes);
    check("a source with only `line`", &Lines(lines));
}

// AC-13: the characters of a line

/// Char, column and width of each character. Characters without a width have
/// no column of their own, so theirs is left out.
fn shape(characters: &[Character]) -> Vec<(char, Option<u64>, u64)> {
    characters
        .iter()
        .map(|c| (c.char, (c.width > 0).then_some(c.column), c.width))
        .collect()
}

#[test]
fn ac13_characters_are_as_they_are_in_the_file() {
    let bytes = "a\tb要ce\u{301}f\x01\u{85}g\r\nnext\n".as_bytes();
    each_source(bytes, |name, source| {
        let all = source.characters(0, WHOLE).expect("line 0 exists");
        assert_eq!(
            shape(&all),
            vec![
                ('a', Some(0), 1),
                ('\t', Some(1), 7),
                ('b', Some(8), 1),
                ('要', Some(9), 2),
                ('c', Some(11), 1),
                ('e', Some(12), 1),
                ('\u{301}', None, 0),
                ('f', Some(13), 1),
                ('\x01', Some(14), 1),
                ('\u{85}', Some(15), 1),
                ('g', Some(16), 1),
            ],
            "{name}: the whole line"
        );
        let some = source.characters(0, 3..10).expect("line 0 exists");
        assert_eq!(
            shape(&some),
            vec![('\t', Some(1), 7), ('b', Some(8), 1), ('要', Some(9), 2)],
            "{name}: columns 3 to 10"
        );
        let accent = source.characters(0, 12..13).expect("line 0 exists");
        assert_eq!(
            shape(&accent),
            vec![('e', Some(12), 1), ('\u{301}', None, 0)],
            "{name}: columns 12 to 13"
        );
        assert_eq!(source.characters(0, 17..30), Some(Vec::new()), "{name}");
        assert_eq!(source.characters(2, WHOLE), None, "{name}: past the end");
    });
}

#[test]
fn ac13_invalid_utf8_is_one_replacement_character() {
    let dir = temp_dir();
    let path = write_file(&dir, "a.log", b"x\xE8\xA6y\xFFz\n");
    for size in CHUNKS {
        let log = open_chunked(&path, size);
        let all = log.characters(0, WHOLE).expect("line 0 exists");
        assert_eq!(
            shape(&all),
            vec![
                ('x', Some(0), 1),
                ('\u{FFFD}', Some(1), 1),
                ('y', Some(2), 1),
                ('\u{FFFD}', Some(3), 1),
                ('z', Some(4), 1),
            ],
            "chunk size {size}"
        );
    }
}

#[test]
fn ac13_a_character_is_a_plain_value() {
    fn assert_value<T: Clone + Copy + std::fmt::Debug + PartialEq + Eq>() {}
    assert_value::<Character>();
    fn assert_place<T: Clone + Copy + std::fmt::Debug + PartialEq + Eq + PartialOrd + Ord>() {}
    assert_place::<TextPosition>();
    assert_value::<CopyError>();
    assert!(place(1, 0) > place(0, u64::MAX));
    assert!(place(3, 4) < place(3, 5));
}

// AC-13: the text of a selection

#[test]
fn ac13_text_as_it_is_in_the_file() {
    let bytes = b"a\tb\x01c\r\nd\xFFe\n\nlast\r\n";
    let dir = temp_dir();
    let path = write_file(&dir, "a.log", bytes);
    for size in CHUNKS {
        let log = open_chunked(&path, size);
        assert_eq!(
            selection::text(&log, place(0, 0)..place(3, u64::MAX), COPY_LIMIT),
            Ok("a\tb\x01c\nd\u{FFFD}e\n\nlast".to_string()),
            "chunk size {size}: all lines"
        );
        assert_eq!(
            selection::text(&log, place(0, 1)..place(1, 2), COPY_LIMIT),
            Ok("\tb\x01c\nd\u{FFFD}".to_string()),
            "chunk size {size}: from the tab"
        );
        assert_eq!(
            selection::text(&log, place(0, 8)..place(0, 9), COPY_LIMIT),
            Ok("b".to_string()),
            "chunk size {size}: after the tab"
        );
        assert_eq!(
            selection::text(&log, place(1, 3)..place(2, 0), COPY_LIMIT),
            Ok("\n".to_string()),
            "chunk size {size}: the end of a line to the start of the next"
        );
    }
}

#[test]
fn ac13_wide_characters_and_accents_come_whole() {
    each_source("x要ye\u{301}z\n".as_bytes(), |name, source| {
        let text = |from, to| selection::text(source, place(0, from)..place(0, to), COPY_LIMIT);
        assert_eq!(text(1, 3), Ok("要".to_string()), "{name}");
        assert_eq!(text(0, 4), Ok("x要y".to_string()), "{name}");
        assert_eq!(text(4, 5), Ok("e\u{301}".to_string()), "{name}");
        assert_eq!(text(4, u64::MAX), Ok("e\u{301}z".to_string()), "{name}");
        assert_eq!(text(5, 6), Ok("z".to_string()), "{name}");
    });
}

/// 30 KB at column 0, in a long line, of which not every column is kept.
#[test]
fn ac13_characters_without_a_width_at_the_start_of_a_long_line_come_whole() {
    let line = format!("{}|text", "\u{200b}".repeat(10_000));
    each_source(format!("{line}\nnext\n").as_bytes(), |name, source| {
        let text = |from, to| {
            let range = place(0, from)..place(0, to);
            selection::text(source, range, COPY_LIMIT).expect("it can be read")
        };
        // Only the lengths: a difference would print it all.
        assert_eq!(text(0, u64::MAX).len(), line.len(), "{name}: the line");
        assert!(text(0, u64::MAX) == line, "{name}: the line");
        assert!(text(0, 1) == line[..30_001], "{name}: the first column");
        assert_eq!(text(1, 3), "te", "{name}: columns 1 to 3");
    });
}

#[test]
fn ac13_whole_lines_have_no_newline_at_the_end() {
    each_source(b"one\ntwo\nthree\n", |name, source| {
        assert_eq!(
            selection::text(source, place(0, 0)..place(1, u64::MAX), COPY_LIMIT),
            Ok("one\ntwo".to_string()),
            "{name}"
        );
        assert_eq!(
            selection::text(source, place(2, 0)..place(2, 5), COPY_LIMIT),
            Ok("three".to_string()),
            "{name}"
        );
    });
}

#[test]
fn ac13_an_empty_line_in_the_middle() {
    each_source(b"abc\n\ndef\n", |name, source| {
        assert_eq!(
            selection::text(source, place(0, 1)..place(2, 2), COPY_LIMIT),
            Ok("bc\n\nde".to_string()),
            "{name}"
        );
        assert_eq!(
            selection::text(source, place(1, 0)..place(2, 1), COPY_LIMIT),
            Ok("\nd".to_string()),
            "{name}"
        );
    });
}

/// SplitMix64, for repeatable content.
fn mix(state: &mut u64) -> u64 {
    *state = state.wrapping_add(0x9e37_79b9_7f4a_7c15);
    let mut z = *state;
    z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    z ^ (z >> 31)
}

/// Tabs, control characters, wide and combining characters, parts of them,
/// and invalid bytes. No `\n`. As for AC-3 of spec M2-2.
const SPECIAL: [&[u8]; 28] = [
    b"\t",
    b"\t",
    b"\t",
    b"\r",
    b"\0",
    b"\x01",
    b"\x1b[31m",
    b"\x1f",
    b"\x7f",
    "\u{80}".as_bytes(),
    "\u{85}".as_bytes(),
    "\u{9f}".as_bytes(),
    "要".as_bytes(),
    "要".as_bytes(),
    "😀".as_bytes(),
    "\u{301}".as_bytes(),
    "e\u{301}".as_bytes(),
    "\u{200B}".as_bytes(),
    "\u{FEFF}".as_bytes(),
    "é".as_bytes(),
    "\u{FFFD}".as_bytes(),
    b"\xE8\xA6",
    b"\xF0\x9F\x98",
    b"\xCC",
    b"\x80",
    b"\xC0",
    b"\xFF",
    b"ab cd",
];

fn fragment() -> impl Strategy<Value = Vec<u8>> {
    prop_oneof![
        3 => Just(b"\n".to_vec()),
        2 => Just(b"\r\n".to_vec()),
        3 => "[a-z ]{1,9}".prop_map(String::into_bytes),
        8 => prop::sample::select(SPECIAL.to_vec()).prop_map(<[u8]>::to_vec),
    ]
}

/// A line of more than 200 KB without `\n`: mixed, plain ASCII, or plain ASCII
/// with one other fragment somewhere.
fn long_line(kind: u8, seed: u64) -> Vec<u8> {
    let mut state = seed;
    let len = 200_001 + (mix(&mut state) % 60_000) as usize;
    let mut bytes = Vec::with_capacity(len + 8);
    while bytes.len() < len {
        let roll = mix(&mut state);
        if kind == 0 && roll.is_multiple_of(3) {
            bytes.extend_from_slice(SPECIAL[(roll >> 8) as usize % SPECIAL.len()]);
        } else {
            bytes.push(b'a' + (roll >> 16) as u8 % 26);
        }
    }
    if kind == 2 {
        let at = (mix(&mut state) % len as u64) as usize;
        let special = SPECIAL[(mix(&mut state) % SPECIAL.len() as u64) as usize];
        bytes.splice(at..at, special.iter().copied());
    }
    bytes
}

fn not_utf16(bytes: &[u8]) -> bool {
    !bytes.starts_with(b"\xFF\xFE") && !bytes.starts_with(b"\xFE\xFF")
}

/// Lines of some bytes, at least one.
fn short_content() -> impl Strategy<Value = Vec<u8>> {
    prop::collection::vec(fragment(), 1..80)
        .prop_map(|fragments| fragments.concat())
        .prop_filter("starts like UTF-16", |bytes| not_utf16(bytes))
}

/// Some short lines, one of more than 200 KB, and some short lines.
fn long_content() -> impl Strategy<Value = Vec<u8>> {
    (
        prop::collection::vec(fragment(), 0..20),
        0..3u8,
        any::<u64>(),
        prop::bool::ANY,
        prop::collection::vec(fragment(), 0..20),
    )
        .prop_map(|(before, kind, seed, crlf, after)| {
            let mut bytes = before.concat();
            bytes.extend_from_slice(&long_line(kind, seed));
            bytes.extend_from_slice(if crlf { b"\r\n" } else { b"\n" });
            bytes.extend_from_slice(&after.concat());
            bytes
        })
        .prop_filter("starts like UTF-16", |bytes| not_utf16(bytes))
}

/// Content with a chunk size from 1 byte to larger than the file.
fn with_chunk(content: impl Strategy<Value = Vec<u8>>) -> impl Strategy<Value = (Vec<u8>, usize)> {
    content.prop_flat_map(|bytes| {
        let len = bytes.len();
        let chunk = prop_oneof![
            1 => 1..=8usize,
            2 => 9..=4096usize,
            2 => 1..=len + 1,
            1 => len + 1..=2 * len + 2,
        ];
        (Just(bytes), chunk)
    })
}

/// A place asked for: a line, and how to pick a column in it.
#[derive(Clone, Debug)]
struct Ask {
    line: Index,
    kind: u8,
    column: u64,
}

fn ask() -> impl Strategy<Value = Ask> {
    (any::<Index>(), any::<u8>(), any::<u64>()).prop_map(|(line, kind, column)| Ask {
        line,
        kind,
        column,
    })
}

/// A place in `lines`: at the start, inside, at the end or past the end of a
/// line.
fn place_in(lines: &[Vec<Cell>], ask: &Ask) -> TextPosition {
    let line = ask.line.index(lines.len());
    let columns = line_columns(&lines[line]);
    let column = match ask.kind % 6 {
        0 => 0,
        1 => columns,
        2 => u64::MAX,
        3 => columns.saturating_sub(ask.column % 600),
        _ => ask.column % (columns + 3),
    };
    place(line as u64, column)
}

/// Checks `text` of each pair of places against the reference, with a limit
/// far above, at and just below the size of the text.
fn check_text(
    source: &dyn LineSource,
    name: &str,
    lines: &[Vec<Cell>],
    asks: &[(Ask, Ask)],
) -> Result<(), TestCaseError> {
    prop_assert_eq!(source.line_count(), lines.len() as u64, "{}", name);
    for (first, second) in asks {
        let (a, b) = (place_in(lines, first), place_in(lines, second));
        let range = a.min(b)..a.max(b);
        let expected = reference_text(lines, &range);
        let got = selection::text(source, range.clone(), COPY_LIMIT);
        prop_assert!(
            got.as_ref() == Ok(&expected),
            "{}, {:?}: got {:?}, not {:?}",
            name,
            range,
            got.map(|text| (text.len(), text.chars().take(40).collect::<String>())),
            (
                expected.len(),
                expected.chars().take(40).collect::<String>()
            ),
        );
        let len = expected.len();
        prop_assert_eq!(
            selection::text(source, range.clone(), len),
            Ok(expected.clone()),
            "{}, {:?}: a limit of exactly the size",
            name,
            range
        );
        if len > 0 {
            prop_assert_eq!(
                selection::text(source, range.clone(), len - 1),
                Err(CopyError::TooLarge),
                "{}, {:?}: a limit of one byte less",
                name,
                range
            );
        }
    }
    Ok(())
}

fn check_content(
    bytes: &[u8],
    chunk_size: usize,
    asks: &[(Ask, Ask)],
) -> Result<(), TestCaseError> {
    let lines = reference_lines(bytes);
    if lines.is_empty() {
        // Only a byte order mark: there is no place to select.
        return Ok(());
    }
    let cells: Vec<Vec<Cell>> = lines.iter().map(|line| cells(line)).collect();
    let dir = temp_dir();
    let path = write_file(&dir, "a.log", bytes);
    let log = open_chunked(&path, chunk_size);
    check_text(&log, "FileLog", &cells, asks)?;
    check_text(&Lines(lines), "a source with only `line`", &cells, asks)
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(256))]

    #[test]
    fn ac13_short_lines_match_the_reference(
        (bytes, chunk_size) in with_chunk(short_content()),
        asks in prop::collection::vec((ask(), ask()), 1..24),
    ) {
        check_content(&bytes, chunk_size, &asks)?;
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(16))]

    #[test]
    fn ac13_lines_of_more_than_200_kb_match_the_reference(
        (bytes, chunk_size) in with_chunk(long_content()),
        asks in prop::collection::vec((ask(), ask()), 1..8),
    ) {
        check_content(&bytes, chunk_size, &asks)?;
    }
}

// AC-15

#[test]
fn ac15_the_limit_of_the_app_is_100_mb() {
    assert_eq!(COPY_LIMIT, 100_000_000);
}

#[test]
fn ac15_below_at_and_above_the_limit_within_one_line() {
    each_source("abcdefghij\n".as_bytes(), |name, source| {
        let range = place(0, 0)..place(0, u64::MAX);
        let text = |limit| selection::text(source, range.clone(), limit);
        assert_eq!(text(9), Err(CopyError::TooLarge), "{name}");
        assert_eq!(text(10), Ok("abcdefghij".to_string()), "{name}");
        assert_eq!(text(11), Ok("abcdefghij".to_string()), "{name}");
        assert_eq!(
            selection::text(source, place(0, 2)..place(0, 7), 5),
            Ok("cdefg".to_string()),
            "{name}: part of the line"
        );
        assert_eq!(
            selection::text(source, place(0, 2)..place(0, 7), 4),
            Err(CopyError::TooLarge),
            "{name}: part of the line"
        );
    });
}

#[test]
fn ac15_the_limit_counts_bytes_of_utf8() {
    each_source("要要\n".as_bytes(), |name, source| {
        let range = place(0, 0)..place(0, u64::MAX);
        assert_eq!(
            selection::text(source, range.clone(), 5),
            Err(CopyError::TooLarge),
            "{name}"
        );
        assert_eq!(
            selection::text(source, range, 6),
            Ok("要要".to_string()),
            "{name}"
        );
    });
}

#[test]
fn ac15_below_at_and_above_the_limit_across_lines() {
    each_source(b"abc\ndef\r\nghi\n", |name, source| {
        let range = place(0, 0)..place(2, u64::MAX);
        let text = |limit| selection::text(source, range.clone(), limit);
        // `abc\ndef\nghi`: the newlines count.
        assert_eq!(text(10), Err(CopyError::TooLarge), "{name}");
        assert_eq!(text(11), Ok("abc\ndef\nghi".to_string()), "{name}");
        assert_eq!(text(12), Ok("abc\ndef\nghi".to_string()), "{name}");
    });
}

#[test]
fn ac15_a_line_far_larger_than_the_limit() {
    let mut bytes = b"start\n".to_vec();
    bytes.extend(std::iter::repeat_n(b'x', 3_000_000));
    bytes.extend_from_slice(b"\nend\n");
    let dir = temp_dir();
    let path = write_file(&dir, "a.log", &bytes);
    for size in [4096, FileLog::DEFAULT_CHUNK_SIZE] {
        let log = open_chunked(&path, size);
        assert_eq!(
            selection::text(&log, place(0, 0)..place(2, u64::MAX), 1_000),
            Err(CopyError::TooLarge),
            "chunk size {size}"
        );
        assert_eq!(
            selection::text(&log, place(1, 1_000)..place(1, 2_000), 1_000),
            Ok("x".repeat(1_000)),
            "chunk size {size}: 1,000 columns from the middle"
        );
    }
}

// AC-16

/// 100 lines `line 00` to `line 99`, each 8 bytes with its `\n`.
fn hundred_lines() -> Vec<u8> {
    (0..100)
        .flat_map(|index| format!("line {index:02}\n").into_bytes())
        .collect()
}

fn cut(path: &Path, len: u64) {
    OpenOptions::new()
        .write(true)
        .open(path)
        .expect("open the test file for writing")
        .set_len(len)
        .expect("cut the test file");
}

#[test]
fn ac16_lines_cut_off_after_opening_cannot_be_copied() {
    for size in [16, 4096] {
        let dir = temp_dir();
        let path = write_file(&dir, "a.log", &hundred_lines());
        let log = open_chunked(&path, size);
        cut(&path, 100);
        assert_eq!(
            selection::text(&log, place(0, 0)..place(99, u64::MAX), COPY_LIMIT),
            Err(CopyError::Unreadable),
            "chunk size {size}: all lines"
        );
        assert_eq!(
            selection::text(&log, place(50, 2)..place(60, 3), COPY_LIMIT),
            Err(CopyError::Unreadable),
            "chunk size {size}: lines after the cut"
        );
    }
}

#[test]
fn ac16_lines_before_the_cut_can_still_be_copied() {
    let dir = temp_dir();
    let path = write_file(&dir, "a.log", &hundred_lines());
    let log = open_chunked(&path, 16);
    cut(&path, 400);
    assert_eq!(
        selection::text(&log, place(0, 0)..place(2, u64::MAX), COPY_LIMIT),
        Ok("line 00\nline 01\nline 02".to_string())
    );
    assert_eq!(
        selection::text(&log, place(10, 0)..place(90, 2), COPY_LIMIT),
        Err(CopyError::Unreadable)
    );
}

#[test]
fn ac16_a_cut_inside_a_selected_line() {
    let dir = temp_dir();
    let mut bytes = b"first\n".to_vec();
    bytes.extend(std::iter::repeat_n(b'y', 300_000));
    bytes.extend_from_slice(b"\nlast\n");
    let path = write_file(&dir, "a.log", &bytes);
    let log = open_chunked(&path, 4096);
    cut(&path, 100_000);
    assert_eq!(
        selection::text(&log, place(0, 0)..place(2, u64::MAX), COPY_LIMIT),
        Err(CopyError::Unreadable)
    );
    assert_eq!(
        selection::text(&log, place(1, 200_000)..place(1, 200_010), COPY_LIMIT),
        Err(CopyError::Unreadable)
    );
}
