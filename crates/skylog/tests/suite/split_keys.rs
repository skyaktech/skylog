//! Which pane has the keys, and what they do there. Spec M3-3, AC-12 to
//! AC-15.
//!
//! Line numbers are those on screen, counted from 1.

use gpui_kit::{ElementId, TestAppContext, point, px, test::TestWindowExt as _};
use skylog::{
    filter_bar::{CHIP, REMOVE},
    log_view::TickKind,
    main_view::{TAB, TAB_CLOSE},
};
use skylog_core::selection::TextPosition;

use crate::filter_ui::{Chip, Ui, menu_item};
use crate::marks_ui::Marks as _;
use crate::minimap_ui::Minimap as _;
use crate::split_ui::{Pane, Split as _, joined, kept, wide_kept, wide_line};
use crate::tabs_ui::{Tabs as _, tabs};

/// The numbers of the lines that the chip `keep` shows, of `lines` lines.
fn kept_numbers(lines: u64) -> Vec<u64> {
    (0..lines).step_by(3).map(|index| index + 1).collect()
}

/// A number drawn in the pane, some rows down.
#[track_caller]
fn drawn(ui: &mut Ui, pane: Pane) -> u64 {
    let numbers = ui.numbers_in(pane);
    assert!(
        numbers.len() > 4,
        "only {} rows in the {pane:?} pane",
        numbers.len()
    );
    numbers[3]
}

/// Gives the keys to `pane` with a press of the left button on its text,
/// two columns right of the first one it shows.
#[track_caller]
fn press_in(ui: &mut Ui, pane: Pane) {
    let number = drawn(ui, pane);
    let column = ui.column_in(pane).column + 2;
    ui.click_text_in(pane, number, column);
    assert!(
        ui.focused(pane),
        "a press did not give the keys to the {pane:?} pane"
    );
    assert!(!ui.focused(pane.other()), "both panes have the keys");
}

#[track_caller]
fn assert_selects_all(ui: &mut Ui, pane: Pane, when: &str) {
    let count = ui.count_in(pane);
    let selection = ui
        .selection_in(pane)
        .unwrap_or_else(|| panic!("{when}: nothing selected in the {pane:?} pane"));
    assert_eq!(
        selection.start,
        TextPosition { line: 0, column: 0 },
        "{when}: the start of the selection in the {pane:?} pane"
    );
    assert_eq!(
        selection.end.line,
        count - 1,
        "{when}: the end of the selection in the {pane:?} pane"
    );
}

fn all_text(pane: Pane) -> String {
    match pane {
        Pane::Upper => joined(1..=1_000, wide_line),
        Pane::Lower => joined(kept_numbers(1_000), wide_line),
    }
}

#[gpui_kit::test]
async fn ac12_keys_act_on_the_pane_that_was_pressed(cx: &mut TestAppContext) {
    let (_dir, mut ui) = wide_kept(1_000, cx).await;
    for pane in [Pane::Upper, Pane::Lower, Pane::Upper] {
        press_in(&mut ui, pane);
        let other = ui.state(pane.other());
        for key in ["down", "pagedown", "end", "right"] {
            let before = ui.state(pane);
            ui.press(key);
            assert_ne!(
                ui.state(pane),
                before,
                "{key} did nothing in the {pane:?} pane"
            );
            assert_eq!(
                ui.state(pane.other()),
                other,
                "{key} in the {pane:?} pane moved the other"
            );
        }
        ui.press("secondary-a");
        assert_selects_all(&mut ui, pane, "Cmd-A");
        assert_eq!(ui.state(pane.other()), other, "Cmd-A in the {pane:?} pane");
        let copied = ui.copy().await;
        assert!(
            copied == all_text(pane),
            "Cmd-C in the {pane:?} pane copied {} bytes that start with {:?}",
            copied.len(),
            copied.chars().take(40).collect::<String>()
        );
        assert_eq!(ui.state(pane.other()), other, "Cmd-C in the {pane:?} pane");
    }
}

#[gpui_kit::test]
async fn ac12_the_menu_items_act_on_the_pane_that_was_pressed(cx: &mut TestAppContext) {
    let (_dir, mut ui) = wide_kept(1_000, cx).await;
    for pane in [Pane::Lower, Pane::Upper] {
        press_in(&mut ui, pane);
        let other = ui.state(pane.other());
        let select_all = ui.cx.update(|cx| menu_item("Edit", "Select All", cx));
        ui.act(|window, cx| window.dispatch_action(select_all, cx));
        assert_selects_all(&mut ui, pane, "Select All");
        assert_eq!(
            ui.state(pane.other()),
            other,
            "Select All in the {pane:?} pane"
        );
        let copy = ui.cx.update(|cx| menu_item("Edit", "Copy", cx));
        let copied = ui
            .copy_with(move |ui| ui.act(|window, cx| window.dispatch_action(copy, cx)))
            .await;
        assert!(
            copied == all_text(pane),
            "Copy in the {pane:?} pane copied {} bytes that start with {:?}",
            copied.len(),
            copied.chars().take(40).collect::<String>()
        );
        assert_eq!(ui.state(pane.other()), other, "Copy in the {pane:?} pane");
    }
}

#[gpui_kit::test]
async fn ac13_cmd_option_up_and_down_give_the_keys_to_a_pane(cx: &mut TestAppContext) {
    let (_dir, mut ui) = kept(1_000, cx).await;
    for (from, key, to) in [
        (Pane::Upper, "secondary-alt-down", Pane::Lower),
        (Pane::Upper, "secondary-alt-up", Pane::Upper),
        (Pane::Lower, "secondary-alt-down", Pane::Lower),
        (Pane::Lower, "secondary-alt-up", Pane::Upper),
    ] {
        press_in(&mut ui, from);
        let states = (ui.state(Pane::Upper), ui.state(Pane::Lower));
        ui.press(key);
        assert!(ui.focused(to), "{key} from the {from:?} pane");
        assert!(!ui.focused(to.other()), "{key} from the {from:?} pane");
        assert_eq!(
            (ui.state(Pane::Upper), ui.state(Pane::Lower)),
            states,
            "{key} from the {from:?} pane moved a pane"
        );
    }
}

#[gpui_kit::test]
async fn ac13_without_a_lower_pane_cmd_option_down_does_nothing(cx: &mut TestAppContext) {
    let (_dir, mut ui) = kept(1_000, cx).await;
    ui.click_chip(0);
    ui.wait_for("the lower pane went", false, |ui| ui.has_lower())
        .await;
    ui.wait_for_focus(Pane::Upper).await;
    let state = ui.state(Pane::Upper);
    ui.press("secondary-alt-down");
    assert!(ui.focused(Pane::Upper), "the upper pane lost the keys");
    assert_eq!(ui.state(Pane::Upper), state);
    ui.press("down");
    assert_ne!(
        ui.state(Pane::Upper),
        state,
        "Down did not reach the upper pane"
    );
}

#[gpui_kit::test]
async fn ac14_the_keys_stay_in_the_upper_pane_when_the_lower_comes(cx: &mut TestAppContext) {
    let (_dir, mut ui) = kept(1_000, cx).await;
    ui.click_chip(0);
    ui.wait_for("the lower pane went", false, |ui| ui.has_lower())
        .await;
    ui.wait_for_focus(Pane::Upper).await;
    ui.click_chip(0);
    ui.wait_for_lower_count(334).await;
    assert!(ui.focused(Pane::Upper), "the keys left the upper pane");
    assert!(!ui.focused(Pane::Lower));
}

#[gpui_kit::test]
async fn ac14_the_keys_stay_in_the_field_when_the_lower_comes(cx: &mut TestAppContext) {
    let (_dir, mut ui) = kept(1_000, cx).await;
    ui.remove_all();
    ui.wait_for("the lower pane went", false, |ui| ui.has_lower())
        .await;
    ui.add(&Chip::include("keep"));
    ui.wait_for_lower_count(334).await;
    assert!(ui.field_focused(), "the field lost the keys");
    assert!(!ui.focused(Pane::Lower));
    assert!(!ui.focused(Pane::Upper));
}

#[gpui_kit::test]
async fn ac14_the_upper_pane_takes_the_keys_when_the_lower_goes(cx: &mut TestAppContext) {
    let (_dir, mut ui) = kept(1_000, cx).await;
    press_in(&mut ui, Pane::Lower);
    ui.click_chip(0);
    ui.wait_for("the lower pane went", false, |ui| ui.has_lower())
        .await;
    assert!(ui.focused(Pane::Upper), "the chip switched off");

    ui.click_chip(0);
    ui.wait_for_lower_count(334).await;
    press_in(&mut ui, Pane::Lower);
    ui.switch();
    assert!(ui.is_in_place());
    assert!(ui.focused(Pane::Upper), "the mode switched");
}

#[gpui_kit::test]
async fn ac15_escape_in_the_field_gives_the_keys_back_to_the_pane(cx: &mut TestAppContext) {
    let (_dir, mut ui) = kept(1_000, cx).await;
    for pane in [Pane::Lower, Pane::Upper, Pane::Lower] {
        press_in(&mut ui, pane);
        ui.focus_field();
        ui.press("escape");
        ui.settle();
        assert!(
            ui.focused(pane),
            "Escape from the field after the {pane:?} pane"
        );
    }
}

#[gpui_kit::test]
async fn ac15_a_closed_dialog_gives_the_keys_back_to_the_pane(cx: &mut TestAppContext) {
    let (_dir, mut ui) = kept(1_000, cx).await;
    for pane in [Pane::Lower, Pane::Upper, Pane::Lower] {
        press_in(&mut ui, pane);
        ui.press("secondary-l");
        ui.settle();
        assert_eq!(ui.dialogs(), 1, "no dialog Go to Line");
        ui.press("escape");
        ui.settle();
        ui.wait(|window, _| crate::split_ui::go_to_line_dialogs(window) == 0)
            .await;
        ui.settle();
        assert!(
            ui.focused(pane),
            "Go to Line closed after the {pane:?} pane"
        );
    }
}

#[gpui_kit::test]
async fn ac15_from_the_lower_pane_that_went_the_upper_pane(cx: &mut TestAppContext) {
    let (_dir, mut ui) = kept(1_000, cx).await;
    press_in(&mut ui, Pane::Lower);
    ui.focus_field();
    ui.click_chip(0);
    ui.wait_for("the lower pane went", false, |ui| ui.has_lower())
        .await;
    assert!(ui.field_focused(), "the field lost the keys");
    ui.press("escape");
    ui.settle();
    assert!(ui.focused(Pane::Upper), "Escape after the lower pane went");
}

/// The spec has a press of the left button in a pane give it the keys, and a
/// scrollbar is part of its pane.
#[gpui_kit::test]
async fn ac12_a_press_on_a_scrollbar_gives_its_pane_the_keys(cx: &mut TestAppContext) {
    let (_dir, mut ui) = wide_kept(1_000, cx).await;
    ui.mark_at(Pane::Upper, 601);
    for pane in Pane::BOTH {
        let tick = ui.tick(pane, TickKind::Mark).bounds.center();
        let thumb = ui.thumb(pane).center();
        let track = ui.track(pane);
        let bottom = {
            let view = ui.pane(pane);
            ui.read(|_, cx| view.read(cx).frame().and_then(|frame| frame.bottom_thumb))
        };
        for (at, what) in [
            (tick, "a tick"),
            (thumb, "the thumb"),
            (
                point(track.center().x, track.bottom() - px(2.0)),
                "the track",
            ),
            (bottom.expect("wide lines").center(), "the bottom thumb"),
        ] {
            press_in(&mut ui, pane.other());
            ui.press_at(at);
            assert!(ui.focused(pane), "{what} of the {pane:?} pane");

            ui.focus_field();
            ui.press_at(at);
            assert!(
                ui.focused(pane),
                "{what} of the {pane:?} pane, from the field"
            );
        }
        ui.scroll_in(pane, 0, 0.0);
        let before = ui.position_in(pane);
        let other = ui.position_in(pane.other());
        ui.press("pagedown");
        assert_ne!(ui.position_in(pane), before, "Page Down, {pane:?}");
        assert_eq!(ui.position_in(pane.other()), other, "Page Down, the other");
    }
}

// What had the keys is gone

/// Presses `key` from the filter field on, until the button `id` inside
/// `scope` has the keys, and then Space.
#[track_caller]
fn press_button(ui: &mut Ui, key: &str, scope: impl Into<ElementId>, id: &'static str, when: &str) {
    let scope = scope.into();
    ui.focus_field();
    for _ in 0..30 {
        ui.press(key);
        let has_keys = ui.read(|window, _| {
            let button = window.within(scope.clone()).find(id);
            button.focused() == Some(true)
        });
        if has_keys {
            ui.press("space");
            ui.settle();
            return;
        }
    }
    panic!("{when}: {key} did not get to the button");
}

/// Asserts that `pane` has the keys, and that those of the window work too.
async fn assert_keys_work(ui: &mut Ui, pane: Pane, when: &str) {
    ui.settle();
    assert!(ui.focused(pane), "{when}: the {pane:?} pane has no keys");
    let before = ui.position_in(pane);
    ui.press("pagedown");
    assert_ne!(ui.position_in(pane), before, "{when}: Page Down");
    ui.press("secondary-alt-f");
    assert!(ui.field_focused(), "{when}: Cmd-Option-F");
    ui.press("escape");
    ui.settle();
    assert!(ui.focused(pane), "{when}: Escape");
}

#[gpui_kit::test]
async fn a_chip_that_is_removed_with_the_keys_gives_them_to_the_pane(cx: &mut TestAppContext) {
    let (_dir, mut ui) = kept(1_000, cx).await;
    ui.add(&Chip::include("1"));
    ui.press("escape");
    ui.wait_for_lower_at_least(335).await;
    for (pane, left) in [(Pane::Lower, 1), (Pane::Upper, 0)] {
        press_in(&mut ui, pane);
        let when = format!("{left} chips left");
        press_button(&mut ui, "tab", (CHIP, left), REMOVE, &when);
        assert_eq!(ui.chip_count(), left, "{when}");
        assert_eq!(ui.has_lower(), left > 0, "{when}");
        if left > 0 {
            ui.wait_for_lower_count(334).await;
        }
        assert_keys_work(&mut ui, pane, &when).await;
    }
}

#[gpui_kit::test]
async fn a_tab_that_is_closed_with_the_keys_gives_them_to_the_pane(cx: &mut TestAppContext) {
    let (_dir, _, mut ui) = tabs(3, cx).await;
    ui.go_to_tab(0);
    ui.wait_for_log_focus().await;
    for (n, left) in [(2usize, vec!["a.log", "b.log"]), (1, vec!["a.log"])] {
        let when = format!("tab {n} is closed");
        press_button(&mut ui, "shift-tab", (TAB, n), TAB_CLOSE, &when);
        ui.assert_tabs(&left, 0, &when);
        assert_keys_work(&mut ui, Pane::Upper, &when).await;
    }
}
