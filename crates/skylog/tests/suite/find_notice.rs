//! The notice of the find bar. Spec M4-2, AC-24 to AC-27.

use gpui_kit::TestAppContext;
use skylog::find_bar::{CLOSE, MATCH_CASE};

use crate::chip_ui::table;
use crate::files::huge_file;
use crate::filter_ui::{Ui, cut, file, lines_file};
use crate::find_ui::{
    FROM_END, FROM_START, Find as _, NOT_FOUND, NOT_FOUND_SO_FAR, SEARCHING, UNCLOSED, UNREADABLE,
    WATCH, endless_search,
};
use crate::match_ui::Colors as _;
use crate::scan_ui::Mode;
use crate::split_ui::{Pane, Split as _, endless, split, split_file, wide_kept};

// AC-24

#[gpui_kit::test]
async fn ac24_going_on_over_an_end_of_the_log(cx: &mut TestAppContext) {
    let (_dir, mut ui) = table(Mode::Split, cx).await;
    ui.type_find("error");
    ui.wait_hit(Pane::Upper, 2, 0..5, "typed").await;
    assert_eq!(ui.notice(), "", "typed");
    for (key, number, columns, notice) in [
        ("enter", 4, 10..15, ""),
        ("enter", 5, 5..10, ""),
        ("enter", 2, 0..5, FROM_START),
        ("shift-enter", 5, 5..10, FROM_END),
        ("shift-enter", 4, 10..15, ""),
    ] {
        ui.press(key);
        let when = format!("{key} to line {number}");
        ui.wait_hit(Pane::Upper, number, columns, &when).await;
        ui.wait_notice(notice, &when).await;
        ui.idle(WATCH).await;
        assert_eq!(ui.notice(), notice, "{when}, later");
    }
}

#[gpui_kit::test]
async fn ac24_no_hit(cx: &mut TestAppContext) {
    let (_dir, mut ui) = table(Mode::Split, cx).await;
    ui.type_find("zebra");
    ui.wait_notice(NOT_FOUND, "zebra").await;
    ui.press("enter");
    ui.idle(WATCH).await;
    assert_eq!(ui.notice(), NOT_FOUND, "Enter");
}

#[gpui_kit::test]
async fn ac24_a_search_that_never_ends(cx: &mut TestAppContext) {
    let mut ui = endless_search(Mode::Split, cx).await;
    ui.idle(WATCH).await;
    assert_eq!(ui.notice(), SEARCHING);
    ui.close();
}

#[gpui_kit::test]
async fn ac24_no_hit_while_the_file_is_indexed(cx: &mut TestAppContext) {
    let huge = huge_file();
    let mut ui = split(file(&huge.path), cx).await;
    ui.wait_for_status("601 lines").await;
    ui.paste_find("zebra");
    ui.wait_notice(NOT_FOUND_SO_FAR, "while indexed").await;
    assert_eq!(ui.hit_in(Pane::Upper), None);
    ui.close();
}

#[gpui_kit::test]
async fn ac24_no_hit_among_the_lines_of_a_chip_that_scans(cx: &mut TestAppContext) {
    let mut ui = endless(100, cx).await;
    let first = ui.numbers_in(Pane::Lower)[0];
    ui.click_number_in(Pane::Lower, first);
    ui.paste_find("zebra");
    ui.wait_notice(NOT_FOUND_SO_FAR, "below, during the scan")
        .await;
    ui.close();
}

#[gpui_kit::test]
async fn ac24_a_file_cut_to_nothing(cx: &mut TestAppContext) {
    let (dir, mut ui) = table(Mode::Split, cx).await;
    cut(&dir.path().join("table.log"), 0);
    ui.type_find("zebra");
    ui.wait_notice(UNREADABLE, "zebra").await;
}

#[gpui_kit::test]
async fn ac24_a_regex_that_cannot_be_used(cx: &mut TestAppContext) {
    let (_dir, mut ui) = table(Mode::Split, cx).await;
    ui.open_find();
    ui.set_find_toggles(true, false);
    ui.type_find("(");
    ui.wait_notice(UNCLOSED, "(").await;
}

// AC-25

/// The panes of [`wide_kept`], scrolled both ways and with selections.
async fn placed(cx: &mut TestAppContext) -> (tempfile::TempDir, Ui) {
    let (dir, mut ui) = wide_kept(1_000, cx).await;
    ui.scroll_in(Pane::Upper, 300, 5.0);
    ui.scroll_column_in(Pane::Upper, 20);
    ui.double_click_in(Pane::Upper, 304, 30);
    ui.scroll_in(Pane::Lower, 60, 3.0);
    ui.scroll_column_in(Pane::Lower, 10);
    (dir, ui)
}

#[gpui_kit::test]
async fn ac25_not_found_moves_nothing(cx: &mut TestAppContext) {
    let (_dir, mut ui) = placed(cx).await;
    ui.open_find();
    let states = ui.states();
    assert!(
        states.iter().all(|state| state.selection.is_some()),
        "nothing selected: {states:?}"
    );
    ui.paste_find("zebra");
    ui.wait_notice(NOT_FOUND, "zebra").await;
    ui.assert_states_stay(&states, NOT_FOUND).await;
}

#[gpui_kit::test]
async fn ac25_unreadable_lines_move_nothing(cx: &mut TestAppContext) {
    let (dir, mut ui) = placed(cx).await;
    ui.open_find();
    let states = ui.states();
    cut(&dir.path().join("wide.log"), 0);
    ui.paste_find("zebra");
    ui.wait_notice(UNREADABLE, "zebra").await;
    ui.assert_states_stay(&states, UNREADABLE).await;
}

#[gpui_kit::test]
async fn ac25_not_found_so_far_moves_nothing(cx: &mut TestAppContext) {
    let mut ui = endless(300, cx).await;
    let number = ui.numbers_in(Pane::Lower)[3];
    ui.scroll_in(Pane::Upper, 40, 5.0);
    ui.click_number_in(Pane::Lower, number);
    ui.scroll_in(Pane::Lower, 2, 5.0);
    ui.open_find();
    let states = ui.states();
    ui.paste_find("zebra");
    ui.wait_notice(NOT_FOUND_SO_FAR, "zebra").await;
    ui.assert_states_stay(&states, NOT_FOUND_SO_FAR).await;
    ui.close();
}

// AC-26

#[gpui_kit::test]
async fn ac26_an_invalid_regex_searches_nothing_until_it_is_usable(cx: &mut TestAppContext) {
    let text = b"one\ntwo (a)\nthree (b)\nfour (a)\n";
    let (_dir, mut ui) = split_file("groups.log", text, 4, cx).await;
    ui.open_find();
    ui.set_find_toggles(true, false);
    let states = ui.states();
    ui.type_find("(");
    for when in ["typed", "Enter", "Shift-Enter"] {
        match when {
            "Enter" => ui.press("enter"),
            "Shift-Enter" => ui.press("shift-enter"),
            _ => {}
        }
        ui.wait_notice(UNCLOSED, when).await;
        ui.assert_states_stay(&states, when).await;
        assert_eq!(ui.notice(), UNCLOSED, "{when}");
        assert!(!ui.any_highlight_in(Pane::Upper), "{when}: colors");
    }
    ui.type_text("a)");
    assert_eq!(ui.find_text(), "(a)");
    ui.wait_hit(Pane::Upper, 2, 5..6, "(a)").await;
    ui.wait_notice("", "(a)").await;

    ui.press("backspace");
    ui.press("backspace");
    assert_eq!(ui.find_text(), "(");
    ui.wait_notice(UNCLOSED, "( again").await;
    assert!(!ui.any_highlight_in(Pane::Upper), "( again: colors");
    ui.set_find_toggles(false, false);
    ui.wait_hit(Pane::Upper, 2, 4..5, "Regex off").await;
    ui.wait_notice("", "Regex off").await;
}

// AC-27

/// The table with `Not found` for `Zebra`.
async fn not_found(cx: &mut TestAppContext) -> (tempfile::TempDir, Ui) {
    let (dir, mut ui) = table(Mode::Split, cx).await;
    ui.type_find("Zebra");
    ui.wait_notice(NOT_FOUND, "Zebra").await;
    (dir, ui)
}

#[gpui_kit::test]
async fn ac27_a_notice_goes_with_the_text(cx: &mut TestAppContext) {
    let (_dir, mut ui) = not_found(cx).await;
    ui.type_find("disk");
    ui.wait_hit(Pane::Upper, 2, 6..10, "a text with a hit")
        .await;
    ui.wait_notice("", "a text with a hit").await;
    ui.type_find("Zebra");
    ui.wait_notice(NOT_FOUND, "Zebra again").await;
    ui.empty_find();
    ui.wait_notice("", "an empty field").await;
}

#[gpui_kit::test]
async fn ac27_a_notice_goes_with_a_toggle(cx: &mut TestAppContext) {
    let (_dir, mut ui) = table(Mode::Split, cx).await;
    ui.open_find();
    ui.set_find_toggles(false, true);
    ui.type_find("Disk");
    ui.wait_notice(NOT_FOUND, "Disk").await;
    ui.click(MATCH_CASE);
    ui.wait_notice("", "Match case off").await;
    ui.wait_hit(Pane::Upper, 2, 6..10, "Match case off").await;
}

#[gpui_kit::test]
async fn ac27_a_notice_goes_when_the_next_search_ends(cx: &mut TestAppContext) {
    let (_dir, mut ui) = table(Mode::Split, cx).await;
    ui.type_find("disk");
    ui.wait_hit(Pane::Upper, 2, 6..10, "typed").await;
    ui.press("shift-enter");
    ui.wait_notice(FROM_END, "Shift-Enter").await;
    ui.press("shift-enter");
    ui.wait_notice("", "Shift-Enter again").await;
    ui.wait_hit(Pane::Upper, 2, 6..10, "Shift-Enter again")
        .await;
}

#[gpui_kit::test]
async fn ac27_a_notice_goes_when_the_bar_closes(cx: &mut TestAppContext) {
    let (_dir, mut ui) = not_found(cx).await;
    for way in ["Escape", "Close"] {
        ui.press("enter");
        ui.wait_notice(NOT_FOUND, "Enter").await;
        if way == "Escape" {
            ui.press("escape");
        } else {
            ui.click(CLOSE);
        }
        assert!(!ui.shows(NOT_FOUND), "{way}: the notice is shown");
        ui.open_find();
        ui.idle(WATCH).await;
        assert_eq!(ui.notice(), "", "{way}, then Cmd-F");
    }
}

#[gpui_kit::test]
async fn ac27_a_notice_goes_with_another_log(cx: &mut TestAppContext) {
    let (dir, mut ui) = not_found(cx).await;
    let second = lines_file(&dir, "second.log", &["one", "two"]);
    ui.choose(&second);
    ui.wait_for_status("2 lines").await;
    ui.wait_notice("", "another log").await;
    ui.idle(WATCH).await;
    assert_eq!(ui.notice(), "", "another log, later");
    assert!(ui.bar_open(), "the bar closed");
}
