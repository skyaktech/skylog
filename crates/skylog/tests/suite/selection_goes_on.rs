//! A selection goes on as it was made after the shown lines changed. Spec
//! 23-2, AC-19 to AC-23.
//!
//! The file has 1,000 lines `keep w0 bravo charlie delta echo foxtrot`, and
//! `drop` instead of `keep` in two of three. In place, the chip `keep` is
//! added between the clicks. Split, it is there from the start, the clicks
//! are in the lower pane, and a chip that excludes `w31` is added. Line
//! numbers are those on screen, counted from 1.

use gpui_kit::{Modifiers, Pixels, Point, TestAppContext, px};
use skylog_core::{
    selection::TextPosition,
    source::{LineSource, SyntheticLog},
};
use tempfile::TempDir;

use crate::chip_ui::rest;
use crate::files::{temp_dir, write_file};
use crate::filter_ui::{Chip, Ui, file, generated};
use crate::scan_ui::{Mode, Scans as _, open};
use crate::split_ui::{Pane, Split as _, generated_matches, joined};

/// A line that is shown before and after the change.
const LINE: u64 = 301;
/// The next lines that are shown before and after it.
const NEXT: u64 = 304;
const AFTER_NEXT: u64 = 307;

fn text_of(index: u64) -> String {
    let first = if index.is_multiple_of(3) {
        "keep"
    } else {
        "drop"
    };
    format!("{first} w{index} bravo charlie delta echo foxtrot")
}

/// The column in the middle of `word` of line [`LINE`]. The lines the tests
/// click have their words at the same columns.
#[track_caller]
fn middle_of(word: &str) -> u64 {
    let start = text_of(LINE - 1).find(word).expect("a word of the line");
    (start + word.len() / 2) as u64
}

fn pane_of(mode: Mode) -> Pane {
    match mode {
        Mode::InPlace => Pane::Upper,
        Mode::Split => Pane::Lower,
    }
}

async fn window(mode: Mode, cx: &mut TestAppContext) -> (TempDir, Ui) {
    let bytes: Vec<u8> = (0..1_000)
        .flat_map(|index| format!("{}\n", text_of(index)).into_bytes())
        .collect();
    let dir = temp_dir();
    let path = write_file(&dir, "words.log", &bytes);
    let mut ui = open(mode, file(&path), cx).await;
    ui.wait_until_indexed("1,000 lines", &path).await;
    if mode == Mode::Split {
        ui.add(&Chip::include("keep"));
    }
    rest(&mut ui).await;
    match mode {
        Mode::InPlace => ui.scroll_in(Pane::Upper, 295, 0.0),
        Mode::Split => ui.scroll_in(Pane::Lower, 98, 0.0),
    }
    (dir, ui)
}

/// Adds the chip that changes the shown lines, and waits for them.
async fn change(ui: &mut Ui, mode: Mode) {
    let pane = pane_of(mode);
    let before = ui.count_in(pane);
    ui.add(&match mode {
        Mode::InPlace => Chip::include("keep"),
        Mode::Split => Chip::exclude("w31"),
    });
    rest(ui).await;
    assert!(ui.count_in(pane) < before, "the shown lines did not change");
}

/// A little left of the middle of column `column`, where the nearest place
/// is its left edge.
#[track_caller]
fn at(ui: &mut Ui, pane: Pane, number: u64, column: u64) -> Point<Pixels> {
    let mut at = ui.on_text_in(pane, number, column);
    at.x -= px(1.5);
    at
}

/// `count` clicks on the text.
#[track_caller]
fn click(ui: &mut Ui, pane: Pane, number: u64, column: u64, count: usize) {
    let at = at(ui, pane, number, column);
    ui.click_at(at, count, Modifiers::default());
}

#[track_caller]
fn shift_click(ui: &mut Ui, pane: Pane, number: u64, column: u64) {
    let at = at(ui, pane, number, column);
    let shift = Modifiers {
        shift: true,
        ..Modifiers::default()
    };
    ui.click_at(at, 1, shift);
}

/// The columns selected in line `number`, the only one with a selection.
#[track_caller]
fn selected_columns(ui: &mut Ui, pane: Pane, number: u64) -> (u64, u64) {
    let selection = ui.selection_in(pane).expect("nothing is selected");
    assert_eq!(
        selection.start.line, selection.end.line,
        "more than one line"
    );
    let row = ui
        .rows_in(pane)
        .into_iter()
        .find(|row| row.0 == selection.start.line)
        .expect("the selected line is not drawn");
    assert_eq!(row.1, number, "the selected line");
    (selection.start.column, selection.end.column)
}

/// Runs `first` and `then` without and with the change of the chips between
/// them. Both have to select `expected` in line [`LINE`].
async fn assert_goes_on(
    mode: Mode,
    first: impl Fn(&mut Ui, Pane),
    then: impl Fn(&mut Ui, Pane),
    expected: &str,
    cx: &mut TestAppContext,
) {
    let pane = pane_of(mode);
    let (_dir, mut ui) = window(mode, cx).await;
    first(&mut ui, pane);
    then(&mut ui, pane);
    let without = selected_columns(&mut ui, pane, LINE);
    assert_eq!(ui.copy().await, expected, "{mode:?}: without a change");

    first(&mut ui, pane);
    let started = selected_columns(&mut ui, pane, LINE);
    change(&mut ui, mode).await;
    assert_eq!(
        selected_columns(&mut ui, pane, LINE),
        started,
        "{mode:?}: the selection after the change"
    );
    then(&mut ui, pane);
    assert_eq!(
        selected_columns(&mut ui, pane, LINE),
        without,
        "{mode:?}: the selection with a change"
    );
    assert_eq!(ui.copy().await, expected, "{mode:?}: with a change");
}

fn double_click_charlie(ui: &mut Ui, pane: Pane) {
    click(ui, pane, LINE, middle_of("charlie"), 2);
}

// By words

async fn words_to_the_right(mode: Mode, cx: &mut TestAppContext) {
    assert_goes_on(
        mode,
        |ui, pane| click(ui, pane, LINE, middle_of("bravo"), 2),
        |ui, pane| shift_click(ui, pane, LINE, middle_of("echo")),
        "bravo charlie delta echo",
        cx,
    )
    .await;
}

#[gpui_kit::test]
async fn ac19_by_words_to_the_right(cx: &mut TestAppContext) {
    words_to_the_right(Mode::InPlace, cx).await;
}

#[gpui_kit::test]
async fn ac23_by_words_to_the_right_in_the_lower_pane(cx: &mut TestAppContext) {
    words_to_the_right(Mode::Split, cx).await;
}

#[gpui_kit::test]
async fn ac19_by_words_to_the_left(cx: &mut TestAppContext) {
    assert_goes_on(
        Mode::InPlace,
        double_click_charlie,
        |ui, pane| shift_click(ui, pane, LINE, middle_of("keep")),
        "keep w300 bravo charlie",
        cx,
    )
    .await;
}

/// The selection was extended to the right before the change. After it, the
/// click is left of the word first selected.
async fn words_from_the_first_word(mode: Mode, cx: &mut TestAppContext) {
    assert_goes_on(
        mode,
        |ui, pane| {
            double_click_charlie(ui, pane);
            shift_click(ui, pane, LINE, middle_of("foxtrot"));
        },
        |ui, pane| shift_click(ui, pane, LINE, middle_of("bravo")),
        "bravo charlie",
        cx,
    )
    .await;
}

#[gpui_kit::test]
async fn ac19_from_the_word_first_selected(cx: &mut TestAppContext) {
    words_from_the_first_word(Mode::InPlace, cx).await;
}

#[gpui_kit::test]
async fn ac23_from_the_word_first_selected_in_the_lower_pane(cx: &mut TestAppContext) {
    words_from_the_first_word(Mode::Split, cx).await;
}

#[gpui_kit::test]
async fn ac19_after_several_changes(cx: &mut TestAppContext) {
    let (_dir, mut ui) = window(Mode::InPlace, cx).await;
    double_click_charlie(&mut ui, Pane::Upper);
    change(&mut ui, Mode::InPlace).await;
    ui.click_chip(0);
    rest(&mut ui).await;
    ui.click_chip(0);
    rest(&mut ui).await;
    ui.remove_chip(0);
    rest(&mut ui).await;
    assert_eq!(ui.line_count(), 1_000, "all lines are shown again");
    shift_click(&mut ui, Pane::Upper, LINE, middle_of("foxtrot"));
    assert_eq!(ui.copy().await, "charlie delta echo foxtrot");
}

// By lines

/// Extends a whole line after the change, first within its line and then to
/// another one.
async fn assert_lines_go_on(mode: Mode, first: impl Fn(&mut Ui, Pane), cx: &mut TestAppContext) {
    let pane = pane_of(mode);
    let (_dir, mut ui) = window(mode, cx).await;
    first(&mut ui, pane);
    assert_eq!(
        ui.copy().await,
        text_of(LINE - 1),
        "{mode:?}: the first line"
    );
    change(&mut ui, mode).await;
    shift_click(&mut ui, pane, LINE, middle_of("charlie"));
    assert_eq!(ui.copy().await, text_of(LINE - 1), "{mode:?}: in the line");
    shift_click(&mut ui, pane, AFTER_NEXT, middle_of("charlie"));
    assert_eq!(
        ui.copy().await,
        joined([LINE, NEXT, AFTER_NEXT], text_of),
        "{mode:?}: two shown lines on"
    );
}

fn triple_click(ui: &mut Ui, pane: Pane) {
    click(ui, pane, LINE, middle_of("charlie"), 3);
}

fn press_number(ui: &mut Ui, pane: Pane) {
    ui.click_number_in(pane, LINE);
}

#[gpui_kit::test]
async fn ac20_a_triple_click_goes_on_by_lines(cx: &mut TestAppContext) {
    assert_lines_go_on(Mode::InPlace, triple_click, cx).await;
}

#[gpui_kit::test]
async fn ac20_a_press_on_a_line_number_goes_on_by_lines(cx: &mut TestAppContext) {
    assert_lines_go_on(Mode::InPlace, press_number, cx).await;
}

#[gpui_kit::test]
async fn ac23_a_triple_click_goes_on_by_lines_in_the_lower_pane(cx: &mut TestAppContext) {
    assert_lines_go_on(Mode::Split, triple_click, cx).await;
}

#[gpui_kit::test]
async fn ac23_a_press_on_a_line_number_goes_on_in_the_lower_pane(cx: &mut TestAppContext) {
    assert_lines_go_on(Mode::Split, press_number, cx).await;
}

// By characters

/// Drags from column `from` to column `to`, then clicks at column `then`:
/// the selection is between `from` and `then`.
async fn assert_drag_goes_on(
    mode: Mode,
    (from, to, then): (u64, u64, u64),
    cx: &mut TestAppContext,
) {
    let text = text_of(LINE - 1);
    let expected = &text[from.min(then) as usize..from.max(then) as usize];
    assert_goes_on(
        mode,
        |ui, pane| {
            let (start, end) = (at(ui, pane, LINE, from), at(ui, pane, LINE, to));
            ui.drag(start, end);
        },
        |ui, pane| shift_click(ui, pane, LINE, then),
        expected,
        cx,
    )
    .await;
}

#[gpui_kit::test]
async fn ac20_a_drag_to_the_left_keeps_its_first_press(cx: &mut TestAppContext) {
    assert_drag_goes_on(Mode::InPlace, (20, 12, 30), cx).await;
}

#[gpui_kit::test]
async fn ac20_a_drag_to_the_right_keeps_its_first_press(cx: &mut TestAppContext) {
    assert_drag_goes_on(Mode::InPlace, (20, 30, 12), cx).await;
}

#[gpui_kit::test]
async fn ac23_a_drag_keeps_its_first_press_in_the_lower_pane(cx: &mut TestAppContext) {
    assert_drag_goes_on(Mode::Split, (20, 12, 30), cx).await;
}

// After a click that selected nothing

async fn assert_click_goes_on(mode: Mode, cx: &mut TestAppContext) {
    let pane = pane_of(mode);
    let (_dir, mut ui) = window(mode, cx).await;
    let text = text_of(LINE - 1);
    click(&mut ui, pane, LINE, 20, 1);
    assert_eq!(ui.selection_in(pane), None, "a click selected something");
    change(&mut ui, mode).await;
    assert_eq!(ui.selection_in(pane), None, "the change selected something");
    shift_click(&mut ui, pane, LINE, 32);
    assert_eq!(
        ui.selection_in(pane).map(|range| range.start.column),
        Some(20)
    );
    assert_eq!(ui.copy().await, text[20..32], "{mode:?}: to the right");
    shift_click(&mut ui, pane, LINE, 7);
    assert_eq!(ui.copy().await, text[7..20], "{mode:?}: to the left");
    shift_click(&mut ui, pane, NEXT, 9);
    let expected = format!("{}\n{}", &text[20..], &text_of(NEXT - 1)[..9]);
    assert_eq!(
        ui.copy().await,
        expected,
        "{mode:?}: to the next shown line"
    );
}

#[gpui_kit::test]
async fn ac21_from_the_place_of_the_click(cx: &mut TestAppContext) {
    assert_click_goes_on(Mode::InPlace, cx).await;
}

#[gpui_kit::test]
async fn ac23_from_the_place_of_the_click_in_the_lower_pane(cx: &mut TestAppContext) {
    assert_click_goes_on(Mode::Split, cx).await;
}

// Dropped

/// Shift and a click are a first click: it selects nothing, and the next one
/// goes on from it.
async fn assert_starts_anew(ui: &mut Ui, pane: Pane, when: &str) {
    assert_eq!(ui.selection_in(pane), None, "{when}: after the change");
    shift_click(ui, pane, NEXT, 12);
    assert_eq!(ui.selection_in(pane), None, "{when}: Shift and a click");
    shift_click(ui, pane, NEXT, 25);
    assert_eq!(
        ui.copy().await,
        text_of(NEXT - 1)[12..25],
        "{when}: the next"
    );
}

#[gpui_kit::test]
async fn ac22_after_a_selection_over_two_lines(cx: &mut TestAppContext) {
    let (_dir, mut ui) = window(Mode::InPlace, cx).await;
    two_lines_are_dropped(&mut ui, Mode::InPlace).await;
}

#[gpui_kit::test]
async fn ac23_after_a_selection_over_two_lines_in_the_lower_pane(cx: &mut TestAppContext) {
    let (_dir, mut ui) = window(Mode::Split, cx).await;
    two_lines_are_dropped(&mut ui, Mode::Split).await;
}

async fn two_lines_are_dropped(ui: &mut Ui, mode: Mode) {
    let pane = pane_of(mode);
    click(ui, pane, LINE, 10, 1);
    shift_click(ui, pane, AFTER_NEXT, 15);
    let selection = ui.selection_in(pane).expect("nothing selected");
    assert!(selection.start.line < selection.end.line, "{selection:?}");
    change(ui, mode).await;
    assert_starts_anew(ui, pane, "two lines").await;
}

/// The change hides the line of the last click, or of the last selection.
async fn assert_hidden_line_is_forgotten(mode: Mode, clicks: usize, cx: &mut TestAppContext) {
    let pane = pane_of(mode);
    let hidden = match mode {
        Mode::InPlace => 302,
        Mode::Split => 313,
    };
    let (_dir, mut ui) = window(mode, cx).await;
    click(&mut ui, pane, hidden, 20, clicks);
    change(&mut ui, mode).await;
    assert!(
        !ui.numbers_in(pane).contains(&hidden),
        "line {hidden} is still shown"
    );
    assert_starts_anew(&mut ui, pane, &format!("{clicks} clicks on a hidden line")).await;
}

#[gpui_kit::test]
async fn ac22_after_a_click_on_a_line_that_is_hidden(cx: &mut TestAppContext) {
    assert_hidden_line_is_forgotten(Mode::InPlace, 1, cx).await;
}

#[gpui_kit::test]
async fn ac22_after_a_word_of_a_line_that_is_hidden(cx: &mut TestAppContext) {
    assert_hidden_line_is_forgotten(Mode::InPlace, 2, cx).await;
}

#[gpui_kit::test]
async fn ac23_after_a_click_on_a_line_that_is_hidden_in_the_lower_pane(cx: &mut TestAppContext) {
    assert_hidden_line_is_forgotten(Mode::Split, 1, cx).await;
}

// While a scan finds more lines

/// Two words of a generated line: the middle column of the first, that of
/// the one two words on, and the text from the first to the other.
fn two_words(line: u64) -> (u64, u64, String) {
    let log = SyntheticLog::new(u64::MAX);
    let text = log.line(line - 1).expect("a generated line");
    let position = |column| TextPosition {
        line: line - 1,
        column,
    };
    let mut words = Vec::new();
    let mut column = 0;
    while column < text.len() as u64 {
        let word = skylog_core::selection::word(&log, line - 1, column).expect("in the line");
        let (start, end) = (word.start, word.end);
        if end.column - start.column >= 4 {
            words.push(start.column..end.column);
        }
        column = end.column;
    }
    assert!(words.len() >= 3, "too few long words in {text:?}");
    let (first, last) = (&words[0], &words[2]);
    let whole = position(first.start)..position(last.end);
    let expected = skylog_core::selection::text(&log, whole, 1_000).expect("the text");
    let middle = |word: &std::ops::Range<u64>| (word.start + word.end) / 2;
    (middle(first), middle(last), expected)
}

/// Waits until `pane` draws line `number` and has got 1,000 lines more.
async fn wait_for_more(ui: &mut Ui, pane: Pane, number: u64) {
    let mut from = None;
    for _ in 0..200_000 {
        ui.idle(1).await;
        if !ui.numbers_in(pane).contains(&number) {
            continue;
        }
        let count = ui.count_in(pane);
        let from = *from.get_or_insert(count);
        if count > from + 1_000 && count < u64::MAX {
            return;
        }
    }
    panic!("no more lines, or line {number} is not drawn");
}

/// Selects a word, or clicks, in line `number` of the endless log, lets
/// the chip `INFO` filter it, and goes on while its scan finds more lines.
async fn assert_goes_on_during_a_scan(number: u64, cx: &mut TestAppContext) {
    let pane = Pane::Upper;
    let (first, last, words) = two_words(number);
    let text = SyntheticLog::new(u64::MAX)
        .line(number - 1)
        .expect("a generated line");
    let characters = text[first as usize..last as usize].to_string();
    let mut ui = open(Mode::InPlace, generated(u64::MAX), cx).await;
    ui.wait_for_lines(1).await;
    for (clicks, expected) in [(2, words), (1, characters)] {
        ui.scroll_in(pane, number.saturating_sub(4), 0.0);
        click(&mut ui, pane, number, first, clicks);
        ui.add(&Chip::include("INFO"));
        wait_for_more(&mut ui, pane, number).await;
        shift_click(&mut ui, pane, number, last);
        assert_eq!(ui.copy().await, expected, "{clicks} clicks before the chip");

        // Made while the scan runs.
        click(&mut ui, pane, number, first, clicks);
        wait_for_more(&mut ui, pane, number).await;
        shift_click(&mut ui, pane, number, last);
        assert_eq!(ui.copy().await, expected, "{clicks} clicks during the scan");
        // A number that grows would move the × away from under the click.
        ui.stop_key();
        ui.remove_all();
        ui.press("escape");
        ui.wait_for_line_count(u64::MAX).await;
    }
    ui.close();
}

#[gpui_kit::test]
async fn ac23_while_a_scan_finds_more_lines(cx: &mut TestAppContext) {
    let number = generated_matches("INFO", 6)[5];
    assert_goes_on_during_a_scan(number, cx).await;
}

#[gpui_kit::test]
async fn ac23_on_a_line_the_scan_comes_to_later(cx: &mut TestAppContext) {
    let log = SyntheticLog::new(u64::MAX);
    let index = (200_000..)
        .find(|&index| log.line(index).is_some_and(|line| line.contains("INFO")))
        .expect("a line with INFO");
    assert_goes_on_during_a_scan(index + 1, cx).await;
}

#[gpui_kit::test]
async fn ac23_in_the_lower_pane_while_a_scan_finds_more_lines(cx: &mut TestAppContext) {
    let pane = Pane::Lower;
    let number = generated_matches("INFO", 6)[5];
    let (first, last, expected) = two_words(number);
    let mut ui = open(Mode::Split, generated(u64::MAX), cx).await;
    ui.wait_for_lines(1).await;
    ui.add(&Chip::include("INFO"));
    ui.wait_for_lower_at_least(100).await;
    click(&mut ui, pane, number, first, 2);
    ui.add(&Chip::include("ERROR"));
    wait_for_more(&mut ui, pane, number).await;
    shift_click(&mut ui, pane, number, last);
    assert_eq!(ui.copy().await, expected);
    ui.close();
}
