//! Lines as they are drawn: a row of characters that each take whole columns.
//! Tabs become spaces and control characters their pictures, so that every
//! character can be put in its place by its column alone.

use std::ops::{ControlFlow, Range};
use std::str::Utf8Chunks;

use unicode_width::UnicodeWidthChar as _;

use crate::filter::{LINE_LIMIT, MATCH_MARGIN, Pattern};
use crate::source::{Character, LinePart};

/// A tab goes up to the next multiple of this.
const TAB_STOP: u64 = 8;
const SPACES: &str = "        ";

/// How a character of a line is drawn.
enum Drawn {
    /// Spaces up to the next tab stop.
    Tab,
    /// A character and how many columns it takes.
    Char(char, u64),
}

fn drawn(c: char) -> Drawn {
    match c {
        '\t' => Drawn::Tab,
        // The pictures of the control characters, U+2400 to U+241F.
        '\0'..='\x1f' => Drawn::Char(
            char::from_u32(0x2400 + c as u32).expect("U+2400 to U+241F are characters"),
            1,
        ),
        '\x7f' => Drawn::Char('\u{2421}', 1),
        '\u{80}'..='\u{9f}' => Drawn::Char('\u{FFFD}', 1),
        _ => Drawn::Char(c, c.width().map_or(1, |width| width as u64)),
    }
}

/// How many columns a character of [`LinePart::text`] takes: mostly 0, 1 or
/// 2, as `unicode-width` tells.
pub fn width(c: char) -> u64 {
    match drawn(c) {
        Drawn::Tab => 1,
        Drawn::Char(_, width) => width,
    }
}

/// Printable ASCII: one column each, drawn as itself.
fn is_plain(byte: u8) -> bool {
    byte.wrapping_sub(0x20) < 0x5f
}

/// How many bytes at the start of `bytes` are printable ASCII.
fn plain_len(bytes: &[u8]) -> usize {
    // Whole blocks first, which the compiler can check many bytes at a time.
    let (blocks, _) = bytes.as_chunks::<32>();
    let mut len = 0;
    for block in blocks {
        if !block.iter().fold(true, |all, &byte| all & is_plain(byte)) {
            break;
        }
        len += block.len();
    }
    len + bytes[len..]
        .iter()
        .position(|&byte| !is_plain(byte))
        .unwrap_or(bytes.len() - len)
}

/// A whole line drawn and cut to `columns`.
pub(crate) fn part_of_line(line: &str, columns: Range<u64>) -> LinePart {
    let mut drawing = Drawing::new(columns, 0, None);
    let _ = drawing.text(line);
    drawing.finish()
}

/// Draws the characters of a line one after another, and keeps those that lie
/// at least partly in a range of columns.
pub(crate) struct Drawing {
    range: Range<u64>,
    /// The column of the next character.
    column: u64,
    /// The column of the first character kept.
    first: Option<u64>,
    text: String,
    /// Whether the last character drawn was kept, and with it the characters
    /// without a width that follow.
    keeping: bool,
    /// Set by the first character at or after the end of the range.
    done: bool,
    /// The columns of the whole line, if known. Drawing then stops when done;
    /// else it goes on to count them.
    line_columns: Option<u64>,
}

impl Drawing {
    /// Starts at `column`, before a character that has a width.
    pub fn new(range: Range<u64>, column: u64, line_columns: Option<u64>) -> Self {
        Self {
            range,
            column,
            first: None,
            text: String::new(),
            keeping: false,
            done: false,
            line_columns,
        }
    }

    /// Whether every character that can be kept has been drawn, and the
    /// columns of the line are known.
    pub fn is_finished(&self) -> bool {
        self.done && self.line_columns.is_some()
    }

    /// Draws text, until finished.
    pub fn text(&mut self, text: &str) -> ControlFlow<()> {
        let bytes = text.as_bytes();
        let mut at = 0;
        while at < bytes.len() && !self.is_finished() {
            let plain = plain_len(&bytes[at..]);
            if plain > 0 {
                self.cells(&text[at..at + plain]);
                at += plain;
            } else if let Some(c) = text[at..].chars().next() {
                self.char(c);
                at += c.len_utf8();
            }
        }
        if self.is_finished() {
            ControlFlow::Break(())
        } else {
            ControlFlow::Continue(())
        }
    }

    /// Draws one character.
    pub fn char(&mut self, c: char) {
        match drawn(c) {
            Drawn::Tab => {
                let spaces = TAB_STOP - self.column % TAB_STOP;
                self.cells(&SPACES[..spaces as usize]);
            }
            Drawn::Char(c, 0) => {
                if self.keeping {
                    self.text.push(c);
                }
            }
            Drawn::Char(c, width) => {
                let start = self.column;
                self.column += width;
                if self.done {
                    return;
                }
                let end = start + width;
                if start.max(self.range.start) < end.min(self.range.end) {
                    self.text.push(c);
                    self.first.get_or_insert(start);
                    self.keeping = true;
                } else {
                    self.keeping = false;
                    self.done = start >= self.range.end;
                }
            }
        }
    }

    /// Draws characters of one column each, as they are.
    fn cells(&mut self, cells: &str) {
        let start = self.column;
        let end = start + cells.len() as u64;
        self.column = end;
        if self.done {
            return;
        }
        let from = start.max(self.range.start);
        let to = end.min(self.range.end);
        if from < to {
            self.text
                .push_str(&cells[(from - start) as usize..(to - start) as usize]);
            self.first.get_or_insert(from);
        }
        self.keeping = from < to && to == end;
        self.done = end > self.range.end;
    }

    pub fn finish(self) -> LinePart {
        LinePart {
            column: self.first.unwrap_or(self.range.start),
            text: self.text,
            line_columns: self.line_columns.unwrap_or(self.column),
        }
    }
}

/// The characters of a whole line that lie at least partly in `columns`.
pub(crate) fn characters_of_line(line: &str, columns: Range<u64>) -> Vec<Character> {
    let mut collector = Collector::new(columns, 0);
    let _ = collector.text(line);
    collector.finish()
}

/// Goes through the characters of a line one after another, and keeps those
/// that lie at least partly in a range of columns, as they are in the file.
pub(crate) struct Collector {
    range: Range<u64>,
    /// The column of the next character.
    column: u64,
    characters: Vec<Character>,
    /// Whether the characters without a width that come next are kept: those
    /// after a character kept, or at the start of a line that the range
    /// starts at.
    keeping: bool,
    /// Set by the first character at or after the end of the range.
    done: bool,
}

impl Collector {
    /// Starts at `column`, before a character that has a width. Column 0 is
    /// the start of the line.
    pub fn new(range: Range<u64>, column: u64) -> Self {
        Self {
            keeping: column == 0 && range.start == 0 && range.end > 0,
            range,
            column,
            characters: Vec::new(),
            done: false,
        }
    }

    /// Goes through text, until done.
    pub fn text(&mut self, text: &str) -> ControlFlow<()> {
        let bytes = text.as_bytes();
        let mut at = 0;
        while at < bytes.len() && !self.done {
            let plain = plain_len(&bytes[at..]);
            if plain > 0 {
                self.cells(&bytes[at..at + plain]);
                at += plain;
            } else if let Some(c) = text[at..].chars().next() {
                self.char(c);
                at += c.len_utf8();
            }
        }
        if self.done {
            ControlFlow::Break(())
        } else {
            ControlFlow::Continue(())
        }
    }

    /// Goes through one character.
    pub fn char(&mut self, c: char) {
        let width = match drawn(c) {
            Drawn::Tab => TAB_STOP - self.column % TAB_STOP,
            Drawn::Char(_, width) => width,
        };
        if width == 0 {
            if self.keeping && !self.done {
                self.characters.push(Character {
                    char: c,
                    column: self.column,
                    width: 0,
                });
            }
            return;
        }
        let start = self.column;
        let end = start + width;
        self.column = end;
        if self.done {
            return;
        }
        if start.max(self.range.start) < end.min(self.range.end) {
            self.characters.push(Character {
                char: c,
                column: start,
                width,
            });
            self.keeping = true;
        } else {
            self.keeping = false;
            self.done = start >= self.range.end;
        }
    }

    /// Goes through printable ASCII, one column each.
    fn cells(&mut self, cells: &[u8]) {
        let start = self.column;
        let end = start + cells.len() as u64;
        self.column = end;
        if self.done {
            return;
        }
        let from = start.max(self.range.start);
        let to = end.min(self.range.end);
        if from < to {
            let kept = &cells[(from - start) as usize..(to - start) as usize];
            self.characters
                .extend(kept.iter().zip(from..).map(|(&byte, column)| Character {
                    char: char::from(byte),
                    column,
                    width: 1,
                }));
        }
        self.keeping = from < to && to == end;
        self.done = end > self.range.end;
    }

    pub fn finish(self) -> Vec<Character> {
        self.characters
    }
}

/// Text decoded from bytes, as [`String::from_utf8_lossy`] decodes it.
pub(crate) enum Unit<'a> {
    Text(&'a str),
    /// Bytes that are not UTF-8: one U+FFFD.
    Invalid,
}

/// Bytes decoded at a time. `utf8_chunks` checks all the bytes it gets
/// before it gives the first text, and a part of a line needs only a few
/// columns of them.
const DECODED_AT_ONCE: usize = 4 * 1024;

/// Decodes bytes that come in pieces as if they came all at once. A
/// character split between two pieces is kept until the next one.
#[derive(Default)]
pub(crate) struct Decoder {
    kept: [u8; 4],
    kept_len: usize,
    /// Where the bytes kept start.
    kept_at: u64,
}

impl Decoder {
    /// Decodes `bytes`, which start at offset `at`, right after the bytes of
    /// the call before. `visit` gets each unit with its offset, and can stop.
    pub fn feed(
        &mut self,
        at: u64,
        bytes: &[u8],
        visit: &mut impl FnMut(u64, Unit<'_>) -> ControlFlow<()>,
    ) -> ControlFlow<()> {
        let mut at = at;
        for piece in bytes.chunks(DECODED_AT_ONCE) {
            self.feed_piece(at, piece, visit)?;
            at += piece.len() as u64;
        }
        ControlFlow::Continue(())
    }

    fn feed_piece(
        &mut self,
        at: u64,
        bytes: &[u8],
        visit: &mut impl FnMut(u64, Unit<'_>) -> ControlFlow<()>,
    ) -> ControlFlow<()> {
        let (mut at, mut bytes) = (at, bytes);
        if self.kept_len > 0 {
            let skip = self.feed_kept(bytes, visit)?;
            if self.kept_len > 0 {
                return ControlFlow::Continue(());
            }
            at += skip as u64;
            bytes = &bytes[skip..];
        }
        let mut offset = 0;
        for chunk in bytes.utf8_chunks() {
            let valid = chunk.valid();
            if !valid.is_empty() {
                visit(at + offset as u64, Unit::Text(valid))?;
                offset += valid.len();
            }
            let invalid = chunk.invalid();
            if invalid.is_empty() {
                continue;
            }
            if offset + invalid.len() == bytes.len() {
                // It may be the start of a character that the next bytes end.
                self.keep(at + offset as u64, invalid);
                break;
            }
            visit(at + offset as u64, Unit::Invalid)?;
            offset += invalid.len();
        }
        ControlFlow::Continue(())
    }

    /// Decodes the units that start in the bytes kept, with the first bytes of
    /// `bytes`. Returns how many bytes of `bytes` they took.
    fn feed_kept(
        &mut self,
        bytes: &[u8],
        visit: &mut impl FnMut(u64, Unit<'_>) -> ControlFlow<()>,
    ) -> ControlFlow<(), usize> {
        // A unit is at most 4 bytes: these are enough to end every unit that
        // starts in the bytes kept.
        let kept = self.kept_len;
        let taken = bytes.len().min(4);
        let mut joined = [0; 8];
        joined[..kept].copy_from_slice(&self.kept[..kept]);
        joined[kept..kept + taken].copy_from_slice(&bytes[..taken]);
        let joined = &joined[..kept + taken];
        let at = self.kept_at;
        self.kept_len = 0;

        let mut offset = 0;
        for chunk in joined.utf8_chunks() {
            let valid = chunk.valid();
            for (index, c) in valid.char_indices() {
                if offset + index >= kept {
                    return ControlFlow::Continue(offset + index - kept);
                }
                let unit = &valid[index..index + c.len_utf8()];
                if let ControlFlow::Break(()) =
                    visit(at + (offset + index) as u64, Unit::Text(unit))
                {
                    return ControlFlow::Break(());
                }
            }
            offset += valid.len();
            let invalid = chunk.invalid();
            if invalid.is_empty() {
                continue;
            }
            if offset >= kept {
                return ControlFlow::Continue(offset - kept);
            }
            if offset + invalid.len() == joined.len() && taken == bytes.len() {
                self.keep(at + offset as u64, invalid);
                return ControlFlow::Continue(bytes.len());
            }
            if let ControlFlow::Break(()) = visit(at + offset as u64, Unit::Invalid) {
                return ControlFlow::Break(());
            }
            offset += invalid.len();
        }
        ControlFlow::Continue(offset.max(kept) - kept)
    }

    fn keep(&mut self, at: u64, bytes: &[u8]) {
        self.kept[..bytes.len()].copy_from_slice(bytes);
        self.kept_len = bytes.len();
        self.kept_at = at;
    }

    /// Ends the bytes: a character that was not ended becomes U+FFFD.
    pub fn finish(
        &mut self,
        visit: &mut impl FnMut(u64, Unit<'_>) -> ControlFlow<()>,
    ) -> ControlFlow<()> {
        if self.kept_len == 0 {
            return ControlFlow::Continue(());
        }
        self.kept_len = 0;
        visit(self.kept_at, Unit::Invalid)
    }
}

/// A place in a line to start drawing from: before a character, with nothing
/// of a character kept by the decoder.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Checkpoint {
    pub offset: u64,
    pub column: u64,
}

/// Counts the columns of a line and keeps checkpoints about every `spacing`
/// bytes, at most `max` of them.
pub(crate) struct Counter {
    pub column: u64,
    pub checkpoints: Vec<Checkpoint>,
    spacing: u64,
    max: usize,
    /// Where the next checkpoint goes, at the earliest.
    next: u64,
}

impl Counter {
    /// A line that starts at `start`.
    pub fn new(start: u64, spacing: u64, max: usize) -> Self {
        Self {
            column: 0,
            checkpoints: vec![Checkpoint {
                offset: start,
                column: 0,
            }],
            spacing,
            max: max.max(2),
            next: start + spacing,
        }
    }

    pub fn unit(&mut self, at: u64, unit: Unit<'_>) {
        match unit {
            Unit::Text(text) => self.text(at, text),
            Unit::Invalid => {
                self.checkpoint(at, self.column);
                self.column += 1;
            }
        }
    }

    fn text(&mut self, at: u64, text: &str) {
        let bytes = text.as_bytes();
        let mut index = 0;
        while index < bytes.len() {
            let plain = plain_len(&bytes[index..]);
            if plain > 0 {
                let start = at + index as u64;
                let end = start + plain as u64;
                while self.next < end {
                    let offset = self.next.max(start);
                    self.checkpoint(offset, self.column + (offset - start));
                }
                self.column += plain as u64;
                index += plain;
            }
            let Some(c) = text[index..].chars().next() else {
                break;
            };
            self.checkpoint(at + index as u64, self.column);
            self.column += match drawn(c) {
                Drawn::Tab => TAB_STOP - self.column % TAB_STOP,
                Drawn::Char(_, width) => width,
            };
            index += c.len_utf8();
        }
    }

    /// Keeps a checkpoint at `offset` if it is time for one.
    fn checkpoint(&mut self, offset: u64, column: u64) {
        if offset < self.next {
            return;
        }
        if self.checkpoints.len() >= self.max {
            // Keep every other one, and twice as far apart from now on.
            let mut index = 0;
            self.checkpoints.retain(|_| {
                index += 1;
                index % 2 == 1
            });
            self.spacing *= 2;
        }
        self.checkpoints.push(Checkpoint { offset, column });
        self.next = offset + self.spacing;
    }
}

/// The columns that [`crate::source::LineSource::matched`] searches for
/// `columns`: `MATCH_MARGIN` more on each side.
pub(crate) fn near_columns(columns: &Range<u64>) -> Range<u64> {
    columns.start.saturating_sub(MATCH_MARGIN)..columns.end.saturating_add(MATCH_MARGIN)
}

/// Finds the bytes of the near part of a line: its characters that lie at
/// least partly in some columns, with the characters without a width that
/// follow them. From the start of the line if the columns start at 0.
pub(crate) struct NearPart {
    near: Range<u64>,
    /// The column of the next character.
    column: u64,
    /// Where the near part starts, and its column.
    start: Option<(u64, u64)>,
    /// Where it ends: at the first character with a width after it.
    end: Option<u64>,
}

impl NearPart {
    /// Starts at `column`, before a character that has a width. Column 0 is
    /// the start of the line.
    pub fn new(near: Range<u64>, column: u64) -> Self {
        Self {
            near,
            column,
            start: None,
            end: None,
        }
    }

    /// Whether the end of the near part was found.
    pub fn is_done(&self) -> bool {
        self.end.is_some()
    }

    /// Goes through text at offset `at`, until the end is found.
    pub fn text(&mut self, at: u64, text: &str) -> ControlFlow<()> {
        let bytes = text.as_bytes();
        let mut index = 0;
        while index < bytes.len() && !self.is_done() {
            let plain = plain_len(&bytes[index..]);
            if plain > 0 {
                self.cells(at + index as u64, plain as u64);
                index += plain;
            } else if let Some(c) = text[index..].chars().next() {
                let width = match drawn(c) {
                    Drawn::Tab => TAB_STOP - self.column % TAB_STOP,
                    Drawn::Char(_, width) => width,
                };
                self.char(at + index as u64, width);
                index += c.len_utf8();
            }
        }
        if self.is_done() {
            ControlFlow::Break(())
        } else {
            ControlFlow::Continue(())
        }
    }

    /// Goes through bytes at `at` that are not UTF-8: one U+FFFD.
    pub fn invalid(&mut self, at: u64) -> ControlFlow<()> {
        if !self.is_done() {
            self.char(at, 1);
        }
        if self.is_done() {
            ControlFlow::Break(())
        } else {
            ControlFlow::Continue(())
        }
    }

    /// `count` characters of one column each, from `at`.
    fn cells(&mut self, at: u64, count: u64) {
        let column = self.column;
        if self.start.is_none() && self.near.start == 0 && column == 0 {
            self.start = Some((at, 0));
        }
        if self.start.is_none() && column + count > self.near.start {
            let skip = self.near.start.saturating_sub(column);
            self.start = Some((at + skip, column + skip));
        }
        if column + count > self.near.end {
            let skip = self.near.end.saturating_sub(column);
            self.end = Some(at + skip);
        }
        self.column += count;
    }

    fn char(&mut self, at: u64, width: u64) {
        let column = self.column;
        if self.start.is_none() && self.near.start == 0 && column == 0 {
            self.start = Some((at, 0));
        }
        if width == 0 {
            return;
        }
        if self.start.is_none() && column + width > self.near.start {
            self.start = Some((at, column));
        }
        if column >= self.near.end {
            self.start.get_or_insert((at, column));
            self.end = Some(at);
        }
        self.column += width;
    }

    /// The bytes of the near part and the column where it starts, in a
    /// line whose text ends at `end`.
    pub fn finish(self, end: u64) -> (Range<u64>, u64) {
        let (start, column) = self.start.unwrap_or((end, self.column));
        (start..self.end.unwrap_or(end).max(start), column)
    }
}

/// The columns of a whole line that each of `patterns` matches, among
/// `columns`, as [`crate::source::LineSource::matched_each`] tells. Only its first `LINE_LIMIT`
/// bytes are matched.
pub(crate) fn matched_in_line(
    line: &[u8],
    patterns: &[&Pattern],
    columns: Range<u64>,
) -> Vec<Vec<Range<u64>>> {
    if columns.is_empty() {
        return vec![Vec::new(); patterns.len()];
    }
    let (line, near, column) = near_part_of_line(line, &columns);
    patterns
        .iter()
        .map(|pattern| matched_in(line, near.clone(), column, pattern, &columns))
        .collect()
}

/// The first of `patterns` that matches in the near part of a whole line, as
/// [`crate::source::LineSource::first_match`] tells.
pub(crate) fn first_match_in_line(
    line: &[u8],
    patterns: &[&Pattern],
    columns: Range<u64>,
) -> Option<usize> {
    if columns.is_empty() {
        return None;
    }
    let (line, near, _) = near_part_of_line(line, &columns);
    patterns
        .iter()
        .position(|pattern| pattern.is_match_in(line, near.clone()))
}

/// The bytes of a whole line that are matched, where in them the near part of
/// `columns` is, and the column where that starts.
fn near_part_of_line<'a>(line: &'a [u8], columns: &Range<u64>) -> (&'a [u8], Range<usize>, u64) {
    let line = &line[..line.len().min(LINE_LIMIT)];
    let mut near = NearPart::new(near_columns(columns), 0);
    let mut offset = 0;
    for chunk in line.utf8_chunks() {
        if near.text(offset as u64, chunk.valid()).is_break() {
            break;
        }
        offset += chunk.valid().len();
        if !chunk.invalid().is_empty() {
            if near.invalid(offset as u64).is_break() {
                break;
            }
            offset += chunk.invalid().len();
        }
    }
    let (bytes, column) = near.finish(line.len() as u64);
    (line, bytes.start as usize..bytes.end as usize, column)
}

/// The columns among `columns` that `pattern` matches in the bytes `near`
/// of `text`, which start before a character that has a width, at
/// `column`. The bytes around them are only looked at: `text` starts at the
/// start of the line, or a few bytes before `near`, and ends where the
/// matched part of the line ends, or a few bytes after `near`.
pub(crate) fn matched_in(
    text: &[u8],
    near: Range<usize>,
    column: u64,
    pattern: &Pattern,
    columns: &Range<u64>,
) -> Vec<Range<u64>> {
    let found = pattern.find_in(text, near.clone());
    let mut matches = found.iter().peekable();
    let mut colored: Vec<Range<u64>> = Vec::new();
    let mut column = column;
    let mut visit = |start: usize, end: usize, width: u64, column: u64| {
        while matches.next_if(|found| found.end <= start).is_some() {}
        let Some(found) = matches.peek() else {
            return ControlFlow::Break(());
        };
        if column >= columns.end {
            return ControlFlow::Break(());
        }
        if found.start < end {
            let from = column.max(columns.start);
            let to = (column + width).min(columns.end);
            if from < to {
                match colored.last_mut() {
                    Some(last) if last.end >= from => last.end = last.end.max(to),
                    _ => colored.push(from..to),
                }
            }
        }
        ControlFlow::Continue(())
    };
    let mut offset = near.start;
    'chunks: for chunk in text[near].utf8_chunks() {
        for (index, c) in chunk.valid().char_indices() {
            let width = match drawn(c) {
                Drawn::Tab => TAB_STOP - column % TAB_STOP,
                Drawn::Char(_, width) => width,
            };
            let start = offset + index;
            if visit(start, start + c.len_utf8(), width, column).is_break() {
                break 'chunks;
            }
            column += width;
        }
        offset += chunk.valid().len();
        let invalid = chunk.invalid().len();
        if invalid > 0 {
            if visit(offset, offset + invalid, 1, column).is_break() {
                break;
            }
            column += 1;
            offset += invalid;
        }
    }
    colored
}

/// Turns bytes of a line into columns, from left to right.
pub(crate) struct ColumnWalk<'a> {
    chunks: Utf8Chunks<'a>,
    /// What is left of the chunk the walk is in: text, then bytes that are
    /// not UTF-8, as one character.
    text: &'a str,
    invalid: usize,
    /// The next character starts at this byte and column.
    at: usize,
    column: u64,
}

impl<'a> ColumnWalk<'a> {
    pub fn new(line: &'a [u8]) -> Self {
        Self {
            chunks: line.utf8_chunks(),
            text: "",
            invalid: 0,
            at: 0,
            column: 0,
        }
    }

    /// The columns of every character that has at least one byte in `bytes`,
    /// or `None` if they have no width. Never before the bytes asked for the
    /// last time.
    pub fn columns(&mut self, bytes: Range<usize>) -> Option<Range<u64>> {
        self.walk_to(bytes.start);
        let start = self.column;
        // The character that `bytes` end in stays the next one: the bytes
        // asked for next may start in it too.
        let width = self.walk_to(bytes.end);
        let end = self.column + width;
        (start < end).then_some(start..end)
    }

    /// Goes past every character that ends at or before `until`. Returns the
    /// width of the character that `until` is inside of, or 0.
    fn walk_to(&mut self, until: usize) -> u64 {
        while self.at < until {
            let room = until - self.at;
            let bytes = self.text.as_bytes();
            let plain = plain_len(&bytes[..bytes.len().min(room)]);
            let (len, width) = if plain > 0 {
                (plain, plain as u64)
            } else if let Some(c) = self.text.chars().next() {
                let width = match drawn(c) {
                    Drawn::Tab => TAB_STOP - self.column % TAB_STOP,
                    Drawn::Char(_, width) => width,
                };
                (c.len_utf8(), width)
            } else if self.invalid > 0 {
                (self.invalid, 1)
            } else if let Some(chunk) = self.chunks.next() {
                self.text = chunk.valid();
                self.invalid = chunk.invalid().len();
                continue;
            } else {
                return 0;
            };
            if len > room {
                return width;
            }
            if self.text.is_empty() {
                self.invalid = 0;
            } else {
                self.text = &self.text[len..];
            }
            self.at += len;
            self.column += width;
        }
        0
    }
}
