//! The find bar with another file, in a generated log, and with light and
//! dark. Spec M4-2, AC-33, AC-34 and AC-36.

use std::time::Instant;

use gpui_kit::{TestAppContext, component::ThemeMode};

use crate::chip_ui::table;
use crate::files::{GUARD, file_id, huge_file, is_open, numbered, temp_dir, write_file};
use crate::filter_ui::{file, generated, lines_file};
use crate::find_ui::{
    Cells, FROM_START, Find as _, Hit, NOTHING, SEARCHING, WATCH, endless_search, generated_hits,
    over,
};
use crate::scan_ui::Mode;
use crate::split_ui::{Pane, Split as _, split};

// AC-33

#[gpui_kit::test]
async fn ac33_another_file_with_the_bar_open(cx: &mut TestAppContext) {
    let (dir, mut ui) = table(Mode::Split, cx).await;
    let second = lines_file(&dir, "second.log", &["ok", "an ERROR", "error", "ERROR"]);
    ui.open_find();
    ui.set_find_toggles(false, true);
    ui.type_find("ERROR");
    ui.wait_hit(Pane::Upper, 2, 0..5, "the first file").await;

    ui.choose(&second);
    ui.wait_for_status("4 lines").await;
    ui.wait_for_log_focus().await;
    ui.idle(WATCH).await;
    assert!(ui.bar_open(), "the bar closed");
    assert_eq!(ui.find_text(), "ERROR", "the text");
    assert_eq!(ui.find_toggles(), (false, true), "the toggles");
    assert_eq!(ui.notice(), "", "the notice");
    assert_eq!(ui.selection(), None, "something was searched");
    assert_eq!(ui.position(), (0, 0.0), "the first line");
    assert!(ui.focused(Pane::Upper), "the log has no keys");
    let (find, _) = ui.find_colors();
    let hits: [Hit; 2] = [(2, 3..8), (4, 0..5)];
    assert_eq!(
        ui.cells_in(Pane::Upper),
        over(Cells::new(), &hits, find),
        "the colors"
    );

    ui.press("secondary-g");
    ui.wait_hit(Pane::Upper, 2, 3..8, "Cmd-G").await;
}

#[gpui_kit::test]
async fn ac33_another_file_with_the_bar_closed(cx: &mut TestAppContext) {
    let (dir, mut ui) = table(Mode::Split, cx).await;
    let second = lines_file(&dir, "second.log", &["ok", "an ERROR"]);
    ui.open_find();
    ui.set_find_toggles(true, false);
    ui.paste_find("err.r");
    ui.wait_hit(Pane::Upper, 2, 0..5, "the first file").await;
    ui.press("escape");

    ui.choose(&second);
    ui.wait_for_status("2 lines").await;
    ui.wait_for_log_focus().await;
    ui.idle(WATCH).await;
    assert!(!ui.bar_open(), "the bar opened");
    assert_eq!(ui.selection(), None, "something was searched");
    assert!(ui.cells_in(Pane::Upper).is_empty(), "colors without a bar");
    ui.open_find();
    assert_eq!(ui.find_text(), "err.r", "the text");
    assert_eq!(ui.find_toggles(), (true, false), "the toggles");
}

#[gpui_kit::test]
async fn ac33_the_earlier_file_is_closed_soon(cx: &mut TestAppContext) {
    let huge = huge_file();
    let id = file_id(&huge.path);
    let dir = temp_dir();
    let small = write_file(&dir, "small.log", &numbered("small", 50));
    let mut ui = split(file(&huge.path), cx).await;
    ui.wait_for_status("601 lines").await;
    ui.paste_find("first 100");
    ui.wait_hit(Pane::Upper, 101, 0..9, "first 100").await;
    // It may run or have ended when the other file comes.
    ui.paste_find("zebra");
    ui.choose(&small);
    ui.wait_for_status("50 lines").await;
    let start = Instant::now();
    ui.wait(move |_, _| {
        assert!(
            start.elapsed() < GUARD,
            "the file was still open after {GUARD:?}"
        );
        is_open(id) == Some(false)
    })
    .await;
    ui.close();
}

// AC-34

#[gpui_kit::test]
async fn ac34_a_generated_log(cx: &mut TestAppContext) {
    let mut ui = split(generated(1_000), cx).await;
    ui.wait_for_status("1,000 lines").await;
    let hits: Vec<Hit> = generated_hits("7", 1).take(11).collect();
    assert!(hits[10].0 <= 1_000, "the hits {hits:?}");
    assert!(
        hits.windows(2).any(|pair| pair[0].0 == pair[1].0),
        "no line with two hits: {hits:?}"
    );
    ui.type_find("7");
    let (line, columns) = hits[0].clone();
    ui.wait_hit(Pane::Upper, line, columns, "typed").await;
    for (line, columns) in hits[1..].iter().cloned() {
        ui.press("enter");
        ui.wait_hit(Pane::Upper, line, columns, "Enter").await;
    }
    for (line, columns) in hits[..10].iter().rev().cloned() {
        ui.press("shift-enter");
        ui.wait_hit(Pane::Upper, line, columns, "Shift-Enter").await;
    }
}

// AC-36

#[gpui_kit::test]
async fn ac36_light_and_dark_with_a_hit(cx: &mut TestAppContext) {
    let (_dir, mut ui) = table(Mode::Split, cx).await;
    ui.open_find();
    ui.set_find_toggles(false, true);
    ui.type_find("ERROR");
    ui.wait_hit(Pane::Upper, 2, 0..5, "typed").await;
    ui.press("enter");
    ui.wait_hit(Pane::Upper, 4, 10..15, "Enter").await;
    ui.press("enter");
    ui.wait_notice(FROM_START, "Enter again").await;
    let states = ui.states();
    for mode in [ThemeMode::Dark, ThemeMode::Light, ThemeMode::Dark] {
        ui.change_theme(mode);
        ui.assert_states_stay(&states, &format!("{mode:?}")).await;
        assert_eq!(ui.find_text(), "ERROR", "{mode:?}: the text");
        assert_eq!(ui.find_toggles(), (false, true), "{mode:?}: the toggles");
        assert_eq!(ui.notice(), FROM_START, "{mode:?}: the notice");
        assert!(ui.find_focused(), "{mode:?}: the keys");
        let (find, current) = ui.find_colors();
        let cells = over(Cells::new(), &[(4, 10..15)], find);
        assert_eq!(
            ui.cells_in(Pane::Upper),
            over(cells, &[(2, 0..5)], current),
            "{mode:?}: the colors of the hits"
        );
    }
}

#[gpui_kit::test]
async fn ac36_light_and_dark_during_a_search(cx: &mut TestAppContext) {
    let mut ui = endless_search(Mode::Split, cx).await;
    for mode in [ThemeMode::Dark, ThemeMode::Light, ThemeMode::Dark] {
        ui.change_theme(mode);
        assert_eq!(ui.notice(), SEARCHING, "{mode:?}: the notice");
        ui.idle(WATCH).await;
        assert_eq!(ui.notice(), SEARCHING, "{mode:?}: the notice, later");
        assert_eq!(ui.find_text(), NOTHING, "{mode:?}: the text");
    }
    ui.close();
}
