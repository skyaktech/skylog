//! A search after the find bar came on screen over the line it has to start
//! from. Spec 83.
//!
//! The bar makes the panes lower. [`L`] is put where a row shows it before the
//! bar is shown, and none with the bar: each test asserts both. All but a few
//! pixels of the row are below the edge of the pane, as a pane may get less
//! lower than a row is high while split.

use std::ops::Range;

use gpui_kit::{Modifiers, Pixels, Point, TestAppContext, px};
use skylog::{
    find_bar::{MATCH_CASE, NEXT, PREVIOUS},
    status,
};
use tempfile::TempDir;

use crate::files::{numbered, temp_dir, write_file};
use crate::filter_ui::{Chip, Ui, file};
use crate::find_ui::{Find as _, NOT_FOUND, WATCH};
use crate::scan_ui::{Mode, open};
use crate::split_ui::{Pane, Split as _, split_file};

const LINES: u64 = 1_000;
/// The number of the line that the bar covers. Its text is `INFO request 527`.
const L: u64 = 528;
/// The lines with a `7` after and before [`L`].
const NEXT_SEVEN: u64 = 538;
const PREVIOUS_SEVEN: u64 = 518;
/// The columns of `INFO` in every line.
const INFO: Range<u64> = 0..4;
/// How much of the row of [`L`] shows before the bar is shown, in pixels.
const SHOWN: f32 = 4.0;
/// How far below the top of a row a test clicks: less than [`SHOWN`].
const CLICK: f32 = 2.0;

/// The log of the examples in one pane, which has the keys.
async fn requests(cx: &mut TestAppContext) -> (TempDir, Ui) {
    let bytes = numbered("INFO request", LINES);
    let (dir, mut ui) = split_file("requests.log", &bytes, LINES, cx).await;
    ui.wait_for_log_focus().await;
    (dir, ui)
}

/// As [`requests`], with lines wider than the pane.
async fn wide_requests(cx: &mut TestAppContext) -> (TempDir, Ui) {
    let bytes: Vec<u8> = (0..LINES)
        .flat_map(|index| format!("INFO request {index} {}\n", "x".repeat(300)).into_bytes())
        .collect();
    let (dir, mut ui) = split_file("wide.log", &bytes, LINES, cx).await;
    ui.wait_for_log_focus().await;
    (dir, ui)
}

/// The log of the examples in `mode`, with the include `7`, and the pane that
/// shows only the lines with a `7`.
async fn sevens(mode: Mode, cx: &mut TestAppContext) -> (TempDir, Ui, Pane) {
    let dir = temp_dir();
    let path = write_file(&dir, "requests.log", &numbered("INFO request", LINES));
    let mut ui = open(mode, file(&path), cx).await;
    ui.wait_until_indexed(&status::lines(LINES), &path).await;
    ui.add(&Chip::include("7"));
    ui.press("escape");
    ui.wait_for_log_focus().await;
    let shown = (0..LINES)
        .filter(|index| index.to_string().contains('7'))
        .count() as u64;
    let pane = match mode {
        Mode::Split => {
            ui.wait_for_lower_count(shown).await;
            Pane::Lower
        }
        Mode::InPlace => {
            ui.wait_for_line_count(shown).await;
            Pane::Upper
        }
    };
    (dir, ui, pane)
}

fn line_height(ui: &mut Ui, pane: Pane) -> f32 {
    let view = ui.pane(pane);
    ui.read(|_, cx| view.read(cx).viewport().line_height)
}

/// Scrolls `pane` to where the top of the row of [`L`] is `pixels` above the
/// bottom of the pane.
#[track_caller]
fn put_low(ui: &mut Ui, pane: Pane, pixels: f32) {
    let view = ui.pane(pane);
    let (index, height, line_height) = ui.read(|_, cx| {
        let view = view.read(cx);
        let viewport = view.viewport();
        let index = (0..viewport.line_count)
            .find(|&line| view.source().number(line) + 1 == L)
            .expect("the pane shows L");
        (index, viewport.height, viewport.line_height)
    });
    let top = index as f32 * line_height - (height - pixels);
    let line = (top / line_height).floor();
    ui.scroll_in(pane, line as u64, top - line * line_height);
    ui.assert_height_in(pane, L, height - pixels, "L before the bar is shown");
}

#[track_caller]
fn assert_no_row(ui: &mut Ui, pane: Pane, when: &str) {
    let numbers = ui.numbers_in(pane);
    assert!(
        !numbers.is_empty() && !numbers.contains(&L),
        "{when}: the {pane:?} pane has to have rows and none of line {L}: {numbers:?}"
    );
}

/// `at`, which is in the middle of a row, near the top of that row.
fn near_top(ui: &mut Ui, pane: Pane, at: Point<Pixels>) -> Point<Pixels> {
    let half = line_height(ui, pane) / 2.0;
    Point {
        y: at.y - px(half - CLICK),
        ..at
    }
}

/// Selects `INFO` in [`L`] with a double-click.
#[track_caller]
fn select_info(ui: &mut Ui, pane: Pane) {
    let position = ui.position_in(pane);
    let at = ui.on_text_in(pane, L, 1);
    let at = near_top(ui, pane, at);
    ui.click_at(at, 2, Modifiers::default());
    assert_eq!(ui.hit_in(pane), Some((L, INFO)), "the double-click");
    assert_eq!(ui.position_in(pane), position, "the double-click scrolled");
}

/// Shows the bar with Cmd-F, which covers [`L`] and puts `INFO` in the field.
#[track_caller]
fn find_info(ui: &mut Ui, pane: Pane) {
    ui.open_find();
    assert_eq!(ui.find_text(), "INFO", "Cmd-F");
    assert_no_row(ui, pane, "with the bar");
}

/// `INFO` selected in [`L`] by a double-click, and then Cmd-F.
#[track_caller]
fn covered(ui: &mut Ui, pane: Pane) {
    put_low(ui, pane, SHOWN);
    select_info(ui, pane);
    find_info(ui, pane);
}

/// Waits until a search went to `columns` of line `number`, without a notice.
/// A selection of the user in the same place is not enough.
async fn went(ui: &mut Ui, pane: Pane, number: u64, columns: Range<u64>, when: &str) {
    let view = ui.pane(pane);
    let what = format!("{when}: the hit in the {pane:?} pane, and whether a search went there");
    ui.wait_until(&what, (Some((number, columns)), true), |ui| {
        let is_hit = ui.read(|_, cx| {
            view.read(cx)
                .selecting()
                .is_some_and(|selecting| selecting.is_hit())
        });
        (ui.hit_in(pane), is_hit)
    })
    .await;
    assert_eq!(ui.notice(), "", "{when}: the notice");
}

/// The number of the top line.
fn top_line(ui: &mut Ui, pane: Pane) -> u64 {
    let (line, _) = ui.position_in(pane);
    let view = ui.pane(pane);
    ui.read(|_, cx| view.read(cx).source().number(line)) + 1
}

/// `INFO` in the field of the closed bar.
async fn info_in_closed_bar(ui: &mut Ui) {
    ui.type_find("INFO");
    went(ui, Pane::Upper, 1, INFO, "INFO typed").await;
    ui.press("escape");
    assert!(!ui.bar_open(), "Escape left the bar open");
}

// AC-2

#[gpui_kit::test]
async fn ac2_enter_goes_to_the_line_after_the_covered_word(cx: &mut TestAppContext) {
    let (_dir, mut ui) = requests(cx).await;
    covered(&mut ui, Pane::Upper);
    ui.press("enter");
    went(&mut ui, Pane::Upper, L + 1, INFO, "Enter").await;
}

#[gpui_kit::test]
async fn ac2_the_button_next_goes_to_the_line_after_the_covered_word(cx: &mut TestAppContext) {
    let (_dir, mut ui) = requests(cx).await;
    covered(&mut ui, Pane::Upper);
    ui.click(NEXT);
    went(&mut ui, Pane::Upper, L + 1, INFO, "Next").await;
}

#[gpui_kit::test]
async fn ac2_cmd_g_goes_to_the_line_after_the_covered_word(cx: &mut TestAppContext) {
    let (_dir, mut ui) = requests(cx).await;
    covered(&mut ui, Pane::Upper);
    ui.press("secondary-g");
    went(&mut ui, Pane::Upper, L + 1, INFO, "Cmd-G").await;
}

#[gpui_kit::test]
async fn ac2_with_the_bar_shown_by_the_menu(cx: &mut TestAppContext) {
    let (_dir, mut ui) = requests(cx).await;
    put_low(&mut ui, Pane::Upper, SHOWN);
    select_info(&mut ui, Pane::Upper);
    ui.menu("Edit", "Find…");
    assert!(ui.find_focused(), "the find field has no keys");
    assert_eq!(ui.find_text(), "INFO", "Find…");
    assert_no_row(&mut ui, Pane::Upper, "with the bar");
    ui.press("enter");
    went(&mut ui, Pane::Upper, L + 1, INFO, "Enter").await;
}

#[gpui_kit::test]
async fn ac2_from_the_last_line_that_is_visible_as_a_whole(cx: &mut TestAppContext) {
    let (_dir, mut ui) = requests(cx).await;
    let line_height = line_height(&mut ui, Pane::Upper);
    put_low(&mut ui, Pane::Upper, line_height + SHOWN);
    assert_eq!(
        ui.numbers_in(Pane::Upper).last(),
        Some(&(L + 1)),
        "the line after L is the one that is cut"
    );
    select_info(&mut ui, Pane::Upper);
    find_info(&mut ui, Pane::Upper);
    ui.press("enter");
    went(&mut ui, Pane::Upper, L + 1, INFO, "Enter").await;
}

// AC-3

#[gpui_kit::test]
async fn ac3_shift_enter_goes_to_the_line_before_the_covered_word(cx: &mut TestAppContext) {
    let (_dir, mut ui) = requests(cx).await;
    covered(&mut ui, Pane::Upper);
    ui.press("shift-enter");
    went(&mut ui, Pane::Upper, L - 1, INFO, "Shift-Enter").await;
}

#[gpui_kit::test]
async fn ac3_the_button_previous_goes_to_the_line_before_the_covered_word(cx: &mut TestAppContext) {
    let (_dir, mut ui) = requests(cx).await;
    covered(&mut ui, Pane::Upper);
    ui.click(PREVIOUS);
    went(&mut ui, Pane::Upper, L - 1, INFO, "Previous").await;
}

#[gpui_kit::test]
async fn ac3_cmd_shift_g_goes_to_the_line_before_the_covered_word(cx: &mut TestAppContext) {
    let (_dir, mut ui) = requests(cx).await;
    covered(&mut ui, Pane::Upper);
    ui.press("secondary-shift-g");
    went(&mut ui, Pane::Upper, L - 1, INFO, "Cmd-Shift-G").await;
}

// AC-4

#[gpui_kit::test]
async fn ac4_enter_goes_on_from_the_covered_current_hit(cx: &mut TestAppContext) {
    let (_dir, mut ui) = requests(cx).await;
    ui.open_find();
    ui.scroll_in(Pane::Upper, L - 1, 0.0);
    ui.type_find("INFO");
    went(&mut ui, Pane::Upper, L, INFO, "INFO typed").await;
    ui.press("escape");
    assert!(!ui.bar_open(), "Escape left the bar open");
    put_low(&mut ui, Pane::Upper, SHOWN);
    assert_eq!(ui.hit_in(Pane::Upper), Some((L, INFO)), "the current hit");
    find_info(&mut ui, Pane::Upper);
    ui.press("enter");
    went(&mut ui, Pane::Upper, L + 1, INFO, "Enter").await;
    assert_eq!(ui.find_text(), "INFO", "the field after Enter");
}

// AC-5

#[gpui_kit::test]
async fn ac5_cmd_g_shows_the_bar_and_goes_on_from_the_word(cx: &mut TestAppContext) {
    let (_dir, mut ui) = requests(cx).await;
    info_in_closed_bar(&mut ui).await;
    put_low(&mut ui, Pane::Upper, SHOWN);
    select_info(&mut ui, Pane::Upper);
    ui.press("secondary-g");
    assert!(ui.bar_open(), "Cmd-G shows no find bar");
    went(&mut ui, Pane::Upper, L + 1, INFO, "Cmd-G").await;
}

#[gpui_kit::test]
async fn ac5_cmd_shift_g_shows_the_bar_and_goes_back_from_the_word(cx: &mut TestAppContext) {
    let (_dir, mut ui) = requests(cx).await;
    info_in_closed_bar(&mut ui).await;
    put_low(&mut ui, Pane::Upper, SHOWN);
    select_info(&mut ui, Pane::Upper);
    ui.press("secondary-shift-g");
    assert!(ui.bar_open(), "Cmd-Shift-G shows no find bar");
    went(&mut ui, Pane::Upper, L - 1, INFO, "Cmd-Shift-G").await;
}

// AC-6

#[gpui_kit::test]
async fn ac6_a_text_typed_is_searched_from_the_covered_word(cx: &mut TestAppContext) {
    let (_dir, mut ui) = requests(cx).await;
    covered(&mut ui, Pane::Upper);
    ui.type_text("r");
    assert_eq!(ui.find_text(), "r", "the first key");
    went(&mut ui, Pane::Upper, L, 5..6, "r").await;
    ui.type_text("e");
    assert_eq!(ui.find_text(), "re", "the second key");
    went(&mut ui, Pane::Upper, L, 5..7, "re").await;
}

#[gpui_kit::test]
async fn ac6_a_toggle_is_searched_from_the_covered_word(cx: &mut TestAppContext) {
    let (_dir, mut ui) = requests(cx).await;
    covered(&mut ui, Pane::Upper);
    ui.click(MATCH_CASE);
    assert_eq!(ui.find_toggles(), (false, true), "Match case");
    went(&mut ui, Pane::Upper, L, INFO, "Match case").await;
}

// AC-7

#[gpui_kit::test]
async fn ac7_a_text_typed_is_searched_from_a_covered_click(cx: &mut TestAppContext) {
    let (_dir, mut ui) = requests(cx).await;
    put_low(&mut ui, Pane::Upper, SHOWN);
    let at = ui.on_text_in(Pane::Upper, L, 7);
    let at = near_top(&mut ui, Pane::Upper, at);
    ui.click_at(at, 1, Modifiers::default());
    assert_eq!(ui.selection(), None, "the click selected something");
    ui.open_find();
    assert_no_row(&mut ui, Pane::Upper, "with the bar");
    ui.type_find("INFO");
    went(&mut ui, Pane::Upper, L + 1, INFO, "INFO typed").await;
}

#[gpui_kit::test]
async fn ac7_a_text_typed_is_searched_from_a_covered_selected_line(cx: &mut TestAppContext) {
    let (_dir, mut ui) = requests(cx).await;
    put_low(&mut ui, Pane::Upper, SHOWN);
    let at = ui.on_number_in(Pane::Upper, L);
    let at = near_top(&mut ui, Pane::Upper, at);
    ui.click_at(at, 1, Modifiers::default());
    assert!(ui.selection().is_some(), "the click selected no line");
    ui.open_find();
    assert_no_row(&mut ui, Pane::Upper, "with the bar");
    ui.type_find("INFO");
    went(&mut ui, Pane::Upper, L, INFO, "INFO typed").await;
}

// AC-8

/// Presses `key` after `INFO` was selected in [`L`] of the pane with the lines
/// that have a `7`, and the bar was shown.
async fn among_sevens(mode: Mode, key: &str, number: u64, cx: &mut TestAppContext) {
    let (_dir, mut ui, pane) = sevens(mode, cx).await;
    covered(&mut ui, pane);
    ui.press(key);
    went(&mut ui, pane, number, INFO, key).await;
}

#[gpui_kit::test]
async fn ac8_next_in_the_lower_pane(cx: &mut TestAppContext) {
    among_sevens(Mode::Split, "enter", NEXT_SEVEN, cx).await;
}

#[gpui_kit::test]
async fn ac8_previous_in_the_lower_pane(cx: &mut TestAppContext) {
    among_sevens(Mode::Split, "shift-enter", PREVIOUS_SEVEN, cx).await;
}

#[gpui_kit::test]
async fn ac8_next_in_place(cx: &mut TestAppContext) {
    among_sevens(Mode::InPlace, "enter", NEXT_SEVEN, cx).await;
}

#[gpui_kit::test]
async fn ac8_previous_in_place(cx: &mut TestAppContext) {
    among_sevens(Mode::InPlace, "shift-enter", PREVIOUS_SEVEN, cx).await;
}

// AC-9

#[gpui_kit::test]
async fn ac9_a_search_that_finds_nothing_leaves_the_place(cx: &mut TestAppContext) {
    let (_dir, mut ui) = requests(cx).await;
    covered(&mut ui, Pane::Upper);
    let states = ui.states();
    ui.type_find("zzz");
    ui.wait_notice(NOT_FOUND, "zzz typed").await;
    ui.press("enter");
    ui.idle(WATCH).await;
    ui.wait_notice(NOT_FOUND, "Enter").await;
    assert_eq!(ui.states(), states, "the searches for zzz moved something");
    ui.type_find("INFO");
    went(&mut ui, Pane::Upper, L, INFO, "INFO typed").await;
}

// AC-10

#[gpui_kit::test]
async fn ac10_a_scroll_by_a_line_ends_it(cx: &mut TestAppContext) {
    let (_dir, mut ui) = requests(cx).await;
    covered(&mut ui, Pane::Upper);
    let before = top_line(&mut ui, Pane::Upper);
    let line_height = line_height(&mut ui, Pane::Upper);
    ui.wheel_in(Pane::Upper, 0.0, line_height);
    let top = top_line(&mut ui, Pane::Upper);
    assert_eq!(top, before - 1, "the wheel");
    assert_no_row(&mut ui, Pane::Upper, "after the wheel");
    ui.press("enter");
    went(&mut ui, Pane::Upper, top, INFO, "Enter").await;
}

#[gpui_kit::test]
async fn ac10_a_scroll_sideways_ends_it(cx: &mut TestAppContext) {
    let (_dir, mut ui) = wide_requests(cx).await;
    covered(&mut ui, Pane::Upper);
    let position = ui.position_in(Pane::Upper);
    let view = ui.pane(Pane::Upper);
    let column_width = ui.read(|_, cx| {
        let frame = view.read(cx).frame().expect("no frame yet");
        f32::from(frame.column_width)
    });
    // A quarter of a column more, so that rounding does not make it 9.
    ui.wheel_in(Pane::Upper, -10.25 * column_width, 0.0);
    assert_eq!(ui.column_in(Pane::Upper).column, 10, "the wheel");
    assert_eq!(ui.position_in(Pane::Upper), position, "it scrolled down");
    assert_no_row(&mut ui, Pane::Upper, "after the wheel");
    let top = top_line(&mut ui, Pane::Upper);
    ui.press("enter");
    went(&mut ui, Pane::Upper, top, INFO, "Enter").await;
}

// AC-11

#[gpui_kit::test]
async fn ac11_a_click_ends_it(cx: &mut TestAppContext) {
    let (_dir, mut ui) = requests(cx).await;
    covered(&mut ui, Pane::Upper);
    let clicked = L - 8;
    let row = ui.height_in(Pane::Upper, clicked).expect("V has a row");
    let height = f32::from(ui.frame_bounds(Pane::Upper).size.height);
    let line_height = line_height(&mut ui, Pane::Upper);
    assert!(
        row >= 0.0 && row + line_height <= height,
        "V is at {row} px of {height}, and not visible as a whole"
    );
    ui.click_text_in(Pane::Upper, clicked, 7);
    assert_eq!(ui.selection(), None, "the click selected something");
    ui.press("secondary-g");
    went(&mut ui, Pane::Upper, clicked + 1, INFO, "Cmd-G").await;
}

// AC-12

/// Moves the keys from the other pane to `pane`: with F6, which only Linux has
/// (AC-17 of spec M9-2), and on macOS with Cmd-Option and an arrow.
#[track_caller]
fn give_keys_to(ui: &mut Ui, pane: Pane) {
    ui.press(match pane {
        _ if cfg!(target_os = "linux") => "f6",
        Pane::Upper => "secondary-alt-up",
        Pane::Lower => "secondary-alt-down",
    });
    assert!(ui.focused(pane), "the {pane:?} pane got no keys");
}

#[gpui_kit::test]
async fn ac12_the_pane_that_is_not_searched_has_its_own(cx: &mut TestAppContext) {
    let (_dir, mut ui, _) = sevens(Mode::Split, cx).await;
    ui.type_find("zzz");
    ui.wait_notice(NOT_FOUND, "zzz typed").await;
    ui.press("escape");
    assert!(!ui.bar_open(), "Escape left the bar open");

    put_low(&mut ui, Pane::Lower, SHOWN);
    select_info(&mut ui, Pane::Lower);
    assert!(ui.focused(Pane::Lower), "the click gave no keys");
    give_keys_to(&mut ui, Pane::Upper);
    let states = ui.states();
    ui.press("secondary-g");
    assert!(ui.bar_open(), "Cmd-G shows no find bar");
    ui.wait_notice(NOT_FOUND, "Cmd-G").await;
    assert_eq!(ui.states(), states, "the search for zzz moved something");
    assert_no_row(&mut ui, Pane::Lower, "with the bar");

    give_keys_to(&mut ui, Pane::Lower);
    find_info(&mut ui, Pane::Lower);
    ui.press("enter");
    went(&mut ui, Pane::Lower, NEXT_SEVEN, INFO, "Enter").await;
}

// AC-13

#[gpui_kit::test]
async fn ac13_a_word_off_the_screen_before_the_bar_does_not_count(cx: &mut TestAppContext) {
    let (_dir, mut ui) = requests(cx).await;
    put_low(&mut ui, Pane::Upper, SHOWN);
    select_info(&mut ui, Pane::Upper);
    let (line, offset) = ui.position_in(Pane::Upper);
    ui.scroll_in(Pane::Upper, line + 100, offset);
    assert_no_row(&mut ui, Pane::Upper, "before the bar");
    let top = top_line(&mut ui, Pane::Upper);
    assert_eq!(top, line + 101, "the scroll");
    find_info(&mut ui, Pane::Upper);
    ui.press("enter");
    went(&mut ui, Pane::Upper, top, INFO, "Enter").await;
}

// AC-14

#[gpui_kit::test]
async fn ac14_the_bar_moves_nothing_in_one_pane(cx: &mut TestAppContext) {
    let (_dir, mut ui) = wide_requests(cx).await;
    ui.scroll_column_in(Pane::Upper, 5);
    put_low(&mut ui, Pane::Upper, SHOWN);
    let at = ui.on_text_in(Pane::Upper, L, 7);
    let at = near_top(&mut ui, Pane::Upper, at);
    ui.click_at(at, 2, Modifiers::default());
    assert_eq!(ui.hit_in(Pane::Upper), Some((L, 5..12)), "the double-click");
    assert_eq!(ui.column_in(Pane::Upper).column, 5, "scrolled sideways");
    let states = ui.states();
    ui.open_find();
    assert_eq!(ui.find_text(), "request", "Cmd-F");
    assert_no_row(&mut ui, Pane::Upper, "with the bar");
    ui.assert_states_stay(&states, "the bar was shown").await;
}

#[gpui_kit::test]
async fn ac14_the_bar_moves_nothing_while_split(cx: &mut TestAppContext) {
    let (_dir, mut ui, _) = sevens(Mode::Split, cx).await;
    for pane in Pane::BOTH {
        put_low(&mut ui, pane, SHOWN);
        select_info(&mut ui, pane);
        let states = ui.states();
        assert_eq!(states.len(), 2, "the panes");
        find_info(&mut ui, pane);
        let when = format!("the bar was shown over the {pane:?} pane");
        ui.assert_states_stay(&states, &when).await;
        ui.press("escape");
        assert!(!ui.bar_open(), "Escape left the bar open");
    }
}
