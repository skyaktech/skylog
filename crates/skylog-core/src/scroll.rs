//! Scroll math for logs of any length.
//!
//! A position is a line number plus a few pixels, never a distance from the top
//! of the file. A billion lines are about 2 * 10^10 pixels tall, and an `f32`
//! holds whole pixels only up to 1.7 * 10^7, so a total would jump or stall.

use std::ops::Range;

/// What is at the top edge of the view.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ScrollPosition {
    /// The first line that is at least partly visible, counted from 0.
    pub line: u64,
    /// How many pixels of that line are hidden above the edge. Less than the
    /// line's height.
    pub offset: f32,
}

impl ScrollPosition {
    pub const TOP: Self = Self {
        line: 0,
        offset: 0.0,
    };
}

/// What is at the left edge of the text.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ColumnPosition {
    pub column: u64,
    /// How many pixels of that column are hidden to the left of the edge.
    /// Less than its width.
    pub offset: f32,
}

/// The log's length and the size of the window onto it. Every new position
/// comes from here, so a position is always in range.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Viewport {
    pub line_count: u64,
    /// Height of one line in pixels. Greater than 0.
    pub line_height: f32,
    /// Height of the visible area in pixels.
    pub height: f32,
}

/// The draggable part of a scrollbar, in pixels from the start of its track.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Thumb {
    pub start: f32,
    pub length: f32,
}

impl Viewport {
    /// The position where the last line touches the bottom edge, or the top if
    /// the whole log fits.
    pub fn end(&self) -> ScrollPosition {
        let line_height = f64::from(self.line_height);
        let height = f64::from(self.height);
        if self.line_count as f64 * line_height <= height {
            return ScrollPosition::TOP;
        }
        let lines = (height / line_height).ceil();
        self.normalized(
            i128::from(self.line_count) - lines as i128,
            lines * line_height - height,
        )
    }

    /// The nearest valid position, for when the log or the window changed size.
    pub fn clamp(&self, position: ScrollPosition) -> ScrollPosition {
        self.scroll_by(position, 0.0)
    }

    /// Moves by pixels. Positive goes toward the end of the log.
    pub fn scroll_by(&self, position: ScrollPosition, pixels: f32) -> ScrollPosition {
        let pixels = if pixels.is_finite() { pixels } else { 0.0 };
        let offset = f64::from(position.offset) + f64::from(pixels);
        let lines = (offset / f64::from(self.line_height)).floor();
        self.limited(self.normalized(
            i128::from(position.line).saturating_add(lines as i128),
            offset - lines * f64::from(self.line_height),
        ))
    }

    /// Moves by whole lines, keeping the pixel offset.
    pub fn scroll_by_lines(&self, position: ScrollPosition, lines: i64) -> ScrollPosition {
        self.limited(self.normalized(
            i128::from(position.line) + i128::from(lines),
            f64::from(position.offset),
        ))
    }

    /// Moves by screens. One line of the old screen stays visible.
    pub fn scroll_by_pages(&self, position: ScrollPosition, pages: i64) -> ScrollPosition {
        let full_lines = (self.height / self.line_height).floor() as i64;
        self.scroll_by_lines(
            position,
            pages.saturating_mul(full_lines.saturating_sub(1).max(1)),
        )
    }

    /// The lines that are at least partly visible.
    pub fn visible_lines(&self, position: ScrollPosition) -> Range<u64> {
        let bottom = f64::from(position.offset) + f64::from(self.height);
        let lines = (bottom / f64::from(self.line_height)).ceil() as u64;
        let end = position.line.saturating_add(lines).min(self.line_count);
        position.line.min(end)..end
    }

    /// The scrollbar thumb for a track of `track` pixels, or `None` if the
    /// whole log fits. The thumb is never shorter than `min_length`, so that it
    /// can still be grabbed.
    pub fn thumb(&self, position: ScrollPosition, track: f32, min_length: f32) -> Option<Thumb> {
        let end = self.lines(self.end());
        if end == 0.0 || track <= 0.0 {
            return None;
        }
        let visible = f64::from(self.height) / f64::from(self.line_height);
        let share = visible / self.line_count as f64;
        let length = ((f64::from(track) * share) as f32)
            .max(min_length)
            .min(track);
        let fraction = (self.lines(position) / end).min(1.0);
        Some(Thumb {
            start: (f64::from(track - length) * fraction) as f32,
            length,
        })
    }

    /// The position that puts a thumb of `length` pixels at `start`. The
    /// reverse of [`Viewport::thumb`].
    pub fn position_for_thumb(&self, start: f32, length: f32, track: f32) -> ScrollPosition {
        let room = track - length;
        if room <= 0.0 || start <= 0.0 {
            return ScrollPosition::TOP;
        }
        if start >= room {
            return self.end();
        }
        let lines = self.lines(self.end()) * (f64::from(start) / f64::from(room));
        self.limited(self.normalized(
            lines.floor() as i128,
            lines.fract() * f64::from(self.line_height),
        ))
    }

    /// A position as a number of lines. An `f64` is exact enough here: at a
    /// billion lines it still resolves a millionth of a line.
    fn lines(&self, position: ScrollPosition) -> f64 {
        position.line as f64 + f64::from(position.offset) / f64::from(self.line_height)
    }

    /// Builds a position, with everything above the first line becoming the top.
    /// Rounding to `f32` can push an offset up to a full line; carry it over.
    /// The line may be the last an `i128` can count.
    fn normalized(&self, line: i128, offset: f64) -> ScrollPosition {
        let offset = offset as f32;
        let (line, offset) = if offset >= self.line_height {
            (line.saturating_add(1), 0.0)
        } else {
            (line, offset.max(0.0))
        };
        match u64::try_from(line) {
            Ok(line) => ScrollPosition { line, offset },
            Err(_) if line < 0 => ScrollPosition::TOP,
            Err(_) => ScrollPosition {
                line: u64::MAX,
                offset: 0.0,
            },
        }
    }

    fn limited(&self, position: ScrollPosition) -> ScrollPosition {
        let end = self.end();
        if (position.line, position.offset) > (end.line, end.offset) {
            end
        } else {
            position
        }
    }
}
