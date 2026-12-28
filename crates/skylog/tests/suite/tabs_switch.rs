//! Switching between tabs, and what a tab is like when it comes back. Spec
//! M7-1, AC-12 to AC-15.

use std::slice;

use gpui_kit::TestAppContext;
use skylog::args::Options;

use crate::filter_ui::{Chip, Ui, menu_names};
use crate::find_ui::Find as _;
use crate::follow_ui::{
    Log, MODES, assert_follow, follow, init, init_unwatched, rest, wait_until_shown, window,
    window_on,
};
use crate::marks_ui::Marks as _;
use crate::scan_ui::Mode;
use crate::split_ui::{Pane, Split as _, menu_items, wide};
use crate::tabs_ui::{
    CLOSE_KEY, NEXT, NEXT_KEYS, OPEN_KEY, PREVIOUS, PREVIOUS_KEYS, Tabs as _, WINDOW, Whole,
    alerts, log_files, tabs,
};

const FOUR: [&str; 4] = ["a.log", "b.log", "c.log", "d.log"];

// AC-12

#[gpui_kit::test]
async fn ac12_a_press_on_a_tab(cx: &mut TestAppContext) {
    let (_dir, _, mut ui) = tabs(4, cx).await;
    for n in [0, 2, 1, 3, 3, 0] {
        ui.click_tab(n);
        ui.assert_tabs(&FOUR, n, &format!("a press on tab {n}"));
        ui.wait_for_log_focus().await;
    }
}

/// Goes round with `step` in both directions from the first tab.
fn assert_goes_round(ui: &mut Ui, way: &str, forward: bool, mut step: impl FnMut(&mut Ui)) {
    ui.go_to_tab(0);
    let order = if forward {
        [1, 2, 3, 0, 1]
    } else {
        [3, 2, 1, 0, 3]
    };
    for n in order {
        step(ui);
        ui.assert_tabs(&FOUR, n, way);
    }
}

#[gpui_kit::test]
async fn ac12_the_next_and_the_previous_tab(cx: &mut TestAppContext) {
    let (_dir, _, mut ui) = tabs(4, cx).await;
    for key in NEXT_KEYS {
        assert_goes_round(&mut ui, key, true, |ui| ui.press(key));
    }
    for key in PREVIOUS_KEYS {
        assert_goes_round(&mut ui, key, false, |ui| ui.press(key));
    }
    assert_goes_round(&mut ui, NEXT, true, |ui| ui.menu(WINDOW, NEXT));
    assert_goes_round(&mut ui, PREVIOUS, false, |ui| ui.menu(WINDOW, PREVIOUS));
}

#[gpui_kit::test]
async fn ac12_the_keys_with_a_number_and_four_tabs(cx: &mut TestAppContext) {
    let (_dir, _, mut ui) = tabs(4, cx).await;
    for (key, n) in [
        ("secondary-1", 0),
        ("secondary-3", 2),
        ("secondary-2", 1),
        ("secondary-4", 3),
        ("secondary-4", 3),
        ("secondary-1", 0),
        ("secondary-9", 3),
        ("secondary-2", 1),
    ] {
        ui.press(key);
        ui.assert_tabs(&FOUR, n, key);
    }
    for key in ["secondary-5", "secondary-6", "secondary-7", "secondary-8"] {
        ui.press(key);
        ui.assert_tabs(&FOUR, 1, &format!("{key}, which has no tab"));
    }
}

#[gpui_kit::test]
async fn ac12_the_keys_with_a_number_and_eleven_tabs(cx: &mut TestAppContext) {
    let (_dir, _, mut ui) = tabs(11, cx).await;
    for n in 0..8 {
        ui.press(&format!("secondary-{}", n + 1));
        assert_eq!(ui.front_tab(), n, "Cmd-{}", n + 1);
    }
    ui.press("secondary-9");
    assert_eq!(ui.front_tab(), 10, "Cmd-9 is for the last tab");
}

#[gpui_kit::test]
async fn ac12_with_one_tab_nothing_happens(cx: &mut TestAppContext) {
    let (_dir, _, mut ui) = tabs(1, cx).await;
    ui.scroll_to(300, 5.0);
    let before = ui.whole();
    for key in NEXT_KEYS.into_iter().chain(PREVIOUS_KEYS).chain([
        "secondary-1",
        "secondary-2",
        "secondary-8",
        "secondary-9",
    ]) {
        ui.press(key);
        ui.assert_tabs(&["a.log"], 0, key);
        assert_eq!(ui.whole(), before, "{key}");
        assert!(ui.focused(Pane::Upper), "{key}: the keys");
    }
}

// AC-13

#[gpui_kit::test]
async fn ac13_the_menu_window_is_the_last_one(cx: &mut TestAppContext) {
    init_unwatched(cx);
    let mut ui = window(Mode::Split, Options::default(), cx).await;
    for when in ["at the start", "after a switch of the mode"] {
        let names = ui.read(|_, cx| menu_names(cx));
        assert_eq!(names.last().map(String::as_str), Some(WINDOW), "{when}");
        let items = ui.read(|_, cx| menu_items(WINDOW, cx));
        assert_eq!(items, [NEXT, PREVIOUS], "{when}");
        ui.switch();
    }
}

// AC-14

/// Gives the tab in front all that a tab can have, but for `Follow`. Its file
/// has the lines of `wide`.
async fn set_all(ui: &mut Ui, mode: Mode) {
    ui.add(&Chip::include("keep"));
    ui.add(&Chip::exclude("drop 7"));
    ui.click_chip(1);
    // In place, the lines come once the chips have found them.
    rest(ui).await;
    for number in [1, 4, 7] {
        ui.press_margin(Pane::Upper, number);
    }
    ui.set_toggles(true, false);
    ui.focus_field();
    ui.type_text("half of a");
    ui.paste_find("keep 30");
    ui.set_find_toggles(false, true);
    ui.wait_hit(Pane::Upper, 31, 0..7, "set up").await;
    rest(ui).await;
    if mode == Mode::Split {
        let top = f32::from(ui.bounds_of(Pane::Lower).top());
        ui.drag_border_to(top - 90.0);
        let now = f32::from(ui.bounds_of(Pane::Lower).top());
        assert!((top - now - 90.0).abs() <= 1.0, "the border did not move");
        let number = ui.numbers_in(Pane::Lower)[3];
        ui.click_number_in(Pane::Lower, number);
    }
    for (pane, line) in [(Pane::Upper, 120), (Pane::Lower, 45)] {
        if pane == Pane::Lower && mode == Mode::InPlace {
            continue;
        }
        ui.scroll_in(pane, line, 6.0);
        ui.scroll_column_in(pane, 20 + line);
    }
    rest(ui).await;
}

/// Asserts that all is there that [`set_all`] sets.
#[track_caller]
fn assert_all_set(whole: &Whole, mode: Mode) {
    assert_eq!(whole.in_place, mode == Mode::InPlace);
    assert!(whole.chips[0].on && !whole.chips[1].on);
    assert_eq!(whole.field, ("half of a".to_string(), (true, false)));
    let find = Some(("keep 30".to_string(), (false, true)));
    assert_eq!(whole.find, find);
    assert_eq!(whole.marks, [1, 4, 7]);
    let places: Vec<_> = whole
        .panes
        .iter()
        .map(|(_, state, _)| {
            assert!(state.selection.is_some(), "nothing is selected");
            (state.position, state.column.column)
        })
        .collect();
    let expected = [((120, 6.0), 140), ((45, 6.0), 65)];
    assert_eq!(places, expected[..whole.panes.len()]);
}

#[gpui_kit::test]
async fn ac14_a_tab_comes_back_as_it_was(cx: &mut TestAppContext) {
    init_unwatched(cx);
    for mode in MODES {
        let first = Log::new("first.log", &wide(1_000));
        let second = Log::new("second.log", &wide(1_500));
        let mut ui = window_on(mode, &first.path, &[], cx).await;
        ui.open_tabs(slice::from_ref(&second.path)).await;
        ui.go_to_tab(0);
        set_all(&mut ui, mode).await;
        let before = ui.whole();
        assert_all_set(&before, mode);
        for frames in [0, 100] {
            ui.go_to_tab(1);
            // The other one gets a place of its own.
            ui.press("pagedown");
            ui.idle(frames).await;
            ui.go_to_tab(0);
            let when = format!("{mode:?}, {frames} frames away");
            assert_eq!(ui.whole(), before, "{when}: at once");
            rest(&mut ui).await;
            assert_eq!(ui.whole(), before, "{when}: at rest");
        }
        ui.close();
    }
}

#[gpui_kit::test]
async fn ac14_the_file_got_lines_meanwhile(cx: &mut TestAppContext) {
    init(cx);
    for mode in MODES {
        let mut first = Log::new("first.log", &wide(1_000));
        let second = Log::table();
        let mut ui = window_on(mode, &first.path, &[], cx).await;
        ui.open_tabs(slice::from_ref(&second.path)).await;
        ui.go_to_tab(0);
        set_all(&mut ui, mode).await;
        let before = ui.whole();
        assert_all_set(&before, mode);
        assert_eq!(before.status.0, "334 of 1,000 lines");
        ui.go_to_tab(1);
        for _ in 0..500 {
            first.append("keep late\ndrop late\n");
        }
        ui.idle(100).await;
        ui.go_to_tab(0);
        ui.wait_for_status("834 of 2,000 lines").await;
        rest(&mut ui).await;
        let after = ui.whole();
        assert_eq!(after.chips[0].count, "834", "{mode:?}");
        let expected = Whole {
            status: after.status.clone(),
            chips: after.chips.clone(),
            ..before.clone()
        };
        // 1,000 and 2,000 lines have line numbers of the same width.
        assert_eq!(after, expected, "{mode:?}");
        let labels = |whole: &Whole| {
            whole
                .chips
                .iter()
                .map(|chip| (chip.label.clone(), chip.on))
                .collect::<Vec<_>>()
        };
        assert_eq!(labels(&after), labels(&before), "{mode:?}: the chips");
        ui.close();
    }
}

#[gpui_kit::test]
async fn ac14_follow_is_that_of_the_tab(cx: &mut TestAppContext) {
    let (_dir, _, mut ui) = tabs(2, cx).await;
    ui.go_to_tab(0);
    follow(&mut ui);
    for round in 0..2 {
        ui.go_to_tab(1);
        assert_follow(&mut ui, false, &format!("the second tab, {round}"));
        assert_eq!(ui.position(), (0, 0.0), "round {round}: the second tab");
        ui.go_to_tab(0);
        assert_follow(&mut ui, true, &format!("the first tab, {round}"));
        assert_eq!(ui.position(), ui.end(), "round {round}: the first tab");
    }
}

// AC-15

/// Two tabs with a lower pane each. The first is in front.
async fn two_split(cx: &mut TestAppContext) -> (tempfile::TempDir, Ui) {
    let (dir, _, mut ui) = tabs(2, cx).await;
    ui.add(&Chip::include("b"));
    ui.press("escape");
    rest(&mut ui).await;
    ui.go_to_tab(0);
    ui.add(&Chip::include("a"));
    ui.press("escape");
    rest(&mut ui).await;
    (dir, ui)
}

/// Asserts that `pane` has the keys, and that they work there.
async fn assert_keys(ui: &mut Ui, pane: Pane, when: &str) {
    ui.wait_for_focus(pane).await;
    ui.scroll_in(pane, 100, 0.0);
    let other = ui.position_in(pane.other());
    ui.press("down");
    assert_eq!(ui.position_in(pane), (101, 0.0), "{when}: Down");
    assert_eq!(
        ui.position_in(pane.other()),
        other,
        "{when}: the other pane"
    );
}

#[gpui_kit::test]
async fn ac15_the_pane_that_had_the_keys_last(cx: &mut TestAppContext) {
    let (_dir, mut ui) = two_split(cx).await;
    type Step = fn(&mut Ui);
    let ways: [(&str, Step, Step); 3] = [
        (
            "numbers",
            |ui| ui.press("secondary-2"),
            |ui| ui.press("secondary-1"),
        ),
        (
            "next, previous",
            |ui| ui.press("ctrl-tab"),
            |ui| ui.press("ctrl-shift-tab"),
        ),
        ("presses", |ui| ui.click_tab(1), |ui| ui.click_tab(0)),
    ];
    for (way, away, back) in ways {
        for pane in [Pane::Lower, Pane::Upper] {
            ui.wait_for_log_or_lower().await;
            ui.keys_to(pane);
            away(&mut ui);
            assert_eq!(ui.front_tab(), 1, "{way}");
            // The pane that had them in the other tab does not count.
            assert_keys(&mut ui, Pane::Upper, &format!("{way}: the second tab")).await;
            back(&mut ui);
            assert_eq!(ui.front_tab(), 0, "{way}");
            assert_keys(&mut ui, pane, &format!("{way}: the {pane:?} pane")).await;
        }
    }
}

trait PaneKeys {
    /// Waits until a pane has the keys.
    async fn wait_for_log_or_lower(&mut self);
}

impl PaneKeys for Ui {
    async fn wait_for_log_or_lower(&mut self) {
        self.wait_until("a pane with the keys", true, |ui| {
            ui.focused(Pane::Upper) || ui.focused(Pane::Lower)
        })
        .await;
    }
}

#[gpui_kit::test]
async fn ac15_a_field_had_the_keys(cx: &mut TestAppContext) {
    let (_dir, mut ui) = two_split(cx).await;
    for pane in Pane::BOTH {
        for field in ["secondary-alt-f", "secondary-f"] {
            ui.wait_for_log_or_lower().await;
            ui.keys_to(pane);
            ui.press(field);
            assert!(
                ui.field_focused() || ui.find_focused(),
                "{field} gave no field the keys"
            );
            ui.go_to_tab(1);
            assert_keys(&mut ui, Pane::Upper, &format!("{field}: the second tab")).await;
            ui.go_to_tab(0);
            assert_keys(&mut ui, pane, &format!("{field}: the {pane:?} pane")).await;
        }
    }
}

#[gpui_kit::test]
async fn ac15_after_the_tab_in_front_closed(cx: &mut TestAppContext) {
    let (_dir, mut ui) = two_split(cx).await;
    ui.keys_to(Pane::Lower);
    ui.go_to_tab(1);
    ui.press(CLOSE_KEY);
    ui.assert_tabs(&["a.log"], 0, "closed");
    assert_keys(&mut ui, Pane::Lower, "the tab that is left").await;
}

/// The spec does not tell whether the second file goes into the empty tab if
/// the first cannot be opened. If it gets a new tab, the empty one comes to the
/// front once that is closed.
#[gpui_kit::test]
async fn ac15_in_an_empty_tab_the_window_has_the_keys(cx: &mut TestAppContext) {
    let (dir, paths) = log_files(2);
    init_unwatched(cx);
    let mut ui = window(Mode::Split, Options::default(), cx).await;
    let missing = dir.path().join("missing.log");
    ui.choose_with(OPEN_KEY, &[&missing, &paths[0]]);
    ui.wait_for_alert().await;
    ui.close_alert().await;
    wait_until_shown(&mut ui, &paths[0], &[]).await;
    ui.wait_for_log_focus().await;
    if ui.tab_count() == 2 {
        ui.assert_tabs(&["Skylog", "a.log"], 1, "the empty tab stayed");
        ui.go_to_tab(0);
        assert!(ui.log().is_none(), "the empty tab has a log");
        ui.go_to_tab(1);
        ui.press(CLOSE_KEY);
        ui.assert_tabs(&["Skylog"], 0, "the second tab closed");
        assert!(ui.log().is_none(), "the empty tab has a log");
    } else {
        ui.assert_tabs(&["a.log"], 0, "the empty tab got the file");
    }
    ui.choose_with(OPEN_KEY, &[&paths[1]]);
    ui.wait_until("the file", 1_001, |ui| {
        ui.log().map_or(0, |_| ui.line_count())
    })
    .await;
    assert_eq!(ui.read(|window, _| alerts(window)), 0);
}
