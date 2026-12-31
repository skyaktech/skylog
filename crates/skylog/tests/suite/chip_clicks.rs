//! Clicks of one series on a chip: a double-click leaves the chip, the panes,
//! the selections and the scans as they were. Spec 23-2, AC-6 to AC-11.
//!
//! Line numbers are those on screen, counted from 1.

use gpui_kit::{
    Bounds, InputEvent as _, Modifiers, MouseButton, MouseDownEvent, MouseUpEvent, Pixels, Point,
    TestAppContext, Window, point, px,
    test::{TestEventExt as _, TestWindowExt as _},
};
use skylog::filter_bar::{CHIP, REMOVE, SWITCH};
use tempfile::TempDir;

use crate::chip_ui::{
    Look, assert_lines_as_before, assert_selections_as_before, click, looks, press_in, rest,
    series, set_on, table, thousand,
};
use crate::filter_ui::{Chip, Shown, Ui};
use crate::scan_ui::{CONTINUE, Mode, STOP, Scans as _, count_in, endless, is_stopped};
use crate::split_ui::{Pane, Split as _};

/// Frames between the clicks of a series: none, and enough for the lines of
/// the first click to come.
const PACES: [usize; 2] = [0, 5];

/// Where the panes are before the first click.
#[derive(Clone, Copy, Debug)]
enum Place {
    Start,
    Middle,
    End,
}

fn scroll_panes(ui: &mut Ui, place: Place) {
    for pane in crate::chip_ui::panes(ui) {
        let lines = ui.count_in(pane);
        match place {
            Place::Start => ui.scroll_in(pane, 0, 0.0),
            Place::Middle => ui.scroll_in(pane, lines / 2, 7.0),
            Place::End => ui.scroll_in(pane, lines, 0.0),
        }
    }
}

/// Double-clicks the first of the chips, on and off, from each of `places`.
async fn assert_undone(ui: &mut Ui, chips: &[Chip], places: &[Place]) {
    for chip in chips {
        ui.add(chip);
    }
    ui.press("escape");
    for on in [true, false] {
        set_on(ui, 0, on);
        for &place in places {
            for pace in PACES {
                let when = format!("chip on: {on}, {place:?}, {pace} frames between");
                rest(ui).await;
                scroll_panes(ui, place);
                rest(ui).await;
                let (chips, before) = (ui.chips(), looks(ui));
                series(ui, 0, 2, pace).await;
                rest(ui).await;
                assert_eq!(ui.chips(), chips, "{when}: the chips");
                assert_lines_as_before(&looks(ui), &before, &when);
                ui.press("escape");
                ui.settle();
            }
        }
    }
}

const PLACES: [Place; 2] = [Place::Middle, Place::End];

#[gpui_kit::test]
async fn ac6_in_place_the_only_chip(cx: &mut TestAppContext) {
    let (_dir, mut ui) = thousand(Mode::InPlace, cx).await;
    assert_undone(&mut ui, &[Chip::include("keep")], &PLACES).await;
}

#[gpui_kit::test]
async fn ac6_in_place_one_of_two_chips(cx: &mut TestAppContext) {
    let (_dir, mut ui) = thousand(Mode::InPlace, cx).await;
    let chips = [Chip::include("keep"), Chip::exclude("5")];
    assert_undone(&mut ui, &chips, &PLACES).await;
}

#[gpui_kit::test]
async fn ac6_split_the_only_chip(cx: &mut TestAppContext) {
    let (_dir, mut ui) = thousand(Mode::Split, cx).await;
    assert_undone(&mut ui, &[Chip::include("keep")], &PLACES).await;
}

#[gpui_kit::test]
async fn ac6_split_one_of_two_chips(cx: &mut TestAppContext) {
    let (_dir, mut ui) = thousand(Mode::Split, cx).await;
    let chips = [Chip::include("keep"), Chip::exclude("5")];
    assert_undone(&mut ui, &chips, &PLACES).await;
}

#[gpui_kit::test]
async fn ac6_the_table_in_place(cx: &mut TestAppContext) {
    let (_dir, mut ui) = table(Mode::InPlace, cx).await;
    assert_undone(&mut ui, &[Chip::include("error")], &[Place::Start]).await;
    ui.remove_all();
    let chips = [Chip::include("error"), Chip::exclude("disk")];
    assert_undone(&mut ui, &chips, &[Place::Start]).await;
}

#[gpui_kit::test]
async fn ac6_the_table_split(cx: &mut TestAppContext) {
    let (_dir, mut ui) = table(Mode::Split, cx).await;
    assert_undone(&mut ui, &[Chip::include("error")], &[Place::Start]).await;
    ui.remove_all();
    let chips = [Chip::include("error"), Chip::exclude("disk")];
    assert_undone(&mut ui, &chips, &[Place::Start]).await;
}

// The selection

#[derive(Clone, Copy, Debug)]
enum Select {
    Word,
    Line,
    ThreeLines,
}

fn select(ui: &mut Ui, pane: Pane, what: Select) {
    let numbers = ui.numbers_in(pane);
    let (first, last) = (numbers[3], numbers[5]);
    match what {
        Select::Word => ui.double_click_in(pane, first, 6),
        Select::Line => ui.click_number_in(pane, first),
        Select::ThreeLines => {
            ui.click_number_in(pane, first);
            let shift = Modifiers {
                shift: true,
                ..Modifiers::default()
            };
            let at = ui.on_number_in(pane, last);
            ui.click_at(at, 1, shift);
        }
    }
    let selection = ui.selection_in(pane).expect("nothing selected");
    let lines = selection.end.line - selection.start.line + 1;
    let expected = if matches!(what, Select::ThreeLines) {
        3
    } else {
        1
    };
    assert_eq!(lines, expected, "{what:?} selected {selection:?}");
}

/// Selects in `pane`, double-clicks the only chip, and copies.
async fn assert_selection_stays(ui: &mut Ui, pane: Pane, on: bool) {
    set_on(ui, 0, on);
    for what in [Select::Word, Select::Line, Select::ThreeLines] {
        for pace in PACES {
            let when = format!("{what:?} in the {pane:?} pane, chip on: {on}, {pace} between");
            rest(ui).await;
            scroll_panes(ui, Place::Middle);
            select(ui, pane, what);
            let text = ui.copy().await;
            rest(ui).await;
            let before = looks(ui);
            series(ui, 0, 2, pace).await;
            rest(ui).await;
            let now = looks(ui);
            assert_selections_as_before(&now, &before, &when);
            assert_lines_as_before(&now, &before, &when);
            ui.press("escape");
            ui.settle();
            ui.press(match pane {
                Pane::Upper => "secondary-alt-up",
                Pane::Lower => "secondary-alt-down",
            });
            assert!(ui.focused(pane), "{when}: the pane has no keys");
            assert_eq!(ui.copy().await, text, "{when}: Cmd-C");
        }
    }
}

#[gpui_kit::test]
async fn ac7_in_place_with_a_chip_that_is_on(cx: &mut TestAppContext) {
    let (_dir, mut ui) = thousand(Mode::InPlace, cx).await;
    ui.add(&Chip::include("keep"));
    ui.press("escape");
    assert_selection_stays(&mut ui, Pane::Upper, true).await;
}

#[gpui_kit::test]
async fn ac7_in_place_with_a_chip_that_is_off(cx: &mut TestAppContext) {
    let (_dir, mut ui) = thousand(Mode::InPlace, cx).await;
    ui.add(&Chip::include("keep"));
    ui.press("escape");
    assert_selection_stays(&mut ui, Pane::Upper, false).await;
}

#[gpui_kit::test]
async fn ac7_in_the_lower_pane_with_the_only_chip(cx: &mut TestAppContext) {
    let (_dir, mut ui) = thousand(Mode::Split, cx).await;
    ui.add(&Chip::include("keep"));
    ui.press("escape");
    assert_selection_stays(&mut ui, Pane::Lower, true).await;
}

#[gpui_kit::test]
async fn ac7_in_the_upper_pane_with_the_only_chip(cx: &mut TestAppContext) {
    let (_dir, mut ui) = thousand(Mode::Split, cx).await;
    ui.add(&Chip::include("keep"));
    ui.press("escape");
    assert_selection_stays(&mut ui, Pane::Upper, true).await;
}

// Scans

/// The item of the menu, the right text, and the chip with its bar.
fn scan_state(ui: &mut Ui) -> ((String, bool), String, Shown, Option<f64>) {
    (ui.item(), ui.right(), ui.chip(0), ui.bar(0))
}

async fn assert_no_scan(ui: &mut Ui, item: (&str, bool)) {
    ui.click_chip(0);
    ui.press("escape");
    ui.settle();
    let before = scan_state(ui);
    assert_eq!(before.0, (item.0.to_string(), item.1), "the item before");
    assert!(!before.2.on, "the chip is on");
    for clicks in [2, 3] {
        for pace in PACES {
            series(ui, 0, clicks, pace).await;
            for frame in 0..10 {
                let now = scan_state(ui);
                assert_eq!(
                    now, before,
                    "{clicks} clicks, {pace} between, frame {frame}"
                );
                assert_eq!((now.2.count.as_str(), now.3), ("", None), "number and bar");
                ui.idle(1).await;
            }
            ui.press("escape");
            ui.settle();
        }
    }
}

#[gpui_kit::test]
async fn ac8_no_scan_runs_for_a_chip_that_is_off_in_place(cx: &mut TestAppContext) {
    let mut ui = endless(Mode::InPlace, cx).await;
    assert_no_scan(&mut ui, (STOP, true)).await;
    ui.close();
}

#[gpui_kit::test]
async fn ac8_no_scan_runs_for_a_chip_that_is_off_split(cx: &mut TestAppContext) {
    let mut ui = endless(Mode::Split, cx).await;
    assert_no_scan(&mut ui, (STOP, true)).await;
    ui.close();
}

#[gpui_kit::test]
async fn ac8_beside_a_chip_that_is_stopped(cx: &mut TestAppContext) {
    let mut ui = endless(Mode::InPlace, cx).await;
    ui.add(&Chip::include("ERROR"));
    ui.wait_for_chip(1, |count| !count.is_empty()).await;
    ui.stop_key();
    let other = ui.count_text(1);
    assert!(is_stopped(&other), "chip 1 shows {other:?}");
    // The chip that is off is not a stopped one.
    ui.remove_chip(0);
    ui.add(&Chip::include("INFO"));
    assert_eq!(ui.chip(1).label, "Include INFO");
    ui.click_chip(1);
    ui.press("escape");
    ui.settle();
    let before = (ui.item(), ui.right(), ui.chips(), ui.bars());
    assert_eq!(before.0, (CONTINUE.to_string(), false), "the item before");
    for pace in PACES {
        series(&mut ui, 1, 2, pace).await;
        ui.idle(10).await;
        let now = (ui.item(), ui.right(), ui.chips(), ui.bars());
        assert_eq!(now, before, "{pace} frames between");
        ui.press("escape");
        ui.settle();
    }
    ui.close();
}

// The keys

async fn assert_keys_go_back(chips: &[Chip], cx: &mut TestAppContext) {
    let (_dir, mut ui) = thousand(Mode::Split, cx).await;
    for chip in chips {
        ui.add(chip);
    }
    rest(&mut ui).await;
    for pane in [Pane::Lower, Pane::Upper, Pane::Lower] {
        for pace in PACES {
            press_in(&mut ui, pane);
            series(&mut ui, 0, 2, pace).await;
            rest(&mut ui).await;
            assert!(ui.field_focused(), "the field has no keys");
            ui.press("escape");
            ui.settle();
            assert!(
                ui.focused(pane),
                "Escape after a double-click from the {pane:?} pane, {pace} frames between"
            );
            let before = ui.position_in(pane);
            ui.press("down");
            assert_ne!(ui.position_in(pane), before, "Down in the {pane:?} pane");
        }
    }
}

#[gpui_kit::test]
async fn ac9_escape_gives_the_keys_back_with_the_only_chip(cx: &mut TestAppContext) {
    assert_keys_go_back(&[Chip::include("keep")], cx).await;
}

#[gpui_kit::test]
async fn ac9_escape_gives_the_keys_back_with_two_chips(cx: &mut TestAppContext) {
    assert_keys_go_back(&[Chip::include("keep"), Chip::exclude("5")], cx).await;
}

// More than two clicks

/// All that a double-click may change.
#[derive(Debug, PartialEq)]
struct Bar {
    chips: Vec<Shown>,
    field: String,
    field_focused: bool,
    toggles: (bool, bool),
    item: (String, bool),
    status: (String, String),
}

fn bar(ui: &mut Ui) -> Bar {
    Bar {
        chips: ui.chips(),
        field: ui.field(),
        field_focused: ui.field_focused(),
        toggles: ui.toggles(),
        item: ui.item(),
        status: ui.status(),
    }
}

/// Puts the window in the same state, clicks `clicks` times, and tells the
/// state after it, and which pane has the keys after Escape.
async fn after(ui: &mut Ui, on: bool, clicks: usize, pace: usize) -> (Bar, Vec<Look>, [bool; 2]) {
    rest(ui).await;
    assert_eq!(ui.chip(0).on, on, "the chip before {clicks} clicks");
    scroll_panes(ui, Place::Middle);
    let pane = if ui.has_lower() {
        Pane::Lower
    } else {
        Pane::Upper
    };
    press_in(ui, pane);
    select(ui, pane, Select::ThreeLines);
    rest(ui).await;
    series(ui, 0, clicks, pace).await;
    rest(ui).await;
    let (bar, looks) = (bar(ui), looks(ui));
    ui.press("escape");
    ui.settle();
    let focused = Pane::BOTH.map(|pane| ui.focused(pane));
    (bar, looks, focused)
}

async fn assert_later_clicks_change_nothing(mode: Mode, on: bool, cx: &mut TestAppContext) {
    let (_dir, mut ui) = thousand(mode, cx).await;
    ui.add(&Chip::include("keep").case());
    ui.set_toggles(true, false);
    ui.press("escape");
    set_on(&mut ui, 0, on);
    for pace in PACES {
        let (double, before, keys) = after(&mut ui, on, 2, pace).await;
        assert_eq!(double.field, "keep", "the field after a double-click");
        assert_eq!(double.toggles, (false, true), "the toggles of the chip");
        for clicks in [3, 4] {
            let when = format!("{clicks} clicks, {pace} frames between");
            let (bar, looks, focused) = after(&mut ui, on, clicks, pace).await;
            assert_eq!(bar, double, "{when}");
            assert_lines_as_before(&looks, &before, &when);
            assert_selections_as_before(&looks, &before, &when);
            assert_eq!(focused, keys, "{when}: the keys after Escape");
            assert_eq!(ui.toggles(), (true, false), "{when}: after Escape");
        }
    }
}

#[gpui_kit::test]
async fn ac10_later_clicks_on_a_chip_that_is_on_in_place(cx: &mut TestAppContext) {
    assert_later_clicks_change_nothing(Mode::InPlace, true, cx).await;
}

#[gpui_kit::test]
async fn ac10_later_clicks_on_a_chip_that_is_off_in_place(cx: &mut TestAppContext) {
    assert_later_clicks_change_nothing(Mode::InPlace, false, cx).await;
}

#[gpui_kit::test]
async fn ac10_later_clicks_on_a_chip_that_is_on_split(cx: &mut TestAppContext) {
    assert_later_clicks_change_nothing(Mode::Split, true, cx).await;
}

#[gpui_kit::test]
async fn ac10_later_clicks_on_a_chip_that_is_off_split(cx: &mut TestAppContext) {
    assert_later_clicks_change_nothing(Mode::Split, false, cx).await;
}

// As today

#[gpui_kit::test]
async fn ac11_the_field_the_toggles_and_the_keys(cx: &mut TestAppContext) {
    for_each_chip(Mode::InPlace, cx).await;
}

#[gpui_kit::test]
async fn ac11_the_field_the_toggles_and_the_keys_split(cx: &mut TestAppContext) {
    for_each_chip(Mode::Split, cx).await;
}

async fn for_each_chip(mode: Mode, cx: &mut TestAppContext) {
    let (_dir, mut ui) = thousand(mode, cx).await;
    let chips = [
        Chip::include("ke+p").regex(),
        Chip::exclude("drop 5").case(),
    ];
    for chip in &chips {
        ui.add(chip);
    }
    ui.click_chip(1);
    ui.set_toggles(true, true);
    for (n, chip) in chips.iter().enumerate() {
        for pace in PACES {
            rest(&mut ui).await;
            let before = ui.chips();
            ui.focus_field();
            ui.type_text("typed");
            series(&mut ui, n, 2, pace).await;
            rest(&mut ui).await;
            assert_eq!(ui.field(), chip.text, "the field for {chip:?}");
            assert_eq!(ui.toggles(), (chip.regex, chip.case), "for {chip:?}");
            assert!(ui.field_focused(), "the field has no keys for {chip:?}");
            assert_eq!(ui.chips(), before, "the chips for {chip:?}");
            ui.press("escape");
            ui.settle();
            assert_eq!(ui.field(), "", "after Escape");
            assert_eq!(ui.toggles(), (true, true), "after Escape");
        }
    }
}

// One click on each of several chips

/// Three chips that show how many lines they found, at rest, and where each
/// is.
async fn three_chips(ui: &mut Ui) -> Vec<Bounds<Pixels>> {
    for text in ["keep", "drop", "1"] {
        ui.add(&Chip::include(text));
    }
    ui.press("escape");
    rest(ui).await;
    (0..3).map(|n| ui.chip_bounds(n)).collect()
}

fn move_to(ui: &mut Ui, x: Pixels, y: Pixels) {
    ui.act(|window, cx| window.pointer_move(point(x, y), None, cx));
    ui.settle();
}

#[gpui_kit::test]
async fn chips_stay_where_they_are_while_one_after_the_other_is_switched_off(
    cx: &mut TestAppContext,
) {
    let (_dir, mut ui) = thousand(Mode::InPlace, cx).await;
    let before = three_chips(&mut ui).await;
    let switches: Vec<_> = (0..3usize)
        .map(|n| ui.read(|window, _| window.within((CHIP, n)).find(SWITCH).bounds().center()))
        .collect();
    let now = |ui: &mut Ui| (0..3).map(|n| ui.chip_bounds(n)).collect::<Vec<_>>();
    for (n, at) in switches.into_iter().enumerate() {
        if n > 0 {
            // Over the gap before the chip.
            let gap = (before[n - 1].right() + before[n].left()) / 2.;
            move_to(&mut ui, gap, at.y);
            assert_eq!(now(&mut ui), before, "the pointer before chip {n}");
        }
        move_to(&mut ui, at.x, at.y);
        assert_eq!(now(&mut ui), before, "the pointer on chip {n}");
        click(&mut ui, at, 1);
        ui.settle();
        assert_eq!(ui.chip_count(), 3, "a click on chip {n} removed one");
        assert!(!ui.chip(n).on, "a click did not switch chip {n} off");
    }
    assert_eq!(now(&mut ui), before, "all are off");

    // They have no numbers any more: they get narrow once the pointer is
    // gone.
    move_to(&mut ui, px(500.), px(500.));
    for (n, (now, before)) in now(&mut ui).into_iter().zip(before).enumerate() {
        assert!(
            now.size.width < before.size.width,
            "chip {n} is still {now:?}, {before:?} with its number"
        );
    }
}

#[gpui_kit::test]
async fn a_chip_switched_off_with_the_keyboard_gets_narrow_at_once(cx: &mut TestAppContext) {
    let (_dir, mut ui) = thousand(Mode::InPlace, cx).await;
    let before = three_chips(&mut ui).await;
    move_to(&mut ui, px(500.), px(500.));
    ui.press("secondary-alt-f");
    for _ in 0..20 {
        ui.press("tab");
        let focused =
            ui.read(|window, _| window.within((CHIP, 0usize)).find(SWITCH).focused() == Some(true));
        if focused {
            break;
        }
    }
    ui.press("space");
    ui.settle();
    assert!(!ui.chip(0).on, "Space did not switch the chip off");
    let now = ui.chip_bounds(0);
    assert!(
        now.size.width < before[0].size.width,
        "the chip is still {now:?}, {:?} with its number",
        before[0]
    );
}

// A chip at the end of a row

/// A window with a row of chips and `keep` as the last one in it, which is
/// chip 4, off, and has no room for its number: at most `room` pixels were
/// left for the chip. The pointer is on the log.
async fn off_at_the_end_of_a_row(room: f32, cx: &mut TestAppContext) -> (TempDir, Ui) {
    let (dir, _, mut ui) = Ui::keep_drop(30_000, cx).await;
    let width = ui.window_width();
    // Three chips as wide as a chip gets, and one that leaves that room.
    for text in ["a", "b", "c"] {
        ui.add(&Chip::include(&text.repeat(60)));
    }
    for length in 1.. {
        ui.add(&Chip::include(&"d".repeat(length)));
        if width - f32::from(ui.chip_bounds(3).right()) < room {
            break;
        }
        ui.remove_chip(3);
    }
    ui.add(&Chip::include("keep"));
    ui.press("escape");
    rest(&mut ui).await;
    let first = ui.chip_bounds(3).top();
    assert!(ui.chip_bounds(4).top() > first, "there is room with it");
    ui.click_chip(4);
    move_to(&mut ui, px(300.), px(600.));
    rest(&mut ui).await;
    assert!(!ui.chip(4).on, "the chip is on");
    assert_eq!(ui.chip_bounds(4).top(), first, "no room without the number");
    (dir, ui)
}

/// Room for most of the number, and for hardly more than the chip without it.
const ROOMS: [f32; 2] = [130., 100.];

#[gpui_kit::test]
async fn ac6_a_chip_that_is_off_at_the_end_of_a_row(cx: &mut TestAppContext) {
    for room in ROOMS {
        let (_dir, mut ui) = off_at_the_end_of_a_row(room, cx).await;
        for clicks in [2, 3] {
            for pace in PACES {
                let when = format!("{clicks} clicks, {pace} frames between, {room} px");
                let (chips, before) = (ui.chips(), ui.chip_bounds(4));
                series(&mut ui, 4, clicks, pace).await;
                rest(&mut ui).await;
                assert_eq!(ui.field(), "keep", "{when}: the field");
                assert_eq!(ui.chips(), chips, "{when}: the chips");
                assert_eq!(ui.chip_bounds(4).origin, before.origin, "{when}: the chip");
                ui.press("escape");
                move_to(&mut ui, px(300.), px(600.));
                assert_eq!(ui.chip_bounds(4), before, "{when}: with the pointer gone");
            }
        }
        ui.close();
    }
}

#[gpui_kit::test]
async fn a_chip_switched_on_stays_in_its_row_until_the_pointer_leaves_the_chips(
    cx: &mut TestAppContext,
) {
    for room in ROOMS {
        let (_dir, mut ui) = off_at_the_end_of_a_row(room, cx).await;
        let before = ui.chip_bounds(4);
        series(&mut ui, 4, 1, 0).await;
        rest(&mut ui).await;
        assert!(ui.chip(4).on, "a click did not switch the chip on");
        assert_eq!(ui.chip(4).count, "10,000", "{room} px: the number");
        let now = ui.chip_bounds(4);
        assert_eq!(now.origin, before.origin, "{room} px: the chip moved");
        assert!(
            now.size.width >= before.size.width && f32::from(now.right()) <= ui.window_width(),
            "{room} px: the chip is {now:?}, and was {before:?}"
        );

        move_to(&mut ui, px(300.), px(600.));
        let now = ui.chip_bounds(4);
        assert!(now.top() > before.top(), "{room} px: still in the row");
        assert!(
            now.size.width > before.size.width,
            "{room} px: the chip is still {now:?}, {before:?} without its number"
        );
        ui.close();
    }
}

#[gpui_kit::test]
async fn a_chip_switched_on_with_room_for_its_number_gets_as_wide_as_it_needs(
    cx: &mut TestAppContext,
) {
    let (_dir, mut ui) = thousand(Mode::InPlace, cx).await;
    let before = three_chips(&mut ui).await;
    ui.click_chip(0);
    move_to(&mut ui, px(500.), px(500.));
    assert!(ui.chip_bounds(0).size.width < before[0].size.width);
    series(&mut ui, 0, 1, 0).await;
    rest(&mut ui).await;
    assert_eq!(ui.chip_bounds(0), before[0], "on again");
}

// A press on a chip whose number changes

fn up_at(ui: &mut Ui, position: Point<Pixels>) {
    ui.act(|window, cx| {
        let up = MouseUpEvent {
            button: MouseButton::Left,
            position,
            modifiers: Modifiers::default(),
            click_count: 1,
        };
        window.dispatch_event(up.to_platform_input(), cx);
    });
}

/// Two chips that scan without an end, with the button held on the × of the
/// first one until the numbers of both have more digits. Returns where the
/// button is held, and where both chips were right after the press.
async fn held_on_a_button(cx: &mut TestAppContext) -> (Ui, Point<Pixels>, [Bounds<Pixels>; 2]) {
    let mut ui = endless(Mode::Split, cx).await;
    ui.add_now(&Chip::include("ERROR"));
    let digits = |ui: &mut Ui| [0, 1].map(|n| ui.count_text(n).len());
    let button = |window: &mut Window| window.within((CHIP, 0usize)).find(REMOVE).bounds().center();
    ui.act(|window, cx| {
        let at = button(window);
        window.pointer_move(at, None, cx);
    });
    // Without a frame between the look at the × and the press on it: it may
    // move in each.
    let at = ui.act(|window, cx| {
        let at = button(window);
        let down = MouseDownEvent {
            button: MouseButton::Left,
            position: at,
            modifiers: Modifiers::default(),
            click_count: 1,
            first_mouse: false,
        };
        window.dispatch_event(down.to_platform_input(), cx);
        at
    });
    let chips = [0, 1].map(|n| ui.chip_bounds(n));
    let before = digits(&mut ui);
    ui.wait_in_scan(|window, _| (0..2).all(|n| count_in(window, n).len() > before[n]));
    (ui, at, chips)
}

#[gpui_kit::test]
async fn a_click_on_the_button_of_a_chip_that_scans_removes_it(cx: &mut TestAppContext) {
    let (mut ui, at, chips) = held_on_a_button(cx).await;
    let now = [0, 1].map(|n| ui.chip_bounds(n));
    up_at(&mut ui, at);
    let left = ui.chip_count();
    ui.close();
    assert_eq!(now, chips, "the chips while the button is down");
    assert_eq!(left, 1, "the click removed no chip");
}

#[gpui_kit::test]
async fn a_chip_that_scans_has_room_for_its_number_after_a_press(cx: &mut TestAppContext) {
    let (mut ui, _, chips) = held_on_a_button(cx).await;
    let log = point(px(300.), px(600.));
    ui.act(|window, cx| window.pointer_move(log, Some(MouseButton::Left), cx));
    up_at(&mut ui, log);
    let now = [0, 1].map(|n| ui.chip_bounds(n));
    let left = ui.chip_count();
    ui.close();
    assert_eq!(left, 2, "the button was let go elsewhere");
    for (now, before) in now.iter().zip(chips) {
        assert!(
            now.size.width > before.size.width,
            "a chip is still {now:?}, {before:?} with a shorter number"
        );
    }
}
