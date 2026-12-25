//! Where lines come from.

use std::fmt::Write as _;
use std::ops::Range;
use std::rc::Rc;

use crate::columns;
use crate::filter::{Matches, Pattern};

/// Random access to the lines of a log.
pub trait LineSource {
    fn line_count(&self) -> u64;

    /// The text of line `index`, counted from 0, without its line ending.
    /// `None` past the last line.
    fn line(&self, index: u64) -> Option<String>;

    /// The part of line `index` in these columns, as it is drawn. The default
    /// takes it from `line`.
    ///
    /// It holds the characters that lie at least partly in `columns`, with
    /// the characters without a width that follow them. If there are none,
    /// the text is empty and the column is the start of the range. `None`
    /// past the last line.
    fn part(&self, index: u64, columns: Range<u64>) -> Option<LinePart> {
        let line = self.line(index)?;
        Some(columns::part_of_line(&line, columns))
    }

    /// The characters of line `index` that lie at least partly in `columns`,
    /// as they are in the file, with those without a width that follow them.
    /// The default takes them from `line`.
    ///
    /// Characters without a width at the start of the line are at column 0,
    /// and are there if `columns` starts at 0 and is not empty. `None` past
    /// the last line, or if the line can no longer be read.
    fn characters(&self, index: u64, columns: Range<u64>) -> Option<Vec<Character>> {
        let line = self.line(index)?;
        Some(columns::characters_of_line(&line, columns))
    }

    /// The columns of line `index` that `pattern` matches, among `columns`:
    /// those of every character that has at least one byte in a match, from
    /// left to right, none overlapping and none empty. The default takes the
    /// line from `line`.
    ///
    /// Only the near part of the line is searched: its characters that lie
    /// at least partly in the columns from `MATCH_MARGIN` before `columns`
    /// to `MATCH_MARGIN` after, and only in the first `LINE_LIMIT` bytes of
    /// the line. `None` past the last line, or if the line can no longer be
    /// read.
    fn matched(
        &self,
        index: u64,
        pattern: &Pattern,
        columns: Range<u64>,
    ) -> Option<Vec<Range<u64>>> {
        let line = self.line(index)?;
        columns::matched_in_line(line.as_bytes(), &[pattern], columns).pop()
    }

    /// For each of `patterns`, in their order, what `matched` gives for it.
    /// The default takes the line from `line`, once.
    ///
    /// `None` past the last line, or if the line can no longer be read.
    fn matched_each(
        &self,
        index: u64,
        patterns: &[&Pattern],
        columns: Range<u64>,
    ) -> Option<Vec<Vec<Range<u64>>>> {
        let line = self.line(index)?;
        Some(columns::matched_in_line(line.as_bytes(), patterns, columns))
    }

    /// The first of `patterns` that matches in the near part of line `index`,
    /// see [`LineSource::matched`], as its place in `patterns`. A match may be
    /// anywhere in the near part, and may be empty. The default takes the line
    /// from `line`.
    ///
    /// `None` if none matches, for empty `columns`, past the last line, and if
    /// the line can no longer be read.
    fn first_match(&self, index: u64, patterns: &[&Pattern], columns: Range<u64>) -> Option<usize> {
        let line = self.line(index)?;
        columns::first_match_in_line(line.as_bytes(), patterns, columns)
    }

    /// The place of line `index` in the whole log, counted from 0, for a log
    /// that shows some lines of another. The default is `index`.
    fn number(&self, index: u64) -> u64 {
        index
    }

    /// How many lines the whole log has, whose numbers [`LineSource::number`]
    /// gives. The default is `line_count`.
    fn number_count(&self) -> u64 {
        self.line_count()
    }

    /// The numbers of its lines, for a log that shows some lines of another.
    /// The default is `None`: it shows all of them.
    fn shown(&self) -> Option<&Matches> {
        None
    }
}

/// The lines of the source it points to.
impl<S: LineSource + ?Sized> LineSource for Rc<S> {
    fn line_count(&self) -> u64 {
        (**self).line_count()
    }

    fn line(&self, index: u64) -> Option<String> {
        (**self).line(index)
    }

    fn part(&self, index: u64, columns: Range<u64>) -> Option<LinePart> {
        (**self).part(index, columns)
    }

    fn characters(&self, index: u64, columns: Range<u64>) -> Option<Vec<Character>> {
        (**self).characters(index, columns)
    }

    fn matched(
        &self,
        index: u64,
        pattern: &Pattern,
        columns: Range<u64>,
    ) -> Option<Vec<Range<u64>>> {
        (**self).matched(index, pattern, columns)
    }

    fn matched_each(
        &self,
        index: u64,
        patterns: &[&Pattern],
        columns: Range<u64>,
    ) -> Option<Vec<Vec<Range<u64>>>> {
        (**self).matched_each(index, patterns, columns)
    }

    fn first_match(&self, index: u64, patterns: &[&Pattern], columns: Range<u64>) -> Option<usize> {
        (**self).first_match(index, patterns, columns)
    }

    fn number(&self, index: u64) -> u64 {
        (**self).number(index)
    }

    fn number_count(&self) -> u64 {
        (**self).number_count()
    }

    fn shown(&self) -> Option<&Matches> {
        (**self).shown()
    }
}

/// A character of a line as it is in the file: a tab is a tab, and bytes
/// that are not UTF-8 are U+FFFD.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Character {
    pub char: char,
    /// The column where it starts. For a character without a width, the
    /// column after the character it follows.
    pub column: u64,
    /// How many columns it takes.
    pub width: u64,
}

/// Part of a line as it is drawn: no tabs and no control characters. Each
/// character takes the columns that [`columns::width`] tells.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LinePart {
    /// The column of the first character of `text`.
    pub column: u64,
    pub text: String,
    /// How many columns the whole line takes.
    pub line_columns: u64,
}

/// A log of any length that takes no memory: each line is computed from its
/// index, so the same index always gives the same text.
#[derive(Clone, Copy, Debug)]
pub struct SyntheticLog {
    line_count: u64,
}

impl SyntheticLog {
    pub fn new(line_count: u64) -> Self {
        Self { line_count }
    }
}

impl LineSource for SyntheticLog {
    fn line_count(&self) -> u64 {
        self.line_count
    }

    fn line(&self, index: u64) -> Option<String> {
        if index >= self.line_count {
            return None;
        }
        const LEVELS: [&str; 8] = [
            "INFO ", "DEBUG", "INFO ", "TRACE", "WARN ", "INFO ", "DEBUG", "ERROR",
        ];
        let noise = mix(index);
        let mut line = String::with_capacity(112);
        write!(
            line,
            "{}.{:03} {} [worker-{:02}] http::server: request {:016x} user={} took {}ms",
            1_767_225_600 + index / 100,
            index % 100 * 10,
            LEVELS[(noise % 8) as usize],
            (noise >> 8) % 64,
            noise,
            (noise >> 16) % 100_000,
            (noise >> 40) % 5_000,
        )
        .expect("writing to a String cannot fail");
        Some(line)
    }
}

/// SplitMix64: turns consecutive numbers into unrelated-looking ones.
fn mix(index: u64) -> u64 {
    let mut z = index.wrapping_add(0x9e37_79b9_7f4a_7c15);
    z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    z ^ (z >> 31)
}
