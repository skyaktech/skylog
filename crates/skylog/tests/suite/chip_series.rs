//! A click with `click_count` 2 on a chip after a click on something else,
//! and after the mode was switched. Spec 23-3, AC-4 to AC-7, and spec 36,
//! AC-6, with two chips.

use gpui_kit::{TestAppContext, test::TestWindowExt as _};
use skylog::{
    filter_bar::{CHIP, EXCLUDE, FIELD, INCLUDE, MATCH_CASE, REGEX, REMOVE, SWITCH},
    status,
};
use tempfile::TempDir;

use crate::chip_ui::{
    LINES, Look, assert_lines_as_before, click, height, is_changing, looks, panes, rest, set_on,
    thousand,
};
use crate::files::{temp_dir, write_file};
use crate::filter_ui::{Chip, Shown, Ui, file};
use crate::scan_ui::{Mode, open};
use crate::split_ui::Split as _;

const MODES: [Mode; 2] = [Mode::InPlace, Mode::Split];

fn click_on_chip(ui: &mut Ui, n: usize, click_count: usize) {
    let at = ui.read(|window, _| window.within((CHIP, n)).find(SWITCH).bounds().center());
    click(ui, at, click_count);
}

fn click_remove(ui: &mut Ui, n: usize) {
    let at = ui.read(|window, _| window.within((CHIP, n)).find(REMOVE).bounds().center());
    let before = ui.chip_count();
    click(ui, at, 1);
    assert_eq!(ui.chip_count(), before - 1, "the × did not remove chip {n}");
}

#[track_caller]
fn assert_no_change(ui: &mut Ui, plain: f32, when: &str) {
    assert_eq!(ui.field(), "", "{when}: the field");
    for n in 0..ui.chip_count() {
        assert!(
            !is_changing(ui, n, plain),
            "{when}: chip {n} is being changed"
        );
    }
}

// A click on something else before

async fn assert_first_click_after(ids: &[&'static str], cx: &mut TestAppContext) {
    let (_dir, mut ui) = thousand(Mode::InPlace, cx).await;
    ui.add(&Chip::include("keep"));
    ui.press("escape");
    let plain = height(&mut ui, 0);
    for &id in ids {
        for on in [true, false] {
            let when = format!("{id}, then the chip that is on: {on}");
            // One click on the chip, a while before.
            set_on(&mut ui, 0, !on);
            ui.click_chip(0);
            rest(&mut ui).await;
            assert_eq!(ui.chip(0).on, on, "{when}: before");

            let at = ui.read(|window, _| window.find(id).bounds().center());
            click(&mut ui, at, 1);
            let toggles = ui.toggles();
            assert_eq!(ui.chip(0).on, on, "{when}: the first click");
            click_on_chip(&mut ui, 0, 2);
            ui.settle();
            assert_eq!(ui.chip(0).on, !on, "{when}: the chip was not switched");
            assert_no_change(&mut ui, plain, &when);
            assert_eq!(ui.toggles(), toggles, "{when}: the toggles");
        }
    }
}

#[gpui_kit::test]
async fn ac4_after_a_click_on_the_regex_toggle(cx: &mut TestAppContext) {
    assert_first_click_after(&[REGEX], cx).await;
}

#[gpui_kit::test]
async fn ac4_after_a_click_on_include_with_the_field_empty(cx: &mut TestAppContext) {
    assert_first_click_after(&[INCLUDE], cx).await;
}

#[gpui_kit::test]
async fn ac4_after_a_click_on_the_rest_of_the_controls(cx: &mut TestAppContext) {
    assert_first_click_after(&[MATCH_CASE, EXCLUDE], cx).await;
}

#[gpui_kit::test]
async fn ac4_after_a_click_in_the_field(cx: &mut TestAppContext) {
    assert_first_click_after(&[FIELD], cx).await;
}

/// 1,000 lines with the chips `drop` and `keep`, the second one on or off.
/// Tells how high a chip is that is not being changed.
async fn two_chips(mode: Mode, on: bool, cx: &mut TestAppContext) -> (TempDir, Ui, f32) {
    let (dir, mut ui) = thousand(mode, cx).await;
    ui.add(&Chip::include("drop"));
    ui.add(&Chip::include("keep"));
    ui.press("escape");
    set_on(&mut ui, 1, on);
    rest(&mut ui).await;
    let plain = height(&mut ui, 1);
    (dir, ui, plain)
}

async fn assert_switched_after_a_double_click(on: bool, cx: &mut TestAppContext) {
    for mode in MODES {
        let when = format!("{mode:?}, chip on: {on}");
        let (_dir, mut ui, plain) = two_chips(mode, on, cx).await;
        click_on_chip(&mut ui, 1, 1);
        click_on_chip(&mut ui, 1, 2);
        assert_eq!(ui.chip(1).on, on, "{when}: after the double-click");
        assert_eq!(ui.field(), "keep", "{when}: after the double-click");
        assert!(is_changing(&mut ui, 1, plain), "{when}: no change started");

        click_remove(&mut ui, 0);
        assert_eq!(ui.chip(0).label, "Include keep", "{when}");
        assert_eq!(ui.chip(0).on, on, "{when}: after the ×");
        click_on_chip(&mut ui, 0, 2);
        ui.settle();
        assert_eq!(ui.chip(0).on, !on, "{when}: the chip was not switched");
    }
}

#[gpui_kit::test]
async fn ac5_a_chip_that_is_on_after_a_double_click_and_a_remove(cx: &mut TestAppContext) {
    assert_switched_after_a_double_click(true, cx).await;
}

#[gpui_kit::test]
async fn ac5_a_chip_that_is_off_after_a_double_click_and_a_remove(cx: &mut TestAppContext) {
    assert_switched_after_a_double_click(false, cx).await;
}

async fn assert_no_change_after_a_single_click(on: bool, cx: &mut TestAppContext) {
    for mode in MODES {
        let when = format!("{mode:?}, chip on: {on}");
        let (_dir, mut ui, plain) = two_chips(mode, on, cx).await;
        click_on_chip(&mut ui, 1, 1);
        assert_eq!(ui.chip(1).on, !on, "{when}: after the first click");
        click_remove(&mut ui, 0);
        assert_eq!(ui.chip(0).on, !on, "{when}: after the ×");
        click_on_chip(&mut ui, 0, 2);
        ui.settle();
        assert_eq!(ui.chip(0).label, "Include keep", "{when}");
        assert_eq!(ui.chip(0).on, on, "{when}: the chip was not switched");
        assert_no_change(&mut ui, plain, &when);
    }
}

#[gpui_kit::test]
async fn ac6_a_chip_that_is_on_after_a_single_click_and_a_remove(cx: &mut TestAppContext) {
    assert_no_change_after_a_single_click(true, cx).await;
}

#[gpui_kit::test]
async fn ac6_a_chip_that_is_off_after_a_single_click_and_a_remove(cx: &mut TestAppContext) {
    assert_no_change_after_a_single_click(false, cx).await;
}

// The mode switched between the clicks

/// Frames between the clicks and the switch: none, and enough for the lines
/// to come.
const PACES: [usize; 2] = [0, 5];

/// 1,000 lines, every tenth with `ten`, and `first` as the number of the
/// first one.
fn tens(first: u64) -> Vec<u8> {
    (0..LINES)
        .map(|index| {
            let word = if index % 10 == 0 { "ten" } else { "other" };
            format!("{word} {}\n", first + index)
        })
        .collect::<String>()
        .into_bytes()
}

/// What a window shows after a click on the first chip, a switch of the mode,
/// and a click on it with the `click_count` `last`.
struct After {
    chip: Shown,
    /// The other chips, before the first click and after the last one.
    others: [Vec<Shown>; 2],
    field: String,
    changing: bool,
    looks: Vec<Look>,
}

async fn after_a_switch(
    mode: Mode,
    log: &[u8],
    chips: &[Chip],
    on: bool,
    pace: usize,
    last: usize,
    cx: &mut TestAppContext,
) -> After {
    let dir = temp_dir();
    let path = write_file(&dir, "tens.log", log);
    let mut ui = open(mode, file(&path), cx).await;
    ui.wait_until_indexed(&status::lines(LINES), &path).await;
    for chip in chips {
        ui.add(chip);
    }
    ui.press("escape");
    rest(&mut ui).await;
    set_on(&mut ui, 0, on);
    rest(&mut ui).await;
    let plain = height(&mut ui, 0);
    for pane in panes(&mut ui) {
        let middle = ui.count_in(pane) / 2;
        ui.scroll_in(pane, middle, 7.0);
    }
    rest(&mut ui).await;
    let others = ui.chips()[1..].to_vec();

    click_on_chip(&mut ui, 0, 1);
    ui.idle(pace).await;
    assert_eq!(ui.chip(0).on, !on, "the first click");
    let in_place = ui.is_in_place();
    ui.press("secondary-alt-s");
    ui.idle(pace).await;
    assert_ne!(ui.is_in_place(), in_place, "Cmd-Option-S");
    click_on_chip(&mut ui, 0, last);
    rest(&mut ui).await;
    let after = After {
        chip: ui.chip(0),
        others: [others, ui.chips()[1..].to_vec()],
        field: ui.field(),
        changing: is_changing(&mut ui, 0, plain),
        looks: looks(&mut ui),
    };
    ui.close();
    after
}

async fn assert_only_the_chip_goes_back(mode: Mode, on: bool, cx: &mut TestAppContext) {
    let (log, chips) = (tens(0), [Chip::include("ten")]);
    for pace in PACES {
        let when = format!("from {mode:?}, chip on: {on}, {pace} frames between");
        let plain = after_a_switch(mode, &log, &chips, on, pace, 1, cx).await;
        assert_eq!(plain.chip.on, on, "{when}: after a plain click");
        assert!(!plain.changing, "{when}: a plain click started a change");
        assert_eq!(plain.field, "", "{when}: after a plain click");

        let double = after_a_switch(mode, &log, &chips, on, pace, 2, cx).await;
        assert_eq!(double.chip, plain.chip, "{when}: the chip");
        assert_eq!(double.field, "ten", "{when}: the field");
        assert!(double.changing, "{when}: no change started");
        assert_lines_as_before(&double.looks, &plain.looks, &when);
    }
}

#[gpui_kit::test]
async fn ac7_from_split_with_a_chip_that_is_on(cx: &mut TestAppContext) {
    assert_only_the_chip_goes_back(Mode::Split, true, cx).await;
}

#[gpui_kit::test]
async fn ac7_from_split_with_a_chip_that_is_off(cx: &mut TestAppContext) {
    assert_only_the_chip_goes_back(Mode::Split, false, cx).await;
}

#[gpui_kit::test]
async fn ac7_from_in_place_with_a_chip_that_is_on(cx: &mut TestAppContext) {
    assert_only_the_chip_goes_back(Mode::InPlace, true, cx).await;
}

#[gpui_kit::test]
async fn ac7_from_in_place_with_a_chip_that_is_off(cx: &mut TestAppContext) {
    assert_only_the_chip_goes_back(Mode::InPlace, false, cx).await;
}

// The same with two chips: spec 36, AC-6

/// Chip A has every tenth line, chip B every line with a `5` in its number.
/// Both include, and B is on.
async fn assert_only_chip_a_goes_back(mode: Mode, on: bool, cx: &mut TestAppContext) {
    let (log, chips) = (tens(1), [Chip::include("ten"), Chip::include("5")]);
    for pace in PACES {
        let when = format!("from {mode:?}, chip A on: {on}, {pace} frames between");
        let plain = after_a_switch(mode, &log, &chips, on, pace, 1, cx).await;
        assert_eq!(plain.chip.on, on, "{when}: chip A after a plain click");
        assert!(!plain.changing, "{when}: a plain click started a change");

        let double = after_a_switch(mode, &log, &chips, on, pace, 2, cx).await;
        assert_eq!(double.chip, plain.chip, "{when}: chip A");
        assert_eq!(double.field, "ten", "{when}: the field");
        assert!(double.changing, "{when}: no change of chip A started");
        let [before, after] = &double.others;
        assert_eq!(before.len(), 1, "{when}: chips beside chip A");
        assert!(before[0].on, "{when}: chip B was off before the clicks");
        assert_eq!(after, before, "{when}: chip B");
        assert_lines_as_before(&double.looks, &plain.looks, &when);
    }
}

#[gpui_kit::test]
async fn spec_36_ac6_from_split_with_chip_a_on(cx: &mut TestAppContext) {
    assert_only_chip_a_goes_back(Mode::Split, true, cx).await;
}

#[gpui_kit::test]
async fn spec_36_ac6_from_split_with_chip_a_off(cx: &mut TestAppContext) {
    assert_only_chip_a_goes_back(Mode::Split, false, cx).await;
}

#[gpui_kit::test]
async fn spec_36_ac6_from_in_place_with_chip_a_on(cx: &mut TestAppContext) {
    assert_only_chip_a_goes_back(Mode::InPlace, true, cx).await;
}

#[gpui_kit::test]
async fn spec_36_ac6_from_in_place_with_chip_a_off(cx: &mut TestAppContext) {
    assert_only_chip_a_goes_back(Mode::InPlace, false, cx).await;
}
