//! A change of a chip that changes nothing, or only its role, does not scan
//! again. Spec 23-2, AC-12 to AC-15.
//!
//! The file is cut to 0 bytes once the chips have looked at all lines: a chip
//! that scanned again would show `0 (incomplete)`.

use gpui_kit::TestAppContext;
use tempfile::TempDir;

use crate::chip_ui::{rest, table};
use crate::files::{temp_dir, write_file};
use crate::filter_ui::{Chip, Ui, Way, count_of, cut, file, is_final, keep_drop};
use crate::scan_ui::{CONTINUE, Mode, Scans as _, assert_near, growing, open, stop_growing};

/// The table of AC-10 of spec M3-2 with `chips`, which have looked at all
/// lines, and then the file cut to 0 bytes.
async fn cut_table(mode: Mode, chips: &[Chip], cx: &mut TestAppContext) -> (TempDir, Ui) {
    let (dir, mut ui) = table(mode, cx).await;
    for chip in chips {
        ui.add(chip);
    }
    rest(&mut ui).await;
    cut(&dir.path().join("table.log"), 0);
    (dir, ui)
}

/// Submits a change of chip `n` in `way`, with its text and toggles as they
/// are.
async fn submit_unchanged(ui: &mut Ui, n: usize, way: Way) {
    ui.double_click_chip(n);
    ui.submit(way);
    rest(ui).await;
}

// The same again

async fn assert_not_scanned(mode: Mode, way: Way, cx: &mut TestAppContext) {
    let chips = [Chip::include("error"), Chip::exclude("a.b").regex().case()];
    let n = chips
        .iter()
        .position(|chip| chip.kind == way.kind())
        .expect("a chip of this kind");
    let (_dir, mut ui) = cut_table(mode, &chips, cx).await;
    let before = ui.chips();
    assert_eq!([&before[0].count, &before[1].count], ["3", "2"]);
    assert_eq!(ui.filtered(), (2, vec![4, 5]), "before");
    submit_unchanged(&mut ui, n, way).await;
    assert_eq!(ui.chips(), before, "the chips after {way:?}");
    assert_eq!(ui.filtered(), (2, vec![4, 5]), "after {way:?}");
    assert_eq!(ui.left_status(), "2 of 6 lines", "after {way:?}");
}

#[gpui_kit::test]
async fn ac12_enter_for_an_include_chip(cx: &mut TestAppContext) {
    assert_not_scanned(Mode::InPlace, Way::Enter, cx).await;
}

#[gpui_kit::test]
async fn ac12_shift_enter_for_an_exclude_chip(cx: &mut TestAppContext) {
    assert_not_scanned(Mode::InPlace, Way::ShiftEnter, cx).await;
}

#[gpui_kit::test]
async fn ac12_the_button_include_split(cx: &mut TestAppContext) {
    assert_not_scanned(Mode::Split, Way::IncludeButton, cx).await;
}

#[gpui_kit::test]
async fn ac12_the_button_exclude_split(cx: &mut TestAppContext) {
    assert_not_scanned(Mode::Split, Way::ExcludeButton, cx).await;
}

#[gpui_kit::test]
async fn ac12_the_same_text_typed_again(cx: &mut TestAppContext) {
    let (_dir, mut ui) = cut_table(Mode::InPlace, &[Chip::include("error")], cx).await;
    ui.double_click_chip(0);
    ui.enter("error", false, false, Way::Enter);
    rest(&mut ui).await;
    assert_eq!(ui.chip(0).count, "3");
    assert_eq!(ui.shown(), (3, vec![2, 4, 5]));
}

// Another role

async fn assert_role_changes(mode: Mode, way: Way, cx: &mut TestAppContext) {
    let (include, exclude) = (Chip::include("error"), Chip::exclude("error"));
    let passing = (3, vec![2, 4, 5]);
    let others = (3, vec![1, 3, 6]);
    let (from, to, before, after) = if way.kind() == exclude.kind {
        (include, exclude, passing, others)
    } else {
        (exclude, include, others, passing)
    };
    let (_dir, mut ui) = cut_table(mode, std::slice::from_ref(&from), cx).await;
    assert_eq!(ui.chip(0).count, "3", "before");
    assert_eq!(ui.filtered(), before, "before");
    submit_unchanged(&mut ui, 0, way).await;
    assert_eq!(ui.labels(), [to.label()], "after {way:?}");
    assert!(ui.chip(0).on, "the chip is off after {way:?}");
    assert_eq!(ui.chip(0).count, "3", "the number after {way:?}");
    assert_eq!(ui.filtered(), after, "the shown lines after {way:?}");
}

#[gpui_kit::test]
async fn ac13_include_to_exclude_with_shift_enter(cx: &mut TestAppContext) {
    assert_role_changes(Mode::InPlace, Way::ShiftEnter, cx).await;
}

#[gpui_kit::test]
async fn ac13_exclude_to_include_with_enter(cx: &mut TestAppContext) {
    assert_role_changes(Mode::InPlace, Way::Enter, cx).await;
}

#[gpui_kit::test]
async fn ac13_include_to_exclude_with_the_button_split(cx: &mut TestAppContext) {
    assert_role_changes(Mode::Split, Way::ExcludeButton, cx).await;
}

#[gpui_kit::test]
async fn ac13_exclude_to_include_with_the_button_split(cx: &mut TestAppContext) {
    assert_role_changes(Mode::Split, Way::IncludeButton, cx).await;
}

// The chip afterwards

async fn assert_on_in_place_and_colored(way: Way, cx: &mut TestAppContext) {
    let chips = [
        Chip::include("disk"),
        Chip::include("ERROR").case(),
        Chip::include("idle"),
    ];
    let (_dir, mut ui) = cut_table(Mode::InPlace, &chips, cx).await;
    ui.click_chip(1);
    assert!(!ui.chip(1).on, "the chip is still on");
    let colors: Vec<_> = (0..3).map(|n| ui.chip_color(n)).collect();
    ui.set_toggles(true, false);
    ui.double_click_chip(1);
    assert_eq!(ui.toggles(), (false, true), "during the change");
    ui.submit(way);
    rest(&mut ui).await;
    let mut labels: Vec<String> = chips.iter().map(Chip::label).collect();
    labels[1] = Chip {
        kind: way.kind(),
        ..chips[1].clone()
    }
    .label();
    assert_eq!(ui.labels(), labels, "the places after {way:?}");
    assert!(ui.chip(1).on, "the chip is off after {way:?}");
    let now: Vec<_> = (0..3).map(|n| ui.chip_color(n)).collect();
    assert_eq!(now, colors, "the colors after {way:?}");
    assert_eq!(ui.field(), "", "the field after {way:?}");
    assert!(ui.field_focused(), "the keys after {way:?}");
    assert_eq!(ui.toggles(), (true, false), "the toggles after {way:?}");
    assert_eq!(ui.chip(1).count, "2", "the number after {way:?}");

    ui.type_text("start");
    ui.submit(Way::Enter);
    assert_eq!(ui.chip_count(), 4, "the change goes on after {way:?}");
}

#[gpui_kit::test]
async fn ac14_a_chip_that_was_off_with_the_same_role(cx: &mut TestAppContext) {
    assert_on_in_place_and_colored(Way::Enter, cx).await;
}

#[gpui_kit::test]
async fn ac14_a_chip_that_was_off_with_another_role(cx: &mut TestAppContext) {
    assert_on_in_place_and_colored(Way::ShiftEnter, cx).await;
}

async fn assert_still_stopped(mode: Mode, way: Way, off: bool, cx: &mut TestAppContext) {
    let mut ui = growing(mode, cx).await;
    stop_growing(&mut ui).await;
    let count = ui.count_text(0);
    let bar = ui.bar(0).expect("the stopped chip has no bar");
    if off {
        ui.click_chip(0);
    }
    ui.double_click_chip(0);
    ui.submit(way);
    for frame in 0..20 {
        ui.idle(1).await;
        assert!(ui.chip(0).on, "{way:?}: the chip is off");
        assert_eq!(
            ui.count_text(0),
            count,
            "{way:?}: the number, frame {frame}"
        );
        let now = ui.bar(0).expect("the stopped chip lost its bar");
        assert_near(now, bar, 0.01, "the bar");
        assert_eq!(
            ui.item(),
            (CONTINUE.to_string(), false),
            "{way:?}: the item"
        );
    }
    ui.close();
}

#[gpui_kit::test]
async fn ac14_a_stopped_chip_is_still_stopped_with_the_same_role(cx: &mut TestAppContext) {
    assert_still_stopped(Mode::InPlace, Way::Enter, false, cx).await;
}

#[gpui_kit::test]
async fn ac14_a_stopped_chip_is_still_stopped_with_another_role(cx: &mut TestAppContext) {
    assert_still_stopped(Mode::Split, Way::ShiftEnter, false, cx).await;
}

#[gpui_kit::test]
async fn ac14_a_stopped_chip_that_was_off_is_still_stopped(cx: &mut TestAppContext) {
    assert_still_stopped(Mode::InPlace, Way::Enter, true, cx).await;
}

/// The file is cut in the middle before the scan, and to nothing after it.
async fn assert_still_incomplete(way: Way, cx: &mut TestAppContext) {
    // More than the 4 MiB that are read at a time in each half.
    let lines = 1_000_000;
    let bytes = keep_drop(lines);
    assert!(bytes.len() <= 20_000_000, "{} bytes", bytes.len());
    let dir = temp_dir();
    let path = write_file(&dir, "keep.log", &bytes);
    let mut ui = open(Mode::InPlace, file(&path), cx).await;
    ui.wait_until_indexed("1,000,000 lines", &path).await;
    cut(&path, bytes.len() as u64 / 2);
    ui.add(&Chip::include("keep"));
    ui.wait_for_chip(0, is_final).await;
    let count = ui.chip(0).count;
    assert!(count.ends_with(" (incomplete)"), "the number {count:?}");
    assert!(count_of(&count) > 0, "nothing was found before the cut");
    cut(&path, 0);
    submit_unchanged(&mut ui, 0, way).await;
    assert_eq!(ui.chip(0).count, count, "the number after {way:?}");
}

#[gpui_kit::test]
async fn ac14_an_incomplete_chip_is_still_incomplete_with_the_same_role(cx: &mut TestAppContext) {
    assert_still_incomplete(Way::Enter, cx).await;
}

#[gpui_kit::test]
async fn ac14_an_incomplete_chip_is_still_incomplete_with_another_role(cx: &mut TestAppContext) {
    assert_still_incomplete(Way::ShiftEnter, cx).await;
}

// As today

async fn assert_scanned_again(text: &str, regex: bool, case: bool, cx: &mut TestAppContext) {
    let (_dir, mut ui) = cut_table(Mode::InPlace, &[Chip::include("error")], cx).await;
    ui.double_click_chip(0);
    ui.enter(text, regex, case, Way::Enter);
    rest(&mut ui).await;
    assert_eq!(ui.chip_count(), 1, "the chip was not changed");
    assert_eq!(
        ui.chip(0).count,
        "0 (incomplete)",
        "{text}, regex {regex}, match case {case}"
    );
    assert_eq!(ui.shown(), (0, vec![]), "the shown lines");
}

#[gpui_kit::test]
async fn ac15_another_text_scans_again(cx: &mut TestAppContext) {
    assert_scanned_again("disk", false, false, cx).await;
}

#[gpui_kit::test]
async fn ac15_the_regex_toggle_scans_again(cx: &mut TestAppContext) {
    assert_scanned_again("error", true, false, cx).await;
}

#[gpui_kit::test]
async fn ac15_the_case_toggle_scans_again(cx: &mut TestAppContext) {
    assert_scanned_again("error", false, true, cx).await;
}

#[gpui_kit::test]
async fn ac15_another_text_scans_from_line_1(cx: &mut TestAppContext) {
    let (_dir, mut ui) = table(Mode::InPlace, cx).await;
    ui.add(&Chip::include("idle"));
    ui.wait_for_shown(&[6]).await;
    ui.double_click_chip(0);
    ui.enter("info", false, false, Way::Enter);
    ui.wait_for_shown(&[1, 5]).await;
    assert_eq!(ui.chip(0).count, "2");
}
