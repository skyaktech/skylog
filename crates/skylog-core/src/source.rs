//! Where lines come from.

use std::fmt::Write as _;
use std::ops::Range;

use crate::columns;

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
