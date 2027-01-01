//! Tab and Shift-Tab go through the panes of the log, and Escape on the tab
//! bar gives the keys back to the log. Spec 81.
//!
//! Between the stops that a test names lie others: the buttons of the bars,
//! and on Linux the menus of the window.

use gpui_kit::{ElementId, TestAppContext, test::TestWindowExt as _};
use skylog::{
    filter_bar::{CHIP, EXCLUDE, FIELD as FILTER_FIELD, REMOVE},
    find_bar::FIELD as FIND_FIELD,
    main_view::{TAB, TAB_CLOSE},
};
use tempfile::TempDir;

use crate::chip_ui::{press_in, thousand};
use crate::filter_ui::{Chip, NO_MATCH, Ui};
use crate::find_ui::Find as _;
use crate::follow_ui::{assert_at_ends, assert_follow, follow, on, rest, wait_until_shown};
use crate::rules_ui::Rules as _;
use crate::scan_ui::Mode;
use crate::split_ui::{Pane, Split as _, kept, shows_within, wide_kept};
use crate::tabs_ui::{Tabs as _, lines_of, tabs};

/// Presses that are more than enough for a way around the window.
const AROUND: usize = 100;

/// The stops that AC-5 names.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Stop {
    Pane(Pane),
    FindField,
    /// The tab in front, in the tab bar.
    FrontTab,
    FilterField,
}

fn has_keys(ui: &mut Ui, id: impl Into<ElementId>) -> bool {
    let id = id.into();
    ui.read(|window, _| {
        window
            .try_find(id)
            .is_some_and(|stop| stop.focused() == Some(true))
    })
}

/// Whether the element `id` within chip or tab `scope`, which is on screen,
/// has the keys.
#[track_caller]
fn has_keys_in(ui: &mut Ui, scope: (&'static str, usize), id: &'static str) -> bool {
    ui.read(|window, _| window.within(scope).find(id).focused() == Some(true))
}

/// Whether tab `n` of the tab bar has the keys, and not its ×: `focused` of an
/// element tells of what is in it, too.
#[track_caller]
fn tab_has_keys(ui: &mut Ui, n: usize) -> bool {
    has_keys(ui, (TAB, n)) && !has_keys_in(ui, (TAB, n), TAB_CLOSE)
}

#[track_caller]
fn stop_with_keys(ui: &mut Ui) -> Option<Stop> {
    let front = ui.front_tab();
    let all = [
        (Stop::Pane(Pane::Upper), ui.focused(Pane::Upper)),
        (Stop::Pane(Pane::Lower), ui.focused(Pane::Lower)),
        (Stop::FindField, has_keys(ui, FIND_FIELD)),
        (Stop::FrontTab, tab_has_keys(ui, front)),
        (Stop::FilterField, has_keys(ui, FILTER_FIELD)),
    ];
    let found: Vec<Stop> = all
        .into_iter()
        .filter_map(|(stop, has_keys)| has_keys.then_some(stop))
        .collect();
    assert!(found.len() <= 1, "more than one has the keys: {found:?}");
    found.first().copied()
}

/// Asserts that `pane` has the keys, and the other one does not.
#[track_caller]
fn assert_keys(ui: &mut Ui, pane: Pane, when: &str) {
    assert!(ui.focused(pane), "{when}: the {pane:?} pane has no keys");
    let other = pane.other();
    assert!(!ui.focused(other), "{when}: the {other:?} pane has keys");
}

#[track_caller]
fn assert_no_pane_has_keys(ui: &mut Ui, when: &str) {
    for pane in Pane::BOTH {
        assert!(!ui.focused(pane), "{when}: the {pane:?} pane has the keys");
    }
}

/// Presses `key` until `ready`, at least once and at most `limit` times.
#[track_caller]
fn press_until(
    ui: &mut Ui,
    key: &str,
    limit: usize,
    what: &str,
    mut ready: impl FnMut(&mut Ui) -> bool,
) {
    for _ in 0..limit {
        ui.press(key);
        if ready(ui) {
            return;
        }
    }
    panic!("{limit} times {key}: {what}");
}

/// Presses `key` until `pane` has the keys.
#[track_caller]
fn press_to_pane(ui: &mut Ui, key: &str, pane: Pane) {
    let what = format!("the {pane:?} pane got no keys");
    press_until(ui, key, AROUND, &what, |ui| ui.focused(pane));
    assert_keys(ui, pane, key);
}

/// Presses `key` from `pane`, which has the keys, until it has them again.
/// Asserts that on the way just `expected` got them, in this order.
#[track_caller]
fn assert_way_around(ui: &mut Ui, key: &str, pane: Pane, expected: &[Stop]) {
    let when = format!("{key} from the {pane:?} pane");
    assert_keys(ui, pane, &when);
    let mut way = Vec::new();
    for _ in 0..AROUND {
        ui.press(key);
        match stop_with_keys(ui) {
            Some(Stop::Pane(found)) if found == pane => {
                assert_eq!(way, expected, "{when}: the way around");
                return;
            }
            found => way.extend(found),
        }
    }
    panic!("{when}: no keys again after {AROUND} times, on the way {way:?}");
}

/// The last stop of the filter bar: the × of the last chip, or `Exclude`.
#[track_caller]
fn last_of_filter_bar_has_keys(ui: &mut Ui) -> bool {
    match ui.chip_count() {
        0 => has_keys(ui, EXCLUDE),
        chips => has_keys_in(ui, (CHIP, chips - 1), REMOVE),
    }
}

// AC-1 to AC-4: from one stop to the next

#[gpui_kit::test]
async fn ac1_tab_from_the_upper_pane_to_the_lower_to_the_find_field(cx: &mut TestAppContext) {
    let (_dir, mut ui) = kept(1_000, cx).await;
    ui.open_find();
    press_in(&mut ui, Pane::Upper);
    ui.press("tab");
    assert_keys(&mut ui, Pane::Lower, "Tab");
    ui.press("tab");
    assert!(ui.find_focused(), "Tab twice: the find field has no keys");
    assert_no_pane_has_keys(&mut ui, "Tab twice");
}

#[gpui_kit::test]
async fn ac2_shift_tab_from_the_find_field_to_the_lower_pane_to_the_upper(cx: &mut TestAppContext) {
    let (_dir, mut ui) = kept(1_000, cx).await;
    ui.open_find();
    ui.press("shift-tab");
    assert_keys(&mut ui, Pane::Lower, "Shift-Tab");
    ui.press("shift-tab");
    assert_keys(&mut ui, Pane::Upper, "Shift-Tab twice");
}

/// AC-3 in a window with one pane.
#[track_caller]
fn assert_to_the_find_field_and_back(ui: &mut Ui, when: &str) {
    assert!(!ui.has_lower(), "{when}: there are two panes");
    ui.open_find();
    press_in(ui, Pane::Upper);
    ui.press("tab");
    assert!(ui.find_focused(), "{when}, Tab: the find field has no keys");
    assert_no_pane_has_keys(ui, when);
    ui.press("shift-tab");
    assert_keys(ui, Pane::Upper, &format!("{when}, Shift-Tab"));
}

#[gpui_kit::test]
async fn ac3_one_pane_and_the_find_field_without_a_chip(cx: &mut TestAppContext) {
    let (_dir, mut ui) = thousand(Mode::Split, cx).await;
    assert_to_the_find_field_and_back(&mut ui, "without a chip");
}

#[gpui_kit::test]
async fn ac3_one_pane_and_the_find_field_in_place(cx: &mut TestAppContext) {
    let (_dir, mut ui) = thousand(Mode::InPlace, cx).await;
    ui.add(&Chip::include("keep"));
    ui.wait_for_line_count(334).await;
    assert_to_the_find_field_and_back(&mut ui, "in place");
}

/// AC-4 from the upper pane, or the only one.
#[track_caller]
fn assert_to_the_filter_bar_and_back(ui: &mut Ui, when: &str) {
    press_in(ui, Pane::Upper);
    ui.press("shift-tab");
    assert!(
        last_of_filter_bar_has_keys(ui),
        "{when}, Shift-Tab: the last stop of the filter bar has no keys"
    );
    assert_no_pane_has_keys(ui, when);
    ui.press("tab");
    assert_keys(ui, Pane::Upper, &format!("{when}, Tab"));
}

#[gpui_kit::test]
async fn ac4_one_pane_and_the_end_of_the_filter_bar(cx: &mut TestAppContext) {
    let (_dir, mut ui) = thousand(Mode::InPlace, cx).await;
    assert_to_the_filter_bar_and_back(&mut ui, "without a chip");
    ui.add(&Chip::include("keep"));
    ui.add(&Chip::exclude("keep 999"));
    ui.wait_for_line_count(333).await;
    assert_eq!(ui.chip_count(), 2);
    assert_to_the_filter_bar_and_back(&mut ui, "in place, two chips");
}

#[gpui_kit::test]
async fn ac4_split_and_the_end_of_the_filter_bar(cx: &mut TestAppContext) {
    let (_dir, mut ui) = kept(1_000, cx).await;
    ui.add(&Chip::exclude("keep 999"));
    ui.wait_for_lower_count(333).await;
    assert_eq!(ui.chip_count(), 2);
    assert_to_the_filter_bar_and_back(&mut ui, "split, two chips");
}

// AC-5: all the way around

#[gpui_kit::test]
async fn ac5_around_a_split_window_with_tabs_and_the_find_bar(cx: &mut TestAppContext) {
    let (_dir, paths, mut ui) = tabs(2, cx).await;
    let chip = Chip::include("1");
    ui.add(&chip);
    wait_until_shown(&mut ui, &paths[1], &on(&[chip])).await;
    ui.open_find();
    let (upper, lower) = (Stop::Pane(Pane::Upper), Stop::Pane(Pane::Lower));
    let (find, tab, filter) = (Stop::FindField, Stop::FrontTab, Stop::FilterField);
    for (pane, way) in [
        (Pane::Upper, [lower, find, tab, filter]),
        (Pane::Lower, [find, tab, filter, upper]),
    ] {
        press_in(&mut ui, pane);
        assert_way_around(&mut ui, "tab", pane, &way);
        let mut back = way;
        back.reverse();
        assert_way_around(&mut ui, "shift-tab", pane, &back);
    }
}

#[gpui_kit::test]
async fn ac5_around_a_window_with_one_pane_and_one_tab(cx: &mut TestAppContext) {
    let (_dir, mut ui) = thousand(Mode::Split, cx).await;
    press_in(&mut ui, Pane::Upper);
    for key in ["tab", "shift-tab"] {
        assert_way_around(&mut ui, key, Pane::Upper, &[Stop::FilterField]);
    }
}

// AC-6: a pane without lines

async fn wait_for_no_match(ui: &mut Ui, pane: Pane) {
    ui.wait_for("the message in the pane", true, |ui| {
        ui.read(|window, _| shows_within(window, NO_MATCH, pane.id()))
    })
    .await;
}

#[gpui_kit::test]
async fn ac6_a_lower_pane_without_matches_is_a_stop(cx: &mut TestAppContext) {
    let (_dir, mut ui) = thousand(Mode::Split, cx).await;
    ui.add(&Chip::include("no such text"));
    wait_for_no_match(&mut ui, Pane::Lower).await;
    press_in(&mut ui, Pane::Upper);
    ui.press("tab");
    assert_keys(&mut ui, Pane::Lower, "Tab");
    ui.press("shift-tab");
    assert_keys(&mut ui, Pane::Upper, "Shift-Tab");
    wait_for_no_match(&mut ui, Pane::Lower).await;
}

#[gpui_kit::test]
async fn ac6_an_only_pane_without_matches_is_a_stop(cx: &mut TestAppContext) {
    let (_dir, mut ui) = thousand(Mode::InPlace, cx).await;
    ui.add(&Chip::include("no such text"));
    wait_for_no_match(&mut ui, Pane::Upper).await;
    ui.open_find();
    ui.press("shift-tab");
    assert_keys(&mut ui, Pane::Upper, "Shift-Tab");
}

// AC-7 and AC-8: the pane that got the keys

/// Asserts that Down scrolls `pane` by a line and Page Down by a screen, of
/// which one line stays, and that the other pane stays.
#[track_caller]
fn assert_keys_scroll(ui: &mut Ui, pane: Pane, when: &str) {
    let other = ui.position_in(pane.other());
    let view = ui.pane(pane);
    let screen = ui.read(|_, cx| {
        let viewport = view.read(cx).viewport();
        (viewport.height / viewport.line_height).floor() as u64
    });
    assert!(screen > 2, "{when}: the {pane:?} pane is too low");
    for (key, lines) in [("down", 1), ("pagedown", screen - 1)] {
        let (line, offset) = ui.position_in(pane);
        ui.press(key);
        assert_eq!(
            ui.position_in(pane),
            (line + lines, offset),
            "{when}: {key} in the {pane:?} pane, from line {line}"
        );
    }
    assert_eq!(ui.position_in(pane.other()), other, "{when}: the other");
}

#[gpui_kit::test]
async fn ac7_down_and_page_down_scroll_the_pane_that_got_the_keys(cx: &mut TestAppContext) {
    let (_dir, mut ui) = kept(1_000, cx).await;
    ui.open_find();
    for (from, key) in [
        (Pane::Upper, "tab"),
        (Pane::Upper, "shift-tab"),
        (Pane::Lower, "tab"),
        (Pane::Lower, "shift-tab"),
    ] {
        press_in(&mut ui, from);
        for pane in Pane::BOTH {
            ui.scroll_in(pane, 20, 3.0);
        }
        let to = from.other();
        press_to_pane(&mut ui, key, to);
        assert_keys_scroll(&mut ui, to, &format!("{key} from the {from:?} pane"));
    }
}

#[gpui_kit::test]
async fn ac8_getting_the_keys_moves_and_selects_nothing(cx: &mut TestAppContext) {
    let (_dir, mut ui) = wide_kept(1_000, cx).await;
    let number = ui.numbers_in(Pane::Lower)[3];
    for pane in [Pane::Lower, Pane::Upper] {
        ui.double_click_in(pane, number, 2);
    }
    for (pane, line, column) in [(Pane::Upper, 300, 20), (Pane::Lower, 100, 35)] {
        ui.scroll_in(pane, line, 4.0);
        ui.scroll_column_in(pane, column);
    }
    ui.settle();
    let states = Pane::BOTH.map(|pane| ui.state(pane));
    for (state, line, column) in [(&states[0], 300, 20), (&states[1], 100, 35)] {
        assert_eq!(state.position, (line, 4.0), "the start");
        assert_eq!(state.column.column, column, "the start");
        let selection = state.selection.as_ref().expect("a selected word");
        assert_eq!(selection.start.line, selection.end.line, "the start");
        assert!(selection.start.column < selection.end.column, "the start");
    }
    assert_keys(&mut ui, Pane::Upper, "the start");
    for (key, pane) in [
        ("tab", Pane::Lower),
        ("tab", Pane::Upper),
        ("shift-tab", Pane::Lower),
        ("shift-tab", Pane::Upper),
    ] {
        press_to_pane(&mut ui, key, pane);
        ui.settle();
        assert_eq!(
            Pane::BOTH.map(|pane| ui.state(pane)),
            states,
            "{key} to the {pane:?} pane"
        );
    }
}

#[gpui_kit::test]
async fn ac8_follow_stays_on(cx: &mut TestAppContext) {
    let (_dir, mut ui) = kept(1_000, cx).await;
    follow(&mut ui);
    let states = Pane::BOTH.map(|pane| ui.state(pane));
    for (key, pane) in [
        ("tab", Pane::Lower),
        ("tab", Pane::Upper),
        ("shift-tab", Pane::Lower),
        ("shift-tab", Pane::Upper),
    ] {
        press_to_pane(&mut ui, key, pane);
        ui.settle();
        let when = format!("{key} to the {pane:?} pane");
        assert_follow(&mut ui, true, &when);
        assert_at_ends(&mut ui, &when);
        assert_eq!(Pane::BOTH.map(|pane| ui.state(pane)), states, "{when}");
    }
}

// AC-9 and AC-10: the search pane

#[gpui_kit::test]
async fn ac9_the_lower_pane_that_got_the_keys_is_searched(cx: &mut TestAppContext) {
    let (_dir, mut ui) = kept(1_000, cx).await;
    ui.open_find();
    press_in(&mut ui, Pane::Upper);
    ui.press("tab");
    assert_keys(&mut ui, Pane::Lower, "Tab");
    ui.press("tab");
    assert!(ui.find_focused(), "Tab twice: the find field has no keys");
    ui.type_find("keep 600");
    ui.wait_hit(Pane::Lower, 601, 0..8, "typed").await;
    ui.press("escape");
    ui.settle();
    assert!(!ui.bar_open(), "Escape did not close the find bar");
    assert_keys(&mut ui, Pane::Lower, "Escape");
}

#[gpui_kit::test]
async fn ac9_the_upper_pane_that_got_the_keys_by_shift_tab_is_the_search_pane(
    cx: &mut TestAppContext,
) {
    let (_dir, mut ui) = kept(1_000, cx).await;
    press_in(&mut ui, Pane::Lower);
    ui.press("shift-tab");
    assert_keys(&mut ui, Pane::Upper, "Shift-Tab");
    ui.press("shift-tab");
    assert!(
        last_of_filter_bar_has_keys(&mut ui),
        "Shift-Tab twice: the last stop of the filter bar has no keys"
    );
    ui.press("escape");
    ui.settle();
    assert_keys(&mut ui, Pane::Upper, "Escape");
}

#[gpui_kit::test]
async fn ac10_escape_in_the_filter_bar_goes_to_the_upper_pane_that_got_the_keys(
    cx: &mut TestAppContext,
) {
    let (_dir, mut ui) = kept(1_000, cx).await;
    press_in(&mut ui, Pane::Lower);
    ui.focus_field();
    press_until(&mut ui, "tab", 30, "no pane got the keys", |ui| {
        Pane::BOTH.into_iter().any(|pane| ui.focused(pane))
    });
    assert_keys(&mut ui, Pane::Upper, "Tab from the filter field");
    ui.press("shift-tab");
    assert!(
        last_of_filter_bar_has_keys(&mut ui),
        "Shift-Tab: the last stop of the filter bar has no keys"
    );
    ui.press("escape");
    ui.settle();
    assert_keys(&mut ui, Pane::Upper, "Escape");
}

// AC-11 and AC-12: Escape on the tab bar

/// The tab in front in the window of [`three_tabs`].
const FRONT: usize = 1;
const TITLES: [&str; 3] = ["a.log", "b.log", "c.log"];

/// A window with three tabs. The one in the middle is in front, and split.
async fn three_tabs(cx: &mut TestAppContext) -> (TempDir, Ui) {
    let (dir, paths, mut ui) = tabs(3, cx).await;
    ui.go_to_tab(FRONT);
    ui.wait_for_log_focus().await;
    let chip = Chip::include("1");
    ui.add(&chip);
    wait_until_shown(&mut ui, &paths[FRONT], &on(&[chip])).await;
    rest(&mut ui).await;
    assert!(ui.has_lower(), "the tab in front is not split");
    assert_eq!(ui.count_in(Pane::Upper), lines_of(FRONT));
    (dir, ui)
}

/// A place in the tab bar.
#[derive(Clone, Copy, Debug)]
enum Place {
    FrontTab,
    /// The tab right of the one in front.
    OtherTab,
    /// The × of a tab.
    Close(usize),
}

impl Place {
    /// Gives the keys to it, from the filter field on.
    #[track_caller]
    fn give_keys(self, ui: &mut Ui) {
        ui.focus_field();
        let what = format!("{self:?} got no keys");
        match self {
            Self::FrontTab | Self::OtherTab => {
                press_until(ui, "shift-tab", AROUND, &what, |ui| tab_has_keys(ui, FRONT));
            }
            Self::Close(n) => press_until(ui, "shift-tab", AROUND, &what, |ui| {
                has_keys_in(ui, (TAB, n), TAB_CLOSE)
            }),
        }
        if let Self::OtherTab = self {
            ui.press("right");
            assert!(tab_has_keys(ui, FRONT + 1), "Right: {what}");
        }
        assert_no_pane_has_keys(ui, &format!("{self:?}"));
        assert_eq!(ui.front_tab(), FRONT, "{self:?}: another tab came");
    }
}

/// Escape on `place` gives the keys to the pane that had them last.
async fn assert_escape_gives_keys(places: &[Place], cx: &mut TestAppContext) {
    let (_dir, mut ui) = three_tabs(cx).await;
    for place in places {
        for pane in [Pane::Lower, Pane::Upper] {
            press_in(&mut ui, pane);
            place.give_keys(&mut ui);
            ui.press("escape");
            ui.settle();
            assert_keys(&mut ui, pane, &format!("Escape on {place:?}"));
        }
    }
}

#[gpui_kit::test]
async fn ac11_escape_on_the_tab_in_front(cx: &mut TestAppContext) {
    assert_escape_gives_keys(&[Place::FrontTab], cx).await;
}

#[gpui_kit::test]
async fn ac11_escape_on_another_tab(cx: &mut TestAppContext) {
    assert_escape_gives_keys(&[Place::OtherTab], cx).await;
}

#[gpui_kit::test]
async fn ac11_escape_on_the_close_button_of_a_tab(cx: &mut TestAppContext) {
    assert_escape_gives_keys(&[0, 1, 2].map(Place::Close), cx).await;
}

#[gpui_kit::test]
async fn ac12_escape_on_the_tab_bar_does_nothing_else(cx: &mut TestAppContext) {
    let (_dir, mut ui) = three_tabs(cx).await;
    press_in(&mut ui, Pane::Lower);
    ui.focus_field();
    ui.type_text("not added");
    for find_bar in [false, true] {
        if find_bar {
            ui.open_find();
        }
        for place in [
            Place::FrontTab,
            Place::OtherTab,
            Place::Close(0),
            Place::Close(FRONT),
        ] {
            let when = format!("Escape on {place:?}, find bar {find_bar}");
            place.give_keys(&mut ui);
            let before = ui.whole();
            assert_eq!(ui.field(), "not added", "{when}: before");
            assert_eq!(ui.bar_open(), find_bar, "{when}: before");
            ui.assert_tabs(&TITLES, FRONT, &format!("{when}: before"));
            ui.press("escape");
            ui.settle();
            assert_keys(&mut ui, Pane::Lower, &when);
            ui.assert_tabs(&TITLES, FRONT, &when);
            assert_eq!(ui.bar_open(), find_bar, "{when}: the find bar");
            assert_eq!(ui.field(), "not added", "{when}: the filter field");
            assert_eq!(ui.whole(), before, "{when}: what the tab shows");
        }
    }
}

// AC-13: a dialog

/// Presses Tab and Shift-Tab in the dialog that `is_shown` tells of.
#[track_caller]
fn assert_dialog_keeps_keys(ui: &mut Ui, dialog: &str, is_shown: impl Fn(&mut Ui) -> bool) {
    assert!(is_shown(ui), "{dialog} is not shown");
    assert_no_pane_has_keys(ui, dialog);
    for key in ["tab", "shift-tab"] {
        for press in 1..=30 {
            ui.press(key);
            assert_no_pane_has_keys(ui, &format!("{dialog}, {key} number {press}"));
        }
    }
    assert!(is_shown(ui), "{dialog} went");
}

#[gpui_kit::test]
async fn ac13_go_to_line_keeps_the_keys(cx: &mut TestAppContext) {
    let (_dir, mut ui) = kept(1_000, cx).await;
    ui.press("secondary-l");
    ui.settle();
    assert_dialog_keeps_keys(&mut ui, "Go to Line", |ui| ui.dialogs() == 1);
}

#[gpui_kit::test]
async fn ac13_the_highlighters_keep_the_keys(cx: &mut TestAppContext) {
    let (_dir, mut ui) = kept(1_000, cx).await;
    ui.open_highlighters();
    assert_dialog_keeps_keys(&mut ui, "Highlighters", |ui| ui.highlighters() == 1);
}
