//! The window while a search runs, and what stops one. Spec M4-2, AC-28 to
//! AC-32.
//!
//! `Ui::settle`, and what calls it, must not be used during a search that
//! never ends.

use gpui_kit::TestAppContext;
use skylog::find_bar::{CLOSE, REGEX};

use crate::chip_ui::press_in;
use crate::files::huge_file;
use crate::filter_ui::{Chip, file, lines_file};
use crate::find_ui::{
    Find as _, NOTHING, SEARCHING, WATCH, columns_of, endless_search, generated_hits,
};
use crate::scan_ui::Mode;
use crate::split_ui::{Pane, Split as _, endless, generated_matches, split};
use crate::{files::temp_dir, scan_ui::open};

// AC-28

#[gpui_kit::test]
async fn ac28_the_window_works_during_a_search(cx: &mut TestAppContext) {
    let mut ui = endless_search(Mode::Split, cx).await;
    press_in(&mut ui, Pane::Upper);
    for key in ["down", "pagedown"] {
        let before = ui.position_in(Pane::Upper);
        ui.press(key);
        assert_ne!(ui.position_in(Pane::Upper), before, "{key}");
    }
    let before = ui.position_in(Pane::Upper);
    ui.wheel_in(Pane::Upper, 0.0, -180.0);
    assert_ne!(ui.position_in(Pane::Upper), before, "the wheel");
    let number = ui.numbers_in(Pane::Upper)[4];
    ui.click_number_in(Pane::Upper, number);
    assert_eq!(
        ui.selection_in(Pane::Upper).map(|range| range.start.line),
        Some(number - 1),
        "a click"
    );
    assert_eq!(ui.notice(), SEARCHING, "after scrolling and a click");

    ui.add_now(&Chip::include("INFO"));
    ui.wait_for_lower_at_least(30).await;
    assert_eq!(ui.chip_count(), 1, "the chip");
    assert_eq!(ui.notice(), SEARCHING, "after a chip was added");
    press_in(&mut ui, Pane::Lower);
    let before = ui.position_in(Pane::Lower);
    ui.press("pagedown");
    assert_ne!(ui.position_in(Pane::Lower), before, "the lower pane");
    ui.remove_chip_now(0);
    ui.wait_until("the lower pane went", false, |ui| ui.has_lower())
        .await;
    assert_eq!(ui.chip_count(), 0, "the chip");

    let number = ui.numbers_in(Pane::Upper)[2];
    ui.click_number_in(Pane::Upper, number);
    ui.paste_find("INFO");
    let (line, columns) = generated_hits("INFO", number).next().expect("a hit");
    ui.wait_hit(Pane::Upper, line, columns, "another text")
        .await;
    ui.close();
}

// AC-29

#[gpui_kit::test]
async fn ac29_another_text_stops_the_search(cx: &mut TestAppContext) {
    let mut ui = endless_search(Mode::Split, cx).await;
    ui.paste_find("INFO");
    let (line, columns) = generated_hits("INFO", 1).next().expect("a hit");
    ui.wait_hit(Pane::Upper, line, columns.clone(), "INFO")
        .await;
    ui.wait_notice("", "INFO").await;
    ui.idle(WATCH).await;
    assert_eq!(ui.hit_in(Pane::Upper), Some((line, columns)), "later");
    assert_eq!(ui.notice(), "", "later");
    ui.close();
}

#[gpui_kit::test]
async fn ac29_a_toggle_stops_the_search(cx: &mut TestAppContext) {
    let mut ui = endless_search(Mode::Split, cx).await;
    // As a text, no line has it.
    ui.paste_find("INFO.*server");
    ui.wait_notice(SEARCHING, "as a text").await;
    ui.click(REGEX);
    let (line, columns) = generated_hits("INFO", 1).next().expect("a hit");
    ui.wait_until("the hit of the regex", Some((line, columns.start)), |ui| {
        ui.hit_in(Pane::Upper)
            .map(|(line, columns)| (line, columns.start))
    })
    .await;
    ui.wait_notice("", "as a regex").await;
    ui.close();
}

#[gpui_kit::test]
async fn ac29_closing_the_bar_stops_the_search(cx: &mut TestAppContext) {
    let mut ui = endless_search(Mode::Split, cx).await;
    for way in ["Escape", "Close"] {
        // The second round starts the search again.
        if ui.notice() != SEARCHING {
            ui.press("enter");
            ui.wait_notice(SEARCHING, "Enter").await;
        }
        let states = ui.states();
        if way == "Escape" {
            ui.press("escape");
        } else {
            ui.click(CLOSE);
        }
        assert!(!ui.bar_open(), "{way}: the bar is open");
        ui.assert_states_stay(&states, way).await;
        ui.open_find();
        assert_eq!(ui.find_text(), NOTHING, "{way}: the text");
        ui.idle(WATCH).await;
        assert_eq!(ui.notice(), "", "{way}, then Cmd-F");
    }
    ui.close();
}

// AC-30

#[gpui_kit::test]
async fn ac30_going_on_in_the_same_direction_does_nothing(cx: &mut TestAppContext) {
    let mut ui = endless_search(Mode::Split, cx).await;
    let states = ui.states();
    for round in 0..20 {
        ui.press("enter");
        assert_eq!(ui.notice(), SEARCHING, "Enter {round}");
        ui.idle(1).await;
    }
    ui.press("shift-enter");
    ui.idle(WATCH).await;
    ui.wait_notice(SEARCHING, "Shift-Enter").await;
    assert_eq!(ui.states(), states, "the pane");
    ui.close();
}

// AC-31

#[gpui_kit::test]
async fn ac31_another_log_stops_the_search(cx: &mut TestAppContext) {
    let dir = temp_dir();
    let small = lines_file(&dir, "small.log", &["one", NOTHING, "three"]);
    let mut ui = endless_search(Mode::Split, cx).await;
    ui.choose(&small);
    ui.wait_for_status("3 lines").await;
    ui.wait_notice("", "another log").await;
    ui.idle(WATCH).await;
    assert_eq!(ui.notice(), "", "later");
    assert_eq!(ui.hit_in(Pane::Upper), None, "something was selected");
    ui.close();
}

#[gpui_kit::test]
async fn ac31_the_mode_stops_the_search(cx: &mut TestAppContext) {
    let mut ui = endless_search(Mode::Split, cx).await;
    for in_place in [true, false] {
        ui.press("secondary-alt-s");
        assert_eq!(ui.is_in_place(), in_place, "the mode");
        ui.wait_notice("", "the mode switched").await;
        ui.idle(WATCH).await;
        assert_eq!(ui.notice(), "", "later");
        ui.press("enter");
        ui.wait_notice(SEARCHING, "Enter").await;
    }
    ui.close();
}

#[gpui_kit::test]
async fn ac31_other_chips_stop_a_search_in_place(cx: &mut TestAppContext) {
    let mut ui = endless_search(Mode::InPlace, cx).await;
    ui.add_now(&Chip::include("INFO"));
    ui.wait_notice("", "a chip was added").await;
    ui.idle(WATCH).await;
    assert_eq!(ui.notice(), "", "later");
    ui.close();
}

#[gpui_kit::test]
async fn ac31_lines_found_meanwhile_do_not_stop_a_search(cx: &mut TestAppContext) {
    let mut ui = endless(100, cx).await;
    ui.paste_find("ERROR");
    for (n, (line, columns)) in generated_hits("ERROR", 1).take(4).enumerate() {
        if n > 0 {
            ui.press("enter");
        }
        ui.wait_hit(Pane::Upper, line, columns, "ERROR above").await;
    }

    let shown = generated_matches("INFO", 20);
    ui.scroll_in(Pane::Lower, 0, 0.0);
    ui.click_number_in(Pane::Lower, shown[0]);
    ui.paste_find("INFO");
    for (index, number) in shown.into_iter().enumerate() {
        if index > 0 {
            ui.press("enter");
        }
        let (line, columns) = generated_hits("INFO", number).next().expect("a hit");
        assert_eq!(line, number);
        ui.wait_hit(Pane::Lower, number, columns.clone(), "INFO below")
            .await;
        assert_eq!(
            ui.selection_in(Pane::Lower),
            Some(columns_of(index as u64, columns)),
            "the line of the lower pane"
        );
    }
    ui.close();
}

// AC-32

#[gpui_kit::test]
async fn ac32_while_the_file_is_indexed(cx: &mut TestAppContext) {
    let huge = huge_file();
    let mut ui = split(file(&huge.path), cx).await;
    ui.wait_for_status("601 lines").await;
    ui.paste_find("first 100");
    ui.wait_hit(Pane::Upper, 101, 0..9, "first 100").await;
    // From the first line again: it is the same series of changes.
    ui.paste_find("first 20");
    ui.wait_hit(Pane::Upper, 21, 0..8, "first 20").await;
    ui.press("enter");
    ui.wait_hit(Pane::Upper, 201, 0..8, "Enter").await;
    ui.press("enter");
    ui.wait_hit(Pane::Upper, 202, 0..8, "Enter").await;
    ui.press("shift-enter");
    ui.wait_hit(Pane::Upper, 201, 0..8, "Shift-Enter").await;
    let (_, right) = ui.status();
    assert!(right.starts_with("Indexing"), "right text '{right}'");
    ui.close();
}

#[gpui_kit::test]
async fn ac32_among_the_lines_of_a_chip_while_the_file_is_indexed(cx: &mut TestAppContext) {
    let huge = huge_file();
    for mode in [Mode::Split, Mode::InPlace] {
        let mut ui = open(mode, file(&huge.path), cx).await;
        ui.wait_for_lines(1).await;
        ui.add(&Chip::include("first"));
        ui.press("escape");
        ui.wait_for_chip(0, |count| count == "300…").await;
        let pane = match mode {
            Mode::Split => {
                ui.wait_for_lower_at_least(300).await;
                ui.click_number_in(Pane::Lower, 1);
                Pane::Lower
            }
            Mode::InPlace => {
                ui.wait_for_status("300 of 601 lines").await;
                Pane::Upper
            }
        };
        ui.paste_find("first 100");
        ui.wait_hit(pane, 101, 0..9, "first 100").await;
        ui.paste_find("first 200");
        ui.wait_hit(pane, 201, 0..9, "first 200").await;
        ui.close();
    }
}
