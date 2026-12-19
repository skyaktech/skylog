//! `Continue Filtering`, and what a stopped chip keeps. Spec M3-4, AC-14 to
//! AC-20, and AC-14 and AC-15 of AC-24.

use gpui_kit::TestAppContext;
use skylog::status;
use skylog_core::source::{LineSource, SyntheticLog};

use crate::files::{huge_file, temp_dir};
use crate::filter_ui::{Chip, TABLE, Ui, Way, count_of, file, grouped, lines_file};
use crate::scan_ui::{
    ALL, CONTINUE, LINES, Mode, STOP, Scans as _, endless, growing, is_scanning, is_stopped,
    size_of, stop_growing,
};
use crate::split_ui::{Pane, Split as _};

/// The pane that shows the lines that pass the chips.
fn filtered_pane(ui: &mut Ui) -> Pane {
    if ui.is_in_place() {
        Pane::Upper
    } else {
        Pane::Lower
    }
}

// Continuing

async fn check_continue(mode: Mode, cx: &mut TestAppContext) {
    let mut ui = growing(mode, cx).await;
    let count = stop_growing(&mut ui).await;
    let before = ui.seen(0);
    let value = before.bar.expect("the stopped chip has no bar");
    assert!(!before.numbers.is_empty(), "no rows drawn at the stop");
    assert_eq!(ui.item(), (CONTINUE.to_string(), false));
    ui.run_item();
    for frame in 0..20 {
        let now = ui.seen(0);
        assert!(
            !is_stopped(&now.count),
            "frame {frame} after continuing: {:?}",
            now.count
        );
        assert!(
            count_of(&now.count) >= count,
            "frame {frame}: the number {:?} after {count}",
            now.count
        );
        if is_scanning(&now.count) {
            let now_value = now.bar.unwrap_or_else(|| panic!("frame {frame}: no bar"));
            assert!(
                now_value >= value,
                "frame {frame}: the bar {now_value} after {value}"
            );
        }
        assert!(
            now.lines >= before.lines,
            "frame {frame}: {} shown lines after {}",
            now.lines,
            before.lines
        );
        assert!(
            now.numbers.len() >= before.numbers.len()
                && now.numbers[..before.numbers.len()] == before.numbers[..],
            "frame {frame}: the rows {:?} after {:?}",
            now.numbers,
            before.numbers
        );
        ui.idle(1).await;
    }
    ui.wait_until_scanned().await;
    assert_eq!(ui.count_text(0), grouped(LINES), "the end");
    ui.wait_for("the shown lines at the end", LINES, |ui| ui.filtered().0)
        .await;
}

#[gpui_kit::test]
async fn ac14_continue_scans_on_from_where_it_stopped(cx: &mut TestAppContext) {
    check_continue(Mode::InPlace, cx).await;
}

#[gpui_kit::test]
async fn ac24_ac14_split(cx: &mut TestAppContext) {
    check_continue(Mode::Split, cx).await;
}

#[gpui_kit::test]
async fn ac24_ac14_a_file_that_is_still_indexed(cx: &mut TestAppContext) {
    let huge = huge_file();
    let mut ui = Ui::start(file(&huge.path), cx).await;
    ui.wait_for_lines(1).await;
    ui.add(&Chip::include("first"));
    ui.wait_for_chip(0, |count| count == "300…").await;
    ui.stop_key();
    assert_eq!(ui.count_text(0), "300 (stopped)");
    let value = ui.bar(0).expect("the stopped chip has no bar");
    let rows = ui.shown();
    ui.run_item();
    ui.idle(2).await;
    assert_eq!(ui.count_text(0), "300…", "after continuing");
    let now = ui.bar(0).expect("no bar after continuing");
    assert!(now >= value, "the bar {now} after {value}");
    assert_eq!(ui.shown(), rows, "the shown lines");
    assert_eq!(ui.item(), (STOP.to_string(), false), "the item");
    ui.close();
}

#[gpui_kit::test]
async fn ac14_a_stopped_chip_that_is_off_scans_when_on_after_continuing(cx: &mut TestAppContext) {
    let mut ui = endless(Mode::InPlace, cx).await;
    ui.add(&Chip::include("ERROR"));
    ui.wait_for_chip(1, |count| !count.is_empty()).await;
    ui.stop_key();
    let stopped = ui.count_text(1);
    assert!(is_stopped(&stopped), "chip 1 shows {stopped:?}");
    ui.click_chip(1);
    assert!(!ui.chip(1).on, "chip 1 is still on");
    assert_eq!(ui.item(), (CONTINUE.to_string(), false), "the item");
    ui.run_item();
    assert!(is_scanning(&ui.count_text(0)), "chip 0 after continuing");
    ui.click_chip(1);
    let count = ui.count_text(1);
    assert!(is_scanning(&count), "chip 1 on after continuing: {count:?}");
    assert!(
        count_of(&count) >= count_of(&stopped),
        "chip 1 shows {count:?} after {stopped:?}"
    );
    ui.close();
}

async fn check_stop_and_continue(mode: Mode, cx: &mut TestAppContext) {
    let mut ui = growing(mode, cx).await;
    let mut last = stop_growing(&mut ui).await;
    ui.run_item();
    for round in 1..3 {
        ui.wait_for_count_above(0, last + LINES / 20).await;
        ui.stop_key();
        let count = ui.count_text(0);
        assert!(is_stopped(&count), "round {round}: not stopped, {count:?}");
        last = count_of(&count);
        assert_eq!(ui.item(), (CONTINUE.to_string(), false), "round {round}");
        ui.run_item();
        assert!(
            !is_stopped(&ui.count_text(0)),
            "round {round}: not continued"
        );
    }
    ui.wait_until_scanned().await;
    assert_eq!(ui.count_text(0), grouped(LINES), "the number at the end");
    ui.wait_for(
        "the status bar at the end",
        (status::filtered(LINES, LINES), String::new()),
        Ui::status,
    )
    .await;
    assert_eq!(ui.filtered().0, LINES, "the shown lines");
    assert_eq!(ui.item(), (STOP.to_string(), true), "the item at the end");

    let pane = filtered_pane(&mut ui);
    let log = SyntheticLog::new(LINES);
    for top in [7_654_321, LINES / 2 + 3, 1_234] {
        ui.scroll_in(pane, top, 0.0);
        let rows = ui.rows_in(pane);
        assert!(rows.len() > 5, "only {} rows at {top}", rows.len());
        for (row, (line, number, text)) in rows.iter().enumerate() {
            let index = top + row as u64;
            assert_eq!((*line, *number), (index, index + 1), "row {row} at {top}");
            assert_eq!(Some(text.clone()), log.line(index), "line {}", index + 1);
        }
    }
}

#[gpui_kit::test]
async fn ac15_stopped_and_continued_ends_as_never_stopped(cx: &mut TestAppContext) {
    check_stop_and_continue(Mode::InPlace, cx).await;
}

#[gpui_kit::test]
async fn ac24_ac15_split(cx: &mut TestAppContext) {
    check_stop_and_continue(Mode::Split, cx).await;
}

// What a stopped chip keeps

#[gpui_kit::test]
async fn ac16_a_stopped_chip_stays_stopped(cx: &mut TestAppContext) {
    let mut ui = growing(Mode::InPlace, cx).await;
    stop_growing(&mut ui).await;
    let kept = (ui.count_text(0), ui.bar(0));
    assert!(kept.1.is_some(), "the stopped chip has no bar");

    ui.click_chip(0);
    assert!(!ui.chip(0).on, "the chip is still on");
    assert_eq!(
        (ui.count_text(0), ui.bar(0)),
        (String::new(), None),
        "off: no number and no bar"
    );
    ui.click_chip(0);
    assert_eq!((ui.count_text(0), ui.bar(0)), kept, "off and on again");

    ui.switch();
    assert!(!ui.is_in_place(), "not split");
    assert_eq!((ui.count_text(0), ui.bar(0)), kept, "split");
    ui.switch();
    assert!(ui.is_in_place(), "not in place");
    assert_eq!((ui.count_text(0), ui.bar(0)), kept, "in place again");

    ui.add(&Chip::include("INFO"));
    assert_eq!(ui.chip_count(), 2, "INFO was not added");
    assert_eq!((ui.count_text(0), ui.bar(0)), kept, "another chip added");

    ui.click_chip(1);
    assert!(!ui.chip(1).on, "INFO is still on");
    assert_eq!((ui.count_text(0), ui.bar(0)), kept, "another chip off");
    ui.click_chip(1);
    assert!(ui.chip(1).on, "INFO is off");
    assert_eq!((ui.count_text(0), ui.bar(0)), kept, "another chip on");

    ui.double_click_chip(1);
    ui.enter("ERROR", false, false, Way::Enter);
    assert_eq!(ui.chip(1).label, Chip::include("ERROR").label(), "changed");
    assert_eq!((ui.count_text(0), ui.bar(0)), kept, "another chip changed");

    ui.remove_chip(1);
    assert_eq!(ui.chip_count(), 1, "ERROR was not removed");
    assert_eq!((ui.count_text(0), ui.bar(0)), kept, "another chip removed");
    assert_eq!(ui.item(), (CONTINUE.to_string(), false), "the item");
    ui.close();
}

#[gpui_kit::test]
async fn ac17_a_chip_added_while_others_are_stopped_scans(cx: &mut TestAppContext) {
    let mut ui = endless(Mode::InPlace, cx).await;
    ui.stop_key();
    let stopped = ui.count_text(0);
    assert!(is_stopped(&stopped), "chip 0 shows {stopped:?}");
    assert_eq!(
        ui.item(),
        (CONTINUE.to_string(), false),
        "before the new chip"
    );
    ui.add(&Chip::include("ERROR"));
    ui.wait_for_chip(1, |count| !count.is_empty()).await;
    let count = ui.count_text(1);
    assert!(is_scanning(&count), "the new chip shows {count:?}");
    assert_eq!(
        ui.item(),
        (STOP.to_string(), false),
        "while the new chip scans"
    );
    ui.idle(10).await;
    assert_eq!(ui.count_text(0), stopped, "the stopped chip");
    assert!(is_scanning(&ui.count_text(1)), "the new chip");
    ui.close();
}

#[gpui_kit::test]
async fn ac17_continue_filtering_again_once_the_new_chip_ended(cx: &mut TestAppContext) {
    let mut ui = growing(Mode::InPlace, cx).await;
    stop_growing(&mut ui).await;
    let stopped = ui.count_text(0);
    ui.add(&Chip::include("INFO"));
    assert!(is_scanning(&ui.count_text(1)), "the new chip does not scan");
    assert_eq!(
        ui.item(),
        (STOP.to_string(), false),
        "while the new chip scans"
    );
    ui.wait_for_chip(1, |count| !count.is_empty() && !is_scanning(count))
        .await;
    assert!(!is_stopped(&ui.count_text(1)), "the new chip was stopped");
    assert_eq!(ui.count_text(0), stopped, "the stopped chip");
    ui.wait_for(
        "the item once the new chip ended",
        (CONTINUE.to_string(), false),
        |ui| ui.item(),
    )
    .await;
    ui.close();
}

#[gpui_kit::test]
async fn ac18_a_stopped_chip_changed_to_another_text(cx: &mut TestAppContext) {
    let mut ui = growing(Mode::InPlace, cx).await;
    stop_growing(&mut ui).await;
    ui.double_click_chip(0);
    ui.enter("erver", false, false, Way::Enter);
    assert_eq!(ui.chip(0).label, Chip::include("erver").label(), "changed");
    let count = ui.count_text(0);
    assert!(!is_stopped(&count), "the changed chip shows {count:?}");
    ui.wait_until_scanned().await;
    assert_eq!(ui.count_text(0), grouped(LINES), "the end");
}

#[gpui_kit::test]
async fn ac18_a_stopped_chip_changed_to_the_same_text_as_exclude(cx: &mut TestAppContext) {
    let mut ui = growing(Mode::InPlace, cx).await;
    stop_growing(&mut ui).await;
    ui.double_click_chip(0);
    ui.enter(ALL, false, false, Way::ShiftEnter);
    assert_eq!(ui.chip(0).label, Chip::exclude(ALL).label(), "changed");
    let count = ui.count_text(0);
    assert!(!is_stopped(&count), "the changed chip shows {count:?}");
    ui.wait_until_scanned().await;
    assert_eq!(ui.count_text(0), grouped(LINES), "the end");
    ui.wait_for_line_count(0).await;
}

#[gpui_kit::test]
async fn ac19_another_file_ends_the_stop(cx: &mut TestAppContext) {
    let dir = temp_dir();
    let table = lines_file(&dir, "table.log", &TABLE);
    let mut ui = endless(Mode::InPlace, cx).await;
    ui.add(&Chip::include("ERROR"));
    ui.wait_for_chip(1, |count| !count.is_empty()).await;
    ui.stop_key();
    assert!(is_stopped(&ui.count_text(0)), "chip 0 is not stopped");
    assert!(is_stopped(&ui.count_text(1)), "chip 1 is not stopped");
    ui.click_chip(1);
    assert!(!ui.chip(1).on, "chip 1 is still on");

    ui.choose(&table);
    ui.wait_for_status("2 of 6 lines").await;
    ui.wait_until_scanned().await;
    assert_eq!(ui.count_text(0), "2", "chip 0 on the new file");
    assert_eq!(ui.item(), (STOP.to_string(), true), "the item");
    let size = size_of(&table);
    ui.wait_for("the right text", size, |ui| ui.right()).await;

    ui.click_chip(1);
    ui.wait_until_scanned().await;
    assert_eq!(ui.count_text(1), "3", "chip 1 on again");
    assert_eq!(ui.item(), (STOP.to_string(), true), "the item");
}

#[gpui_kit::test]
async fn ac20_the_last_stopped_chip_removed(cx: &mut TestAppContext) {
    let mut ui = endless(Mode::InPlace, cx).await;
    ui.stop_key();
    assert_eq!(ui.right(), status::FILTERING_STOPPED);
    ui.remove_chip(0);
    assert_eq!(ui.chip_count(), 0, "the chip was not removed");
    assert_eq!(ui.item(), (STOP.to_string(), true), "the item");
    assert_eq!(ui.right(), "", "the right text of a generated log");
    ui.close();
}

#[gpui_kit::test]
async fn ac20_one_of_two_stopped_chips_removed(cx: &mut TestAppContext) {
    let mut ui = endless(Mode::InPlace, cx).await;
    ui.add(&Chip::include("ERROR"));
    ui.wait_for_chip(1, |count| !count.is_empty()).await;
    ui.stop_key();
    ui.remove_chip(1);
    assert_eq!(ui.chip_count(), 1, "the chip was not removed");
    assert!(is_stopped(&ui.count_text(0)), "chip 0 is not stopped");
    assert_eq!(ui.item(), (CONTINUE.to_string(), false), "the item");
    assert_eq!(ui.right(), status::FILTERING_STOPPED, "the right text");
    ui.remove_chip(0);
    assert_eq!(
        ui.item(),
        (STOP.to_string(), true),
        "the item without chips"
    );
    assert_eq!(ui.right(), "", "the right text without chips");
    ui.close();
}
