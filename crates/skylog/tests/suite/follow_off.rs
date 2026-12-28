//! What switches `Follow` off, and what does not. Spec M5-3, AC-19 and
//! AC-20.
//!
//! The logs have lines of `keep_drop_line` or `wide_line`, and the chip
//! `keep` is on. A log here always ends with a line that passes, so that the
//! last line of both panes is the same.

use std::time::Duration;

use gpui_kit::{MouseButton, TestAppContext, point, px, test::TestEventExt as _};

use crate::filter_ui::{Chip, Ui, keep_drop, keep_drop_line};
use crate::find_ui::{Find as _, NOT_FOUND};
use crate::follow_ui::{
    FOLLOW_KEY, Log, MODES, Writer, assert_at_ends, assert_follow, assert_stays_at_ends,
    filtered_pane, follow, init, on, wait_until_shown, watched, window_on,
};
use crate::scan_ui::Mode;
use crate::split_ui::{Pane, Split as _, wide, wide_line};

fn chips() -> [Chip; 1] {
    [Chip::include("keep")]
}

/// Appends `count` lines, a multiple of 3, and waits for them.
async fn grow(ui: &mut Ui, log: &mut Log, count: u64, line: fn(u64) -> String) {
    assert!(count.is_multiple_of(3), "the last line would not pass");
    let lines = ui.left_status();
    let lines: u64 = lines
        .rsplit(' ')
        .nth(1)
        .and_then(|number| number.replace(',', "").parse().ok())
        .unwrap_or_else(|| panic!("no lines in '{lines}'"));
    let added: String = (lines..lines + count)
        .map(|index| format!("{}\n", line(index)))
        .collect();
    log.append(&added);
    wait_until_shown(ui, &log.path, &on(&chips())).await;
}

// AC-19

/// Gives the keys to the pane, which moves nothing.
#[track_caller]
fn keys_to(ui: &mut Ui, pane: Pane) {
    if !ui.focused(pane) {
        ui.press(match pane {
            Pane::Upper => "secondary-alt-up",
            Pane::Lower => "secondary-alt-down",
        });
    }
    assert!(ui.focused(pane), "the {pane:?} pane has no keys");
}

/// Asserts that `Follow` went off, that `pane` is away from its end, and
/// that lines that come move nothing.
async fn assert_went_off(ui: &mut Ui, log: &mut Log, pane: Pane, when: &str) {
    ui.idle(2).await;
    assert_follow(ui, false, when);
    assert_ne!(
        ui.position_in(pane),
        ui.end_in(pane),
        "{when}: did not move"
    );
    let states = ui.states();
    grow(ui, log, 102, keep_drop_line).await;
    ui.assert_states_stay(&states, &format!("{when}, and lines came"))
        .await;
    assert_follow(ui, false, &format!("{when}, and lines came"));
}

/// Switches `Follow` on, moves `pane` with `act`, and asserts that this
/// switches it off and leaves the other pane alone.
async fn assert_leaves(
    ui: &mut Ui,
    log: &mut Log,
    pane: Pane,
    when: &str,
    act: impl AsyncFnOnce(&mut Ui),
) {
    let when = format!("{when} in the {pane:?} pane");
    follow(ui);
    let other = pane.other();
    let before = ui.has_lower().then(|| ui.position_in(other));
    act(ui).await;
    let after = ui.has_lower().then(|| ui.position_in(other));
    assert_eq!(after, before, "{when}: the other pane");
    assert_went_off(ui, log, pane, &when).await;
}

#[gpui_kit::test]
async fn ac19_scrolling_a_pane_up(cx: &mut TestAppContext) {
    init(cx);
    for mode in MODES {
        let mut log = Log::new("keep.log", &keep_drop(1_000));
        let mut ui = window_on(mode, &log.path, &chips(), cx).await;
        let panes = match mode {
            Mode::Split => &Pane::BOTH[..],
            Mode::InPlace => &[Pane::Upper],
        };
        for &pane in panes {
            assert_leaves(&mut ui, &mut log, pane, "the wheel", async |ui| {
                ui.wheel_in(pane, 0.0, 40.0);
            })
            .await;
            for key in ["up", "pageup", "home", "secondary-up"] {
                assert_leaves(&mut ui, &mut log, pane, key, async |ui| {
                    if mode == Mode::Split {
                        keys_to(ui, pane);
                    }
                    ui.press(key);
                })
                .await;
            }
            assert_leaves(&mut ui, &mut log, pane, "the scrollbar", async |ui| {
                let view = ui.pane(pane);
                let (thumb, track) = ui.read(|_, cx| {
                    let frame = view.read(cx).frame().expect("no frame yet");
                    (frame.thumb.expect("no thumb"), frame.track)
                });
                ui.drag(thumb.center(), point(thumb.center().x, track.center().y));
            })
            .await;
        }
    }
}

/// The pointer is held above the rows, and the pane scrolls up on its own.
#[gpui_kit::test]
async fn ac19_a_drag_of_a_selection_over_the_top(cx: &mut TestAppContext) {
    init(cx);
    for mode in MODES {
        let mut log = Log::new("keep.log", &keep_drop(1_000));
        let mut ui = window_on(mode, &log.path, &chips(), cx).await;
        let pane = filtered_pane(mode);
        assert_leaves(
            &mut ui,
            &mut log,
            pane,
            "a drag of a selection",
            async |ui| {
                // The last line, so that the press moves no pane.
                let last = *ui.numbers_in(pane).last().expect("rows");
                let from = ui.on_text_in(pane, last, 2);
                let to = point(from.x, ui.frame_bounds(pane).top() - px(30.));
                ui.act(|window, cx| window.pointer_move(from, None, cx));
                ui.act(|window, cx| window.pointer_down(from, MouseButton::Left, cx));
                assert_at_ends(ui, "the press");
                ui.act(|window, cx| window.pointer_move(to, Some(MouseButton::Left), cx));
                ui.idle(20).await;
                ui.act(|window, cx| window.pointer_up(to, MouseButton::Left, cx));
            },
        )
        .await;
    }
}

#[gpui_kit::test]
async fn ac19_go_to_line(cx: &mut TestAppContext) {
    init(cx);
    for mode in MODES {
        let mut log = Log::new("keep.log", &keep_drop(1_000));
        let mut ui = window_on(mode, &log.path, &chips(), cx).await;
        follow(&mut ui);
        ui.go_to("301");
        for pane in crate::chip_ui::panes(&mut ui) {
            ui.assert_went_to(pane, 301, "Go to Line");
        }
        assert_went_off(&mut ui, &mut log, Pane::Upper, "Go to Line").await;
    }
}

#[gpui_kit::test]
async fn ac19_a_hit_of_the_find_bar(cx: &mut TestAppContext) {
    init(cx);
    for mode in MODES {
        let mut log = Log::new("keep.log", &keep_drop(1_000));
        let mut ui = window_on(mode, &log.path, &chips(), cx).await;
        follow(&mut ui);
        ui.paste_find("keep 300");
        ui.wait_hit(Pane::Upper, 301, 0..8, "the find bar").await;
        ui.wait_until("the panes went to the hit", false, |ui| {
            ui.position_in(Pane::Upper) == ui.end_in(Pane::Upper)
        })
        .await;
        assert_went_off(&mut ui, &mut log, Pane::Upper, "the find bar").await;
    }
}

#[gpui_kit::test]
async fn ac19_a_click_that_moves_the_other_pane(cx: &mut TestAppContext) {
    let mut log = Log::new("keep.log", &keep_drop(1_000));
    let mut ui = watched(Mode::Split, &log.path, &chips(), cx).await;
    follow(&mut ui);
    // The second row is all on screen, and far above what the upper pane
    // shows.
    let number = ui.numbers_in(Pane::Lower)[1];
    assert!(number < ui.numbers_in(Pane::Upper)[0]);
    let before = ui.position_in(Pane::Lower);
    ui.click_number_in(Pane::Lower, number);
    ui.assert_went_to(Pane::Upper, number, "a click below");
    assert_eq!(ui.position_in(Pane::Lower), before, "the pane clicked in");
    assert_went_off(&mut ui, &mut log, Pane::Upper, "a click below").await;
}

/// Chips that changed while `Follow` was on leave nothing behind that lines
/// that come could move a pane to.
#[gpui_kit::test]
async fn ac5_nothing_moves_once_it_was_switched_off_with_its_key(cx: &mut TestAppContext) {
    init(cx);
    for mode in MODES {
        let mut log = Log::new("keep.log", &keep_drop(1_000));
        let mut ui = window_on(mode, &log.path, &chips(), cx).await;
        ui.scroll_in(Pane::Upper, 100, 0.0);
        ui.click_chip(0);
        ui.click_chip(0);
        wait_until_shown(&mut ui, &log.path, &on(&chips())).await;
        follow(&mut ui);
        grow(&mut ui, &mut log, 99, keep_drop_line).await;
        ui.press(FOLLOW_KEY);
        assert_follow(&mut ui, false, "the key");
        let states = ui.states();
        assert_at_ends(&mut ui, "right after it was switched off");
        grow(&mut ui, &mut log, 102, keep_drop_line).await;
        ui.assert_states_stay(&states, &format!("{mode:?}: lines came"))
            .await;
    }
}

// AC-20

/// Asserts that `Follow` is still on after something, also once more lines
/// came.
async fn assert_still_on(ui: &mut Ui, log: &mut Log, when: &str) {
    assert_follow(ui, true, when);
    assert_stays_at_ends(ui, 3, when).await;
    grow(ui, log, 3, wide_line).await;
    assert_stays_at_ends(ui, 3, &format!("{when}, and lines came")).await;
    assert_follow(ui, true, &format!("{when}, and lines came"));
}

#[gpui_kit::test]
async fn ac20_what_leaves_it_on(cx: &mut TestAppContext) {
    init(cx);
    for mode in MODES {
        let mut log = Log::new("wide.log", &wide(1_000));
        let mut ui = window_on(mode, &log.path, &chips(), cx).await;
        follow(&mut ui);
        for pane in crate::chip_ui::panes(&mut ui) {
            let when = |what: &str| format!("{mode:?}: {what} in the {pane:?} pane");
            let before = ui.column_in(pane);
            ui.wheel_in(pane, -120.0, 0.0);
            assert_ne!(ui.column_in(pane), before, "the wheel sideways");
            assert_still_on(&mut ui, &mut log, &when("the wheel sideways")).await;

            if mode == Mode::Split {
                keys_to(&mut ui, pane);
            }
            for key in [
                "right",
                "alt-right",
                "secondary-right",
                "left",
                "alt-left",
                "secondary-left",
                "end",
                "pagedown",
                "secondary-down",
                "down",
            ] {
                ui.press(key);
                assert_still_on(&mut ui, &mut log, &when(key)).await;
            }
            ui.wheel_in(pane, 0.0, -90.0);
            assert_still_on(&mut ui, &mut log, &when("the wheel down")).await;

            let last = *ui.numbers_in(pane).last().expect("rows");
            ui.double_click_in(pane, last, 1);
            assert_eq!(ui.copy().await, "keep", "copied");
            assert_still_on(&mut ui, &mut log, &when("selecting and copying a word")).await;

            let last = *ui.numbers_in(pane).last().expect("rows");
            ui.click_number_in(pane, last);
            assert_still_on(&mut ui, &mut log, &when("a click on the last line")).await;

            ui.press("secondary-a");
            assert_still_on(&mut ui, &mut log, &when("selecting all")).await;
        }
        assert!(
            ui.states().iter().any(|state| state.selection.is_some()),
            "{mode:?}: nothing was selected"
        );
    }
}

#[gpui_kit::test]
async fn ac20_typing_leaves_it_on(cx: &mut TestAppContext) {
    init(cx);
    for mode in MODES {
        let mut log = Log::new("wide.log", &wide(1_000));
        let mut ui = window_on(mode, &log.path, &chips(), cx).await;
        follow(&mut ui);
        ui.focus_field();
        ui.type_text("half typed");
        assert_still_on(&mut ui, &mut log, "typing in the filter field").await;
        assert_eq!(ui.field(), "half typed");
        // `up` and `home` belong to the field.
        for key in ["home", "up", "end", "down"] {
            ui.press(key);
            assert_still_on(&mut ui, &mut log, &format!("{key} in the filter field")).await;
        }
        ui.type_find("zebra");
        ui.wait_notice(NOT_FOUND, "zebra").await;
        assert_still_on(&mut ui, &mut log, "typing in the find field").await;
        ui.press("secondary-l");
        ui.settle();
        ui.type_text("12");
        assert_still_on(&mut ui, &mut log, "typing in Go to Line").await;
        ui.press("escape");
        ui.settle();
        assert_still_on(&mut ui, &mut log, "Go to Line was cancelled").await;
    }
}

/// The same with lines that come at any time.
#[gpui_kit::test]
async fn ac20_scrolling_down_and_sideways_while_lines_come(cx: &mut TestAppContext) {
    let log = Log::new("wide.log", &wide(1_000));
    let mut ui = watched(Mode::Split, &log.path, &chips(), cx).await;
    follow(&mut ui);
    let writer = Writer::start(&log, Duration::from_millis(1), |n| {
        (n < 20_000).then(|| format!("{}\n", wide_line(1_000 + n)))
    });
    for round in 0..20 {
        for pane in Pane::BOTH {
            keys_to(&mut ui, pane);
            for key in ["end", "pagedown", "right", "down", "secondary-left"] {
                ui.press(key);
                let when = format!("{key} in the {pane:?} pane, round {round}");
                assert_follow(&mut ui, true, &when);
                assert_stays_at_ends(&mut ui, 2, &when).await;
            }
            ui.wheel_in(pane, -30.0, -30.0);
            assert_follow(&mut ui, true, "the wheel");
        }
    }
    writer.stop();
    wait_until_shown(&mut ui, &log.path, &on(&chips())).await;
    assert_at_ends(&mut ui, "all lines came");
}

#[gpui_kit::test]
async fn ac20_what_comes_from_the_file_leaves_it_on(cx: &mut TestAppContext) {
    init(cx);
    for mode in MODES {
        let mut log = Log::new("keep.log", &keep_drop(1_000));
        let mut ui = window_on(mode, &log.path, &chips(), cx).await;
        follow(&mut ui);
        let away = log.beside("away.log");
        std::fs::rename(&log.path, &away).expect("rename the file");
        crate::follow_ui::wait_for_right(&mut ui, crate::follow_ui::GONE).await;
        assert_stays_at_ends(&mut ui, 5, "the file is gone").await;
        assert_follow(&mut ui, true, "the file is gone");
        std::fs::rename(&away, &log.path).expect("rename the file back");
        wait_until_shown(&mut ui, &log.path, &on(&chips())).await;
        grow(&mut ui, &mut log, 30, keep_drop_line).await;
        // A few lines, which fit into the panes, and then many again.
        for lines in [5, 2_000] {
            log.replace(&keep_drop(lines));
            wait_until_shown(&mut ui, &log.path, &on(&chips())).await;
            let when = format!("{mode:?}: loaded again with {lines} lines");
            assert_stays_at_ends(&mut ui, 5, &when).await;
            assert_follow(&mut ui, true, &when);
        }
    }
}
