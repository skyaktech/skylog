//! Which lines a search looks at next.

use std::ops::Range;

use super::Direction;
use crate::file::{FileLog, KnownLines};
use crate::filter::Matches;
use crate::selection::TextPosition;

/// Bytes of the first piece of a file, at least. Pieces double from there.
const FIRST_BYTES: u64 = 64 * 1024;
/// Lines of the first piece of any other log, before it is known how long a
/// line takes.
const FIRST_LINES: u64 = 64;

/// Lines that one job looks at.
pub(super) struct Piece {
    pub lines: Range<u64>,
    /// In a file: lines around `lines` whose place is known.
    pub known: Option<KnownLines>,
    /// How many lines the search has passed after this piece.
    pub passed: u64,
    /// Whether the search went over an end of the log before it.
    pub wrapped: bool,
}

/// The pieces of a search still to look at, in its order.
///
/// Every line is in one piece at most. That of the place where the search
/// starts is in the first, although the part of it on the other side of the
/// place comes last.
pub(super) struct Plan<'a> {
    file: Option<&'a FileLog>,
    among: Option<&'a Matches>,
    direction: Direction,
    line_count: u64,
    /// The lines left before the search goes over an end of the log, and
    /// those after.
    left: [Range<u64>; 2],
    /// Bytes of the next piece of a file, or lines of any other log.
    size: u64,
}

impl<'a> Plan<'a> {
    pub fn new(
        file: Option<&'a FileLog>,
        among: Option<&'a Matches>,
        from: TextPosition,
        direction: Direction,
        line_count: u64,
    ) -> Self {
        let left = match direction {
            Direction::Forward => {
                let border = from.line.min(line_count);
                [border..line_count, 0..border]
            }
            Direction::Backward => {
                let border = from.line.saturating_add(1).min(line_count);
                [0..border, border..line_count]
            }
        };
        Self {
            file,
            among,
            direction,
            line_count,
            left,
            size: match file {
                Some(log) => FIRST_BYTES.min(log.chunk_size()),
                None => FIRST_LINES,
            },
        }
    }

    pub fn next(&mut self) -> Option<Piece> {
        for turn in 0..self.left.len() {
            let left = self.left[turn].clone();
            let taken = match self.direction {
                _ if left.is_empty() => None,
                Direction::Forward => self.first(left),
                Direction::Backward => self.last(left),
            };
            let Some((lines, known, left)) = taken else {
                self.left[turn] = 0..0;
                continue;
            };
            self.left[turn] = left;
            if let Some(log) = self.file {
                self.size = self.size.saturating_mul(2).min(log.chunk_size());
            }
            let left: u64 = self.left.iter().map(|left| left.end - left.start).sum();
            return Some(Piece {
                lines,
                known,
                passed: self.line_count - left,
                wrapped: turn == 1,
            });
        }
        None
    }

    /// Makes the next pieces of a log other than a file have about `lines`
    /// lines to look at, but not many more at once than those before.
    pub fn resize(&mut self, lines: u64) {
        if self.file.is_none() {
            self.size = lines.clamp(1, self.size.saturating_mul(2));
        }
    }

    /// The first piece of `left`, and what is left after it. `None` if no
    /// line in it is to be looked at.
    fn first(&self, left: Range<u64>) -> Option<(Range<u64>, Option<KnownLines>, Range<u64>)> {
        let first = match self.among {
            None => left.start,
            Some(set) => set
                .nth(set.rank(left.start))
                .filter(|&line| line < left.end)?,
        };
        let known = self.file.map(|log| log.known_lines_from(first, self.size));
        let end = match (&known, self.among) {
            (Some(known), _) => known.lines.end,
            (None, None) => first.saturating_add(self.size),
            (None, Some(set)) => set
                .nth(set.rank(first).saturating_add(self.size))
                .unwrap_or(left.end),
        }
        .min(left.end);
        // Not further than the last line to look at.
        let last = match self.among {
            None => end - 1,
            Some(set) => set.nth(set.rank(end) - 1)?,
        };
        Some((first..last + 1, known, end..left.end))
    }

    /// Like `first`, from the end.
    fn last(&self, left: Range<u64>) -> Option<(Range<u64>, Option<KnownLines>, Range<u64>)> {
        let last = match self.among {
            None => left.end - 1,
            Some(set) => set
                .nth(set.rank(left.end).checked_sub(1)?)
                .filter(|&line| line >= left.start)?,
        };
        let known = self.file.map(|log| log.known_lines_to(last, self.size));
        let start = match (&known, self.among) {
            (Some(known), _) => known.lines.start,
            (None, None) => (last + 1).saturating_sub(self.size),
            (None, Some(set)) => set
                .rank(last + 1)
                .checked_sub(self.size)
                .and_then(|n| set.nth(n))
                .unwrap_or(left.start),
        }
        .max(left.start);
        let first = match self.among {
            None => start,
            Some(set) => set.nth(set.rank(start))?,
        };
        Some((first..last + 1, known, left.start..start))
    }
}
