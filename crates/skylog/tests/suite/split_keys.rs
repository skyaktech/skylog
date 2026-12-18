//! Which pane has the keys, and what they do there. Spec M3-3, AC-12 to
//! AC-15.
//!
//! Line numbers are those on screen, counted from 1.

use gpui_kit::TestAppContext;
use skylog_core::selection::TextPosition;

use crate::filter_ui::{Chip, Ui, menu_item};
use crate::split_ui::{Pane, Split as _, joined, kept, wide_kept, wide_line};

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
        ui.press("cmd-a");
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
        (Pane::Upper, "cmd-alt-down", Pane::Lower),
        (Pane::Upper, "cmd-alt-up", Pane::Upper),
        (Pane::Lower, "cmd-alt-down", Pane::Lower),
        (Pane::Lower, "cmd-alt-up", Pane::Upper),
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
    ui.press("cmd-alt-down");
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
        ui.press("cmd-l");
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
