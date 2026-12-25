//! Presses on the ticks. Spec M6-3, AC-5 to AC-9.

use gpui_kit::{Pixels, Point, TestAppContext, point, px};
use skylog::log_view::TickKind::{self, Mark, Pass};

use crate::filter_ui::{Ui, keep_drop};
use crate::find_ui::Find as _;
use crate::follow_ui::{Log, assert_follow, follow, wait_until_shown, watched};
use crate::marks_ui::Marks as _;
use crate::minimap_ui::{Minimap as _, NEAR, assert_same_place, kept_where, line, log_of};
use crate::scan_ui::Mode;
use crate::split_ui::{Pane, Split as _, hit, wide_kept};

/// `at`, moved down by `pixels`.
fn below(at: Point<Pixels>, pixels: f32) -> Point<Pixels> {
    point(at.x, at.y + px(pixels))
}

/// With the pane at its start, presses at `at` and asserts that this is a press
/// on the track where no tick is.
#[track_caller]
fn assert_track_press(ui: &mut Ui, pane: Pane, at: Point<Pixels>, when: &str) {
    ui.scroll_in(pane, 0, 0.0);
    let expected = ui.after_track_press(pane, at);
    ui.press_at(at);
    let found = ui.position_in(pane);
    assert_same_place(ui, pane, found, expected, when);
}

/// With the pane at its start, presses at `at` and asserts that the pane goes
/// to the line numbered `number`.
#[track_caller]
fn assert_goes_to(ui: &mut Ui, pane: Pane, at: Point<Pixels>, number: u64, when: &str) {
    ui.scroll_in(pane, 0, 0.0);
    let thumb = ui.thumb(pane);
    assert!(!thumb.contains(&at), "{when}: {at:?} is on the thumb");
    ui.press_at(at);
    ui.assert_went_to(pane, number, when);
}

// AC-5

#[gpui_kit::test]
async fn ac5_a_press_on_a_tick_or_3_pixels_from_it(cx: &mut TestAppContext) {
    let mut ui = log_of(1_000_000, cx).await;
    ui.mark_at(Pane::Upper, 300_000);
    let tick = ui.tick(Pane::Upper, Mark).bounds;
    let above = point(tick.center().x, tick.top() - px(NEAR));
    let under = point(tick.center().x, tick.bottom() + px(NEAR));
    for (at, when) in [
        (tick.center(), "on the tick"),
        (above, "3 px above"),
        (under, "3 px below"),
    ] {
        assert_goes_to(&mut ui, Pane::Upper, at, 300_000, when);
    }
    // The whole half counts.
    for x in [tick.left() + px(0.5), tick.right() - px(0.5)] {
        let at = point(x, tick.center().y);
        assert_goes_to(&mut ui, Pane::Upper, at, 300_000, &format!("at {x:?}"));
    }
    for (y, when) in [
        (tick.bottom() + px(4.0), "4 px below"),
        (tick.top() - px(4.0), "4 px above"),
    ] {
        let at = point(tick.center().x, y);
        assert_track_press(&mut ui, Pane::Upper, at, when);
    }
}

#[gpui_kit::test]
async fn ac5_the_nearest_of_two_lines_of_one_tick(cx: &mut TestAppContext) {
    let mut ui = log_of(1_000_000, cx).await;
    ui.mark_at(Pane::Upper, 300_000);
    ui.mark_at(Pane::Upper, 300_400);
    let tick = ui.tick(Pane::Upper, Mark).bounds;
    for number in [300_000, 300_400] {
        let at = ui.place_of(Pane::Upper, Mark, number - 1);
        let when = format!("at the place of line {number}");
        assert_goes_to(&mut ui, Pane::Upper, at, number, &when);
    }
    // Past the two of them.
    let at = point(tick.center().x, tick.top() - px(NEAR));
    assert_goes_to(&mut ui, Pane::Upper, at, 300_000, "3 px above");
    let at = point(tick.center().x, tick.bottom() + px(NEAR));
    assert_goes_to(&mut ui, Pane::Upper, at, 300_400, "3 px below");
}

/// The two are as far from the middle of the log, and the pointer is in the
/// middle of the track.
#[gpui_kit::test]
async fn ac5_the_earlier_of_two_that_are_as_near(cx: &mut TestAppContext) {
    const LINES: u64 = 1 << 20;
    let mut ui = log_of(LINES, cx).await;
    let (first, second) = (LINES / 2 - 200, LINES / 2 + 201);
    ui.mark_at(Pane::Upper, second);
    ui.mark_at(Pane::Upper, first);
    let tick = ui.tick(Pane::Upper, Mark).bounds;
    let at = point(tick.center().x, ui.track(Pane::Upper).center().y);
    assert_goes_to(&mut ui, Pane::Upper, at, first, "in the middle of the two");
}

/// Every 1,000th line of 100,000 passes.
#[gpui_kit::test]
async fn ac5_the_nearest_line_that_passes(cx: &mut TestAppContext) {
    let (_dir, mut ui) = hit(cx).await;
    for number in [20_001, 57_001, 88_001] {
        let at = ui.place_of(Pane::Upper, Pass, number - 1);
        let when = format!("at the place of line {number}");
        assert_goes_to(&mut ui, Pane::Upper, at, number, &when);
        let at = ui.place_of(Pane::Upper, Pass, number + 350);
        let when = format!("350 lines after line {number}");
        assert_goes_to(&mut ui, Pane::Upper, at, number, &when);
        let at = ui.place_of(Pane::Upper, Pass, number + 650);
        let when = format!("650 lines after line {number}");
        assert_goes_to(&mut ui, Pane::Upper, at, number + 1_000, &when);
    }
}

// AC-6

/// Scrolls both panes to their starts and 40 columns to the right, presses on
/// the only tick of `pane`, and asserts all that the press does and does not.
#[track_caller]
fn assert_only_scrolls(ui: &mut Ui, pane: Pane, number: u64, when: &str) {
    let other = pane.other();
    for pane in Pane::BOTH {
        ui.scroll_in(pane, 0, 0.0);
        ui.scroll_column_in(pane, 40);
    }
    ui.scroll_in(other, 20, 3.0);
    // The keys after a press on the thumb, which moves nothing.
    let thumb = ui.thumb(pane).center();
    ui.keys_to(other);
    ui.press_at(thumb);
    let focus = Pane::BOTH.map(|pane| ui.focused(pane));
    ui.keys_to(other);

    let before = (ui.state(pane), ui.state(other));
    assert_eq!(before.0.column.column, 40, "{when}: not at column 40");
    let tick = ui.tick(pane, Mark).bounds;
    ui.press_at(tick.center());
    ui.settle();
    ui.assert_went_to(pane, number, when);
    let after = (ui.state(pane), ui.state(other));
    assert_ne!(after.0.position, before.0.position, "{when}: no move");
    assert_eq!(after.0.column, before.0.column, "{when}: the column");
    assert_eq!(after.0.selection, before.0.selection, "{when}: selection");
    assert_eq!(after.1, before.1, "{when}: the other pane");
    let keys = Pane::BOTH.map(|pane| ui.focused(pane));
    assert_eq!(keys, focus, "{when}: which pane has the keys");
}

#[gpui_kit::test]
async fn ac6_a_press_only_scrolls_its_pane(cx: &mut TestAppContext) {
    let (_dir, mut ui) = wide_kept(1_000, cx).await;
    ui.mark_at(Pane::Upper, 601);
    for pane in Pane::BOTH {
        let when = format!("the {pane:?} pane, nothing selected");
        assert_eq!(ui.selection_in(pane), None, "{when}");
        assert_only_scrolls(&mut ui, pane, 601, &when);
    }
    for clicked in Pane::BOTH {
        ui.scroll_column_in(clicked, 0);
        let number = ui.numbers_in(clicked)[2];
        ui.double_click_in(clicked, number, 1);
        assert!(ui.selection_in(clicked).is_some(), "nothing is selected");
        for pane in Pane::BOTH {
            let when = format!("the {pane:?} pane, a word selected in the {clicked:?} one");
            assert_only_scrolls(&mut ui, pane, 601, &when);
        }
    }
    ui.assert_marked(&[601], "later");
}

#[gpui_kit::test]
async fn ac6_as_near_to_the_middle_as_scrolling_goes(cx: &mut TestAppContext) {
    let mut ui = log_of(1_000_000, cx).await;
    ui.mark_at(Pane::Upper, 3);
    ui.scroll_in(Pane::Upper, 500_000, 0.0);
    let tick = ui.tick(Pane::Upper, Mark).bounds;
    ui.press_at(tick.center());
    assert_eq!(ui.position(), (0, 0.0), "a mark in line 3");
    ui.press_margin(Pane::Upper, 3);

    ui.mark_at(Pane::Upper, 999_998);
    ui.scroll_in(Pane::Upper, 500_000, 0.0);
    let tick = ui.tick(Pane::Upper, Mark).bounds;
    ui.press_at(tick.center());
    assert_eq!(ui.position(), ui.end(), "a mark in line 999,998");
}

#[gpui_kit::test]
async fn ac6_follow_goes_off(cx: &mut TestAppContext) {
    let mut log = Log::new("keep.log", &keep_drop(3_000));
    let chips = [crate::filter_ui::Chip::include("keep")];
    let mut ui = watched(Mode::Split, &log.path, &chips, cx).await;
    ui.mark_at(Pane::Upper, 1_201);
    for (round, pane) in Pane::BOTH.into_iter().enumerate() {
        let when = format!("a press in the {pane:?} pane");
        follow(&mut ui);
        let other = ui.position_in(pane.other());
        let tick = ui.tick(pane, Mark).bounds;
        ui.press_at(tick.center());
        ui.idle(2).await;
        assert_follow(&mut ui, false, &when);
        ui.assert_went_to(pane, 1_201, &when);
        assert_eq!(ui.position_in(pane.other()), other, "{when}: the other");
        let states = ui.states();
        let first = 3_000 + round as u64 * 300;
        let more: String = (first..first + 300)
            .map(|index| format!("{}\n", crate::filter_ui::keep_drop_line(index)))
            .collect();
        log.append(&more);
        wait_until_shown(&mut ui, &log.path, &crate::follow_ui::on(&chips)).await;
        ui.assert_states_stay(&states, &format!("{when}, and lines came"))
            .await;
        assert_follow(&mut ui, false, &when);
    }
}

// AC-7

#[gpui_kit::test]
async fn ac7_the_half_decides(cx: &mut TestAppContext) {
    let (_dir, mut ui) = kept_where(10_000, |index| index == 7_999, cx).await;
    ui.mark_at(Pane::Upper, 2_000);
    ui.assert_ticks(Pane::Upper, Mark, &[line(2_000)], "one mark");
    ui.assert_ticks(Pane::Upper, Pass, &[line(8_000)], "one line passes");
    let mark = |ui: &mut Ui, half: TickKind| ui.place_of(Pane::Upper, half, 1_999);
    let pass = |ui: &mut Ui, half: TickKind| ui.place_of(Pane::Upper, half, 7_999);

    let at = pass(&mut ui, Mark);
    assert_track_press(&mut ui, Pane::Upper, at, "left, at the tick at the right");
    let at = pass(&mut ui, Pass);
    assert_goes_to(&mut ui, Pane::Upper, at, 8_000, "right, on the tick");
    let at = mark(&mut ui, Pass);
    assert_track_press(&mut ui, Pane::Upper, at, "right, at the tick at the left");
    let at = mark(&mut ui, Mark);
    assert_goes_to(&mut ui, Pane::Upper, at, 2_000, "left, on the tick");
}

// AC-8

/// Holds the button at `at`, which goes to the line numbered `number`, and
/// drags from there.
#[track_caller]
fn assert_drags_on(ui: &mut Ui, at: Point<Pixels>, number: u64, when: &str) {
    const DRAG: f32 = 40.0;
    let pane = Pane::Upper;
    ui.scroll_in(pane, 0, 0.0);
    ui.hold(at);
    ui.assert_went_to(pane, number, when);
    let start = ui.position_in(pane);
    ui.move_held(at);
    assert_eq!(ui.position_in(pane), start, "{when}: a move of 0");
    ui.move_held(below(at, DRAG));
    let dragged = ui.position_in(pane);
    assert_ne!(dragged, start, "{when}: a move of 40 px");
    ui.let_go(below(at, DRAG));
    ui.act(|window, cx| {
        use gpui_kit::test::TestEventExt as _;
        window.pointer_move(at, None, cx)
    });
    assert_eq!(ui.position_in(pane), dragged, "{when}: let go");

    ui.scroll_in(pane, start.0, start.1);
    assert_eq!(ui.position_in(pane), start, "{when}: back");
    let grab = ui.thumb(pane).center();
    ui.hold(grab);
    ui.move_held(below(grab, DRAG));
    let expected = ui.position_in(pane);
    ui.let_go(below(grab, DRAG));
    assert_same_place(ui, pane, dragged, expected, when);
}

#[gpui_kit::test]
async fn ac8_the_thumb_is_grabbed_where_the_pointer_is(cx: &mut TestAppContext) {
    for (lines, number) in [(10_000, 6_001), (1_000_000, 300_000), (1_000_000, 45_000)] {
        let mut ui = log_of(lines, cx).await;
        ui.mark_at(Pane::Upper, number);
        ui.scroll_in(Pane::Upper, 0, 0.0);
        let tick = ui.tick(Pane::Upper, Mark).bounds;
        let on = tick.center();
        let above = point(on.x, tick.top() - px(NEAR));
        let under = point(on.x, tick.bottom() + px(NEAR));
        for (at, what) in [(on, "on"), (above, "above"), (under, "below")] {
            let when = format!("{what} the tick of line {number} of {lines}");
            assert_drags_on(&mut ui, at, number, &when);
        }
    }
}

// AC-9

/// Where the pane is after a press at `at`, and after a move of 40 pixels
/// from there, from `position` on.
fn press_and_drag(ui: &mut Ui, position: (u64, f32), at: Point<Pixels>) -> [(u64, f32); 2] {
    ui.scroll_in(Pane::Upper, position.0, position.1);
    ui.hold(at);
    let pressed = ui.position();
    ui.move_held(below(at, 40.0));
    let dragged = ui.position();
    ui.let_go(below(at, 40.0));
    [pressed, dragged]
}

#[gpui_kit::test]
async fn ac9_the_thumb_and_the_track_are_as_without_marks(cx: &mut TestAppContext) {
    const START: (u64, f32) = (5_000, 0.0);
    let mut ui = log_of(10_000, cx).await;
    ui.scroll_in(Pane::Upper, START.0, START.1);
    let thumb = ui.thumb(Pane::Upper);
    // Where the ticks of the lines 5,001 and 2,000 will be.
    let under_thumb = ui.place_of(Pane::Upper, Mark, 5_000);
    assert!(thumb.contains(&under_thumb), "the thumb {thumb:?}");
    let tick = ui.place_of(Pane::Upper, Mark, 1_999);
    let right = ui.place_of(Pane::Upper, Pass, 1_999);
    let presses = [
        ("on the tick under the thumb", under_thumb),
        ("on the thumb", point(under_thumb.x, thumb.top() + px(3.0))),
        // A tick reaches 1 px up and down from its middle.
        ("4 px above the tick", below(tick, -5.0)),
        ("4 px below the tick", below(tick, 5.0)),
        ("far above the tick", below(tick, -60.0)),
        ("far below the tick", below(tick, 60.0)),
        ("in the other half", right),
    ];
    let before = presses.map(|(_, at)| press_and_drag(&mut ui, START, at));
    assert_eq!(before[0][0], START, "a press on the thumb moves the log");
    ui.scroll_in(Pane::Upper, START.0, START.1);
    let expected = ui.after_track_press(Pane::Upper, presses[2].1);
    assert_same_place(&mut ui, Pane::Upper, before[2][0], expected, "today");

    ui.mark_at(Pane::Upper, 5_001);
    ui.mark_at(Pane::Upper, 2_000);
    let marked = [line(2_000), line(5_001)];
    ui.assert_ticks(Pane::Upper, Mark, &marked, "two marks");
    for ((when, at), before) in presses.into_iter().zip(before) {
        let after = press_and_drag(&mut ui, START, at);
        for (what, found, expected) in [
            ("pressed", after[0], before[0]),
            ("dragged", after[1], before[1]),
        ] {
            let when = format!("{when}, {what}");
            assert_same_place(&mut ui, Pane::Upper, found, expected, &when);
        }
    }
}

#[gpui_kit::test]
async fn ac9_the_thumb_and_the_track_with_lines_that_pass(cx: &mut TestAppContext) {
    const START: (u64, f32) = (5_000, 0.0);
    let passes = |index| index == 1_999 || index == 5_000;
    let (_dir, mut ui) = kept_where(10_000, passes, cx).await;
    ui.scroll_in(Pane::Upper, START.0, START.1);
    let passing = [line(2_000), line(5_001)];
    ui.assert_ticks(Pane::Upper, Pass, &passing, "two lines pass");
    let at = ui.place_of(Pane::Upper, Pass, 5_000);
    assert!(ui.thumb(Pane::Upper).contains(&at), "not under the thumb");
    let pressed = press_and_drag(&mut ui, START, at)[0];
    assert_eq!(pressed, START, "on the tick under the thumb");
    let tick = ui.place_of(Pane::Upper, Pass, 1_999);
    for (when, away) in [("4 px above", -5.0), ("4 px below", 5.0), ("far", 40.0)] {
        assert_track_press(&mut ui, Pane::Upper, below(tick, away), when);
    }
}

/// In the lower pane no line has a tick of the kind `Pass`.
#[gpui_kit::test]
async fn ac9_the_right_half_of_the_lower_pane(cx: &mut TestAppContext) {
    let (_dir, mut ui) = kept_where(10_000, |index| index.is_multiple_of(2), cx).await;
    ui.assert_ticks(Pane::Lower, Pass, &[], "below");
    let at = ui.place_of(Pane::Lower, Pass, 3_000);
    assert_track_press(&mut ui, Pane::Lower, at, "the right half below");
}
