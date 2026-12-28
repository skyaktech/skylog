//! What the tests of spec M6-1 in the modules `marks_*.rs` share: the margin
//! at the left of the line numbers, the dots in it, presses there, and the
//! lines that are marked.
//!
//! The window is the `Ui` of `filter_ui.rs`, in place or split. Lines have
//! the numbers on screen, counted from 1. Only `MainView::is_marked` counts
//! from 0.

use std::{cell::Cell, rc::Rc};

use gpui_kit::{
    AppContext as _, Bounds, Modifiers, Pixels, Point, TestAppContext, point, px,
    test::TestEventExt as _,
};
use skylog_core::selection::TextPosition;
use tempfile::TempDir;

use crate::chip_ui::{panes, table};
use crate::filter_ui::{Chip, Ui};
use crate::find_ui::Find as _;
use crate::match_ui::{GUTTER_PADDING, number_of};
use crate::scan_ui::Mode;
use crate::split_ui::{Pane, Split as _};

pub const MENU: &str = "Marks";
pub const TOGGLE: &str = "Toggle Mark";
pub const NEXT: &str = "Next Mark";
pub const PREVIOUS: &str = "Previous Mark";
pub const CLEAR: &str = "Clear All Marks";
/// The keys of the first three items.
pub const TOGGLE_KEY: &str = "secondary-d";
pub const NEXT_KEY: &str = "secondary-]";
pub const PREVIOUS_KEY: &str = "secondary-[";

/// How wide the margin is.
pub const MARGIN: f32 = 16.0;
/// How wide and how high a dot is.
const DOT: f32 = 8.0;
/// How far bounds may be from what a test computes.
const TOLERANCE: f32 = 0.5;
/// Frames a test watches a window at rest.
const WATCH: usize = 30;

/// A row, as far as marks are concerned.
#[derive(Clone, Debug, PartialEq)]
pub struct MarginRow {
    pub number: u64,
    pub top: f32,
    pub line_height: f32,
    /// The left edge of the line number.
    pub number_left: f32,
    pub mark: Option<Bounds<Pixels>>,
    pub strip: Option<Bounds<Pixels>>,
}

#[track_caller]
pub fn assert_near(found: impl Into<f32>, expected: f32, what: &str) {
    let found = found.into();
    assert!(
        (found - expected).abs() <= TOLERANCE,
        "{what}: {found}, not {expected}"
    );
}

/// The file of the table in split mode, with the chip include `disk`, which
/// shows lines 2 and 5 below. The keys are in the upper pane.
pub async fn split_disk(cx: &mut TestAppContext) -> (TempDir, Ui) {
    let (dir, mut ui) = table(Mode::Split, cx).await;
    ui.add(&Chip::include("disk"));
    ui.press("escape");
    ui.wait_for_lower_count(2).await;
    ui.wait_for_log_focus().await;
    (dir, ui)
}

/// The same in place: lines 2 and 5 are all that is shown.
pub async fn in_place_disk(cx: &mut TestAppContext) -> (TempDir, Ui) {
    let (dir, mut ui) = table(Mode::InPlace, cx).await;
    ui.add(&Chip::include("disk"));
    ui.press("escape");
    ui.wait_for_shown(&[2, 5]).await;
    ui.wait_for_log_focus().await;
    (dir, ui)
}

/// What the tests of spec M6-1 do and read.
pub trait Marks {
    /// `MainView::mark_count`, without drawing a frame.
    fn mark_count(&mut self) -> u64;
    /// `MainView::is_marked` for the line numbered `number`, without drawing
    /// a frame.
    fn is_marked(&mut self, number: u64) -> bool;
    fn margin_in(&mut self, pane: Pane) -> Bounds<Pixels>;
    fn margin_rows(&mut self, pane: Pane) -> Vec<MarginRow>;
    /// The numbers of the rows with a dot.
    fn dots_in(&mut self, pane: Pane) -> Vec<u64>;
    /// Where a test presses in the margin: the middle of the dot, or where
    /// that would be.
    fn in_margin(&mut self, pane: Pane, number: u64) -> Point<Pixels>;
    /// The left edge of column 0 of the row, with the pane at column 0.
    fn at_line_start(&mut self, pane: Pane, number: u64) -> Point<Pixels>;
    /// A click in the margin.
    fn press_margin(&mut self, pane: Pane, number: u64);
    /// Scrolls the pane to near the line, and marks it with a click in the
    /// margin.
    fn mark_at(&mut self, pane: Pane, number: u64);
    fn shift_click(&mut self, at: Point<Pixels>);
    /// Gives the keys to the pane with its key, which selects nothing.
    fn keys_to(&mut self, pane: Pane);
    /// Asserts that exactly these lines of the log are marked, and that each
    /// pane on screen has dots in their rows and in no other.
    fn assert_marked(&mut self, numbers: &[u64], when: &str);
    /// The number of the line that is selected as a whole line, alone.
    fn whole_line_in(&mut self, pane: Pane) -> Option<u64>;
    /// Asserts that the pane went to the line as `Go to Line` does.
    fn assert_at_mark(&mut self, pane: Pane, number: u64, when: &str);
    /// Asserts that the window asks for no frame and changes nothing by
    /// itself.
    fn assert_draws_no_more(&mut self, when: &str);
}

impl Marks for Ui {
    fn mark_count(&mut self) -> u64 {
        let main = self.main.clone();
        self.cx.read(|cx| main.read(cx).mark_count())
    }

    fn is_marked(&mut self, number: u64) -> bool {
        let main = self.main.clone();
        self.cx.read(|cx| main.read(cx).is_marked(number - 1))
    }

    fn margin_in(&mut self, pane: Pane) -> Bounds<Pixels> {
        let view = self.pane(pane);
        self.read(|_, cx| view.read(cx).frame().expect("no frame yet").marks)
    }

    fn margin_rows(&mut self, pane: Pane) -> Vec<MarginRow> {
        let view = self.pane(pane);
        self.read(|_, cx| {
            let view = view.read(cx);
            let line_height = view.viewport().line_height;
            let frame = view.frame().expect("no frame yet");
            let numbers_right = frame.text.left() - px(GUTTER_PADDING);
            frame
                .rows
                .iter()
                .map(|row| MarginRow {
                    number: number_of(row),
                    top: row.top.into(),
                    line_height,
                    number_left: (numbers_right - row.number.width()).into(),
                    mark: row.mark,
                    strip: row.strip,
                })
                .collect()
        })
    }

    fn dots_in(&mut self, pane: Pane) -> Vec<u64> {
        self.margin_rows(pane)
            .into_iter()
            .filter(|row| row.mark.is_some())
            .map(|row| row.number)
            .collect()
    }

    #[track_caller]
    fn in_margin(&mut self, pane: Pane, number: u64) -> Point<Pixels> {
        let margin = self.margin_in(pane);
        let rows = self.margin_rows(pane);
        let row = rows
            .iter()
            .find(|row| row.number == number)
            .unwrap_or_else(|| panic!("line {number} is not drawn in the {pane:?} pane"));
        match row.mark {
            Some(mark) => mark.center(),
            None => point(margin.center().x, px(row.top + row.line_height / 2.0)),
        }
    }

    #[track_caller]
    fn at_line_start(&mut self, pane: Pane, number: u64) -> Point<Pixels> {
        let y = self.on_text_in(pane, number, 0).y;
        point(px(self.text_left_in(pane) + 1.0), y)
    }

    #[track_caller]
    fn press_margin(&mut self, pane: Pane, number: u64) {
        let at = self.in_margin(pane, number);
        self.click_at(at, 1, Modifiers::default());
    }

    #[track_caller]
    fn mark_at(&mut self, pane: Pane, number: u64) {
        assert!(!self.is_marked(number), "line {number} is marked already");
        self.scroll_in(pane, (number - 1).saturating_sub(3), 0.0);
        self.press_margin(pane, number);
        assert!(self.is_marked(number), "line {number} was not marked");
    }

    fn shift_click(&mut self, at: Point<Pixels>) {
        let shift = Modifiers {
            shift: true,
            ..Modifiers::default()
        };
        self.click_at(at, 1, shift);
    }

    #[track_caller]
    fn keys_to(&mut self, pane: Pane) {
        self.press(match pane {
            Pane::Upper => "secondary-alt-up",
            Pane::Lower => "secondary-alt-down",
        });
        assert!(self.focused(pane), "the {pane:?} pane has no keys");
    }

    #[track_caller]
    fn assert_marked(&mut self, numbers: &[u64], when: &str) {
        assert_eq!(
            self.mark_count(),
            numbers.len() as u64,
            "{when}: the number of marks"
        );
        for &number in numbers {
            assert!(self.is_marked(number), "{when}: line {number} has no mark");
        }
        for pane in panes(self) {
            let shown = self.numbers_in(pane);
            let expected: Vec<u64> = shown
                .iter()
                .copied()
                .filter(|number| numbers.contains(number))
                .collect();
            assert_eq!(
                self.dots_in(pane),
                expected,
                "{when}: the dots in the {pane:?} pane"
            );
            for number in shown {
                assert_eq!(
                    self.is_marked(number),
                    numbers.contains(&number),
                    "{when}: whether line {number} is marked"
                );
            }
        }
    }

    fn whole_line_in(&mut self, pane: Pane) -> Option<u64> {
        let selection = self.selection_in(pane)?;
        let line = selection.start.line;
        if selection != TextPosition::whole_line(line) {
            return None;
        }
        let view = self.pane(pane);
        Some(self.read(|_, cx| view.read(cx).source().number(line) + 1))
    }

    #[track_caller]
    fn assert_at_mark(&mut self, pane: Pane, number: u64, when: &str) {
        assert_eq!(
            self.whole_line_in(pane),
            Some(number),
            "{when}: the line selected in the {pane:?} pane"
        );
        self.assert_went_to(pane, number, when);
    }

    #[track_caller]
    fn assert_draws_no_more(&mut self, when: &str) {
        self.settle();
        let before = (self.status(), self.states());
        // Reading drew frames of its own.
        self.settle();
        let notified = Rc::new(Cell::new(0));
        let main = self.main.clone();
        let views = [self.log(), self.lower()];
        let watched: Vec<_> = self.cx.update(|cx| {
            let count = Rc::clone(&notified);
            let of_main = cx.observe(&main, move |_, _| count.set(count.get() + 1));
            views
                .into_iter()
                .flatten()
                .map(|view| {
                    let count = Rc::clone(&notified);
                    cx.observe(&view, move |_, _| count.set(count.get() + 1))
                })
                .chain([of_main])
                .collect()
        });
        // A callback of the frames drawn above may be left.
        self.cx.run_until_parked();
        next_frame(self);
        self.cx.run_until_parked();
        notified.set(0);
        for frame in 0..WATCH {
            self.cx.run_until_parked();
            let asked = next_frame(self);
            assert_eq!(asked, 0, "{when}: a frame was asked for in frame {frame}");
            assert_eq!(notified.get(), 0, "{when}: drawn again in frame {frame}");
        }
        drop(watched);
        assert_eq!((self.status(), self.states()), before, "{when}: later");
    }
}

/// Runs what waits for the next frame, and tells how much that was.
fn next_frame(ui: &mut Ui) -> usize {
    ui.cx
        .update_window(ui.window, |_, window, cx| window.simulate_next_frame(cx))
        .expect("the window is open")
}

/// Asserts that each dot of the pane is a circle of 8 pixels in the middle of
/// the margin and of the height of its row. Gives the numbers of the rows.
#[track_caller]
pub fn assert_dots(ui: &mut Ui, pane: Pane, when: &str) -> Vec<u64> {
    let margin = ui.margin_in(pane);
    ui.margin_rows(pane)
        .into_iter()
        .filter_map(|row| {
            let mark = row.mark?;
            let what = |what: &str| format!("{when}: {what} of the dot of line {}", row.number);
            assert_near(mark.size.width, DOT, &what("the width"));
            assert_near(mark.size.height, DOT, &what("the height"));
            let middle = f32::from(margin.center().x);
            assert_near(mark.center().x, middle, &what("the middle, sideways,"));
            let middle = row.top + row.line_height / 2.0;
            assert_near(mark.center().y, middle, &what("the middle, in height,"));
            Some(row.number)
        })
        .collect()
}

/// Drags with the left button from the first of `path` to its last point,
/// with a frame at each.
pub fn drag_along(ui: &mut Ui, path: &[Point<Pixels>]) {
    use gpui_kit::MouseButton::Left;
    let (from, to) = (path[0], path[path.len() - 1]);
    ui.act(|window, cx| window.pointer_move(from, None, cx));
    ui.act(|window, cx| window.pointer_down(from, Left, cx));
    for &at in &path[1..] {
        ui.act(|window, cx| window.pointer_move(at, Some(Left), cx));
    }
    ui.act(|window, cx| window.pointer_up(to, Left, cx));
    ui.act(|_, _| {});
}
