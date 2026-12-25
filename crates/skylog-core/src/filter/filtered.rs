//! The matching lines of a log, as a log.

use std::ops::Range;

use super::{Matches, Pattern};
use crate::source::{Character, LinePart, LineSource};

/// The matching lines of a log, as a log: its line `n` is line
/// `matches.nth(n)` of the log behind it.
#[derive(Clone, Debug)]
pub struct Filtered<S> {
    source: S,
    matches: Matches,
}

impl<S: LineSource> Filtered<S> {
    pub fn new(source: S, matches: Matches) -> Self {
        Self { source, matches }
    }

    pub fn matches(&self) -> &Matches {
        &self.matches
    }
}

impl<S: LineSource> LineSource for Filtered<S> {
    fn line_count(&self) -> u64 {
        self.matches.len()
    }

    fn line(&self, index: u64) -> Option<String> {
        self.source.line(self.matches.nth(index)?)
    }

    fn part(&self, index: u64, columns: Range<u64>) -> Option<LinePart> {
        self.source.part(self.matches.nth(index)?, columns)
    }

    fn characters(&self, index: u64, columns: Range<u64>) -> Option<Vec<Character>> {
        self.source.characters(self.matches.nth(index)?, columns)
    }

    fn matched(
        &self,
        index: u64,
        pattern: &Pattern,
        columns: Range<u64>,
    ) -> Option<Vec<Range<u64>>> {
        self.source
            .matched(self.matches.nth(index)?, pattern, columns)
    }

    fn matched_each(
        &self,
        index: u64,
        patterns: &[&Pattern],
        columns: Range<u64>,
    ) -> Option<Vec<Vec<Range<u64>>>> {
        self.source
            .matched_each(self.matches.nth(index)?, patterns, columns)
    }

    fn first_match(&self, index: u64, patterns: &[&Pattern], columns: Range<u64>) -> Option<usize> {
        self.source
            .first_match(self.matches.nth(index)?, patterns, columns)
    }

    /// Past the last line, the first line that has not been looked at.
    fn number(&self, index: u64) -> u64 {
        self.matches
            .nth(index)
            .unwrap_or_else(|| self.matches.scanned())
    }

    fn number_count(&self) -> u64 {
        self.source.number_count()
    }

    fn shown(&self) -> Option<&Matches> {
        Some(&self.matches)
    }
}
