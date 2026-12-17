//! Places in a log, what a double-click selects, and the text between two
//! places, as Cmd-C copies it.

use std::ops::Range;

use crate::source::{Character, LineSource};

/// A place between two characters. A column past the end of the line stands
/// for the end.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct TextPosition {
    pub line: u64,
    pub column: u64,
}

impl TextPosition {
    /// From the start of `line` to past its end: the line as a whole.
    pub fn whole_line(line: u64) -> Range<Self> {
        Self { line, column: 0 }..Self {
            line,
            column: u64::MAX,
        }
    }
}

/// The most bytes Cmd-C copies.
pub const COPY_LIMIT: usize = 100_000_000;

/// Why a selection could not be copied.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CopyError {
    /// The text is larger than the limit.
    TooLarge,
    /// A line can no longer be read, for example because the file was cut
    /// shorter.
    Unreadable,
}

/// A word is cut this many columns left and right of the pointer.
pub const WORD_LIMIT: u64 = 4_096;

/// Columns asked for at a time, so that a line of any length is never read
/// whole.
const COLUMNS_AT_ONCE: u64 = 64 * 1024;

/// The text between two places, as Cmd-C copies it: the characters that start
/// in the range, with the lines joined by `\n`. At most `limit` bytes.
pub fn text(
    source: &dyn LineSource,
    range: Range<TextPosition>,
    limit: usize,
) -> Result<String, CopyError> {
    let mut copying = Copying::new(range, limit);
    loop {
        if let Some(done) = copying.step(source) {
            return done;
        }
    }
}

/// The text of a selection, taken a piece at a time, so that the window can
/// draw in between.
#[derive(Debug)]
pub struct Copying {
    range: Range<TextPosition>,
    limit: usize,
    /// The next place to take characters from.
    next: TextPosition,
    text: String,
}

impl Copying {
    pub fn new(range: Range<TextPosition>, limit: usize) -> Self {
        Self {
            next: range.start,
            range,
            limit,
            text: String::new(),
        }
    }

    /// Takes the next piece: some columns of one line. Returns the text, or
    /// why it cannot be copied, once that is known, and `None` until then.
    /// Not to be called after that.
    pub fn step(&mut self, source: &dyn LineSource) -> Option<Result<String, CopyError>> {
        let line = self.next.line;
        if line > self.range.end.line {
            return Some(Ok(std::mem::take(&mut self.text)));
        }
        let to = if line == self.range.end.line {
            self.range.end.column
        } else {
            u64::MAX
        };
        let from = self.next.column;
        if from >= to {
            return self.next_line();
        }
        let until = to.min(from.saturating_add(COLUMNS_AT_ONCE));
        let Some(characters) = source.characters(line, from..until) else {
            return Some(Err(CopyError::Unreadable));
        };
        // Whether the line goes on after these columns.
        let goes_on = characters
            .iter()
            .any(|c| c.width > 0 && c.column + c.width >= until);
        let taken = starting_in(&characters, from..until);
        let bytes: usize = taken.clone().map(|c| c.char.len_utf8()).sum();
        if let Err(error) = self.make_room(bytes) {
            return Some(Err(error));
        }
        self.text.extend(taken.map(|c| c.char));
        if goes_on && until < to {
            self.next.column = until;
            None
        } else {
            self.next_line()
        }
    }

    fn next_line(&mut self) -> Option<Result<String, CopyError>> {
        if self.next.line >= self.range.end.line {
            return Some(Ok(std::mem::take(&mut self.text)));
        }
        if let Err(error) = self.make_room(1) {
            return Some(Err(error));
        }
        self.text.push('\n');
        self.next = TextPosition {
            line: self.next.line + 1,
            column: 0,
        };
        None
    }

    /// Makes room for `bytes` more, within the limit. Grows by doubling, but
    /// never past the limit.
    fn make_room(&mut self, bytes: usize) -> Result<(), CopyError> {
        let needed = self.text.len() + bytes;
        if needed > self.limit {
            self.text = String::new();
            return Err(CopyError::TooLarge);
        }
        if needed > self.text.capacity() {
            let wanted = (self.text.capacity() * 2).clamp(needed, self.limit);
            self.text.reserve_exact(wanted - self.text.len());
        }
        Ok(())
    }
}

/// The characters that start in `columns`, with those without a width that
/// follow them.
fn starting_in(
    characters: &[Character],
    columns: Range<u64>,
) -> impl Iterator<Item = &Character> + Clone {
    // Characters without a width at the start of a line come first, before
    // any with a width.
    let mut keeping = columns.start == 0 && columns.end > 0;
    characters.iter().filter(move |c| {
        if c.width > 0 {
            keeping = columns.contains(&c.column);
        }
        keeping
    })
}

/// The place nearest to `column` in line `line`: the nearer edge of the
/// character there, or the end of the line right of it. `column` counts
/// columns and parts of them from the left end of the line.
pub fn nearest_place(source: &dyn LineSource, line: u64, column: f64) -> TextPosition {
    let at = |column| TextPosition { line, column };
    if column.is_nan() || column <= 0. {
        return at(0);
    }
    let whole = column.floor() as u64;
    let characters = source
        .characters(line, whole..whole.saturating_add(1))
        .unwrap_or_default();
    match characters.iter().find(|c| c.width > 0) {
        Some(c) => {
            let left = column - c.column as f64;
            let right = (c.column + c.width) as f64 - column;
            at(if left <= right {
                c.column
            } else {
                c.column + c.width
            })
        }
        None => end_of_line(source, line),
    }
}

/// The place at the end of line `line`.
pub fn end_of_line(source: &dyn LineSource, line: u64) -> TextPosition {
    let column = source.part(line, 0..0).map_or(0, |part| part.line_columns);
    TextPosition { line, column }
}

/// What a double-click on column `column` of line `line` selects: letters,
/// digits and `_-./\+~` in a row, spaces and tabs in a row, or else the
/// character there. Cut `WORD_LIMIT` columns left and right of `column`.
/// `None` right of the end of the line, and past the last line.
pub fn word(source: &dyn LineSource, line: u64, column: u64) -> Option<Range<TextPosition>> {
    let first = column.saturating_sub(WORD_LIMIT);
    let last = column.saturating_add(WORD_LIMIT + 1);
    let characters = source.characters(line, first..last)?;
    // Only characters with a width: those without go with the one before.
    let wide: Vec<&Character> = characters.iter().filter(|c| c.width > 0).collect();
    let under = wide
        .iter()
        .position(|c| c.column <= column && column < c.column + c.width)?;
    let kind = Kind::of(wide[under].char);
    let (mut start, mut end) = (under, under);
    if kind != Kind::Other {
        while start > 0 && wide[start - 1].column >= first && Kind::of(wide[start - 1].char) == kind
        {
            start -= 1;
        }
        while end + 1 < wide.len()
            && wide[end + 1].column + wide[end + 1].width <= last
            && Kind::of(wide[end + 1].char) == kind
        {
            end += 1;
        }
    }
    let at = |column| TextPosition { line, column };
    Some(at(wide[start].column)..at(wide[end].column + wide[end].width))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    Word,
    Blank,
    Other,
}

impl Kind {
    fn of(c: char) -> Self {
        if c.is_alphanumeric() || "_-./\\+~".contains(c) {
            Self::Word
        } else if c == ' ' || c == '\t' {
            Self::Blank
        } else {
            Self::Other
        }
    }
}
