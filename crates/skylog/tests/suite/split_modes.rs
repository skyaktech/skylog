//! The two modes, split and in place, and the panes of a split window. Spec
//! M3-3, AC-1 to AC-11.
//!
//! Line numbers are those on screen, counted from 1.

use gpui_kit::{TestAppContext, test::TestWindowExt as _};
use skylog::{
    filter_bar::BAR,
    main_view::{LOG_PANE, MATCHES_PANE, STATUS_LEFT},
};
use skylog_core::selection::TextPosition;

use crate::files::{numbered, temp_dir, write_file};
use crate::filter_ui::{
    Chip, NO_MATCH, TABLE, Ui, file, generated, keep_drop, keep_drop_line, lines_file, text_field,
};
use crate::split_ui::{
    Pane, Split as _, kept, lies_within, menu_checked, menu_items, shows_within, split, split_file,
};

const MENU: &str = "Filter";
const ITEM: &str = "Filter in Place";

/// Asserts the mode, through `is_in_place` and the checkmark.
#[track_caller]
fn assert_mode(ui: &mut Ui, in_place: bool, when: &str) {
    assert_eq!(ui.is_in_place(), in_place, "{when}: is_in_place");
    let checked = ui.cx.update(|cx| menu_checked(MENU, ITEM, cx));
    assert_eq!(checked, in_place, "{when}: the checkmark");
}

/// The table of AC-10 of spec M3-2, split.
async fn table(cx: &mut TestAppContext) -> (tempfile::TempDir, Ui) {
    let dir = temp_dir();
    let path = lines_file(&dir, "table.log", &TABLE);
    let mut ui = split(file(&path), cx).await;
    ui.wait_until_indexed("6 lines", &path).await;
    (dir, ui)
}

fn table_rows(numbers: &[u64]) -> Vec<(u64, u64, String)> {
    numbers
        .iter()
        .enumerate()
        .map(|(row, &number)| (row as u64, number, TABLE[number as usize - 1].to_string()))
        .collect()
}

// The two modes

#[gpui_kit::test]
async fn ac1_a_window_starts_split(cx: &mut TestAppContext) {
    let (_dir, mut ui) = table(cx).await;
    assert_mode(&mut ui, false, "at the start");
    let items = cx.update(|cx| menu_items(MENU, cx));
    let at = |name: &str| {
        items
            .iter()
            .position(|found| found == name)
            .unwrap_or_else(|| panic!("no item {name} in {items:?}"))
    };
    assert_eq!(at(ITEM), at("Add Filter") + 1, "the items {items:?}");
}

#[gpui_kit::test]
async fn ac1_cmd_option_s_switches_to_in_place_and_back(cx: &mut TestAppContext) {
    let (_dir, mut ui) = table(cx).await;
    ui.switch();
    assert_mode(&mut ui, true, "after one Cmd-Option-S");
    ui.switch();
    assert_mode(&mut ui, false, "after two");
    ui.switch();
    assert_mode(&mut ui, true, "after three");
}

#[gpui_kit::test]
async fn ac1_the_menu_item_switches_to_in_place_and_back(cx: &mut TestAppContext) {
    let (_dir, mut ui) = table(cx).await;
    ui.menu(MENU, ITEM);
    assert_mode(&mut ui, true, "after the item once");
    ui.menu(MENU, ITEM);
    assert_mode(&mut ui, false, "after the item twice");
    ui.switch();
    ui.menu(MENU, ITEM);
    assert_mode(&mut ui, false, "after the key and the item");
}

#[gpui_kit::test]
async fn ac2_the_switch_works_without_a_log(cx: &mut TestAppContext) {
    let mut ui = split(Default::default(), cx).await;
    ui.switch();
    assert_mode(&mut ui, true, "Cmd-Option-S without a log");
    ui.menu(MENU, ITEM);
    assert_mode(&mut ui, false, "the item without a log");
    assert_eq!(ui.alert(), None);
    assert!(ui.shows("No file open"));
}

#[gpui_kit::test]
async fn ac2_the_field_keeps_the_keys_and_its_text(cx: &mut TestAppContext) {
    let (_dir, mut ui) = table(cx).await;
    ui.add(&Chip::include("error"));
    ui.wait_for_lower_count(3).await;
    ui.type_text("abc");
    assert!(ui.field_focused());
    ui.switch();
    assert_mode(&mut ui, true, "from the field");
    assert_eq!(ui.field(), "abc", "the text of the field");
    assert!(ui.field_focused(), "the field lost the keys");
    ui.menu(MENU, ITEM);
    assert_mode(&mut ui, false, "with the item from the field");
    assert_eq!(ui.field(), "abc", "the text of the field");
    assert!(ui.field_focused(), "the field lost the keys");
    ui.type_text("d");
    assert_eq!(ui.field(), "abcd", "typed after the switches");
}

#[gpui_kit::test]
async fn ac2_while_go_to_line_is_open_the_switch_does_nothing(cx: &mut TestAppContext) {
    let (_dir, mut ui) = table(cx).await;
    ui.add(&Chip::include("error"));
    ui.press("escape");
    ui.wait_for_lower_count(3).await;
    ui.press("cmd-l");
    ui.settle();
    ui.type_text("4");
    ui.switch();
    assert_mode(&mut ui, false, "Cmd-Option-S with Go to Line open");
    assert!(ui.has_lower(), "the lower pane went after Cmd-Option-S");
    let line = ui.read(|window, _| text_field(window, "Line"));
    assert_eq!(
        line,
        Some(("4".to_string(), true)),
        "the dialog lost the keys or its text after Cmd-Option-S"
    );
    ui.menu(MENU, ITEM);
    assert_mode(&mut ui, false, "the item with Go to Line open");
    assert!(ui.has_lower(), "the lower pane went after the item");
    let line = ui.read(|window, _| text_field(window, "Line"));
    assert_eq!(
        line,
        Some(("4".to_string(), true)),
        "the dialog lost the keys or its text after the item"
    );
}

#[gpui_kit::test]
async fn ac2_another_file_opens_in_the_mode_of_the_window(cx: &mut TestAppContext) {
    let (dir, mut ui) = table(cx).await;
    let second = lines_file(&dir, "second.log", &["ok", "error one", "error two"]);
    let third = lines_file(&dir, "third.log", &["error 1", "fine", "error 3", "x"]);
    ui.add(&Chip::include("error"));
    ui.press("escape");
    ui.wait_for_lower_count(3).await;

    ui.choose(&second);
    ui.wait_for_status("2 of 3 lines").await;
    ui.wait_for_lower_count(2).await;
    assert_mode(&mut ui, false, "the second file");
    assert_eq!(ui.count_in(Pane::Upper), 3, "the upper pane of the second");

    ui.switch();
    assert_mode(&mut ui, true, "switched");
    ui.choose(&third);
    ui.wait_for_status("2 of 4 lines").await;
    ui.wait_for_shown(&[1, 3]).await;
    assert_mode(&mut ui, true, "the third file");
    assert!(!ui.has_lower(), "a lower pane in place");
}

#[gpui_kit::test]
async fn ac3_in_place_there_is_no_lower_pane(cx: &mut TestAppContext) {
    let (_dir, mut ui) = table(cx).await;
    ui.add(&Chip::include("error"));
    ui.wait_for_lower_count(3).await;
    ui.switch();
    ui.wait_for_shown(&[2, 4, 5]).await;
    assert!(!ui.has_lower(), "matches_view in place");
    assert!(!ui.has(MATCHES_PANE), "the element of the lower pane");
    assert_eq!(ui.rows(), table_rows(&[2, 4, 5]), "the rows in place");
}

#[gpui_kit::test]
async fn ac4_without_chips_a_switch_changes_nothing_on_screen(cx: &mut TestAppContext) {
    let (_dir, mut ui) = split_file("keep.log", &keep_drop(1_000), 1_000, cx).await;
    ui.add(&Chip::include("keep"));
    ui.click_chip(0);
    ui.press("escape");
    ui.wait_for_log_focus().await;
    ui.scroll_to(300, 7.0);
    ui.click_number(310);
    let rows = ui.rows();
    let state = ui.state(Pane::Upper);
    let bounds = ui.bounds_of(Pane::Upper);
    let status = ui.status();
    for when in ["in place", "split again"] {
        ui.switch();
        assert_eq!(
            ui.state(Pane::Upper),
            state,
            "{when}: position or selection"
        );
        assert_eq!(ui.rows(), rows, "{when}: the rows");
        assert_eq!(ui.bounds_of(Pane::Upper), bounds, "{when}: the pane");
        assert_eq!(ui.status(), status, "{when}: the status bar");
        assert!(!ui.has_lower(), "{when}: a lower pane");
    }
}

// The panes

#[gpui_kit::test]
async fn ac5_without_chips_one_pane_with_all_lines(cx: &mut TestAppContext) {
    let (_dir, mut ui) = table(cx).await;
    assert!(!ui.has_lower(), "no chips: matches_view");
    assert!(!ui.has(MATCHES_PANE), "no chips: the lower pane");
    assert!(ui.has(LOG_PANE), "no chips: the upper pane");
    assert_eq!(ui.rows(), table_rows(&[1, 2, 3, 4, 5, 6]));

    ui.add(&Chip::include("error"));
    ui.wait_for_lower_count(3).await;
    ui.click_chip(0);
    ui.wait_for("a chip off: the lower pane", false, |ui| ui.has_lower())
        .await;
    assert!(!ui.has(MATCHES_PANE), "a chip off: the lower pane");
    assert_eq!(ui.rows(), table_rows(&[1, 2, 3, 4, 5, 6]));
}

/// Chips, and the lines the lower pane shows.
fn some_table_rows() -> Vec<(Vec<Chip>, Vec<u64>)> {
    vec![
        (vec![Chip::include("error")], vec![2, 4, 5]),
        (vec![Chip::include("error"), Chip::exclude("disk")], vec![4]),
        (vec![Chip::exclude("debug")], vec![1, 2, 4, 5]),
        (vec![Chip::include("a.b").regex()], vec![2, 3]),
    ]
}

#[gpui_kit::test]
async fn ac6_the_upper_pane_shows_all_lines_and_the_lower_the_shown_ones(cx: &mut TestAppContext) {
    let (_dir, mut ui) = table(cx).await;
    for (chips, expected) in some_table_rows() {
        for chip in &chips {
            ui.add(chip);
        }
        let what: Vec<String> = chips.iter().map(Chip::label).collect();
        let rows = table_rows(&expected);
        ui.wait_for(&format!("the lower pane for {what:?}"), rows, |ui| {
            if ui.has_lower() {
                ui.rows_in(Pane::Lower)
            } else {
                Vec::new()
            }
        })
        .await;
        assert_eq!(
            ui.rows_in(Pane::Upper),
            table_rows(&[1, 2, 3, 4, 5, 6]),
            "the upper pane for {what:?}"
        );
        ui.remove_all();
    }
}

#[gpui_kit::test]
async fn ac6_two_panes_one_above_the_other_as_wide_as_the_window(cx: &mut TestAppContext) {
    let (_dir, mut ui) = table(cx).await;
    ui.add(&Chip::include("error"));
    ui.wait_for_lower_count(3).await;
    let upper = ui.bounds_of(Pane::Upper);
    let lower = ui.bounds_of(Pane::Lower);
    let width = ui.window_width();
    let (bar, status) =
        ui.read(|window, _| (window.find(BAR).bounds(), window.find(STATUS_LEFT).bounds()));
    assert!(upper.top() >= bar.bottom(), "{upper:?} and the bar {bar:?}");
    assert!(
        upper.bottom() <= lower.top() + gpui_kit::px(1.),
        "upper {upper:?}, lower {lower:?}"
    );
    assert!(
        lower.bottom() <= status.top(),
        "{lower:?} and the status bar {status:?}"
    );
    for (pane, bounds) in [(Pane::Upper, upper), (Pane::Lower, lower)] {
        assert!(
            (f32::from(bounds.size.width) - width).abs() <= 1.0,
            "{pane:?} is {bounds:?} in a window {width} px wide"
        );
        assert!(
            lies_within(ui.view_bounds(pane), bounds),
            "the {pane:?} LogView lies outside its pane"
        );
    }
}

#[gpui_kit::test]
async fn ac6_a_chip_that_matches_nothing_has_an_empty_lower_pane(cx: &mut TestAppContext) {
    let (_dir, mut ui) = table(cx).await;
    ui.add(&Chip::include("nothing"));
    ui.wait_for_lower_count(0).await;
    assert!(ui.has(MATCHES_PANE), "no lower pane");
    assert_eq!(ui.rows_in(Pane::Lower), Vec::new());
    assert_eq!(ui.count_in(Pane::Upper), 6);
}

#[gpui_kit::test]
async fn ac6_the_text_starts_equally_far_left_in_both(cx: &mut TestAppContext) {
    let (_dir, mut ui) = split_file("keep.log", &keep_drop(100_000), 100_000, cx).await;
    ui.add(&Chip::include("keep 9"));
    ui.press("escape");
    ui.wait_until_scanned().await;
    ui.wait_for_lower_at_least(1).await;
    let numbers = ui.numbers_in(Pane::Lower);
    assert!(numbers[0] < 100, "the first shown line is {}", numbers[0]);
    let upper = ui.text_left_in(Pane::Upper);
    let lower = ui.text_left_in(Pane::Lower);
    assert!(
        (upper - lower).abs() < 0.01,
        "the text starts at {upper} px above, at {lower} px below"
    );
}

#[gpui_kit::test]
async fn ac7_the_upper_pane_stays_the_same_view(cx: &mut TestAppContext) {
    let (_dir, mut ui) = kept(1_000, cx).await;
    let id = ui.view().entity_id();
    let check = |ui: &mut Ui, when: &str| assert_eq!(ui.view().entity_id(), id, "{when}");
    ui.click_chip(0);
    check(&mut ui, "a chip switched off");
    ui.click_chip(0);
    check(&mut ui, "on");
    ui.switch();
    check(&mut ui, "in place");
    ui.switch();
    check(&mut ui, "split");
    ui.add(&Chip::exclude("5"));
    check(&mut ui, "a chip added");
    ui.remove_all();
    check(&mut ui, "the chips removed");
}

/// Line `index` of a file whose lines are wider than a pane.
fn wide_line(index: u64) -> String {
    format!("{} {}", keep_drop_line(index), "x".repeat(300))
}

#[gpui_kit::test]
async fn ac7_chips_do_not_move_the_upper_pane(cx: &mut TestAppContext) {
    let bytes: Vec<u8> = (0..1_000)
        .flat_map(|index| format!("{}\n", wide_line(index)).into_bytes())
        .collect();
    let (_dir, mut ui) = split_file("wide.log", &bytes, 1_000, cx).await;
    ui.scroll_to(301, 7.0);
    ui.scroll_column_in(Pane::Upper, 40);
    ui.double_click_in(Pane::Upper, 305, 45);
    let state = ui.state(Pane::Upper);
    assert!(state.selection.is_some(), "nothing selected");
    assert_ne!(state.column, Default::default(), "not sideways");

    let check = |ui: &mut Ui, when: &str| {
        assert_eq!(ui.state(Pane::Upper), state, "{when}");
    };
    ui.add(&Chip::include("keep"));
    ui.wait_for_lower_count(334).await;
    check(
        &mut ui,
        "a chip added, its lines found, the lower pane come",
    );
    ui.add(&Chip::exclude("5"));
    ui.wait_until_scanned().await;
    ui.idle(5).await;
    check(&mut ui, "a second chip");
    ui.click_chip(1);
    ui.wait_for_lower_count(334).await;
    check(&mut ui, "a chip switched off");
    ui.click_chip(0);
    ui.wait_for("the lower pane went", false, |ui| ui.has_lower())
        .await;
    check(&mut ui, "both off, the lower pane gone");
    ui.click_chip(0);
    ui.wait_for_lower_count(334).await;
    check(&mut ui, "on again");
    ui.double_click_chip(0);
    ui.clear();
    ui.type_text("drop");
    ui.submit(crate::filter_ui::Way::Enter);
    ui.wait_for_lower_count(666).await;
    check(&mut ui, "a chip changed");
    ui.remove_all();
    ui.wait_for("the lower pane went", false, |ui| ui.has_lower())
        .await;
    check(&mut ui, "the chips removed");
}

#[gpui_kit::test]
async fn ac7_an_endless_scan_does_not_move_the_upper_pane(cx: &mut TestAppContext) {
    let mut ui = split(generated(u64::MAX), cx).await;
    ui.wait_for_lines(1).await;
    ui.scroll_to(5_000, 3.0);
    ui.click_number(5_005);
    let state = ui.state(Pane::Upper);
    ui.add(&Chip::include("INFO"));
    ui.wait_for_lower_at_least(1_000).await;
    let count = ui.lower_count().unwrap();
    ui.wait_for_lower_at_least(count + 1_000).await;
    assert_eq!(ui.state(Pane::Upper), state);
    assert_eq!(
        state.selection,
        Some(TextPosition::whole_line(5_004)),
        "the click selected another line"
    );
    ui.close();
}

#[gpui_kit::test]
async fn ac8_the_status_bar_in_both_modes(cx: &mut TestAppContext) {
    let (_dir, mut ui) = table(cx).await;
    ui.add(&Chip::include("error"));
    ui.wait_for_lower_count(3).await;
    ui.wait_for("split", "3 of 6 lines".to_string(), Ui::left_status)
        .await;
    ui.switch();
    assert!(ui.is_in_place(), "not in place");
    ui.wait_for("in place", "3 of 6 lines".to_string(), Ui::left_status)
        .await;
    ui.switch();
    assert!(!ui.is_in_place(), "in place");
    ui.wait_for("split again", "3 of 6 lines".to_string(), Ui::left_status)
        .await;
}

#[gpui_kit::test]
async fn ac9_no_matching_lines_inside_the_lower_pane(cx: &mut TestAppContext) {
    let (_dir, mut ui) = table(cx).await;
    ui.add(&Chip::include("nothing"));
    ui.wait_for("the message", true, |ui| ui.shows(NO_MATCH))
        .await;
    let inside = ui.read(|window, _| shows_within(window, NO_MATCH, MATCHES_PANE));
    assert!(inside, "'{NO_MATCH}' is not inside the lower pane");
    let in_upper = ui.read(|window, _| shows_within(window, NO_MATCH, LOG_PANE));
    assert!(!in_upper, "'{NO_MATCH}' is inside the upper pane");
    assert_eq!(ui.rows_in(Pane::Upper), table_rows(&[1, 2, 3, 4, 5, 6]));
}

// The border

/// A split window with both panes full of lines.
async fn full(cx: &mut TestAppContext) -> (tempfile::TempDir, Ui) {
    kept(1_000, cx).await
}

#[track_caller]
fn assert_rows_inside(ui: &mut Ui, when: &str) {
    for pane in Pane::BOTH {
        let frame = ui.frame_bounds(pane);
        let bounds = ui.bounds_of(pane);
        assert!(
            lies_within(frame, bounds),
            "{when}: the rows of the {pane:?} pane {frame:?} lie outside it {bounds:?}"
        );
    }
}

#[gpui_kit::test]
async fn ac10_at_first_both_panes_have_the_same_height(cx: &mut TestAppContext) {
    let (_dir, mut ui) = full(cx).await;
    let upper = f32::from(ui.bounds_of(Pane::Upper).size.height);
    let lower = f32::from(ui.bounds_of(Pane::Lower).size.height);
    assert!(
        (upper - lower).abs() <= 1.0,
        "{upper} px above, {lower} below"
    );
    assert_rows_inside(&mut ui, "at first");
}

#[gpui_kit::test]
async fn ac10_a_drag_moves_the_border_as_far_as_the_pointer(cx: &mut TestAppContext) {
    let (_dir, mut ui) = full(cx).await;
    let upper = ui.upper_height();
    let top = f32::from(ui.bounds_of(Pane::Lower).top());
    ui.drag_border_to(top - 50.0);
    let now = ui.upper_height();
    assert!(
        (now - (upper - 50.0)).abs() <= 1.0,
        "50 px up: {now} px high, from {upper}"
    );
    let lower_top = f32::from(ui.bounds_of(Pane::Lower).top());
    assert!(
        (lower_top - (top - 50.0)).abs() <= 1.0,
        "the lower pane starts at {lower_top}"
    );
    assert_rows_inside(&mut ui, "50 px up");

    let top = f32::from(ui.bounds_of(Pane::Lower).top());
    ui.drag_border_to(top + 100.0);
    let now = ui.upper_height();
    assert!(
        (now - (upper + 50.0)).abs() <= 1.0,
        "then 100 px down: {now} px high, from {upper}"
    );
    assert_rows_inside(&mut ui, "100 px down");
}

#[gpui_kit::test]
async fn ac10_each_pane_stays_at_least_100_px_high(cx: &mut TestAppContext) {
    let (_dir, mut ui) = full(cx).await;
    ui.drag_border_to(2.0);
    let upper = ui.upper_height();
    assert!((upper - 100.0).abs() <= 1.0, "to the top: {upper} px above");
    assert_rows_inside(&mut ui, "to the top");

    let bottom = ui.window_height();
    ui.drag_border_to(bottom - 2.0);
    let lower = f32::from(ui.bounds_of(Pane::Lower).size.height);
    assert!(
        (lower - 100.0).abs() <= 1.0,
        "to the bottom: {lower} px below"
    );
    assert_rows_inside(&mut ui, "to the bottom");
}

#[gpui_kit::test]
async fn ac11_the_border_stays_when_the_lower_pane_goes_and_comes(cx: &mut TestAppContext) {
    let (dir, mut ui) = full(cx).await;
    let top = f32::from(ui.bounds_of(Pane::Lower).top());
    ui.drag_border_to(top - 80.0);
    let height = ui.upper_height();

    let assert_height = |ui: &mut Ui, when: &str| {
        let now = ui.upper_height();
        assert!(
            (now - height).abs() <= 1.0,
            "{when}: the upper pane is {now} px high, not {height}"
        );
    };

    ui.click_chip(0);
    ui.wait_for("the lower pane went", false, |ui| ui.has_lower())
        .await;
    ui.click_chip(0);
    ui.wait_for_lower_count(334).await;
    assert_height(&mut ui, "the chip off and on");

    ui.switch();
    ui.switch();
    ui.wait_for_lower_count(334).await;
    assert_height(&mut ui, "two switches");

    let other = write_file(&dir, "other.log", &numbered("keep", 500));
    ui.choose(&other);
    ui.wait_for_status("500 of 500 lines").await;
    ui.wait_for_lower_count(500).await;
    assert_height(&mut ui, "another file");
}
