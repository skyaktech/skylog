//! What a scan finds. Spec M3-1, AC-4, AC-5 and AC-7 to AC-12.
//!
//! The reference splits a file into lines as AC-7 of spec M1-1 does, keeps
//! the bytes, and asks the crate `regex` about each line. Text with case is
//! searched without it. Waiting is guarded by 60 seconds, so that a hang
//! fails the test. That is a guard, not a speed limit.

use std::fs::{self, File};
use std::io::{Seek, SeekFrom, Write};
use std::num::NonZeroUsize;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::mpsc::{self, RecvTimeoutError};
use std::thread;
use std::time::Duration;

use proptest::prelude::*;
use regex::bytes::RegexBuilder;
use skylog_core::file::FileLog;
use skylog_core::filter::{Case, LINE_LIMIT, Matches, Pattern, Scan, ScanError};
use skylog_core::source::{LineSource, SyntheticLog};
use tempfile::TempDir;

const GIB: u64 = 1024 * 1024 * 1024;

/// A guard against a hang, not a speed limit.
const GUARD: Duration = Duration::from_secs(60);

fn temp_dir() -> TempDir {
    tempfile::tempdir().expect("make a temporary folder")
}

fn write_file(dir: &TempDir, name: &str, bytes: &[u8]) -> PathBuf {
    let path = dir.path().join(name);
    fs::write(&path, bytes).expect("write the test file");
    path
}

fn chunk(size: usize) -> NonZeroUsize {
    NonZeroUsize::new(size).expect("chunk size is not 0")
}

/// Opens with this chunk size, or the default for `None`.
fn open(path: &Path, chunk_size: Option<usize>) -> FileLog {
    match chunk_size {
        None => FileLog::open(path),
        Some(size) => FileLog::open_with_chunk_size(path, chunk(size)),
    }
    .expect("open the test file")
}

/// Runs `work` on its own thread and returns what it returns. Fails the test
/// if that takes longer than the guard.
fn guarded<T: Send + 'static>(what: &str, work: impl FnOnce() -> T + Send + 'static) -> T {
    let (sender, receiver) = mpsc::channel();
    thread::spawn(move || {
        let _ = sender.send(work());
    });
    match receiver.recv_timeout(GUARD) {
        Ok(value) => value,
        Err(RecvTimeoutError::Timeout) => panic!("{what} did not return within {GUARD:?}"),
        Err(RecvTimeoutError::Disconnected) => panic!("{what} panicked"),
    }
}

fn wait(scan: Scan) -> Result<Matches, ScanError> {
    guarded("wait", move || scan.wait())
}

/// The lines of `matches`, in rising order, through `nth`.
fn lines_of(matches: &Matches) -> Vec<u64> {
    (0..matches.len())
        .map(|n| matches.nth(n).expect("nth below len"))
        .collect()
}

#[derive(Clone, Copy, Debug)]
enum Kind {
    Text,
    Regex,
}

fn pattern(kind: Kind, source: &str, case: Case) -> Pattern {
    match kind {
        Kind::Text => Pattern::text(source, case),
        Kind::Regex => Pattern::regex(source, case),
    }
    .unwrap_or_else(|error| panic!("{kind:?} {source:?}: {error}"))
}

/// Whether a line matches.
type Matcher = Box<dyn Fn(&[u8]) -> bool>;

/// The reference matcher of the test plan.
fn reference_matcher(kind: Kind, source: &str, case: Case) -> Matcher {
    let insensitive = case == Case::Insensitive;
    match (kind, insensitive) {
        (Kind::Text, false) => {
            let needle = source.as_bytes().to_vec();
            Box::new(move |bytes: &[u8]| bytes.windows(needle.len()).any(|w| w == needle))
        }
        (Kind::Text, true) => {
            let regex = RegexBuilder::new(&regex::escape(source))
                .case_insensitive(true)
                .build()
                .expect("an escaped text is a regex");
            Box::new(move |bytes: &[u8]| regex.is_match(bytes))
        }
        (Kind::Regex, _) => {
            let regex = RegexBuilder::new(source)
                .case_insensitive(insensitive)
                .build()
                .expect("the reference regex builds");
            Box::new(move |bytes: &[u8]| regex.is_match(bytes))
        }
    }
}

/// The lines of AC-7 of spec M1-1, as bytes.
fn split_lines(bytes: &[u8]) -> Vec<&[u8]> {
    let bytes = bytes.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(bytes);
    bytes
        .split_inclusive(|&byte| byte == b'\n')
        .map(|line| match line.strip_suffix(b"\n") {
            Some(text) => text.strip_suffix(b"\r").unwrap_or(text),
            None => line,
        })
        .collect()
}

/// The matching lines of a file, by the reference, as `Matches`.
fn reference(bytes: &[u8], matcher: &dyn Fn(&[u8]) -> bool) -> Matches {
    let lines = split_lines(bytes);
    let count = lines.len() as u64;
    let found: Vec<u64> = lines
        .iter()
        .enumerate()
        .filter(|(_, text)| matcher(&text[..text.len().min(LINE_LIMIT)]))
        .map(|(index, _)| index as u64)
        .collect();
    Matches::new(found, count)
}

/// Scans a file to its end and checks `scanned()` against the line count.
fn scan_file(log: &FileLog, pattern: &Pattern) -> Matches {
    let matches = wait(Scan::file(log, pattern)).expect("the scan completes");
    assert_eq!(
        matches.scanned(),
        log.line_count(),
        "scanned() of the result"
    );
    matches
}

/// The lines a regex finds in a file of these bytes, with this chunk size.
fn found_in(bytes: &[u8], kind: Kind, source: &str, chunk_size: Option<usize>) -> Vec<u64> {
    let dir = temp_dir();
    let path = write_file(&dir, "a.log", bytes);
    let log = open(&path, chunk_size);
    lines_of(&scan_file(&log, &pattern(kind, source, Case::Sensitive)))
}

/// Chunk sizes from 1 byte up, and the default.
const CHUNKS: [Option<usize>; 5] = [Some(1), Some(2), Some(3), Some(5), None];

// AC-4

#[test]
fn ac4_no_pattern_matches_across_lines() {
    let rows: [(&[u8], &[&str], &[u64]); 7] = [
        (b"a\nb\n", &[r"a\s+b", "a[^x]+b", "(?s)a.b", r"a\nb"], &[]),
        (b"foo\r\nbar\nfoo\nxfoo", &["foo$"], &[0, 2, 3]),
        (b"a\n\nb\n\r\n", &["^$"], &[1, 3]),
        (b"a\r\nb\rc\n", &[r"\r"], &[1]),
        (b"a\r\nb\r\r\nc\n", &[r"\r$"], &[1]),
        (b"a\rb\nc\n", &["a.b", r"a\sb"], &[0]),
        (b"a\rb\nc\n", &["a$", "^b"], &[]),
    ];
    for (bytes, regexes, expected) in rows {
        for source in regexes {
            for chunk_size in CHUNKS {
                assert_eq!(
                    found_in(bytes, Kind::Regex, source, chunk_size),
                    expected,
                    "{source:?} in {:?}, chunk {chunk_size:?}",
                    String::from_utf8_lossy(bytes)
                );
            }
        }
    }
}

// AC-5

#[test]
fn ac5_bytes_that_are_not_utf8_are_matched_as_bytes() {
    let rows: [(&[u8], &str, &[u64]); 4] = [
        (b"\xFF\na\n\xE2\x82\n", ".", &[1]),
        (b"a\xFFb\nab\n", "a.b", &[]),
        (b"a\xFFb\nab\n", "(?-u:a.b)", &[0]),
        (b"a\xFFb\n\xEF\xBF\xBD\n", r"\x{FFFD}", &[1]),
    ];
    for (bytes, source, expected) in rows {
        for chunk_size in CHUNKS {
            assert_eq!(
                found_in(bytes, Kind::Regex, source, chunk_size),
                expected,
                "{source:?} in {bytes:?}, chunk {chunk_size:?}"
            );
        }
    }
}

// AC-7

fn fragment() -> impl Strategy<Value = Vec<u8>> {
    prop_oneof![
        5 => Just(b"\n".to_vec()),
        2 => Just(b"\r".to_vec()),
        3 => Just(b"\r\n".to_vec()),
        4 => "[abc ]{1,6}".prop_map(String::into_bytes),
        1 => "[ABCK]{1,3}".prop_map(String::into_bytes),
        2 => prop::sample::select(vec!["é", "É", "\u{212A}", "\u{FFFD}", "\u{FEFF}"])
            .prop_map(|text| text.as_bytes().to_vec()),
        1 => prop::sample::select(vec![&b"\xC3"[..], b"\xE2\x82", b"\xEF\xBB"])
            .prop_map(<[u8]>::to_vec),
        1 => prop::sample::select(vec![0x80u8, 0xBF, 0xC0, 0xFE, 0xFF])
            .prop_map(|byte| vec![byte]),
    ]
}

/// Small files, and files of well over 300 lines. None starts as UTF-16
/// does, which `open` refuses.
fn content() -> impl Strategy<Value = Vec<u8>> {
    prop_oneof![
        1 => Just(Vec::new()),
        8 => prop::collection::vec(fragment(), 0..40),
        8 => prop::collection::vec(fragment(), 900..2_000),
    ]
    .prop_map(|fragments| fragments.concat())
    .prop_filter("UTF-16", |bytes| {
        !bytes.starts_with(b"\xFF\xFE") && !bytes.starts_with(b"\xFE\xFF")
    })
}

/// Content with a chunk size from 1 byte to larger than the file. `None` is
/// the default chunk size.
fn content_and_chunk() -> impl Strategy<Value = (Vec<u8>, Option<usize>)> {
    content().prop_flat_map(|bytes| {
        let len = bytes.len();
        let chunk = prop_oneof![
            1 => Just(None),
            3 => (1..=8usize).prop_map(Some),
            3 => (1..=len + 1).prop_map(Some),
            3 => (len + 1..=2 * len + 2).prop_map(Some),
        ];
        (Just(bytes), chunk)
    })
}

const TEXTS: [&str; 11] = ["a", "b", "ab", "a b", "c", "é", "É", "A", "k", "\r", " "];

const REGEXES: [&str; 16] = [
    "a.",
    "^a",
    "b$",
    "ab?",
    "[ab]+c",
    "a.*b",
    r"\s",
    r"\r",
    "^$",
    r"\Aa",
    r"b\z",
    ".",
    "(?-u:a.b)",
    r"\x{FFFD}",
    "é$",
    "^k",
];

fn some_pattern() -> impl Strategy<Value = (Kind, &'static str, Case)> {
    let case = prop_oneof![Just(Case::Sensitive), Just(Case::Insensitive)];
    let source = prop_oneof![
        prop::sample::select(TEXTS.to_vec()).prop_map(|text| (Kind::Text, text)),
        prop::sample::select(REGEXES.to_vec()).prop_map(|regex| (Kind::Regex, regex)),
    ];
    (source, case).prop_map(|((kind, source), case)| (kind, source, case))
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(128))]

    #[test]
    fn ac7_any_content_chunk_size_and_pattern_match_the_reference(
        (bytes, chunk_size) in content_and_chunk(),
        patterns in prop::collection::vec(some_pattern(), 1..4),
    ) {
        let dir = temp_dir();
        let path = write_file(&dir, "a.log", &bytes);
        let log = open(&path, chunk_size);
        prop_assert_eq!(log.line_count(), split_lines(&bytes).len() as u64);
        for (kind, source, case) in patterns {
            let expected = reference(&bytes, &*reference_matcher(kind, source, case));
            let found = wait(Scan::file(&log, &pattern(kind, source, case)))
                .expect("the scan completes");
            prop_assert_eq!(found.scanned(), log.line_count(), "{:?} {:?} {:?}", kind, source, case);
            prop_assert_eq!(lines_of(&found), lines_of(&expected), "{:?} {:?} {:?}", kind, source, case);
            prop_assert_eq!(found, expected);
        }
    }
}

#[test]
fn ac7_the_reference_follows_the_tables() {
    let lines = split_lines(b"\xEF\xBB\xBFa\r\nb\rc\r\r\nd\r");
    assert_eq!(lines, [&b"a"[..], b"b\rc\r", b"d\r"]);
    let foo = reference_matcher(Kind::Regex, "foo$", Case::Sensitive);
    assert_eq!(
        lines_of(&reference(b"foo\r\nbar\nfoo\nxfoo", &*foo)),
        [0, 2, 3]
    );
    let sensitive = reference_matcher(Kind::Text, "a.b", Case::Sensitive);
    assert!(sensitive(b"xa.by"));
    assert!(!sensitive(b"axb"));
    assert!(!sensitive(b"A.B"));
    let insensitive = reference_matcher(Kind::Text, "a.b", Case::Insensitive);
    assert!(insensitive(b"A.B"));
    assert!(!insensitive(b"axb"));
}

#[test]
fn ac7_many_lines_with_every_pattern() {
    let mut bytes = Vec::new();
    for i in 0..1_000u32 {
        let text = match i % 7 {
            0 => "a b c".to_string(),
            1 => format!("ab{}c\r", "b".repeat(i as usize % 5)),
            2 => String::new(),
            3 => "É k \u{212A} a\u{FFFD}b".to_string(),
            4 => "b\ra".to_string(),
            5 => "AB\u{FF}".to_string(),
            _ => "cab".to_string(),
        };
        bytes.extend_from_slice(text.as_bytes());
        if i % 5 == 0 {
            bytes.push(0xFF);
        }
        bytes.extend_from_slice(if i % 3 == 0 { b"\r\n" } else { b"\n" });
    }
    let dir = temp_dir();
    let path = write_file(&dir, "a.log", &bytes);
    for chunk_size in [Some(1), Some(7), Some(64), None] {
        let log = open(&path, chunk_size);
        for case in [Case::Sensitive, Case::Insensitive] {
            let all = TEXTS
                .iter()
                .map(|text| (Kind::Text, *text))
                .chain(REGEXES.iter().map(|regex| (Kind::Regex, *regex)));
            for (kind, source) in all {
                let expected = reference(&bytes, &*reference_matcher(kind, source, case));
                let found = scan_file(&log, &pattern(kind, source, case));
                assert_eq!(
                    lines_of(&found),
                    lines_of(&expected),
                    "{kind:?} {source:?} {case:?}, chunk {chunk_size:?}"
                );
                assert_eq!(found, expected);
            }
        }
    }
}

/// Scans content that starts with `start`, alone and before other bytes,
/// for every pattern.
fn check_content_that_starts_with(start: &[u8]) {
    for rest in [
        &b""[..],
        b"\n",
        b"a b\nab\n\r\nk",
        b"\r\na\xFE\xFFb\n\xFF\xFE",
    ] {
        let bytes = [start, rest].concat();
        let dir = temp_dir();
        let path = write_file(&dir, "a.log", &bytes);
        for chunk_size in CHUNKS {
            let log = open(&path, chunk_size);
            assert_eq!(log.line_count(), split_lines(&bytes).len() as u64);
            let all = TEXTS
                .iter()
                .map(|text| (Kind::Text, *text))
                .chain(REGEXES.iter().map(|regex| (Kind::Regex, *regex)));
            for (kind, source) in all {
                for case in [Case::Sensitive, Case::Insensitive] {
                    let expected = reference(&bytes, &*reference_matcher(kind, source, case));
                    let found = scan_file(&log, &pattern(kind, source, case));
                    assert_eq!(
                        found, expected,
                        "{kind:?} {source:?} {case:?} in {bytes:?}, chunk {chunk_size:?}"
                    );
                }
            }
        }
    }
}

#[test]
fn ac7_content_that_starts_with_fe_alone() {
    check_content_that_starts_with(b"\xFE");
}

#[test]
fn ac7_content_that_starts_with_ff_alone() {
    check_content_that_starts_with(b"\xFF");
}

#[test]
fn ac7_content_that_starts_with_fe_fe() {
    check_content_that_starts_with(b"\xFE\xFE");
}

#[test]
fn ac7_content_that_starts_with_ff_ff() {
    check_content_that_starts_with(b"\xFF\xFF");
}

// AC-8

fn check_default_chunk(bytes: &[u8], kind: Kind, source: &str) -> Matches {
    let dir = temp_dir();
    let path = write_file(&dir, "a.log", bytes);
    let log = open(&path, None);
    let expected = reference(bytes, &*reference_matcher(kind, source, Case::Sensitive));
    let found = scan_file(&log, &pattern(kind, source, Case::Sensitive));
    assert_eq!(lines_of(&found), lines_of(&expected), "{kind:?} {source:?}");
    assert_eq!(found, expected);
    found
}

/// Short lines up to `end`.
fn filler(end: usize) -> Vec<u8> {
    let mut bytes = Vec::with_capacity(end + 64);
    let mut i = 0;
    while bytes.len() < end {
        bytes.extend_from_slice(format!("line {i} some text\r\n").as_bytes());
        i += 1;
    }
    bytes
}

#[test]
fn ac8_a_text_across_the_4_mib_border() {
    let border = FileLog::DEFAULT_CHUNK_SIZE;
    let mut bytes = filler(border - 200);
    bytes.extend_from_slice(b"before ");
    bytes.resize(border - 3, b'x');
    bytes.extend_from_slice(b"needle after\nneedle\nlast");
    assert_eq!(&bytes[border - 3..border + 3], b"needle");
    let found = check_default_chunk(&bytes, Kind::Text, "needle");
    let lines = split_lines(&bytes).len() as u64;
    assert_eq!(lines_of(&found), [lines - 3, lines - 2]);
}

#[test]
fn ac8_x_dollar_on_a_crlf_split_by_the_4_mib_border() {
    let border = FileLog::DEFAULT_CHUNK_SIZE;
    let mut bytes = filler(border - 200);
    bytes.extend_from_slice(b"ends in x\r\n");
    bytes.extend_from_slice(b"before the border ");
    bytes.resize(border - 1, b'x');
    bytes.extend_from_slice(b"\r\nafter the border x\r\nend");
    assert_eq!(&bytes[border - 2..border + 1], b"x\r\n");
    let found = check_default_chunk(&bytes, Kind::Regex, "x$");
    let lines = split_lines(&bytes).len() as u64;
    assert_eq!(lines_of(&found), [lines - 4, lines - 3, lines - 2]);
}

#[test]
fn ac8_a_last_line_without_newline() {
    let found = check_default_chunk(b"foo\nbar foo", Kind::Regex, "foo$");
    assert_eq!(lines_of(&found), [0, 1]);

    let border = FileLog::DEFAULT_CHUNK_SIZE;
    let mut bytes = filler(border + 1_000);
    bytes.extend_from_slice(b"the last line has no newline, foo");
    let found = check_default_chunk(&bytes, Kind::Regex, "foo$");
    assert_eq!(lines_of(&found), [split_lines(&bytes).len() as u64 - 1]);
    let found = check_default_chunk(&bytes, Kind::Text, "no newline");
    assert_eq!(found.len(), 1);
}

// AC-9

/// Part of a file: bytes, or zeros left as a hole.
#[derive(Clone)]
enum Part {
    Bytes(Vec<u8>),
    Hole(u64),
}

/// Writes the parts. Holes keep the file small on disk.
fn sparse_file(dir: &TempDir, parts: &[Part]) -> PathBuf {
    let path = dir.path().join("sparse.log");
    let mut file = File::create(&path).expect("create the sparse file");
    for part in parts {
        match part {
            Part::Bytes(bytes) => file.write_all(bytes).unwrap(),
            Part::Hole(len) => {
                file.seek(SeekFrom::Current(*len as i64)).unwrap();
            }
        }
    }
    file.flush().unwrap();
    path
}

fn bytes(text: &[u8]) -> Part {
    Part::Bytes(text.to_vec())
}

const LIMIT: u64 = LINE_LIMIT as u64;

/// The long lines of AC-9 for `needle`, each followed by `\n`:
/// found, cut off by one byte, after the limit, exactly `LINE_LIMIT` bytes.
fn needle_lines() -> Vec<Part> {
    vec![
        Part::Hole(LIMIT - 6),
        bytes(b"needle"),
        Part::Hole(1000),
        bytes(b"\n"),
        Part::Hole(LIMIT - 5),
        bytes(b"needle"),
        Part::Hole(1000),
        bytes(b"\n"),
        Part::Hole(LIMIT + 10),
        bytes(b"needle\n"),
        Part::Hole(LIMIT - 6),
        bytes(b"needle\n"),
        bytes(b"end needle\n"),
    ]
}

/// The long lines of AC-9 for `x$`: `x` then `y` at the limit, exactly
/// `LINE_LIMIT` bytes ending in `x`, and `x` just past the limit.
fn x_lines() -> Vec<Part> {
    vec![
        Part::Hole(LIMIT - 1),
        bytes(b"xy"),
        Part::Hole(1000),
        bytes(b"\n"),
        Part::Hole(LIMIT - 1),
        bytes(b"x\n"),
        Part::Hole(LIMIT),
        bytes(b"x\n"),
        bytes(b"end x\n"),
    ]
}

/// Short lines before the long ones, so that they start inside a chunk.
fn short_lines(count: usize) -> Part {
    let mut text = Vec::new();
    for i in 0..count {
        text.extend_from_slice(format!("short {i} x\n").as_bytes());
    }
    Part::Bytes(text)
}

fn check_long_lines(
    lines: Vec<Part>,
    kind: Kind,
    source: &str,
    found_in_long: &[u64],
    long_count: u64,
) {
    for before in [0usize, 1, 1_000] {
        let mut parts = Vec::new();
        if before > 0 {
            parts.push(short_lines(before));
        }
        parts.extend(lines.iter().cloned());
        let dir = temp_dir();
        let path = sparse_file(&dir, &parts);
        let pattern = pattern(kind, source, Case::Sensitive);
        let before = before as u64;
        let mut expected: Vec<u64> = found_in_long.iter().map(|line| before + line).collect();
        if source == "x$" {
            // Every short line ends in `x`.
            expected.splice(0..0, 0..before);
        }
        // The last line, `end ...`, always matches.
        expected.push(before + long_count);
        for chunk_size in [None, Some(64 * 1024), Some(1_000_000)] {
            let log = open(&path, chunk_size);
            assert_eq!(log.line_count(), before + long_count + 1);
            let found = scan_file(&log, &pattern);
            assert_eq!(
                lines_of(&found),
                expected,
                "{source:?} after {before} short lines, chunk {chunk_size:?}"
            );
        }
    }
}

#[test]
fn ac9_only_the_first_line_limit_bytes_are_searched_for_a_text() {
    check_long_lines(needle_lines(), Kind::Text, "needle", &[0, 3], 4);
}

#[test]
fn ac9_only_the_first_line_limit_bytes_are_searched_for_x_dollar() {
    check_long_lines(x_lines(), Kind::Regex, "x$", &[0, 1], 3);
}

// AC-10

#[test]
fn ac10_lines_more_than_4_gib_into_the_file() {
    let dir = temp_dir();
    let mut tail = Vec::new();
    for i in 0..300 {
        tail.extend_from_slice(format!("line {i}\n").as_bytes());
    }
    let path = sparse_file(
        &dir,
        &[
            bytes(b"first\n"),
            Part::Hole(5 * GIB),
            bytes(b"\n"),
            Part::Bytes(tail),
        ],
    );
    let log = open(&path, None);
    assert_eq!(log.line_count(), 302);
    let expected: Vec<u64> = (0..300u64)
        .filter(|i| format!("line {i}").contains("line 2"))
        .map(|i| i + 2)
        .collect();
    assert_eq!(expected.len(), 111);
    let found = scan_file(&log, &pattern(Kind::Text, "line 2", Case::Sensitive));
    assert_eq!(lines_of(&found), expected);
}

// AC-11

#[test]
fn ac11_a_log_without_lines_has_no_matches() {
    let dir = temp_dir();
    let path = write_file(&dir, "empty.log", b"");
    for chunk_size in [None, Some(1), Some(16)] {
        let log = open(&path, chunk_size);
        for (kind, source) in [(Kind::Text, "a"), (Kind::Regex, "^$"), (Kind::Regex, "a*")] {
            let found = scan_file(&log, &pattern(kind, source, Case::Sensitive));
            assert_eq!(found, Matches::new([], 0));
            assert_eq!(found.scanned(), 0);
            assert!(found.is_empty());
        }
    }

    let empty: Arc<dyn LineSource + Send + Sync> = Arc::new(SyntheticLog::new(0));
    let found = wait(Scan::lines(
        empty,
        &pattern(Kind::Regex, "a*", Case::Sensitive),
    ))
    .expect("the scan completes");
    assert_eq!(found, Matches::new([], 0));
    assert_eq!(found.scanned(), 0);
}

// AC-12

#[test]
fn ac12_scan_lines_finds_info_in_a_generated_log() {
    let log = SyntheticLog::new(100_000);
    let expected: Vec<u64> = (0..100_000)
        .filter(|&line| log.line(line).unwrap().contains("INFO"))
        .collect();
    assert!(expected.len() > 10_000);
    let found = wait(Scan::lines(
        Arc::new(log),
        &pattern(Kind::Text, "INFO", Case::Sensitive),
    ))
    .expect("the scan completes");
    assert_eq!(found.scanned(), 100_000);
    assert_eq!(lines_of(&found), expected);
    assert_eq!(found, Matches::new(expected, 100_000));
}

/// A log of lines of 5 MB, made when they are asked for.
struct LongLines;

const LONG_LINE: usize = 5_000_000;

impl LongLines {
    fn text(index: u64) -> Option<String> {
        let at = match index {
            0 => return Some("short needle".to_string()),
            1 => LINE_LIMIT - 6,
            2 => LINE_LIMIT - 5,
            3 => LINE_LIMIT + 10,
            4 => return Some(format!("{}needle", "a".repeat(LINE_LIMIT - 6))),
            _ => return None,
        };
        let mut line = "a".repeat(at);
        line.push_str("needle");
        line.push_str(&"b".repeat(LONG_LINE - line.len()));
        Some(line)
    }
}

impl LineSource for LongLines {
    fn line_count(&self) -> u64 {
        5
    }

    fn line(&self, index: u64) -> Option<String> {
        Self::text(index)
    }
}

#[test]
fn ac12_scan_lines_looks_only_at_the_first_line_limit_bytes() {
    assert_eq!(LongLines::text(1).unwrap().len(), LONG_LINE);
    assert_eq!(LongLines::text(4).unwrap().len(), LINE_LIMIT);
    let found = wait(Scan::lines(
        Arc::new(LongLines),
        &pattern(Kind::Text, "needle", Case::Sensitive),
    ))
    .expect("the scan completes");
    assert_eq!(found.scanned(), 5);
    assert_eq!(lines_of(&found), [0, 1, 4]);
}
