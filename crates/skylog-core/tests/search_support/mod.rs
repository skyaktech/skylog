//! What the tests of spec M4-1 share: logs to search, the naive search, and
//! waiting with a guard.
//!
//! The naive search splits a file into lines, takes the matches of a line
//! from the crate `regex`, and turns bytes into columns character by
//! character. It uses nothing of `skylog-core` but `columns::width`.

// Each test binary uses a part of it.
#![allow(dead_code)]

use std::fs::{self, OpenOptions};
use std::num::NonZeroUsize;
use std::ops::Range;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::mpsc::{self, RecvTimeoutError};
use std::thread;
use std::time::{Duration, Instant};

use regex::bytes::{Regex, RegexBuilder};
use skylog_core::columns;
use skylog_core::file::FileLog;
use skylog_core::filter::{Case, LINE_LIMIT, Matches, Pattern, ScanError};
use skylog_core::search::{Direction, Hit, Search};
use skylog_core::selection::TextPosition;
use skylog_core::source::LineSource;
use tempfile::TempDir;

pub const GIB: u64 = 1024 * 1024 * 1024;

/// A guard against a hang, not a speed limit.
pub const GUARD: Duration = Duration::from_secs(60);

pub const BOTH: [Direction; 2] = [Direction::Forward, Direction::Backward];

/// The file of the examples.
pub const TABLE: [&str; 6] = [
    "INFO start",
    "ERROR disk a.b",
    "DEBUG axb",
    "WARN slow ERROR",
    "INFO error disk",
    "DEBUG idle",
];

// Files

pub fn temp_dir() -> TempDir {
    tempfile::tempdir().expect("make a temporary folder")
}

pub fn write_file(dir: &TempDir, name: &str, bytes: &[u8]) -> PathBuf {
    let path = dir.path().join(name);
    fs::write(&path, bytes).expect("write the test file");
    path
}

/// Opens with this chunk size, or the default for `None`.
pub fn open(path: &Path, chunk_size: Option<usize>) -> FileLog {
    match chunk_size {
        None => FileLog::open(path),
        Some(size) => FileLog::open_with_chunk_size(
            path,
            NonZeroUsize::new(size).expect("chunk size is not 0"),
        ),
    }
    .expect("open the test file")
}

pub fn cut(path: &Path, len: u64) {
    OpenOptions::new()
        .write(true)
        .open(path)
        .expect("open the test file to cut it")
        .set_len(len)
        .expect("cut the test file");
}

/// `lines` joined, each with `\n`.
pub fn joined(lines: &[impl AsRef<str>]) -> Vec<u8> {
    lines
        .iter()
        .flat_map(|line| format!("{}\n", line.as_ref()).into_bytes())
        .collect()
}

// Waiting

/// Runs `work` on its own thread and returns what it returns. Fails the test
/// if that takes longer than the guard.
#[track_caller]
pub fn guarded<T: Send + 'static>(what: &str, work: impl FnOnce() -> T + Send + 'static) -> T {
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

/// Polls `done` until it is true. Fails the test after the guard.
#[track_caller]
pub fn poll_until(what: &str, mut done: impl FnMut() -> bool) {
    let start = Instant::now();
    while !done() {
        assert!(start.elapsed() < GUARD, "waited {GUARD:?} for {what}");
        thread::sleep(Duration::from_millis(1));
    }
}

#[track_caller]
pub fn wait(search: Search) -> Result<Option<Hit>, ScanError> {
    guarded("wait", move || search.wait())
}

#[track_caller]
pub fn wait_until_finished(search: &Search) {
    poll_until("is_finished()", || search.is_finished());
}

// Logs

/// A log of lines in memory, with the defaults of the trait.
pub struct Lines(pub Vec<String>);

impl Lines {
    pub fn new(lines: &[impl AsRef<str>]) -> Self {
        Self(lines.iter().map(|line| line.as_ref().to_owned()).collect())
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

/// A log and with it the constructor of `Search` to use.
#[derive(Clone)]
pub enum Log {
    File(FileLog),
    Lines(Arc<dyn LineSource + Send + Sync>),
}

impl Log {
    pub fn lines(source: impl LineSource + Send + Sync + 'static) -> Self {
        Self::Lines(Arc::new(source))
    }

    pub fn name(&self) -> String {
        match self {
            Self::File(log) => format!("{log:?}"),
            Self::Lines(_) => "Search::lines".to_owned(),
        }
    }

    pub fn start(
        &self,
        pattern: &Pattern,
        from: TextPosition,
        direction: Direction,
        among: Option<&Matches>,
    ) -> Search {
        let log = self.clone();
        let pattern = pattern.clone();
        let among = among.cloned();
        guarded("starting a search", move || match log {
            Self::File(log) => Search::file(&log, &pattern, from, direction, among.as_ref()),
            Self::Lines(source) => Search::lines(source, &pattern, from, direction, among.as_ref()),
        })
    }

    /// What a search finds that is not cancelled and can read every line.
    #[track_caller]
    pub fn find(
        &self,
        pattern: &Pattern,
        from: TextPosition,
        direction: Direction,
        among: Option<&Matches>,
    ) -> Option<Hit> {
        match wait(self.start(pattern, from, direction, among)) {
            Ok(found) => found,
            Err(error) => panic!("{direction:?} from {from:?} in {}: {error}", self.name()),
        }
    }
}

/// The same lines as files with these chunk sizes, and as any log.
pub fn every_log(dir: &TempDir, lines: &[impl AsRef<str>], chunks: &[Option<usize>]) -> Vec<Log> {
    let path = write_file(dir, "a.log", &joined(lines));
    chunks
        .iter()
        .map(|&chunk_size| Log::File(open(&path, chunk_size)))
        .chain([Log::lines(Lines::new(lines))])
        .collect()
}

// Patterns

#[derive(Clone, Copy, Debug)]
pub enum Kind {
    Text,
    Regex,
}

/// A pattern, for `skylog-core` and for the naive search.
#[derive(Clone, Copy, Debug)]
pub struct What {
    pub kind: Kind,
    pub source: &'static str,
    pub case: Case,
}

/// A text with case.
pub fn text(source: &'static str) -> What {
    What {
        kind: Kind::Text,
        source,
        case: Case::Sensitive,
    }
}

/// A text in any case.
pub fn any_case(source: &'static str) -> What {
    What {
        case: Case::Insensitive,
        ..text(source)
    }
}

/// A regex with case.
pub fn regex(source: &'static str) -> What {
    What {
        kind: Kind::Regex,
        ..text(source)
    }
}

impl What {
    pub fn pattern(&self) -> Pattern {
        match self.kind {
            Kind::Text => Pattern::text(self.source, self.case),
            Kind::Regex => Pattern::regex(self.source, self.case),
        }
        .unwrap_or_else(|error| panic!("{self:?}: {error}"))
    }

    fn reference(&self) -> Regex {
        let source = match self.kind {
            Kind::Text => regex::escape(self.source),
            Kind::Regex => self.source.to_owned(),
        };
        RegexBuilder::new(&source)
            .case_insensitive(self.case == Case::Insensitive)
            .build()
            .expect("the reference regex builds")
    }
}

// The naive search

/// A place in the log.
pub fn at(line: u64, column: u64) -> TextPosition {
    TextPosition { line, column }
}

/// The line and the columns of a hit.
pub type Found = (u64, Range<u64>);

/// The lines of AC-7 of spec M1-1, as bytes.
pub fn split_lines(bytes: &[u8]) -> Vec<&[u8]> {
    let bytes = bytes.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(bytes);
    bytes
        .split_inclusive(|&byte| byte == b'\n')
        .map(|line| match line.strip_suffix(b"\n") {
            Some(text) => text.strip_suffix(b"\r").unwrap_or(text),
            None => line,
        })
        .collect()
}

/// The bytes and the columns of every character of a line. Bytes that are
/// not UTF-8 are one U+FFFD for each piece that `from_utf8_lossy` replaces.
fn characters(text: &[u8]) -> Vec<(Range<usize>, Range<u64>)> {
    let mut found = Vec::new();
    let (mut byte, mut column) = (0, 0);
    let mut add = |len: usize, c: char| {
        let width = match c {
            '\t' => 8 - column % 8,
            _ => columns::width(c),
        };
        found.push((byte..byte + len, column..column + width));
        byte += len;
        column += width;
    };
    for chunk in text.utf8_chunks() {
        for c in chunk.valid().chars() {
            add(c.len_utf8(), c);
        }
        if !chunk.invalid().is_empty() {
            add(chunk.invalid().len(), '\u{FFFD}');
        }
    }
    found
}

/// How many columns a line has.
pub fn width_of(text: &[u8]) -> u64 {
    characters(text)
        .last()
        .map_or(0, |(_, columns)| columns.end)
}

fn hits_of_line(text: &[u8], regex: &Regex) -> Vec<Range<u64>> {
    let matches: Vec<Range<usize>> = regex
        .find_iter(&text[..text.len().min(LINE_LIMIT)])
        .map(|found| found.range())
        .filter(|range| !range.is_empty())
        .collect();
    if matches.is_empty() {
        return Vec::new();
    }
    let characters = characters(text);
    let mut hits: Vec<Range<u64>> = Vec::new();
    for found in matches {
        let first = characters.partition_point(|(bytes, _)| bytes.end <= found.start);
        let touched: Vec<&Range<u64>> = characters[first..]
            .iter()
            .take_while(|(bytes, _)| bytes.start < found.end)
            .map(|(_, columns)| columns)
            .filter(|columns| !columns.is_empty())
            .collect();
        let (Some(first), Some(last)) = (touched.first(), touched.last()) else {
            continue;
        };
        let columns = first.start..last.end;
        match hits.last_mut() {
            Some(before) if columns.start < before.end => {
                before.end = before.end.max(columns.end);
            }
            _ => hits.push(columns),
        }
    }
    hits
}

/// The hits of lines with these numbers.
pub fn hits_of<T: AsRef<[u8]>>(
    lines: impl IntoIterator<Item = (u64, T)>,
    what: What,
) -> Vec<Found> {
    let regex = what.reference();
    lines
        .into_iter()
        .flat_map(|(line, text)| {
            hits_of_line(text.as_ref(), &regex)
                .into_iter()
                .map(move |columns| (line, columns))
        })
        .collect()
}

/// The hits of a file.
pub fn hits_of_file(bytes: &[u8], what: What) -> Vec<Found> {
    hits_of((0..).zip(split_lines(bytes)), what)
}

/// The hits of a log with these lines.
pub fn hits_of_lines(lines: &[impl AsRef<str>], what: What) -> Vec<Found> {
    hits_of((0..).zip(lines.iter().map(|line| line.as_ref())), what)
}

/// The rules of AC-1 and AC-2, applied to a list of all hits.
pub fn rule(hits: &[Found], from: TextPosition, direction: Direction) -> Option<Hit> {
    let (near, over) = match direction {
        Direction::Forward => (
            hits.iter()
                .find(|(line, columns)| at(*line, columns.start) >= from),
            hits.first(),
        ),
        Direction::Backward => (
            hits.iter()
                .rev()
                .find(|(line, columns)| at(*line, columns.end) <= from),
            hits.last(),
        ),
    };
    near.or(over).map(|(line, columns)| Hit {
        line: *line,
        columns: columns.clone(),
        wrapped: near.is_none(),
    })
}

/// Every column of every line, up to two past its end, with `u64::MAX`, and
/// the same few columns in lines past the last.
pub fn every_place(lines: &[impl AsRef<[u8]>]) -> Vec<TextPosition> {
    let widths = lines.iter().map(|line| width_of(line.as_ref()));
    (0..)
        .zip(widths.chain([0, 0, 0]))
        .chain([(u64::MAX, 0)])
        .flat_map(|(line, width)| {
            (0..=width + 2)
                .chain([u64::MAX])
                .map(move |column| at(line, column))
        })
        .collect()
}

/// Checks a search from each of `places`, in both directions, against the
/// rules applied to `hits`.
#[track_caller]
pub fn check(log: &Log, what: What, hits: &[Found], places: &[TextPosition]) {
    check_among(log, what, hits, places, None);
}

/// Like `check`, with `among`. `hits` are those of the lines in it.
#[track_caller]
pub fn check_among(
    log: &Log,
    what: What,
    hits: &[Found],
    places: &[TextPosition],
    among: Option<&Matches>,
) {
    let pattern = what.pattern();
    for &from in places {
        for direction in BOTH {
            assert_eq!(
                log.find(&pattern, from, direction, among),
                rule(hits, from, direction),
                "{what:?}, {direction:?} from {from:?}, among {among:?}, in {}",
                log.name()
            );
        }
    }
}

// Content

/// SplitMix64, for repeatable content.
pub fn mix(state: &mut u64) -> u64 {
    *state = state.wrapping_add(0x9e37_79b9_7f4a_7c15);
    let mut z = *state;
    z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    z ^ (z >> 31)
}

/// Lines of different lengths that start with their number in six digits,
/// each with none to three `ERROR`, some with wide characters, a tab or a
/// lone `\r`, about half of them ended by `\r\n`.
pub fn content(lines: usize) -> Vec<u8> {
    let mut state = 11;
    let mut bytes = Vec::new();
    for i in 0..lines {
        let noise = mix(&mut state);
        let mut text = match i % 4 {
            0 => format!("{i:06} worker-{:02} ", noise % 64),
            1 => format!("{i:06}\té日本 {} ", "x".repeat(i % 37)),
            2 => format!("{i:06} a\rb "),
            _ => format!("{i:06} {}", "long ".repeat(i % 23)),
        };
        for _ in 0..(noise >> 8) % 4 {
            text.push_str("ERROR disk ");
        }
        bytes.extend_from_slice(text.as_bytes());
        bytes.extend_from_slice(if noise >> 63 == 0 { b"\r\n" } else { b"\n" });
    }
    bytes
}
