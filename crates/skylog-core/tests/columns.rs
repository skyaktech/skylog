//! Lines as they are drawn, in columns, and parts of them. Spec M2-2.

use std::fs::{self, OpenOptions};
use std::num::NonZeroUsize;
use std::ops::Range;
use std::path::{Path, PathBuf};

use proptest::prelude::*;
use proptest::sample::Index;
use skylog_core::file::FileLog;
use skylog_core::source::{LinePart, LineSource};
use tempfile::TempDir;
use unicode_width::UnicodeWidthChar as _;

/// Every column there is.
const WHOLE: Range<u64> = 0..u64::MAX;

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

/// A source that has only `line`, so that `part` is the default.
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

/// One drawn character: its column, its width, and its text with the
/// characters without a width that follow it.
struct Cell {
    column: u64,
    width: u64,
    text: String,
}

/// A line drawn by the rules of AC-1, naively.
fn draw(line: &str) -> Vec<Cell> {
    let mut cells: Vec<Cell> = Vec::new();
    let mut column = 0;
    for c in line.chars() {
        let (drawn, width) = match c {
            '\t' => {
                for _ in 0..8 - column % 8 {
                    cells.push(Cell {
                        column,
                        width: 1,
                        text: " ".to_string(),
                    });
                    column += 1;
                }
                continue;
            }
            '\0'..='\x1f' => (char::from_u32(0x2400 + c as u32).unwrap(), 1),
            '\x7f' => ('\u{2421}', 1),
            '\u{80}'..='\u{9f}' => ('\u{FFFD}', 1),
            _ => match c.width() {
                Some(0) => (c, 0),
                Some(1) | None => (c, 1),
                Some(_) => (c, 2),
            },
        };
        if width == 0 {
            if let Some(last) = cells.last_mut() {
                last.text.push(drawn);
            }
            continue;
        }
        cells.push(Cell {
            column,
            width,
            text: drawn.to_string(),
        });
        column += width;
    }
    cells
}

/// The naive reference of AC-3: the whole line drawn, then cut to `columns`.
fn cut(cells: &[Cell], columns: Range<u64>) -> LinePart {
    let line_columns = cells.last().map_or(0, |cell| cell.column + cell.width);
    let inside: Vec<&Cell> = cells
        .iter()
        .filter(|cell| cell.column.max(columns.start) < (cell.column + cell.width).min(columns.end))
        .collect();
    LinePart {
        column: inside.first().map_or(columns.start, |cell| cell.column),
        text: inside.iter().map(|cell| cell.text.as_str()).collect(),
        line_columns,
    }
}

fn reference_part(line: &str, columns: Range<u64>) -> LinePart {
    cut(&draw(line), columns)
}

fn part(column: u64, text: &str, line_columns: u64) -> LinePart {
    LinePart {
        column,
        text: text.to_string(),
        line_columns,
    }
}

/// Chunk sizes that split every character, some, and none.
const CHUNKS: [usize; 4] = [1, 3, 7, FileLog::DEFAULT_CHUNK_SIZE];

/// Checks `part` of the whole range of every line against what it must be
/// drawn as: for a `FileLog` of `bytes` in several chunk sizes and, if the
/// bytes are UTF-8 without `\r`, for a source with only `line`.
fn assert_drawn(bytes: &[u8], expected: &[(&str, u64)]) {
    let dir = temp_dir();
    let path = write_file(&dir, "a.log", bytes);
    let mut sources: Vec<(String, Box<dyn LineSource>)> = CHUNKS
        .iter()
        .map(|&size| {
            let log: Box<dyn LineSource> = Box::new(open_chunked(&path, size));
            (format!("FileLog with chunk size {size}"), log)
        })
        .collect();
    if let Ok(text) = std::str::from_utf8(bytes)
        && !text.contains('\r')
    {
        let lines: Vec<&str> = text.split_terminator('\n').collect();
        sources.push((
            "a source with only `line`".into(),
            Box::new(Lines::new(&lines)),
        ));
    }
    for (name, source) in &sources {
        assert_eq!(source.line_count(), expected.len() as u64, "{name}: lines");
        for (index, &(text, columns)) in expected.iter().enumerate() {
            assert_eq!(
                source.part(index as u64, WHOLE),
                Some(part(0, text, columns)),
                "{name}: line {index}"
            );
        }
        let count = expected.len() as u64;
        assert_eq!(
            source.part(count, WHOLE),
            None,
            "{name}: past the last line"
        );
    }
}

// AC-1

#[test]
fn ac1_a_tab_goes_up_to_the_next_multiple_of_8() {
    assert_drawn(
        b"\tx\na\tx\nabcdefg\tx\nabcdefgh\tx\n\t\t\nab\t\tc\n",
        &[
            ("        x", 9),
            ("a       x", 9),
            ("abcdefg x", 9),
            ("abcdefgh        x", 17),
            ("                ", 16),
            ("ab              c", 17),
        ],
    );
}

#[test]
fn ac1_the_examples() {
    assert_drawn(
        "a\tb\n要\tb\n\x1b[31mred\n".as_bytes(),
        &[("a       b", 9), ("要      b", 9), ("␛[31mred", 8)],
    );
}

#[test]
fn ac1_control_characters_are_drawn_as_their_pictures() {
    assert_drawn(
        b"\0\na\rb\n\x01\x1f\n\x07\x08\x0b\x0c\nab\r\r\nd\r",
        &[
            ("␀", 1),
            ("a␍b", 3),
            ("␁␟", 2),
            ("␇␈␋␌", 4),
            ("ab␍", 3),
            ("d␍", 2),
        ],
    );
}

#[test]
fn ac1_delete_and_the_controls_from_0x80_are_one_column() {
    assert_drawn(
        "\x7f\n\u{80}\n\u{9f}\na\u{85}b\x7fc\n".as_bytes(),
        &[
            ("\u{2421}", 1),
            ("\u{FFFD}", 1),
            ("\u{FFFD}", 1),
            ("a\u{FFFD}b\u{2421}c", 5),
        ],
    );
}

#[test]
fn ac1_wide_characters_take_2_columns() {
    assert_drawn(
        "要\n😀x\na要b😀c\n要要\n".as_bytes(),
        &[("要", 2), ("😀x", 3), ("a要b😀c", 7), ("要要", 4)],
    );
}

#[test]
fn ac1_characters_without_a_width_follow_the_one_before() {
    assert_drawn(
        "e\u{301}\n\u{301}a\n\u{301}\n\u{301}\u{301}x\u{301}\n要\u{301}b\n\t\u{301}x\n\x1b\u{301}\n"
            .as_bytes(),
        &[
            ("e\u{301}", 1),
            ("a", 1),
            ("", 0),
            ("x\u{301}", 1),
            ("要\u{301}b", 3),
            ("        \u{301}x", 9),
            ("␛\u{301}", 1),
        ],
    );
}

#[test]
fn ac1_all_others_take_1_column() {
    assert_drawn(
        "é€ab\n\u{FFFD}\n \n".as_bytes(),
        &[("é€ab", 4), ("\u{FFFD}", 1), (" ", 1)],
    );
}

#[test]
fn ac1_invalid_utf8_is_a_replacement_character_of_1_column() {
    assert_drawn(
        b"a\xFFb\n\xE2\x82\n\xE8\xA6\tx\n",
        &[("a\u{FFFD}b", 3), ("\u{FFFD}", 1), ("\u{FFFD}       x", 9)],
    );
}

#[test]
fn ac1_an_empty_line_takes_no_columns() {
    assert_drawn(b"\n\nx\n", &[("", 0), ("", 0), ("x", 1)]);
}

#[test]
fn ac1_the_reference_follows_the_table() {
    // The reference of AC-3 itself, on every example above.
    for (line, text, columns) in [
        ("a\tb", "a       b", 9),
        ("要\tb", "要      b", 9),
        ("\x1b[31mred", "␛[31mred", 8),
        ("\u{301}a\u{301}", "a\u{301}", 1),
        ("\u{80}\x7f\0", "\u{FFFD}\u{2421}␀", 3),
    ] {
        assert_eq!(
            reference_part(line, WHOLE),
            part(0, text, columns),
            "{line:?}"
        );
    }
}

// AC-2

/// Each source of `lines`: `FileLog`s in several chunk sizes, and a source
/// with only `line`.
fn each_source(lines: &[&str], check: impl Fn(&str, &dyn LineSource)) {
    let dir = temp_dir();
    let bytes: String = lines.iter().map(|line| format!("{line}\n")).collect();
    let path = write_file(&dir, "a.log", bytes.as_bytes());
    for size in CHUNKS {
        check(
            &format!("FileLog with chunk size {size}"),
            &open_chunked(&path, size),
        );
    }
    check("a source with only `line`", &Lines::new(lines));
}

#[test]
fn ac2_a_range_that_cuts_a_wide_character_on_either_side() {
    // a 0, b 1, 要 2 and 3, c 4, d 5.
    each_source(&["ab要cd"], |name, source| {
        for (columns, expected) in [
            (3..5, part(2, "要c", 6)),
            (0..3, part(0, "ab要", 6)),
            (3..4, part(2, "要", 6)),
            (2..3, part(2, "要", 6)),
            (1..2, part(1, "b", 6)),
            (4..100, part(4, "cd", 6)),
        ] {
            assert_eq!(
                source.part(0, columns.clone()),
                Some(expected),
                "{name}: {columns:?}"
            );
        }
    });
}

#[test]
fn ac2_a_range_inside_a_tab() {
    // a 0, the tab 1 to 7, b 8.
    each_source(&["a\tb"], |name, source| {
        for (columns, expected) in [
            (3..5, part(3, "  ", 9)),
            (0..2, part(0, "a ", 9)),
            (7..9, part(7, " b", 9)),
            (1..8, part(1, "       ", 9)),
        ] {
            assert_eq!(
                source.part(0, columns.clone()),
                Some(expected),
                "{name}: {columns:?}"
            );
        }
    });
}

#[test]
fn ac2_characters_without_a_width_come_with_the_one_before() {
    each_source(&["ae\u{301}b", "😀😀"], |name, source| {
        for (index, columns, expected) in [
            (0, 1..2, part(1, "e\u{301}", 3)),
            (0, 0..1, part(0, "a", 3)),
            (0, 2..3, part(2, "b", 3)),
            (1, 1..3, part(0, "😀😀", 4)),
        ] {
            assert_eq!(
                source.part(index, columns.clone()),
                Some(expected),
                "{name}: line {index}, {columns:?}"
            );
        }
    });
}

#[test]
fn ac2_a_range_past_the_end_or_empty_has_no_text() {
    each_source(&["ab要cd"], |name, source| {
        for (columns, expected) in [
            (6..10, part(6, "", 6)),
            (9..12, part(9, "", 6)),
            (3..3, part(3, "", 6)),
            (0..0, part(0, "", 6)),
            (u64::MAX - 1..u64::MAX, part(u64::MAX - 1, "", 6)),
        ] {
            assert_eq!(
                source.part(0, columns.clone()),
                Some(expected),
                "{name}: {columns:?}"
            );
        }
    });
}

#[test]
fn ac2_an_empty_line() {
    each_source(&["x", "", "y"], |name, source| {
        for (columns, expected) in [
            (0..10, part(0, "", 0)),
            (4..10, part(4, "", 0)),
            (0..0, part(0, "", 0)),
        ] {
            assert_eq!(
                source.part(1, columns.clone()),
                Some(expected),
                "{name}: {columns:?}"
            );
        }
    });
}

#[test]
fn ac2_past_the_last_line_there_is_no_part() {
    each_source(&["a", "b", "c"], |name, source| {
        for index in [3, 4, u64::MAX - 1, u64::MAX] {
            assert_eq!(source.part(index, 0..10), None, "{name}: line {index}");
        }
        assert_eq!(source.part(2, 0..10), Some(part(0, "c", 1)), "{name}");
    });
}

#[test]
fn ac2_a_part_is_a_plain_value() {
    fn assert_value<T: Clone + std::fmt::Debug + PartialEq + Eq>() {}
    assert_value::<LinePart>();
}

// AC-3

/// SplitMix64, for repeatable content.
fn mix(state: &mut u64) -> u64 {
    *state = state.wrapping_add(0x9e37_79b9_7f4a_7c15);
    let mut z = *state;
    z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    z ^ (z >> 31)
}

/// Tabs, control characters, wide and combining characters, parts of them,
/// and invalid bytes. No `\n`.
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

/// Lines of some bytes.
fn short_content() -> impl Strategy<Value = Vec<u8>> {
    prop::collection::vec(fragment(), 0..80)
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

/// A question to a log: a line, or a part of it.
#[derive(Clone, Debug)]
struct Ask {
    line: Index,
    whole_line: bool,
    start: u64,
    len: u64,
    kind: u8,
}

fn ask() -> impl Strategy<Value = Ask> {
    (
        any::<Index>(),
        prop::bool::weighted(0.15),
        any::<u64>(),
        any::<u64>(),
        any::<u8>(),
    )
        .prop_map(|(line, whole_line, start, len, kind)| Ask {
            line,
            whole_line,
            start,
            len,
            kind,
        })
}

/// A range for a line of `columns` columns: at its start, inside, near its
/// end, past it or anywhere, of a few columns, a screen, the whole line or
/// everything up to `u64::MAX`.
fn range(columns: u64, ask: &Ask) -> Range<u64> {
    let span = columns + 16;
    let start = match ask.kind % 8 {
        0 => 0,
        1 => ask.start,
        2 | 3 => columns.saturating_sub(ask.start % 600),
        _ => ask.start % span,
    };
    let len = match ask.kind / 8 % 4 {
        0 => ask.len % 8,
        1 => ask.len % 600,
        2 => ask.len % span,
        _ => u64::MAX - start,
    };
    start..start.saturating_add(len)
}

/// Asks `log` everything in `asks`, in that order, and checks each answer
/// against the reference.
fn check_asks(
    log: &FileLog,
    lines: &[String],
    cells: &[Vec<Cell>],
    asks: &[Ask],
) -> Result<(), TestCaseError> {
    prop_assert_eq!(log.line_count(), lines.len() as u64);
    if lines.is_empty() {
        prop_assert_eq!(log.part(0, WHOLE), None);
        return Ok(());
    }
    for ask in asks {
        let index = ask.line.index(lines.len());
        if ask.whole_line {
            let line = log.line(index as u64);
            prop_assert!(
                line.as_ref() == Some(&lines[index]),
                "line {} differs",
                index
            );
            continue;
        }
        let line_columns = cells[index]
            .last()
            .map_or(0, |cell| cell.column + cell.width);
        let columns = range(line_columns, ask);
        let expected = cut(&cells[index], columns.clone());
        let got = log.part(index as u64, columns.clone());
        prop_assert!(
            got.as_ref() == Some(&expected),
            "line {} of {} columns, {:?}: got {:?}, not {:?}",
            index,
            line_columns,
            columns,
            got.map(|part| (
                part.column,
                part.text.chars().take(40).collect::<String>(),
                part.line_columns
            )),
            (
                expected.column,
                expected.text.chars().take(40).collect::<String>(),
                expected.line_columns
            ),
        );
    }
    prop_assert_eq!(log.part(lines.len() as u64, 0..10), None);
    Ok(())
}

/// The asks in order on one log, then backwards on a fresh one.
fn check_content(bytes: &[u8], chunk_size: usize, asks: &[Ask]) -> Result<(), TestCaseError> {
    let dir = temp_dir();
    let path = write_file(&dir, "a.log", bytes);
    let lines = reference_lines(bytes);
    let cells: Vec<Vec<Cell>> = lines.iter().map(|line| draw(line)).collect();
    check_asks(&open_chunked(&path, chunk_size), &lines, &cells, asks)?;
    let backwards: Vec<Ask> = asks.iter().rev().cloned().collect();
    check_asks(&open_chunked(&path, chunk_size), &lines, &cells, &backwards)
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(256))]

    #[test]
    fn ac3_short_lines_match_the_reference(
        (bytes, chunk_size) in with_chunk(short_content()),
        asks in prop::collection::vec(ask(), 1..48),
    ) {
        check_content(&bytes, chunk_size, &asks)?;
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(24))]

    #[test]
    fn ac3_lines_of_more_than_200_kb_match_the_reference(
        (bytes, chunk_size) in with_chunk(long_content()),
        asks in prop::collection::vec(ask(), 1..32),
    ) {
        check_content(&bytes, chunk_size, &asks)?;
    }
}

#[test]
fn ac3_parts_all_along_a_long_line_in_random_order() {
    let mut bytes = b"before\t\xE8\xA6\n".to_vec();
    bytes.extend_from_slice(&long_line(0, 7));
    bytes.extend_from_slice(b"\nafter\n");
    let lines = reference_lines(&bytes);
    let cells = draw(&lines[1]);
    let columns = cells.last().unwrap().column + cells.last().unwrap().width;

    let dir = temp_dir();
    let path = write_file(&dir, "a.log", &bytes);
    for chunk_size in [5, 4096, FileLog::DEFAULT_CHUNK_SIZE] {
        let log = open_chunked(&path, chunk_size);
        let mut state = chunk_size as u64;
        for _ in 0..200 {
            let start = mix(&mut state) % (columns + 10);
            let range = start..start + mix(&mut state) % 700;
            assert_eq!(
                log.part(1, range.clone()),
                Some(cut(&cells, range.clone())),
                "chunk size {chunk_size}, {range:?}"
            );
        }
        assert_eq!(log.part(0, WHOLE), Some(reference_part(&lines[0], WHOLE)));
        assert_eq!(log.part(2, WHOLE), Some(reference_part(&lines[2], WHOLE)));
        let end = columns - 300..columns;
        assert_eq!(log.part(1, end.clone()), Some(cut(&cells, end)));
    }
}

// AC-4

/// Short lines, a long line of mixed content, short lines.
fn content_with_a_long_line() -> (Vec<u8>, Range<usize>) {
    let mut bytes = Vec::new();
    for index in 0..5 {
        bytes.extend_from_slice(format!("short {index}\tend\n").as_bytes());
    }
    let start = bytes.len();
    bytes.extend_from_slice(&long_line(0, 4));
    let end = bytes.len();
    bytes.push(b'\n');
    for index in 0..5 {
        bytes.extend_from_slice(format!("after {index}\t要\n").as_bytes());
    }
    (bytes, start..end)
}

/// Asks for parts in `before`, cuts the file at `cut_at`, then checks that
/// every part asked for is what it was or `None`.
fn check_cut(chunk_size: usize, cut_at: usize, before: &[(u64, Range<u64>)]) {
    let (bytes, _) = content_with_a_long_line();
    let lines = reference_lines(&bytes);
    let cells: Vec<Vec<Cell>> = lines.iter().map(|line| draw(line)).collect();
    let long_columns = cells[5].last().unwrap().column + 1;
    let dir = temp_dir();
    let path = write_file(&dir, "a.log", &bytes);
    let log = open_chunked(&path, chunk_size);
    for (index, columns) in before {
        assert_eq!(
            log.part(*index, columns.clone()),
            Some(cut(&cells[*index as usize], columns.clone())),
            "line {index}, {columns:?} before the cut"
        );
    }

    OpenOptions::new()
        .write(true)
        .open(&path)
        .unwrap()
        .set_len(cut_at as u64)
        .unwrap();

    let mut asks: Vec<(u64, Range<u64>)> = before.to_vec();
    for index in 0..lines.len() as u64 {
        for columns in [
            0..100,
            long_columns / 2..long_columns / 2 + 100,
            long_columns - 100..long_columns,
            WHOLE,
        ] {
            asks.push((index, columns));
        }
    }
    for (index, columns) in asks.iter().chain(asks.iter().rev()) {
        let got = log.part(*index, columns.clone());
        let expected = cut(&cells[*index as usize], columns.clone());
        assert!(
            got.is_none() || got.as_ref() == Some(&expected),
            "line {index}, {columns:?} after the cut: got {:?}",
            got.map(|part| (part.column, part.line_columns))
        );
    }
    assert_eq!(log.part(lines.len() as u64, WHOLE), None);
    let _ = log.part(u64::MAX, WHOLE);
}

#[test]
fn ac4_cut_inside_a_long_line_with_parts_of_it_read_before() {
    let (_, long) = content_with_a_long_line();
    for chunk_size in [5, 4096, 65_536, FileLog::DEFAULT_CHUNK_SIZE] {
        for cut_at in [long.start + long.len() / 3, long.start + long.len() * 2 / 3] {
            check_cut(
                chunk_size,
                cut_at,
                &[(0, 0..50), (5, 0..300), (5, 150_000..150_300), (9, WHOLE)],
            );
        }
    }
}

#[test]
fn ac4_cut_inside_a_long_line_never_read_before() {
    let (_, long) = content_with_a_long_line();
    for chunk_size in [5, 4096, 65_536, FileLog::DEFAULT_CHUNK_SIZE] {
        for cut_at in [long.start + 10, long.start + long.len() / 2, long.end - 1] {
            check_cut(chunk_size, cut_at, &[(1, 0..50), (8, 2..9)]);
        }
    }
}
