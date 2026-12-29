//! The item `Stop Filtering` and Cmd-., and what a stopped chip does. Spec
//! M3-4, AC-7 to AC-13, and AC-8 of AC-24.

use gpui_kit::TestAppContext;
use skylog::status;
use skylog_core::selection::TextPosition;

use crate::files::huge_file;
use crate::filter_ui::{Chip, NO_MATCH, Ui, count_of, file, generated, grouped};
use crate::scan_ui::{
    ALL, CONTINUE, LINES, Mode, STOP, Scans as _, WATCH, empty, endless, generated_text, growing,
    is_scanning, is_stopped, stop_growing, stopped_text,
};
use crate::split_ui::{Pane, Split as _};

// The item

#[gpui_kit::test]
async fn ac7_the_item_comes_after_filter_in_place(cx: &mut TestAppContext) {
    let mut ui = Ui::start(generated(1_000), cx).await;
    assert_eq!(
        ui.filter_items(),
        ["Add Filter", "Filter in Place", STOP],
        "the menu Filter"
    );
}

#[gpui_kit::test]
async fn ac7_every_row_of_the_table(cx: &mut TestAppContext) {
    let mut ui = endless(Mode::InPlace, cx).await;
    assert_eq!(ui.item(), (STOP.to_string(), false), "a chip scans");
    ui.stop_key();
    assert_eq!(
        ui.item(),
        (CONTINUE.to_string(), false),
        "no chip scans, one that is on is stopped"
    );
    ui.remove_all();
    assert_eq!(ui.item(), (STOP.to_string(), true), "no chips");
    ui.close();
}

#[gpui_kit::test]
async fn ac7_grey_after_a_scan_ended(cx: &mut TestAppContext) {
    let mut ui = Ui::start(generated(1_000), cx).await;
    ui.wait_for_status("1,000 lines").await;
    ui.add(&Chip::include(ALL));
    ui.wait_until_scanned().await;
    ui.idle(2).await;
    assert_eq!(ui.item(), (STOP.to_string(), true), "the scan ended");
    ui.stop_key();
    ui.run_item();
    ui.settle();
    assert_eq!(ui.count_text(0), "1,000", "the number");
    assert_eq!(ui.item(), (STOP.to_string(), true), "the item");
    assert_eq!(ui.right(), "", "the right text of a generated log");
}

#[gpui_kit::test]
async fn ac7_grey_with_a_log_without_chips_does_nothing(cx: &mut TestAppContext) {
    let mut ui = Ui::start(generated(1_000), cx).await;
    ui.wait_for_status("1,000 lines").await;
    assert_eq!(ui.item(), (STOP.to_string(), true), "no chips");
    let status = ui.status();
    ui.run_item();
    ui.stop_key();
    ui.settle();
    assert_eq!(ui.item(), (STOP.to_string(), true), "the item");
    assert_eq!(ui.status(), status, "the status bar");
    assert_eq!(ui.chip_count(), 0, "chips");
    assert_eq!(ui.line_count(), 1_000, "the shown lines");
}

#[gpui_kit::test]
async fn ac7_grey_without_a_log_does_nothing(cx: &mut TestAppContext) {
    let mut ui = empty(cx).await;
    assert!(ui.log().is_none(), "a log is open");
    assert_eq!(ui.item(), (STOP.to_string(), true), "no log");
    let status = ui.status();
    ui.run_item();
    ui.stop_key();
    ui.settle();
    assert_eq!(ui.item(), (STOP.to_string(), true), "the item");
    assert_eq!(ui.status(), status, "the status bar");
    assert!(ui.log().is_none(), "a log was opened");
}

#[gpui_kit::test]
async fn ac7_cmd_period_does_what_the_item_does(cx: &mut TestAppContext) {
    let mut ui = endless(Mode::InPlace, cx).await;
    ui.stop_key();
    assert!(is_stopped(&ui.count_text(0)), "Cmd-. did not stop");
    assert_eq!(ui.item(), (CONTINUE.to_string(), false));
    ui.stop_key();
    assert!(is_scanning(&ui.count_text(0)), "Cmd-. did not continue");
    assert_eq!(ui.item(), (STOP.to_string(), false));
    ui.run_item();
    assert!(is_stopped(&ui.count_text(0)), "the item did not stop");
    assert_eq!(ui.item(), (CONTINUE.to_string(), false));
    ui.run_item();
    assert!(is_scanning(&ui.count_text(0)), "the item did not continue");
    assert_eq!(ui.item(), (STOP.to_string(), false));
    ui.close();
}

// Stopping

/// Asserts that chip `n` is stopped at the number it showed, and stays so
/// with its bar for [`WATCH`] frames.
async fn assert_chip_stays(ui: &mut Ui, n: usize, what: &str) {
    let count = ui.count_text(n);
    assert!(is_stopped(&count), "{what}: chip {n} shows {count:?}");
    let bar = ui.bar(n);
    assert!(bar.is_some(), "{what}: the stopped chip {n} has no bar");
    for frame in 0..WATCH {
        ui.idle(1).await;
        assert_eq!(
            (ui.count_text(n), ui.bar(n)),
            (count.clone(), bar),
            "{what}: chip {n} in frame {frame} after the stop"
        );
    }
}

#[gpui_kit::test]
async fn ac8_cmd_period_stops_the_endless_scan(cx: &mut TestAppContext) {
    let mut ui = endless(Mode::InPlace, cx).await;
    let before = count_of(&ui.count_text(0));
    ui.stop_key();
    let count = ui.count_text(0);
    assert!(
        is_stopped(&count) && count_of(&count) >= before,
        "after {before} lines the chip shows {count:?}"
    );
    assert_chip_stays(&mut ui, 0, "the endless scan").await;
    ui.close();
}

#[gpui_kit::test]
async fn ac8_the_item_stops_the_growing_scan(cx: &mut TestAppContext) {
    let mut ui = growing(Mode::InPlace, cx).await;
    ui.wait_for_count_above(0, 0).await;
    assert_eq!(ui.item(), (STOP.to_string(), false));
    ui.run_item();
    let count = ui.count_text(0);
    let found = count_of(&count);
    assert!(
        found > 0 && found < LINES,
        "stopped at {count:?} of {LINES} lines: the scan has to be stopped part of the way"
    );
    assert_eq!(count, stopped_text(found), "the text of the chip");
    let seen = ui.seen(0);
    assert!(seen.bar.is_some(), "the stopped chip has no bar");
    ui.assert_stays(0, &seen, "the growing scan").await;
    ui.close();
}

#[gpui_kit::test]
async fn ac8_two_chips_that_scan_are_both_stopped(cx: &mut TestAppContext) {
    let mut ui = endless(Mode::InPlace, cx).await;
    ui.add(&Chip::include("ERROR"));
    ui.wait_for_chip(1, |count| !count.is_empty()).await;
    assert!(is_scanning(&ui.count_text(1)), "chip 1 does not scan");
    ui.stop_key();
    let chips = [(ui.count_text(0), ui.bar(0)), (ui.count_text(1), ui.bar(1))];
    for (n, (count, bar)) in chips.iter().enumerate() {
        assert!(is_stopped(count), "chip {n} shows {count:?}");
        assert!(bar.is_some(), "the stopped chip {n} has no bar");
    }
    for frame in 0..WATCH {
        ui.idle(1).await;
        let now = [(ui.count_text(0), ui.bar(0)), (ui.count_text(1), ui.bar(1))];
        assert_eq!(now, chips, "frame {frame} after the stop");
    }
    ui.close();
}

#[gpui_kit::test]
async fn ac24_ac8_split(cx: &mut TestAppContext) {
    let mut ui = growing(Mode::Split, cx).await;
    assert!(!ui.is_in_place(), "the window is not split");
    stop_growing(&mut ui);
    let seen = ui.seen(0);
    assert!(seen.bar.is_some(), "the stopped chip has no bar");
    ui.assert_stays(0, &seen, "split").await;
    ui.close();
}

#[gpui_kit::test]
async fn ac24_ac8_the_endless_scan_split(cx: &mut TestAppContext) {
    let mut ui = endless(Mode::Split, cx).await;
    assert!(!ui.is_in_place(), "the window is not split");
    ui.run_item();
    assert_chip_stays(&mut ui, 0, "the endless scan, split").await;
    ui.close();
}

#[gpui_kit::test]
async fn ac24_ac8_a_file_that_is_still_indexed(cx: &mut TestAppContext) {
    let huge = huge_file();
    let mut ui = Ui::start(file(&huge.path), cx).await;
    ui.wait_for_lines(1).await;
    ui.add(&Chip::include("first"));
    ui.wait_for_chip(0, |count| count == "300…").await;
    let value = ui.bar(0).expect("the chip that scans has no bar");
    assert!(value < 1.0, "the bar is {value} after 300 short lines");
    ui.stop_key();
    assert_eq!(ui.count_text(0), "300 (stopped)");
    assert_chip_stays(&mut ui, 0, "the huge file").await;
    let value = ui.bar(0).expect("the stopped chip has no bar");
    assert!(value < 1.0, "the bar is {value} after 300 short lines");
    ui.close();
}

#[gpui_kit::test]
async fn ac9_no_line_is_added_after_the_stop(cx: &mut TestAppContext) {
    let mut ui = growing(Mode::InPlace, cx).await;
    let count = stop_growing(&mut ui);
    let seen = ui.seen(0);
    assert_eq!(
        seen.lines, count,
        "the shown lines of a chip all lines match"
    );
    assert_eq!(
        seen.numbers,
        (1..=seen.numbers.len() as u64).collect::<Vec<_>>(),
        "the rows drawn"
    );
    assert_eq!(
        seen.status.0,
        status::filtered(count, LINES),
        "the left text"
    );
    ui.assert_stays(0, &seen, "the shown lines").await;
    ui.close();
}

#[gpui_kit::test]
async fn ac9_no_matching_lines_is_not_shown_while_stopped(cx: &mut TestAppContext) {
    let mut ui = Ui::start(generated(u64::MAX), cx).await;
    ui.wait_for_lines(1).await;
    ui.add(&Chip::include("no such text"));
    ui.wait_for_chip(0, |count| !count.is_empty()).await;
    ui.stop_key();
    let count = ui.count_text(0);
    assert_eq!(count, "0 (stopped)");
    ui.idle(10).await;
    assert_eq!(ui.shown(), (0, vec![]));
    assert!(!ui.shows(NO_MATCH), "'{NO_MATCH}' is shown");
    ui.close();
}

#[gpui_kit::test]
async fn ac10_filtering_stopped_in_the_right_text(cx: &mut TestAppContext) {
    let mut ui = endless(Mode::InPlace, cx).await;
    ui.stop_key();
    assert_eq!(ui.right(), status::FILTERING_STOPPED, "after the stop");
    ui.click_chip(0);
    assert!(!ui.chip(0).on, "the chip is still on");
    assert_eq!(
        ui.right(),
        "",
        "with the stopped chip off: as for a generated log"
    );
    assert_eq!(
        ui.item(),
        (STOP.to_string(), true),
        "with the stopped chip off"
    );
    ui.click_chip(0);
    assert_eq!(ui.right(), status::FILTERING_STOPPED, "on again");
    ui.close();
}

#[gpui_kit::test]
async fn ac11_indexing_goes_on_after_a_stop(cx: &mut TestAppContext) {
    let huge = huge_file();
    let mut ui = Ui::start(file(&huge.path), cx).await;
    ui.wait_for_lines(1).await;
    ui.add(&Chip::include("first"));
    ui.wait_for_chip(0, |count| count == "300…").await;
    ui.stop_key();
    assert_eq!(ui.count_text(0), "300 (stopped)");
    ui.wait_for_status("300 of 601 lines").await;
    let right = ui.right();
    assert!(right.starts_with("Indexing "), "the right text {right:?}");
    assert_eq!(
        ui.count_text(0),
        "300 (stopped)",
        "the chip after more lines"
    );
    assert_eq!(ui.line_count(), 300, "the shown lines");
    ui.close();
}

#[gpui_kit::test]
async fn ac11_a_stopped_chip_does_not_look_at_lines_found_since(cx: &mut TestAppContext) {
    let huge = huge_file();
    let mut ui = Ui::start(file(&huge.path), cx).await;
    ui.wait_for_lines(1).await;
    // `s` is in `first` and in `second`, of the group after the gap.
    ui.add(&Chip::include("s"));
    ui.wait_for_chip(0, |count| !count.is_empty() && count_of(count) > 0)
        .await;
    ui.stop_key();
    let count = ui.count_text(0);
    assert!(is_stopped(&count), "not stopped: {count:?}");
    let found = count_of(&count);
    ui.wait_for_status(&format!("{} of 601 lines", grouped(found)))
        .await;
    assert_eq!(ui.count_text(0), count, "the chip after more lines");
    ui.close();
}

#[gpui_kit::test]
async fn ac12_from_each_pane(cx: &mut TestAppContext) {
    let mut ui = endless(Mode::Split, cx).await;
    ui.press("escape");
    ui.wait_for_focus(Pane::Upper).await;
    ui.stop_key();
    assert!(is_stopped(&ui.count_text(0)), "from the upper pane");
    ui.stop_key();
    assert!(
        is_scanning(&ui.count_text(0)),
        "continued from the upper pane"
    );
    ui.press("secondary-alt-down");
    ui.wait_for_focus(Pane::Lower).await;
    ui.stop_key();
    assert!(is_stopped(&ui.count_text(0)), "from the lower pane");
    ui.stop_key();
    assert!(
        is_scanning(&ui.count_text(0)),
        "continued from the lower pane"
    );
    ui.run_item();
    assert!(
        is_stopped(&ui.count_text(0)),
        "the item from the lower pane"
    );
    ui.close();
}

#[gpui_kit::test]
async fn ac12_from_the_field_with_text_in_it(cx: &mut TestAppContext) {
    let mut ui = endless(Mode::InPlace, cx).await;
    if !ui.field_focused() {
        ui.focus_field();
    }
    ui.type_text("abc");
    assert_eq!(ui.field(), "abc");
    ui.stop_key();
    assert!(is_stopped(&ui.count_text(0)), "Cmd-. from the field");
    assert_eq!(ui.field(), "abc", "the text of the field");
    assert!(ui.field_focused(), "the field lost the keys");
    ui.run_item();
    assert!(is_scanning(&ui.count_text(0)), "the item from the field");
    assert_eq!(ui.field(), "abc", "the text of the field");
    assert!(ui.field_focused(), "the field lost the keys");
    ui.close();
}

#[gpui_kit::test]
async fn ac12_nothing_while_go_to_line_is_open(cx: &mut TestAppContext) {
    let mut ui = endless(Mode::InPlace, cx).await;
    ui.press("escape");
    ui.wait_for_log_focus().await;
    ui.press("secondary-l");
    ui.settle();
    assert_eq!(ui.dialogs(), 1, "Go to Line is not open");
    ui.stop_key();
    ui.run_item();
    ui.settle();
    assert_eq!(ui.dialogs(), 1, "Go to Line was closed");
    let count = ui.count_text(0);
    assert!(is_scanning(&count), "with Go to Line open: {count:?}");
    ui.press("escape");
    ui.settle();
    ui.close();
}

#[gpui_kit::test]
async fn ac13_everything_else_works_with_a_stopped_chip(cx: &mut TestAppContext) {
    let mut ui = growing(Mode::Split, cx).await;
    let count = stop_growing(&mut ui);
    let stopped = ui.count_text(0);

    // Page Down and End in the lower pane.
    ui.press("escape");
    ui.press("secondary-alt-down");
    ui.wait_for_focus(Pane::Lower).await;
    ui.press("pagedown");
    assert!(
        ui.position_in(Pane::Lower).0 > 0,
        "Page Down did not scroll"
    );
    ui.press("end");
    assert_eq!(
        ui.position_in(Pane::Lower),
        ui.end_in(Pane::Lower),
        "End did not go to the end"
    );
    assert_eq!(
        ui.numbers_in(Pane::Lower).last(),
        Some(&count),
        "the last shown line"
    );

    // Cmd-A and Cmd-C in the lower pane.
    ui.press("secondary-a");
    let copied = ui.copy_with(|ui| ui.press("secondary-c")).await;
    assert!(copied == generated_text(count), "Cmd-C copied other lines");

    // A press in each pane.
    ui.scroll_in(Pane::Lower, 0, 0.0);
    ui.click_number_in(Pane::Lower, 5);
    ui.assert_went_to(Pane::Upper, 5, "a press below");
    assert_eq!(
        ui.selection_in(Pane::Upper),
        Some(TextPosition::whole_line(4))
    );
    ui.scroll_in(Pane::Upper, 0, 0.0);
    ui.click_number_in(Pane::Upper, 8);
    ui.assert_went_to(Pane::Lower, 8, "a press above");
    assert_eq!(
        ui.selection_in(Pane::Lower),
        Some(TextPosition::whole_line(7))
    );

    // Cmd-Option-S, then Cmd-L in place to a line after the stop.
    ui.switch();
    assert!(ui.is_in_place(), "Cmd-Option-S did not switch to in place");
    assert_eq!(ui.line_count(), count, "the shown lines in place");
    assert_eq!(ui.count_text(0), stopped, "the chip in place");
    let line = count + 10;
    ui.go_to(&line.to_string());
    assert_eq!(ui.dialogs(), 1, "the dialog was closed");
    let message = format!("Line {} is not filtered yet.", grouped(line));
    assert!(ui.shows(&message), "'{message}' is not shown");
    ui.press("escape");
    ui.settle();
    ui.switch();
    assert!(!ui.is_in_place(), "Cmd-Option-S did not split");
    assert_eq!(ui.count_in(Pane::Lower), count, "the lower pane");
    assert_eq!(ui.count_text(0), stopped, "the chip split again");
    ui.close();
}
