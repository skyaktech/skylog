//! Where the ticks on a scrollbar are that show lines of a log, and which
//! line is nearest to a place on it.
//!
//! A tick covers at least `LEAST` pixels, so there are few of them on a track,
//! and each step of making them covers new pixels. So their number and the
//! steps depend on the height of the track, not on how many lines there are.

use std::ops::Range;

use roaring::RoaringTreemap;

use crate::{
    filter::{Matches, first_from, last_to},
    marks::Marks,
};

/// How high the part of the track for a line is at least, in pixels.
const LEAST: f64 = 2.;
/// For computing which line starts at a place, in lines.
const ROUNDING: f64 = 1e-6;

/// The lines of a pane that ticks stand for.
#[derive(Clone, Copy, Debug)]
pub enum Lines<'a> {
    /// The marked ones among the `shown` lines of the log, which are those of
    /// the pane, or among all lines.
    Marked {
        marks: &'a Marks,
        shown: Option<&'a Matches>,
    },
    /// These, in a pane that shows all lines of the log.
    Passing(&'a Matches),
}

impl<'a> Lines<'a> {
    fn cursor(self) -> Cursor<'a> {
        match self {
            Self::Marked { marks, shown: None } => Cursor::Marked(marks.lines()),
            Self::Marked {
                marks,
                shown: Some(shown),
            } => Cursor::Shown {
                marked: shown.intersection(marks.lines()),
                shown,
                counted: (0, 0),
            },
            Self::Passing(lines) => Cursor::Passing(lines),
        }
    }
}

/// Finds lines by their place in the pane. Asked from its start to its end.
enum Cursor<'a> {
    Marked(&'a RoaringTreemap),
    Passing(&'a Matches),
    Shown {
        /// As numbers in the whole log, like `shown`.
        marked: RoaringTreemap,
        shown: &'a Matches,
        /// A number, and how many shown lines are below it.
        counted: (u64, u64),
    },
}

impl Cursor<'_> {
    /// The first line at or after `line`.
    fn first_from(&mut self, line: u64) -> Option<u64> {
        match self {
            Self::Marked(lines) => first_from(lines, line),
            Self::Passing(lines) => lines.first_from(line),
            Self::Shown { marked, shown, .. } => {
                let found = first_from(marked, shown.nth(line)?)?;
                Some(self.place(found))
            }
        }
    }

    /// The last line at or before `line`.
    fn last_to(&mut self, line: u64) -> Option<u64> {
        match self {
            Self::Marked(lines) => last_to(lines, line),
            Self::Passing(lines) => lines.last_to(line),
            Self::Shown { marked, shown, .. } => {
                let found = last_to(marked, shown.nth(line)?)?;
                Some(self.place(found))
            }
        }
    }

    /// The place among the shown lines of the one with this number.
    fn place(&mut self, number: u64) -> u64 {
        let Self::Shown { shown, counted, .. } = self else {
            return number;
        };
        // Counts from the last one on, not from the start each time.
        if number < counted.0 {
            *counted = (0, 0);
        }
        *counted = (number, counted.1 + shown.count_in(counted.0..number));
        counted.1
    }
}

/// A track `height` pixels high for `count` lines, both more than 0.
#[derive(Clone, Copy)]
struct Track {
    count: u64,
    height: f64,
    /// How high the part of a line is, if it is not made higher.
    line_height: f64,
    /// `LEAST`, or all of a track that is lower.
    least: f64,
}

impl Track {
    fn new(count: u64, height: f32) -> Option<Self> {
        let height = f64::from(height);
        (count > 0 && height > 0.).then(|| Self {
            count,
            height,
            line_height: height / count as f64,
            least: LEAST.min(height),
        })
    }

    /// The part of the track for `line`.
    fn part(&self, line: u64) -> Range<f64> {
        let line = line as f64;
        if self.line_height >= self.least {
            return line * self.line_height..(line + 1.) * self.line_height;
        }
        let middle = (line + 0.5) * self.line_height;
        let top = (middle - self.least / 2.).clamp(0., self.height - self.least);
        top..top + self.least
    }

    /// The last line whose part starts at or above `bottom`, where the part
    /// of a line ends.
    fn last_touching(&self, bottom: f64) -> u64 {
        let last = self.count - 1;
        let line = if self.line_height >= self.least {
            bottom / self.line_height + ROUNDING
        } else if bottom >= self.height - self.least {
            return last;
        } else {
            (bottom + self.least / 2.) / self.line_height - 0.5
        };
        (line as u64).min(last)
    }
}

/// The ticks that stand for `lines` in a pane of `count` lines, on a track
/// `height` pixels high: from top to bottom, in pixels below its top. Those of
/// lines whose parts of the track touch are one.
pub fn ticks(lines: Lines<'_>, count: u64, height: f32) -> Vec<Range<f32>> {
    let mut ticks = Vec::new();
    let Some(track) = Track::new(count, height) else {
        return ticks;
    };
    let mut lines = lines.cursor();
    let mut next = lines.first_from(0);
    while let Some(first) = next.filter(|&line| line < count) {
        let mut last = first;
        let mut part = track.part(first);
        let touching = loop {
            let touching = track.last_touching(part.end).max(last);
            match lines.last_to(touching) {
                Some(line) if line > last => {
                    last = line;
                    part.end = track.part(line).end;
                }
                _ => break touching,
            }
        };
        ticks.push(part.start as f32..part.end as f32);
        next = lines.first_from(touching + 1);
    }
    ticks
}

/// The one of `lines`, in a pane of `count` lines, whose middle has the place
/// nearest to `y`, in pixels below the top of a track `height` pixels high. Of
/// two that are as near, the earlier.
pub fn nearest(lines: Lines<'_>, count: u64, height: f32, y: f32) -> Option<u64> {
    let track = Track::new(count, height)?;
    let at = f64::from(y) * count as f64 / track.height;
    let line = (at as u64).min(count - 1);
    let mut lines = lines.cursor();
    let before = lines.last_to(line);
    let after = lines.first_from(line + 1).filter(|&line| line < count);
    let away = |line: u64| (line as f64 + 0.5 - at).abs();
    match (before, after) {
        (Some(before), Some(after)) if away(after) < away(before) => Some(after),
        (before, after) => before.or(after),
    }
}
