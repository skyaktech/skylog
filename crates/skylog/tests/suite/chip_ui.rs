//! What the tests of the specs 23-2, 23-3 and 36 in the modules `chip_*.rs`
//! share: clicks of a series on a chip, and what the panes show once
//! everything is at rest.
//!
//! The window is the `Ui` of `filter_ui.rs`, in place or split.

use std::ops::Range;

use gpui_kit::{
    InputEvent as _, Modifiers, MouseButton, MouseDownEvent, MouseUpEvent, Pixels, Point,
    TestAppContext,
    test::{TestEventExt as _, TestWindowExt as _},
};
use skylog::{
    filter_bar::{CHIP, SWITCH},
    status,
};
use skylog_core::selection::TextPosition;
use tempfile::TempDir;

use crate::files::{temp_dir, write_file};
use crate::filter_ui::{Shown, TABLE, Ui, file, keep_drop, lines_file};
use crate::scan_ui::{Mode, Scans as _, open};
use crate::split_ui::{Pane, Split as _};

/// Frames in a row without a change that count as rest.
const REST: usize = 20;
/// Frames that may pass until then.
const REST_LIMIT: usize = 2_000;
/// Lines of the log of [`thousand`].
pub const LINES: u64 = 1_000;

/// The file of the table of AC-10 of spec M3-2 in `mode`, indexed.
pub async fn table(mode: Mode, cx: &mut TestAppContext) -> (TempDir, Ui) {
    let dir = temp_dir();
    let path = lines_file(&dir, "table.log", &TABLE);
    let mut ui = open(mode, file(&path), cx).await;
    ui.wait_until_indexed("6 lines", &path).await;
    (dir, ui)
}

/// 1,000 lines of `keep_drop_line` in `mode`, indexed.
pub async fn thousand(mode: Mode, cx: &mut TestAppContext) -> (TempDir, Ui) {
    let dir = temp_dir();
    let path = write_file(&dir, "keep.log", &keep_drop(LINES));
    let mut ui = open(mode, file(&path), cx).await;
    ui.wait_until_indexed(&status::lines(LINES), &path).await;
    (dir, ui)
}

/// What a pane shows.
#[derive(Clone, Debug, PartialEq)]
pub struct Look {
    pub pane: Pane,
    pub lines: u64,
    /// The number of each row, and how far below the top of the pane it is.
    pub rows: Vec<(u64, f32)>,
    pub selection: Option<Range<TextPosition>>,
}

/// The panes on screen.
pub fn panes(ui: &mut Ui) -> Vec<Pane> {
    if ui.has_lower() {
        Pane::BOTH.to_vec()
    } else {
        vec![Pane::Upper]
    }
}

/// What every pane on screen shows.
pub fn looks(ui: &mut Ui) -> Vec<Look> {
    panes(ui)
        .into_iter()
        .map(|pane| {
            let rows = ui
                .numbers_in(pane)
                .into_iter()
                .map(|number| {
                    let height = ui.height_in(pane, number).expect("the row is drawn");
                    (number, height)
                })
                .collect();
            Look {
                pane,
                lines: ui.count_in(pane),
                rows,
                selection: ui.selection_in(pane),
            }
        })
        .collect()
}

/// Asserts that the same panes show the same lines, each as far below the top
/// of its pane to 1 px. The pane may be a little higher or lower, so one row
/// at its end may come or go.
#[track_caller]
pub fn assert_lines_as_before(now: &[Look], before: &[Look], when: &str) {
    let on_screen = |looks: &[Look]| looks.iter().map(|look| look.pane).collect::<Vec<_>>();
    assert_eq!(on_screen(now), on_screen(before), "{when}: the panes");
    for (now, before) in now.iter().zip(before) {
        let pane = before.pane;
        assert_eq!(
            now.lines, before.lines,
            "{when}: lines of the {pane:?} pane"
        );
        assert!(
            now.rows.len().abs_diff(before.rows.len()) <= 1,
            "{when}: the {pane:?} pane shows {:?}, not {:?}",
            now.rows,
            before.rows
        );
        for (row, was) in now.rows.iter().zip(&before.rows) {
            assert!(
                row.0 == was.0 && (row.1 - was.1).abs() <= 1.0,
                "{when}: in the {pane:?} pane, line {} is at {} px, where line {} was at {} px",
                row.0,
                row.1,
                was.0,
                was.1
            );
        }
    }
}

/// Asserts that every pane selects what it did.
#[track_caller]
pub fn assert_selections_as_before(now: &[Look], before: &[Look], when: &str) {
    let selections = |looks: &[Look]| {
        looks
            .iter()
            .map(|look| (look.pane, look.selection.clone()))
            .collect::<Vec<_>>()
    };
    assert_eq!(selections(now), selections(before), "{when}: the selection");
}

/// Waits until the numbers of the chips and the lines of the panes change no
/// more.
pub async fn rest(ui: &mut Ui) {
    ui.wait_until_scanned().await;
    let mut last: (Vec<Shown>, Vec<Look>) = (ui.chips(), looks(ui));
    let mut same = 0;
    for _ in 0..REST_LIMIT {
        ui.idle(1).await;
        let now = (ui.chips(), looks(ui));
        if now == last {
            same += 1;
            if same == REST {
                return;
            }
        } else {
            same = 0;
            last = now;
        }
    }
    panic!("the window did not come to rest: {last:?}");
}

/// `clicks` clicks of one series on chip `n`, all at the same place, with a
/// frame after each event and `frames` more frames after each click.
pub async fn series(ui: &mut Ui, n: usize, clicks: usize, frames: usize) {
    let at = ui.read(|window, _| window.within((CHIP, n)).find(SWITCH).bounds().center());
    ui.act(|window, cx| window.pointer_move(at, None, cx));
    for click_count in 1..=clicks {
        ui.act(|window, cx| {
            let down = MouseDownEvent {
                button: MouseButton::Left,
                position: at,
                modifiers: Modifiers::default(),
                click_count,
                first_mouse: false,
            };
            window.dispatch_event(down.to_platform_input(), cx);
        });
        ui.act(|window, cx| {
            let up = MouseUpEvent {
                button: MouseButton::Left,
                position: at,
                modifiers: Modifiers::default(),
                click_count,
            };
            window.dispatch_event(up.to_platform_input(), cx);
        });
        if frames > 0 {
            ui.idle(frames).await;
        }
    }
    ui.settle();
}

/// A click at `at` with this `click_count`, with a frame after each event.
pub fn click(ui: &mut Ui, at: Point<Pixels>, click_count: usize) {
    ui.act(|window, cx| window.pointer_move(at, None, cx));
    ui.act(|window, cx| {
        let down = MouseDownEvent {
            button: MouseButton::Left,
            position: at,
            modifiers: Modifiers::default(),
            click_count,
            first_mouse: false,
        };
        window.dispatch_event(down.to_platform_input(), cx);
    });
    ui.act(|window, cx| {
        let up = MouseUpEvent {
            button: MouseButton::Left,
            position: at,
            modifiers: Modifiers::default(),
            click_count,
        };
        window.dispatch_event(up.to_platform_input(), cx);
    });
}

/// How high chip `n` is. The border of a chip being changed is wider.
pub fn height(ui: &mut Ui, n: usize) -> f32 {
    f32::from(ui.chip_bounds(n).size.height)
}

/// Whether chip `n` has the border of a chip being changed, if one that is
/// not is `plain` px high.
pub fn is_changing(ui: &mut Ui, n: usize, plain: f32) -> bool {
    height(ui, n) > plain + 1.0
}

/// Switches chip `n` on or off with a click, if it is not.
pub fn set_on(ui: &mut Ui, n: usize, on: bool) {
    if ui.chip(n).on != on {
        ui.click_chip(n);
    }
    assert_eq!(ui.chip(n).on, on, "a click did not switch chip {n}");
}

/// Gives the keys to `pane` with a press on the text of a line it shows.
#[track_caller]
pub fn press_in(ui: &mut Ui, pane: Pane) {
    let number = ui.numbers_in(pane)[3];
    ui.click_text_in(pane, number, 2);
    assert!(
        ui.focused(pane),
        "a press gave no keys to the {pane:?} pane"
    );
}
