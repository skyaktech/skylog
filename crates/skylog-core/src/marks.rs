//! The lines of a log that the user marked.

use std::ops::Range;

use roaring::RoaringTreemap;

use crate::filter::Matches;

/// How many lines a jump looks at first, among shown lines. Then twice as
/// many each time.
const FIRST_LOOK: u64 = 1 << 20;

/// Marked lines, compressed: lines in a row take next to no memory. Where
/// `shown` lines are asked for, they are those a pane shows, or `None` for all
/// lines. With a result of `combine` or `combine_after`, nothing goes through
/// the lines one by one.
#[derive(Clone, Debug, Default)]
pub struct Marks {
    lines: RoaringTreemap,
}

impl Marks {
    pub fn len(&self) -> u64 {
        self.lines.len()
    }

    pub fn is_empty(&self) -> bool {
        self.lines.is_empty()
    }

    pub fn contains(&self, line: u64) -> bool {
        self.lines.contains(line)
    }

    /// Marks `line`, or takes its mark away.
    pub fn toggle(&mut self, line: u64) {
        if !self.lines.remove(line) {
            self.lines.insert(line);
        }
    }

    /// Marks the shown lines in `range`, or takes their marks away if each of
    /// them has one.
    pub fn toggle_all(&mut self, range: Range<u64>, shown: Option<&Matches>) {
        let Some(shown) = shown else {
            if self.lines.contains_range(range.clone()) {
                self.lines.remove_range(range);
            } else {
                self.lines.insert_range(range);
            }
            return;
        };
        let lines = shown.intersection(&all_in(range));
        // Not `is_subset`, which looks at each line of some containers.
        if self.lines.intersection_len(&lines) == lines.len() {
            self.lines -= lines;
        } else {
            self.lines |= lines;
        }
        // Lines in a row may have come as bitmaps.
        self.lines.optimize();
    }

    /// Marks every line in `range`.
    pub fn mark(&mut self, range: Range<u64>) {
        self.lines.insert_range(range);
    }

    /// The marked lines as ranges that do not touch, from first to last.
    /// `None` if there are more than `most`: the rest is not looked at.
    pub fn ranges(&self, most: usize) -> Option<Vec<Range<u64>>> {
        let mut ranges: Vec<Range<u64>> = Vec::new();
        for (high, lines) in self.lines.bitmaps() {
            let line = |low: u32| u64::from(high) << 32 | u64::from(low);
            let mut lines = lines.iter();
            while let Some(range) = lines.next_range() {
                let (first, end) = (line(*range.start()), line(*range.end()) + 1);
                let count = ranges.len();
                match ranges.last_mut() {
                    Some(last) if last.end == first => last.end = end,
                    _ if count == most => return None,
                    _ => ranges.push(first..end),
                }
            }
        }
        Some(ranges)
    }

    pub fn clear(&mut self) {
        self.lines.clear();
    }

    /// The first marked line at or after `from` that is shown, or else the
    /// first one from the start of the log.
    pub fn next(&self, from: u64, shown: Option<&Matches>) -> Option<u64> {
        self.first_in(from..u64::MAX, shown)
            .or_else(|| self.first_in(0..from, shown))
    }

    /// The last marked line before `before` that is shown, or else the last
    /// one from the end of the log.
    pub fn previous(&self, before: u64, shown: Option<&Matches>) -> Option<u64> {
        self.last_in(0..before, shown)
            .or_else(|| self.last_in(before..u64::MAX, shown))
    }

    pub(crate) fn lines(&self) -> &RoaringTreemap {
        &self.lines
    }

    fn first_in(&self, mut range: Range<u64>, shown: Option<&Matches>) -> Option<u64> {
        let mut look = FIRST_LOOK;
        loop {
            let mut lines = self.lines.iter();
            lines.advance_to(range.start);
            let first = lines.next().filter(|line| *line < range.end)?;
            let Some(shown) = shown else {
                return Some(first);
            };
            let end = first.saturating_add(look).min(range.end);
            let found = shown.intersection(&self.marked_in(first..end)).min();
            if found.is_some() {
                return found;
            }
            range.start = end;
            look = look.saturating_mul(2);
        }
    }

    fn last_in(&self, mut range: Range<u64>, shown: Option<&Matches>) -> Option<u64> {
        let mut look = FIRST_LOOK;
        loop {
            let mut lines = self.lines.iter();
            lines.advance_back_to(range.end.checked_sub(1)?);
            let last = lines.next_back().filter(|line| *line >= range.start)?;
            let Some(shown) = shown else {
                return Some(last);
            };
            let start = (last + 1).saturating_sub(look).max(range.start);
            let found = shown.intersection(&self.marked_in(start..last + 1)).max();
            if found.is_some() {
                return found;
            }
            range.end = start;
            look = look.saturating_mul(2);
        }
    }

    fn marked_in(&self, range: Range<u64>) -> RoaringTreemap {
        &all_in(range) & &self.lines
    }
}

fn all_in(range: Range<u64>) -> RoaringTreemap {
    let mut lines = RoaringTreemap::new();
    lines.insert_range(range);
    lines
}
