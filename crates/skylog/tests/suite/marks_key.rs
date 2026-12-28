//! The menu `Marks`, and marking by the key. Spec M6-1, AC-12 to AC-17.

use gpui_kit::{Focusable as _, Pixels, Point, TestAppContext, point};
use skylog_core::selection::TextPosition;

use crate::chip_ui::{table, thousand};
use crate::files::temp_dir;
use crate::filter_ui::{Chip, Ui, generated, menu_names, text_field};
use crate::find_ui::{Find as _, NOT_FOUND, NOTHING};
use crate::marks_ui::{
    CLEAR, MENU, Marks as _, NEXT, NEXT_KEY, PREVIOUS, PREVIOUS_KEY, TOGGLE, TOGGLE_KEY,
    drag_along, in_place_disk, split_disk,
};
use crate::scan_ui::{Mode, empty, open};
use crate::split_ui::{Pane, Split as _, hit, hit_numbers, menu_items, split_file};

const KEYS: [&str; 3] = [TOGGLE_KEY, NEXT_KEY, PREVIOUS_KEY];
const ITEMS: [&str; 4] = [TOGGLE, NEXT, PREVIOUS, CLEAR];

// AC-12

#[gpui_kit::test]
async fn ac12_the_menu_marks_comes_after_go(cx: &mut TestAppContext) {
    let (_dir, mut ui) = table(Mode::Split, cx).await;
    let names = ui.read(|_, cx| menu_names(cx));
    let go = names.iter().position(|name| name == "Go");
    let marks = names.iter().position(|name| name == MENU);
    assert!(go.is_some(), "no menu Go in {names:?}");
    assert_eq!(marks, go.map(|at| at + 1), "the menus {names:?}");
    assert_eq!(ui.read(|_, cx| menu_items(MENU, cx)), ITEMS);
    // The menus are set anew when what they show changes.
    ui.switch();
    assert_eq!(ui.read(|_, cx| menu_items(MENU, cx)), ITEMS, "in place");
}

#[gpui_kit::test]
async fn ac12_each_key_in_each_pane(cx: &mut TestAppContext) {
    let (_dir, mut ui) = split_disk(cx).await;
    for pane in Pane::BOTH {
        let when = |what: &str| format!("{what} in the {pane:?} pane");
        for number in [5, 2] {
            ui.click_number_in(pane, number);
            ui.press(TOGGLE_KEY);
            assert!(ui.is_marked(number), "{}", when("Cmd-D"));
        }
        ui.assert_marked(&[2, 5], &when("Cmd-D"));
        ui.press(NEXT_KEY);
        ui.assert_at_mark(pane, 5, &when("Cmd-]"));
        ui.press(PREVIOUS_KEY);
        ui.assert_at_mark(pane, 2, &when("Cmd-["));
        assert!(ui.focused(pane), "the {pane:?} pane lost the keys");
        ui.menu(MENU, CLEAR);
        ui.assert_marked(&[], &when(CLEAR));
    }
}

#[gpui_kit::test]
async fn ac12_each_key_in_place(cx: &mut TestAppContext) {
    let (_dir, mut ui) = in_place_disk(cx).await;
    for number in [5, 2] {
        ui.click_number(number);
        ui.press(TOGGLE_KEY);
    }
    ui.assert_marked(&[2, 5], "Cmd-D");
    ui.press(NEXT_KEY);
    ui.assert_at_mark(Pane::Upper, 5, "Cmd-]");
    ui.press(PREVIOUS_KEY);
    ui.assert_at_mark(Pane::Upper, 2, "Cmd-[");
}

/// Runs each item. Line 2 is selected in `pane`, which had the keys last, and
/// line 5 is marked. `check` asserts that the field has its keys and its text.
async fn run_items(ui: &mut Ui, pane: Pane, when: &str, check: impl Fn(&mut Ui, &str)) {
    ui.menu(MENU, TOGGLE);
    ui.assert_marked(&[2, 5], &format!("{when}: {TOGGLE}"));
    check(ui, TOGGLE);
    ui.menu(MENU, NEXT);
    ui.assert_at_mark(pane, 5, &format!("{when}: {NEXT}"));
    check(ui, NEXT);
    ui.menu(MENU, PREVIOUS);
    ui.assert_at_mark(pane, 2, &format!("{when}: {PREVIOUS}"));
    check(ui, PREVIOUS);
    ui.menu(MENU, CLEAR);
    ui.assert_marked(&[], &format!("{when}: {CLEAR}"));
    check(ui, CLEAR);
}

#[gpui_kit::test]
async fn ac12_the_items_with_the_keys_in_the_filter_field(cx: &mut TestAppContext) {
    let (_dir, mut ui) = split_disk(cx).await;
    for pane in Pane::BOTH {
        let when = format!("the filter field after the {pane:?} pane");
        ui.press_margin(pane, 5);
        ui.click_number_in(pane, 2);
        ui.focus_field();
        ui.clear();
        ui.type_text("half typed");
        run_items(&mut ui, pane, &when, |ui, item| {
            assert!(ui.field_focused(), "{when}: {item} took the keys");
            assert_eq!(ui.field(), "half typed", "{when}: {item}");
        })
        .await;
    }
}

#[gpui_kit::test]
async fn ac12_the_items_with_the_keys_in_the_find_field(cx: &mut TestAppContext) {
    let (_dir, mut ui) = split_disk(cx).await;
    for pane in Pane::BOTH {
        let when = format!("the find field after the {pane:?} pane");
        ui.press_margin(pane, 5);
        ui.click_number_in(pane, 2);
        ui.open_find();
        ui.paste_find(NOTHING);
        ui.wait_notice(NOT_FOUND, &when).await;
        run_items(&mut ui, pane, &when, |ui, item| {
            assert!(ui.find_focused(), "{when}: {item} took the keys");
            assert_eq!(ui.find_text(), NOTHING, "{when}: {item}");
        })
        .await;
    }
}

#[gpui_kit::test]
async fn ac12_the_items_with_the_keys_in_a_pane(cx: &mut TestAppContext) {
    let (_dir, mut ui) = split_disk(cx).await;
    for pane in Pane::BOTH {
        ui.press_margin(pane, 5);
        ui.click_number_in(pane, 2);
        run_items(&mut ui, pane, &format!("the {pane:?} pane"), |ui, item| {
            assert!(ui.focused(pane), "{item} took the keys");
        })
        .await;
    }
}

#[gpui_kit::test]
async fn ac12_without_a_log_nothing_happens(cx: &mut TestAppContext) {
    let mut ui = empty(cx).await;
    for key in KEYS {
        ui.press(key);
        ui.settle();
        assert_eq!(ui.mark_count(), 0, "{key}");
    }
    for item in ITEMS {
        ui.menu(MENU, item);
        assert_eq!(ui.mark_count(), 0, "{item}");
    }
    assert!(!ui.is_marked(1), "a line is marked without a log");
    assert!(ui.shows("No file open"));
}

/// Runs each key and each item, and asserts that nothing changes.
fn assert_nothing_happens(ui: &mut Ui, marks: &[u64], when: &str) {
    let states = ui.states();
    for key in KEYS {
        ui.press(key);
        ui.settle();
        ui.assert_marked(marks, &format!("{when}: {key}"));
        assert_eq!(ui.states(), states, "{when}: {key}");
    }
    for item in ITEMS {
        ui.menu(MENU, item);
        ui.assert_marked(marks, &format!("{when}: {item}"));
        assert_eq!(ui.states(), states, "{when}: {item}");
    }
}

#[gpui_kit::test]
async fn ac12_while_go_to_line_is_open_nothing_happens(cx: &mut TestAppContext) {
    let (_dir, mut ui) = table(Mode::Split, cx).await;
    ui.press_margin(Pane::Upper, 5);
    ui.click_number(2);
    ui.press("secondary-l");
    ui.settle();
    ui.type_text("6");
    assert_nothing_happens(&mut ui, &[5], "with Go to Line");
    assert_eq!(
        ui.read(|window, _| text_field(window, "Line")),
        Some(("6".to_string(), true)),
        "the dialog lost its text or the keys"
    );
    // The same with the keys in the pane behind the dialog.
    let view = ui.pane(Pane::Upper);
    ui.act(|window, cx| {
        let handle = view.read(cx).focus_handle(cx);
        handle.focus(window, cx);
    });
    assert_eq!(ui.dialogs(), 1, "the dialog closed");
    assert_nothing_happens(&mut ui, &[5], "with the keys behind Go to Line");
}

#[gpui_kit::test]
async fn ac12_while_an_error_is_shown_nothing_happens(cx: &mut TestAppContext) {
    let (_dir, mut ui) = table(Mode::Split, cx).await;
    ui.press_margin(Pane::Upper, 5);
    ui.click_number(2);
    let other = temp_dir();
    ui.choose(&other.path().join("missing.log"));
    ui.wait_for_alert().await;
    assert_nothing_happens(&mut ui, &[5], "with an error shown");
    assert!(ui.alert().is_some(), "the error closed");
}

// AC-13

#[gpui_kit::test]
async fn ac13_the_example(cx: &mut TestAppContext) {
    let (_dir, mut ui) = table(Mode::Split, cx).await;
    ui.press_margin(Pane::Upper, 3);
    ui.click_number(2);
    ui.shift_click_number(4);
    ui.press(TOGGLE_KEY);
    ui.assert_marked(&[2, 3, 4], "Cmd-D");
    ui.press(TOGGLE_KEY);
    ui.assert_marked(&[], "Cmd-D once more");
}

/// Marks of other lines count for nothing.
#[gpui_kit::test]
async fn ac13_other_marks_stay(cx: &mut TestAppContext) {
    let (_dir, mut ui) = table(Mode::Split, cx).await;
    for number in [1, 6] {
        ui.press_margin(Pane::Upper, number);
    }
    ui.click_number(4);
    ui.shift_click_number(3);
    ui.press(TOGGLE_KEY);
    ui.assert_marked(&[1, 3, 4, 6], "Cmd-D");
    // A part of the marked lines.
    ui.click_number(3);
    ui.press(TOGGLE_KEY);
    ui.assert_marked(&[1, 4, 6], "Cmd-D on line 3");
}

/// Drags over the text of the table and asserts what is selected, by line
/// number and column, and that Cmd-D marks the lines numbered `marks`.
#[track_caller]
fn assert_drag_marks(
    ui: &mut Ui,
    path: [Point<Pixels>; 2],
    selected: ((u64, u64), (u64, u64)),
    marks: &[u64],
) {
    drag_along(ui, &path);
    let at = |(number, column)| TextPosition {
        line: number - 1,
        column,
    };
    let expected = at(selected.0)..at(selected.1);
    assert_eq!(ui.selection(), Some(expected), "the selection");
    ui.press(TOGGLE_KEY);
    ui.assert_marked(marks, &format!("{selected:?}"));
    ui.press(TOGGLE_KEY);
    ui.assert_marked(&[], &format!("{selected:?}, once more"));
}

#[gpui_kit::test]
async fn ac13_a_selection_of_characters(cx: &mut TestAppContext) {
    let (_dir, mut ui) = table(Mode::Split, cx).await;
    // Right of the left edge of a column by 1 pixel, so that the place is
    // sure.
    let at = |ui: &mut Ui, number: u64, column: u64| {
        let middle = ui.on_text(number, column);
        let start = ui.at_line_start(Pane::Upper, number).x;
        let zero = ui.on_text(number, 0).x;
        point(start + (middle.x - zero), middle.y)
    };
    let (from, to) = (at(&mut ui, 3, 1), at(&mut ui, 3, 4));
    assert_drag_marks(&mut ui, [from, to], ((3, 1), (3, 4)), &[3]);
    let (from, to) = (at(&mut ui, 2, 3), at(&mut ui, 4, 2));
    assert_drag_marks(&mut ui, [from, to], ((2, 3), (4, 2)), &[2, 3, 4]);
    // Cmd-C copies nothing of line 4.
    let (from, to) = (at(&mut ui, 2, 3), at(&mut ui, 4, 0));
    assert_drag_marks(&mut ui, [from, to], ((2, 3), (4, 0)), &[2, 3]);
    // And of line 2 only the line ending. It has 14 columns.
    let past = ui.on_text(2, 30);
    let to = at(&mut ui, 3, 2);
    assert_drag_marks(&mut ui, [past, to], ((2, 14), (3, 2)), &[2, 3]);
    let to = at(&mut ui, 3, 0);
    assert_drag_marks(&mut ui, [past, to], ((2, 14), (3, 0)), &[2]);
}

#[gpui_kit::test]
async fn ac13_a_selection_of_words_over_two_lines(cx: &mut TestAppContext) {
    let (_dir, mut ui) = table(Mode::Split, cx).await;
    ui.double_click_word(4, 6);
    let to = ui.on_text(5, 7);
    ui.shift_click(to);
    assert_eq!(ui.copy().await, "slow ERROR\nINFO error");
    ui.press(TOGGLE_KEY);
    ui.assert_marked(&[4, 5], "Cmd-D");
}

#[gpui_kit::test]
async fn ac13_whole_lines_that_are_empty(cx: &mut TestAppContext) {
    let (_dir, mut ui) = split_file("empty.log", b"one\n\n\nfour\n", 4, cx).await;
    ui.click_number(2);
    ui.press(TOGGLE_KEY);
    ui.assert_marked(&[2], "an empty line");
    ui.click_number(1);
    ui.shift_click_number(3);
    ui.press(TOGGLE_KEY);
    ui.assert_marked(&[1, 2, 3], "three lines");
}

/// It need not be on screen.
#[gpui_kit::test]
async fn ac13_a_selection_that_was_scrolled_away(cx: &mut TestAppContext) {
    let (_dir, mut ui) = thousand(Mode::Split, cx).await;
    ui.click_number(3);
    ui.shift_click_number(4);
    ui.scroll_to(500, 0.0);
    ui.press(TOGGLE_KEY);
    ui.assert_marked(&[3, 4], "scrolled away");
    assert_eq!(ui.position(), (500, 0.0), "it scrolled");
}

/// The upper pane is the active one once the lower pane has gone.
#[gpui_kit::test]
async fn ac13_after_the_lower_pane_has_gone(cx: &mut TestAppContext) {
    let (_dir, mut ui) = split_disk(cx).await;
    ui.click_number_in(Pane::Lower, 5);
    ui.focus_field();
    ui.remove_chip(0);
    assert!(!ui.has_lower(), "the lower pane is still there");
    assert_eq!(ui.whole_line_in(Pane::Upper), Some(5), "the upper pane");
    ui.menu(MENU, TOGGLE);
    ui.assert_marked(&[5], TOGGLE);
}

// AC-14

#[gpui_kit::test]
async fn ac14_a_click_that_selects_nothing(cx: &mut TestAppContext) {
    let (_dir, mut ui) = split_disk(cx).await;
    ui.click_text_in(Pane::Upper, 3, 4);
    assert_eq!(ui.selection(), None, "the click selected something");
    ui.press(TOGGLE_KEY);
    ui.assert_marked(&[3], "Cmd-D");
    ui.press(TOGGLE_KEY);
    ui.assert_marked(&[], "Cmd-D once more");

    ui.click_text_in(Pane::Lower, 5, 4);
    assert_eq!(ui.selection_in(Pane::Lower), None, "below");
    ui.press(TOGGLE_KEY);
    ui.assert_marked(&[5], "Cmd-D in the lower pane");
}

#[gpui_kit::test]
async fn ac14_a_click_in_a_line_that_was_scrolled_away(cx: &mut TestAppContext) {
    let (_dir, mut ui) = thousand(Mode::Split, cx).await;
    ui.click_text_in(Pane::Upper, 3, 2);
    for (line, offset, marks) in [
        (500, 0.0, &[][..]),
        // Line 3 is right above the first row.
        (3, 0.0, &[]),
        // It is partly visible.
        (2, 5.0, &[3]),
    ] {
        ui.scroll_to(line, offset);
        ui.press(TOGGLE_KEY);
        ui.assert_marked(marks, &format!("at line {line} and {offset} px"));
    }
}

#[gpui_kit::test]
async fn ac14_a_new_log_without_a_click(cx: &mut TestAppContext) {
    let (_dir, mut ui) = split_disk(cx).await;
    for pane in Pane::BOTH {
        ui.keys_to(pane);
        ui.press(TOGGLE_KEY);
        ui.menu(MENU, TOGGLE);
        ui.press(TOGGLE_KEY);
        ui.assert_marked(&[], &format!("the {pane:?} pane"));
    }
}

// AC-15

/// Selects from line 2 to line 5 in `pane`, where the lines between them are
/// hidden, and runs Cmd-D there.
fn check_shown_lines(ui: &mut Ui, pane: Pane) {
    ui.click_number_in(pane, 2);
    let to = ui.on_number_in(pane, 5);
    ui.shift_click(to);
    ui.press(TOGGLE_KEY);
    ui.assert_marked(&[2, 5], "Cmd-D");
    // All that are shown have a mark, so it takes them away.
    ui.press(TOGGLE_KEY);
    ui.assert_marked(&[], "Cmd-D once more");
}

#[gpui_kit::test]
async fn ac15_only_the_lines_shown_count_in_the_lower_pane(cx: &mut TestAppContext) {
    let (_dir, mut ui) = split_disk(cx).await;
    check_shown_lines(&mut ui, Pane::Lower);
    // Marks of the lines between them stay.
    ui.press_margin(Pane::Upper, 3);
    ui.keys_to(Pane::Lower);
    ui.press(TOGGLE_KEY);
    ui.assert_marked(&[2, 3, 5], "with line 3 marked");
    ui.press(TOGGLE_KEY);
    ui.assert_marked(&[3], "with line 3 marked, once more");

    // Of line 5, nothing is copied.
    let from = ui.on_text_in(Pane::Lower, 2, 6);
    let to = ui.at_line_start(Pane::Lower, 5);
    drag_along(&mut ui, &[from, to]);
    ui.press(TOGGLE_KEY);
    ui.assert_marked(&[2, 3], "up to the start of line 5");
}

#[gpui_kit::test]
async fn ac15_only_the_lines_shown_count_in_place(cx: &mut TestAppContext) {
    let (_dir, mut ui) = in_place_disk(cx).await;
    check_shown_lines(&mut ui, Pane::Upper);
    ui.press(TOGGLE_KEY);
    ui.switch();
    ui.wait_for_lower_count(2).await;
    ui.assert_marked(&[2, 5], "split again");
}

#[gpui_kit::test]
async fn ac15_all_lines_of_the_lower_pane(cx: &mut TestAppContext) {
    let (_dir, mut ui) = hit(cx).await;
    let numbers = hit_numbers();
    ui.keys_to(Pane::Lower);
    ui.press("secondary-a");
    ui.press(TOGGLE_KEY);
    ui.assert_marked(&numbers, "Cmd-A and Cmd-D");
    ui.press(TOGGLE_KEY);
    ui.assert_marked(&[], "Cmd-D once more");
}

// AC-16

#[gpui_kit::test]
async fn ac16_a_billion_lines(cx: &mut TestAppContext) {
    const LINES: u64 = 1_000_000_000;
    let mut ui = open(Mode::Split, generated(LINES), cx).await;
    ui.wait_for_lines(LINES).await;
    ui.wait_for_log_focus().await;
    let end = ui.end();
    let places = [(0, 0.0), (LINES / 2, 0.0), end];
    ui.press("secondary-a");
    ui.press(TOGGLE_KEY);
    assert_eq!(ui.mark_count(), LINES);
    for number in [1, LINES / 2, LINES] {
        assert!(ui.is_marked(number), "line {number} has no mark");
    }
    for (line, offset) in places {
        ui.scroll_to(line, offset);
        let numbers = ui.numbers_in(Pane::Upper);
        assert!(numbers.len() > 10, "only {} rows", numbers.len());
        assert_eq!(ui.dots_in(Pane::Upper), numbers, "the dots at line {line}");
    }
    assert_eq!(ui.numbers_in(Pane::Upper).last(), Some(&LINES));

    ui.press(TOGGLE_KEY);
    assert_eq!(ui.mark_count(), 0, "once more");
    for number in [1, LINES / 2, LINES] {
        assert!(!ui.is_marked(number), "line {number} is still marked");
    }
    for (line, offset) in places {
        ui.scroll_to(line, offset);
        assert!(ui.dots_in(Pane::Upper).is_empty(), "dots at line {line}");
    }
}

/// One line without a mark, and Cmd-D marks it instead of taking all others
/// away.
#[gpui_kit::test]
async fn ac16_a_billion_lines_but_one(cx: &mut TestAppContext) {
    const LINES: u64 = 1_000_000_000;
    let mut ui = open(Mode::Split, generated(LINES), cx).await;
    ui.wait_for_lines(LINES).await;
    ui.wait_for_log_focus().await;
    ui.press("secondary-a");
    ui.press(TOGGLE_KEY);
    ui.scroll_to(LINES / 2, 0.0);
    let number = ui.numbers_in(Pane::Upper)[4];
    ui.press_margin(Pane::Upper, number);
    assert_eq!(ui.mark_count(), LINES - 1, "a press");
    assert!(!ui.is_marked(number), "a press");
    let mut others = ui.numbers_in(Pane::Upper);
    others.retain(|other| *other != number);
    assert_eq!(ui.dots_in(Pane::Upper), others, "a press");
    ui.press(TOGGLE_KEY);
    assert_eq!(ui.mark_count(), LINES, "Cmd-D");
}

// AC-17

#[gpui_kit::test]
async fn ac17_clear_all_marks(cx: &mut TestAppContext) {
    let (_dir, mut ui) = split_disk(cx).await;
    for select in [false, true] {
        let when = format!("{CLEAR}, with a selection: {select}");
        ui.click_number(3);
        ui.shift_click_number(4);
        ui.press(TOGGLE_KEY);
        ui.press_margin(Pane::Upper, 1);
        ui.press_margin(Pane::Lower, 5);
        ui.assert_marked(&[1, 3, 4, 5], "marked in both ways");
        if select {
            ui.click_number(6);
        } else {
            ui.click_text_in(Pane::Upper, 6, 2);
        }
        ui.menu(MENU, CLEAR);
        ui.assert_marked(&[], &when);
        ui.menu(MENU, CLEAR);
        ui.assert_marked(&[], &format!("{when}, once more"));
    }
    assert_eq!(ui.chip_count(), 1, "the chip went");
    ui.add(&Chip::exclude("idle"));
    ui.assert_marked(&[], "with one more chip");
}
