//! Where a search starts and what it looks for: while typing, and to the
//! next and the previous hit. Spec M4-2, AC-11 to AC-14.

use gpui_kit::{Modifiers, TestAppContext};
use skylog::find_bar::{MATCH_CASE, NEXT, PREVIOUS};

use crate::chip_ui::table;
use crate::files::numbered;
use crate::filter_ui::{Chip, Ui};
use crate::find_ui::Find as _;
use crate::scan_ui::Mode;
use crate::split_ui::{Pane, Split as _, split_file};

// AC-11

#[gpui_kit::test]
async fn ac11_the_example_typed_and_deleted_key_by_key(cx: &mut TestAppContext) {
    let (_dir, mut ui) = table(Mode::Split, cx).await;
    ui.open_find();
    for (end, key) in (7..).zip(["d", "i", "s", "k", " ", "a"]) {
        ui.type_text(key);
        ui.wait_hit(Pane::Upper, 2, 6..end, "a key typed").await;
    }
    for end in (7..12).rev() {
        ui.press("backspace");
        ui.wait_hit(Pane::Upper, 2, 6..end, "a key deleted").await;
    }
    assert_eq!(ui.find_text(), "d");
    ui.type_text("e");
    ui.wait_hit(Pane::Upper, 3, 0..2, "de").await;
    ui.press("backspace");
    ui.wait_hit(Pane::Upper, 2, 6..7, "back to d").await;
}

#[gpui_kit::test]
async fn ac11_from_the_start_of_a_selected_word(cx: &mut TestAppContext) {
    let (_dir, mut ui) = table(Mode::Split, cx).await;
    ui.double_click_word(4, 6);
    assert_eq!(ui.hit_in(Pane::Upper), Some((4, 5..9)), "the word");
    ui.type_find("error");
    ui.wait_hit(Pane::Upper, 4, 10..15, "error").await;
}

#[gpui_kit::test]
async fn ac11_after_a_scroll_from_the_top_line(cx: &mut TestAppContext) {
    let (_dir, mut ui) = split_file("lines.log", &numbered("alpha", 1_000), 1_000, cx).await;
    ui.type_find("al");
    ui.wait_hit(Pane::Upper, 1, 0..2, "al").await;
    let line_height = 18.0;
    ui.wheel_in(Pane::Upper, 0.0, -500.0 * line_height);
    let (top, _) = ui.position_in(Pane::Upper);
    assert_eq!(top, 500, "the wheel");
    ui.type_text("p");
    ui.wait_hit(Pane::Upper, top + 1, 0..3, "after a scroll")
        .await;
}

#[gpui_kit::test]
async fn ac11_after_a_click_from_the_clicked_line(cx: &mut TestAppContext) {
    let (_dir, mut ui) = table(Mode::Split, cx).await;
    ui.type_find("d");
    ui.wait_hit(Pane::Upper, 2, 6..7, "d").await;
    ui.click_number(5);
    ui.type_find("di");
    ui.wait_hit(Pane::Upper, 5, 11..13, "after a click").await;
}

#[gpui_kit::test]
async fn ac11_after_the_next_hit_from_that_hit(cx: &mut TestAppContext) {
    let (_dir, mut ui) = table(Mode::Split, cx).await;
    ui.type_find("er");
    ui.wait_hit(Pane::Upper, 2, 0..2, "er").await;
    ui.press("enter");
    ui.wait_hit(Pane::Upper, 4, 10..12, "Enter").await;
    ui.type_text("r");
    ui.wait_hit(Pane::Upper, 4, 10..13, "err").await;
}

#[gpui_kit::test]
async fn ac11_after_the_bar_was_closed_from_the_hit(cx: &mut TestAppContext) {
    let (_dir, mut ui) = table(Mode::Split, cx).await;
    ui.type_find("d");
    ui.wait_hit(Pane::Upper, 2, 6..7, "d").await;
    ui.press("escape");
    ui.type_find("r");
    // From the first origin it would be 1:8..9.
    ui.wait_hit(Pane::Upper, 4, 2..3, "r").await;
}

/// A pane at line 501 that a chip empties, a text typed there, and then the
/// lines back on screen.
async fn typed_while_empty(ui: &mut Ui) {
    ui.switch();
    ui.scroll_to(500, 0.0);
    ui.add(&Chip::include("zebra"));
    ui.wait_for_shown(&[]).await;
    ui.type_find("a");
    ui.wait_notice("Not found", "in the empty pane").await;
    ui.click_chip(0);
    ui.wait_for_line_count(1_000).await;
    assert_eq!(ui.position(), (500, 0.0), "the lines are back");
}

#[gpui_kit::test]
async fn ac11_after_the_pane_was_empty_from_the_top_line(cx: &mut TestAppContext) {
    let (_dir, mut ui) = split_file("lines.log", &numbered("alpha", 1_000), 1_000, cx).await;
    typed_while_empty(&mut ui).await;
    ui.type_text("l");
    ui.wait_hit(Pane::Upper, 501, 0..2, "the lines are back")
        .await;
    ui.wait_notice("", "the lines are back").await;
    // The origin stays from now on.
    ui.type_text("p");
    ui.wait_hit(Pane::Upper, 501, 0..3, "one more key").await;
}

// AC-12

#[gpui_kit::test]
async fn ac12_the_example_in_each_way(cx: &mut TestAppContext) {
    let (_dir, mut ui) = table(Mode::Split, cx).await;
    type Way = (&'static str, fn(&mut Ui), fn(&mut Ui));
    let ways: [Way; 3] = [
        (
            "Enter",
            |ui| ui.press("enter"),
            |ui| {
                ui.press("shift-enter");
            },
        ),
        (
            "Cmd-G",
            |ui| ui.press("secondary-g"),
            |ui| {
                ui.press("secondary-shift-g");
            },
        ),
        ("the buttons", |ui| ui.click(NEXT), |ui| ui.click(PREVIOUS)),
    ];
    ui.type_find("error");
    ui.wait_hit(Pane::Upper, 2, 0..5, "typed").await;
    for (what, next, previous) in ways {
        for (number, columns) in [(4, 10..15), (5, 5..10), (2, 0..5)] {
            next(&mut ui);
            ui.wait_hit(Pane::Upper, number, columns, &format!("{what}, next"))
                .await;
        }
        for (number, columns) in [(5, 5..10), (4, 10..15), (2, 0..5)] {
            previous(&mut ui);
            ui.wait_hit(Pane::Upper, number, columns, &format!("{what}, previous"))
                .await;
        }
    }
}

// AC-13

#[gpui_kit::test]
async fn ac13_from_a_selected_line(cx: &mut TestAppContext) {
    let (_dir, mut ui) = table(Mode::Split, cx).await;
    ui.type_find("error");
    ui.wait_hit(Pane::Upper, 2, 0..5, "typed").await;
    for (number, key, hit, columns) in [
        (3, "secondary-g", 4, 10..15),
        (4, "secondary-g", 4, 10..15),
        (4, "secondary-shift-g", 2, 0..5),
        (5, "secondary-shift-g", 4, 10..15),
    ] {
        ui.click_number(number);
        ui.press(key);
        let when = format!("{key} after a click on the number of line {number}");
        ui.wait_hit(Pane::Upper, hit, columns, &when).await;
    }
}

#[gpui_kit::test]
async fn ac13_from_a_click_in_the_middle_of_a_hit(cx: &mut TestAppContext) {
    let (_dir, mut ui) = table(Mode::Split, cx).await;
    ui.type_find("error");
    ui.wait_hit(Pane::Upper, 2, 0..5, "typed").await;
    for (key, number, columns) in [("secondary-g", 5, 5..10), ("secondary-shift-g", 2, 0..5)] {
        let at = ui.on_text(4, 12);
        ui.click_at(at, 1, Modifiers::default());
        assert_eq!(ui.selection(), None, "the click selected something");
        ui.press(key);
        ui.wait_hit(Pane::Upper, number, columns, key).await;
    }
}

#[gpui_kit::test]
async fn ac13_after_scrolling_from_the_top_line(cx: &mut TestAppContext) {
    let (_dir, mut ui) = split_file("many.log", &numbered("line", 100_000), 100_000, cx).await;
    ui.type_find("line");
    ui.wait_hit(Pane::Upper, 1, 0..4, "typed").await;
    ui.scroll_in(Pane::Upper, 50_000, 0.0);
    ui.press("secondary-g");
    ui.wait_hit(Pane::Upper, 50_001, 0..4, "Cmd-G in the middle")
        .await;
    ui.scroll_in(Pane::Upper, 70_000, 9.0);
    ui.press("secondary-g");
    ui.wait_hit(Pane::Upper, 70_001, 0..4, "a top line partly visible")
        .await;
    ui.scroll_in(Pane::Upper, 30_000, 0.0);
    ui.press("secondary-shift-g");
    ui.wait_hit(Pane::Upper, 30_000, 0..4, "Cmd-Shift-G").await;
}

#[gpui_kit::test]
async fn ac13_a_click_that_is_off_screen_does_not_count(cx: &mut TestAppContext) {
    let (_dir, mut ui) = split_file("lines.log", &numbered("line", 1_000), 1_000, cx).await;
    ui.type_find("line");
    ui.wait_hit(Pane::Upper, 1, 0..4, "typed").await;
    let at = ui.on_text(5, 6);
    ui.click_at(at, 1, Modifiers::default());
    assert_eq!(ui.selection(), None, "the click selected something");
    ui.scroll_in(Pane::Upper, 500, 0.0);
    ui.press("secondary-g");
    ui.wait_hit(Pane::Upper, 501, 0..4, "Cmd-G").await;
}

// AC-14

#[gpui_kit::test]
async fn ac14_match_case(cx: &mut TestAppContext) {
    let (_dir, mut ui) = table(Mode::Split, cx).await;
    ui.open_find();
    ui.set_find_toggles(false, true);
    ui.type_find("ERROR");
    ui.wait_hit(Pane::Upper, 2, 0..5, "typed").await;
    for (number, columns) in [(4, 10..15), (2, 0..5)] {
        ui.press("enter");
        ui.wait_hit(Pane::Upper, number, columns, "Enter").await;
    }
}

#[gpui_kit::test]
async fn ac14_match_case_switched_with_the_text_there(cx: &mut TestAppContext) {
    let (_dir, mut ui) = table(Mode::Split, cx).await;
    ui.type_find("error");
    ui.wait_hit(Pane::Upper, 2, 0..5, "in any case").await;
    ui.click(MATCH_CASE);
    ui.wait_hit(Pane::Upper, 5, 5..10, "Match case on").await;
    ui.click(MATCH_CASE);
    ui.wait_hit(Pane::Upper, 2, 0..5, "Match case off").await;
}

#[gpui_kit::test]
async fn ac14_regex(cx: &mut TestAppContext) {
    let (_dir, mut ui) = table(Mode::Split, cx).await;
    ui.open_find();
    ui.set_find_toggles(true, false);
    ui.paste_find("a.b");
    ui.wait_hit(Pane::Upper, 2, 11..14, "the regex").await;
    for (number, columns) in [(3, 6..9), (2, 11..14)] {
        ui.press("enter");
        ui.wait_hit(Pane::Upper, number, columns, "Enter, the regex")
            .await;
    }
    ui.set_find_toggles(false, false);
    ui.press("enter");
    ui.wait_notice(crate::find_ui::FROM_START, "the text has one hit")
        .await;
    assert_eq!(ui.hit_in(Pane::Upper), Some((2, 11..14)), "the text");
}
