//! What the tests of spec M3-5 in the modules `match_*.rs` share: the colors
//! of the rows of a pane, column by column, which chip each color is, and
//! the strips.
//!
//! The window is the `Ui` of `filter_ui.rs`, in place or split. Colors are
//! compared by column, for the columns on screen: ranges that touch may be
//! one `Highlighted` or two.

use std::{collections::BTreeMap, ops::Range};

use gpui_kit::{Bounds, Hsla, Pixels, TestAppContext, px};
use skylog::log_view::{Frame, LogView, Row};
use skylog_core::filter::{Case, Pattern};
use tempfile::TempDir;

use crate::filter_ui::{Chip, TABLE, Ui};
use crate::split_ui::{Pane, Split as _, split_file};

/// Between line numbers and text, as in `log_view.rs`.
pub const GUTTER_PADDING: f32 = 10.0;
/// How wide a strip is.
pub const STRIP_WIDTH: f32 = 3.0;

/// Runs of columns of one row with the same color: columns and color.
pub type Runs = Vec<(Range<u64>, Hsla)>;
/// Columns of one row with the same chip, and the chip.
pub type ChipRun = (Range<u64>, usize);
/// Runs of columns of one row with the same chip.
pub type ChipRuns = Vec<ChipRun>;
/// A line number and the runs of its row, as a test expects them.
pub type Expected<'a> = (u64, &'a [ChipRun]);

/// The bytes of the file of the table of AC-10 of spec M3-2.
pub fn table_bytes() -> Vec<u8> {
    TABLE
        .iter()
        .flat_map(|line| format!("{line}\n").into_bytes())
        .collect()
}

/// A split window on the file of the table, indexed, without chips.
pub async fn split_table(cx: &mut TestAppContext) -> (TempDir, Ui) {
    split_file("table.log", &table_bytes(), 6, cx).await
}

/// The pattern a chip looks for.
pub fn pattern_of(chip: &Chip) -> Pattern {
    let case = if chip.case {
        Case::Sensitive
    } else {
        Case::Insensitive
    };
    if chip.regex {
        Pattern::regex(&chip.text, case).expect("a valid regex")
    } else {
        Pattern::text(&chip.text, case).expect("a valid text")
    }
}

/// The number on screen of a row.
pub fn number_of(row: &Row) -> u64 {
    let text = row.number.text.trim();
    text.parse()
        .unwrap_or_else(|_| panic!("the row number {text:?} is not a number"))
}

/// The columns at least partly in the text area of the last frame.
pub fn visible_columns(view: &LogView) -> Range<u64> {
    let frame = view.frame().expect("no frame yet");
    let width = f32::from(frame.column_width);
    let first = view.column_position();
    let count = ((first.offset + f32::from(frame.text.size.width)) / width).ceil() as u64;
    first.column..first.column + count
}

/// Where column `column` starts on screen.
pub fn left_of(view: &LogView, column: u64) -> Pixels {
    let frame = view.frame().expect("no frame yet");
    let first = view.column_position();
    let columns = (i128::from(column) - i128::from(first.column)) as f32;
    frame.text.left() + px(columns * f32::from(frame.column_width) - first.offset)
}

/// The color of each column of `visible` in a row, or none. Checks that the
/// highlights of the row do not overlap.
pub fn column_colors(row: &Row, visible: &Range<u64>) -> Vec<Option<Hsla>> {
    let mut colors = vec![None; (visible.end - visible.start) as usize];
    let mut covered: Vec<Range<u64>> = Vec::new();
    for highlighted in &row.highlights {
        let columns = &highlighted.columns;
        assert!(
            columns.start < columns.end,
            "an empty Highlighted {columns:?} in the row of line {}",
            row.line
        );
        for other in &covered {
            assert!(
                columns.end <= other.start || other.end <= columns.start,
                "the highlights {other:?} and {columns:?} of the row of line {} overlap",
                row.line
            );
        }
        covered.push(columns.clone());
        for column in columns.start.max(visible.start)..columns.end.min(visible.end) {
            colors[(column - visible.start) as usize] = Some(highlighted.color);
        }
    }
    colors
}

/// Runs of equal values, by column, from column `first` on.
pub fn runs_of<T: Copy + PartialEq>(first: u64, values: &[Option<T>]) -> Vec<(Range<u64>, T)> {
    let mut runs: Vec<(Range<u64>, T)> = Vec::new();
    for (offset, value) in values.iter().enumerate() {
        let column = first + offset as u64;
        let Some(value) = *value else { continue };
        match runs.last_mut() {
            Some((range, last)) if range.end == column && *last == value => range.end += 1,
            _ => runs.push((column..column + 1, value)),
        }
    }
    runs
}

/// The colors of a row on screen.
pub fn runs(row: &Row, visible: &Range<u64>) -> Runs {
    runs_of(visible.start, &column_colors(row, visible))
}

/// Number on screen and colors of each row of the last frame.
pub fn painted(view: &LogView) -> Vec<(u64, Runs)> {
    let visible = visible_columns(view);
    let frame = view.frame().expect("no frame yet");
    frame
        .rows
        .iter()
        .map(|row| (number_of(row), runs(row, &visible)))
        .collect()
}

/// Whether `color` has the hue, saturation and lightness of `chip`.
pub fn is_chip_color(color: Hsla, chip: Hsla) -> bool {
    (color.h - chip.h).abs() <= 1e-4
        && (color.s - chip.s).abs() <= 1e-4
        && (color.l - chip.l).abs() <= 1e-4
}

/// Which of the chips with the colors `chips` has the color `color`. Checks
/// its opacity too.
#[track_caller]
pub fn which_chip(color: Hsla, chips: &[Hsla]) -> usize {
    assert!(
        color.a > 0.0 && color.a < 1.0,
        "the opacity of {color:?} is not above 0 and below 1"
    );
    let found: Vec<usize> = (0..chips.len())
        .filter(|&n| is_chip_color(color, chips[n]))
        .collect();
    assert_eq!(
        found.len(),
        1,
        "the color {color:?} is not that of exactly one of the chips {chips:?}"
    );
    found[0]
}

/// The runs of each row by chip, for the rows with any color.
pub fn by_chip(painted: &[(u64, Runs)], chips: &[Hsla]) -> BTreeMap<u64, ChipRuns> {
    painted
        .iter()
        .filter(|(_, runs)| !runs.is_empty())
        .map(|(number, runs)| {
            let mut chip_runs: ChipRuns = Vec::new();
            for (range, color) in runs {
                let chip = which_chip(*color, chips);
                match chip_runs.last_mut() {
                    Some((last, last_chip)) if last.end == range.start && *last_chip == chip => {
                        last.end = range.end;
                    }
                    _ => chip_runs.push((range.clone(), chip)),
                }
            }
            (*number, chip_runs)
        })
        .collect()
}

/// The runs by chip that `patterns` give in a line of ASCII, in the columns
/// `visible`: the later pattern lies over the earlier one.
pub fn expected_runs(text: &str, patterns: &[Pattern], visible: &Range<u64>) -> ChipRuns {
    assert!(text.is_ascii(), "not ASCII: {text:?}");
    let mut chips = vec![None; (visible.end - visible.start) as usize];
    for (n, pattern) in patterns.iter().enumerate() {
        for range in pattern.find(text.as_bytes()) {
            for column in
                (range.start as u64).max(visible.start)..(range.end as u64).min(visible.end)
            {
                chips[(column - visible.start) as usize] = Some(n);
            }
        }
    }
    runs_of(visible.start, &chips)
}

/// The rows of the last frame with any color, by chip, as `expected_runs`
/// gives them for the text of each line: `line(number)` is the text of the
/// line numbered `number`.
pub fn expected_rows(
    view: &LogView,
    patterns: &[Pattern],
    line: impl Fn(u64) -> Option<String>,
) -> BTreeMap<u64, ChipRuns> {
    let visible = visible_columns(view);
    let frame = view.frame().expect("no frame yet");
    frame
        .rows
        .iter()
        .filter_map(|row| {
            let number = number_of(row);
            let text = line(number)?;
            let runs = expected_runs(&text, patterns, &visible);
            (!runs.is_empty()).then_some((number, runs))
        })
        .collect()
}

/// A map from what the tests give.
pub fn rows(expected: &[Expected<'_>]) -> BTreeMap<u64, ChipRuns> {
    expected
        .iter()
        .map(|(number, runs)| (*number, runs.to_vec()))
        .collect()
}

/// Strip, top and height of each row of the last frame, with its number.
pub fn strips(frame: &Frame) -> Vec<(u64, Option<Bounds<Pixels>>)> {
    frame
        .rows
        .iter()
        .map(|row| (number_of(row), row.strip))
        .collect()
}

/// What the tests of spec M3-5 read from the window.
pub trait Colors {
    /// The colors of all chips, in the order of the bar.
    fn chip_colors(&mut self) -> Vec<Hsla>;
    fn painted_in(&mut self, pane: Pane) -> Vec<(u64, Runs)>;
    /// The rows of `pane` with any color, by chip.
    fn colored_in(&mut self, pane: Pane) -> BTreeMap<u64, ChipRuns>;
    /// Asserts that the rows numbered as in `expected` are drawn in `pane`,
    /// colored as it says, and that no other row has a color.
    fn assert_colored(&mut self, pane: Pane, expected: &[Expected<'_>], what: &str);
    /// Asserts that every row of `pane` is colored as the chips give for its
    /// text: `line(number)` is the text of the line numbered `number`.
    /// Gives how many rows have a color.
    fn assert_rows_follow(
        &mut self,
        pane: Pane,
        chips: &[Chip],
        line: impl Fn(u64) -> Option<String>,
        what: &str,
    ) -> usize;
    /// Whether some row of `pane` has a `Highlighted`.
    fn any_highlight_in(&mut self, pane: Pane) -> bool;
    /// The strip of each row of `pane`, with its number.
    fn strips_in(&mut self, pane: Pane) -> Vec<(u64, Option<Bounds<Pixels>>)>;
    /// The numbers of the rows of `pane` that have a strip.
    fn striped_in(&mut self, pane: Pane) -> Vec<u64>;
}

impl Colors for Ui {
    fn chip_colors(&mut self) -> Vec<Hsla> {
        let count = self.chip_count();
        (0..count)
            .map(|n| {
                self.chip_color(n)
                    .unwrap_or_else(|| panic!("chip {n} has no color"))
            })
            .collect()
    }

    fn painted_in(&mut self, pane: Pane) -> Vec<(u64, Runs)> {
        let view = self.pane(pane);
        self.read(|_, cx| painted(view.read(cx)))
    }

    fn colored_in(&mut self, pane: Pane) -> BTreeMap<u64, ChipRuns> {
        let chips = self.chip_colors();
        let painted = self.painted_in(pane);
        by_chip(&painted, &chips)
    }

    #[track_caller]
    fn assert_colored(&mut self, pane: Pane, expected: &[Expected<'_>], what: &str) {
        let numbers = self.numbers_in(pane);
        for (number, _) in expected {
            assert!(
                numbers.contains(number),
                "{what}: line {number} is not drawn in the {pane:?} pane, only {numbers:?}"
            );
        }
        assert_eq!(
            self.colored_in(pane),
            rows(expected),
            "{what}: the colored rows of the {pane:?} pane"
        );
    }

    #[track_caller]
    fn assert_rows_follow(
        &mut self,
        pane: Pane,
        chips: &[Chip],
        line: impl Fn(u64) -> Option<String>,
        what: &str,
    ) -> usize {
        let patterns: Vec<Pattern> = chips.iter().map(pattern_of).collect();
        let view = self.pane(pane);
        let expected = self.read(|_, cx| expected_rows(view.read(cx), &patterns, line));
        assert_eq!(
            self.colored_in(pane),
            expected,
            "{what}: the colored rows of the {pane:?} pane"
        );
        expected.len()
    }

    fn any_highlight_in(&mut self, pane: Pane) -> bool {
        let view = self.pane(pane);
        self.read(|_, cx| {
            view.read(cx)
                .frame()
                .expect("no frame yet")
                .rows
                .iter()
                .any(|row| !row.highlights.is_empty())
        })
    }

    fn strips_in(&mut self, pane: Pane) -> Vec<(u64, Option<Bounds<Pixels>>)> {
        let view = self.pane(pane);
        self.read(|_, cx| strips(view.read(cx).frame().expect("no frame yet")))
    }

    fn striped_in(&mut self, pane: Pane) -> Vec<u64> {
        self.strips_in(pane)
            .into_iter()
            .filter(|(_, strip)| strip.is_some())
            .map(|(number, _)| number)
            .collect()
    }
}
