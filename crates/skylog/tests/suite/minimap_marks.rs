//! The ticks for marked lines. Spec M6-3, AC-1 to AC-4.

use gpui_kit::{TestAppContext, px};
use skylog::log_view::TickKind::{Mark, Pass};

use crate::filter_ui::Ui;
use crate::marks_ui::{Marks as _, TOGGLE_KEY, assert_near};
use crate::minimap_ui::{Minimap as _, kept_where, line, log_of, span};
use crate::split_ui::{Pane, Split as _};

// AC-1

/// Asserts the tick of the example: line 5,001 of 10,000.
#[track_caller]
fn assert_in_the_middle(ui: &mut Ui, when: &str) {
    let tick = ui.tick(Pane::Upper, Mark).bounds;
    assert_near(tick.size.height, 2.0, &format!("{when}: the height"));
    let off = f32::from(tick.center().y - ui.track(Pane::Upper).center().y);
    assert!(off.abs() <= 1.0, "{when}: {off} px from the middle");
    ui.assert_ticks(Pane::Upper, Mark, &[line(5_001)], when);
}

#[gpui_kit::test]
async fn ac1_the_example_with_a_press_in_the_margin(cx: &mut TestAppContext) {
    let mut ui = log_of(10_000, cx).await;
    ui.mark_at(Pane::Upper, 5_001);
    assert_in_the_middle(&mut ui, "with the line on screen");
    ui.scroll_in(Pane::Upper, 0, 0.0);
    assert_in_the_middle(&mut ui, "from the start of the log");
}

#[gpui_kit::test]
async fn ac1_the_example_with_cmd_d(cx: &mut TestAppContext) {
    let mut ui = log_of(10_000, cx).await;
    ui.go_to("5001");
    ui.press(TOGGLE_KEY);
    assert!(ui.is_marked(5_001), "Cmd-D did not mark");
    assert_in_the_middle(&mut ui, "Cmd-D");
}

#[gpui_kit::test]
async fn ac1_three_marks_far_apart(cx: &mut TestAppContext) {
    let mut ui = log_of(10_000, cx).await;
    for number in [9_000, 1_000, 4_000] {
        ui.mark_at(Pane::Upper, number);
    }
    let lines = [line(1_000), line(4_000), line(9_000)];
    ui.assert_ticks(Pane::Upper, Mark, &lines, "three marks");
    let ticks = ui.ticks(Pane::Upper, Mark);
    assert_eq!(ticks.len(), 3, "the ticks {ticks:?}");
    for (tick, line) in ticks.iter().zip(&lines) {
        let place = ui.place_of(Pane::Upper, Mark, line.start);
        let off = f32::from(tick.bounds.center().y - place.y);
        assert!(off.abs() <= 1.0, "the tick of {line:?} is {off} px off");
    }
}

/// Lines that are high on the track: a tick is as high as its lines.
#[gpui_kit::test]
async fn ac1_a_tick_is_as_high_as_its_lines(cx: &mut TestAppContext) {
    let mut ui = log_of(100, cx).await;
    ui.mark_at(Pane::Upper, 50);
    ui.assert_ticks(Pane::Upper, Mark, &[line(50)], "one line of 100");
    let part = f32::from(ui.track(Pane::Upper).size.height) / 100.0;
    assert!(part > 4.0, "the part of a line is {part} px high");
    let tick = ui.tick(Pane::Upper, Mark).bounds;
    let off = f32::from(tick.size.height) - part;
    assert!(off.abs() <= 1.0, "{tick:?} is not {part} px high");
    ui.press_margin(Pane::Upper, 51);
    ui.press_margin(Pane::Upper, 52);
    ui.assert_ticks(Pane::Upper, Mark, &[span(49..52)], "three lines of 100");
    ui.tick(Pane::Upper, Mark);
}

// AC-2

#[gpui_kit::test]
async fn ac2_the_first_and_the_last_line(cx: &mut TestAppContext) {
    for lines in [10_000, 1_000_000] {
        let mut ui = log_of(lines, cx).await;
        ui.mark_at(Pane::Upper, 1);
        ui.mark_at(Pane::Upper, lines);
        let track = ui.track(Pane::Upper);
        let ticks = ui.ticks(Pane::Upper, Mark);
        assert_eq!(ticks.len(), 2, "{lines} lines: the ticks {ticks:?}");
        for tick in &ticks {
            let at = tick.bounds;
            let what = |what: &str| format!("{lines} lines: {what} of {at:?}");
            assert_near(at.left(), track.left().into(), &what("the left edge"));
            assert_near(at.right(), track.center().x.into(), &what("the right edge"));
            assert_near(at.size.height, 2.0, &what("the height"));
            assert!(
                at.top() >= track.top() - px(0.01) && at.bottom() <= track.bottom() + px(0.01),
                "{lines} lines: {at:?} is not inside {track:?}"
            );
        }
        assert_near(ticks[0].bounds.top(), track.top().into(), "the first line");
        let bottom = ticks[1].bounds.bottom();
        assert_near(bottom, track.bottom().into(), "the last line");
        let marked = [line(1), line(lines)];
        ui.assert_ticks(Pane::Upper, Mark, &marked, "both");
    }
}

// AC-3

#[gpui_kit::test]
async fn ac3_the_place_is_among_the_lines_of_the_pane(cx: &mut TestAppContext) {
    let (_dir, mut ui) = kept_where(10_000, |index| index.is_multiple_of(10), cx).await;
    // The last line that passes, and one that does not.
    ui.mark_at(Pane::Upper, 9_991);
    ui.mark_at(Pane::Upper, 5_005);
    let both = [line(5_005), line(9_991)];
    let at_the_bottom = |ui: &mut Ui, pane: Pane, when: &str| {
        ui.assert_ticks(pane, Mark, &[line(1_000)], when);
        let bottom = ui.tick(pane, Mark).bounds.bottom();
        assert_near(bottom, ui.track(pane).bottom().into(), when);
    };
    ui.assert_ticks(Pane::Upper, Mark, &both, "above");
    at_the_bottom(&mut ui, Pane::Lower, "below");

    ui.switch();
    ui.wait_for_line_count(1_000).await;
    at_the_bottom(&mut ui, Pane::Upper, "in place");

    ui.switch();
    ui.wait_for_lower_count(1_000).await;
    ui.assert_ticks(Pane::Upper, Mark, &both, "above again");
    at_the_bottom(&mut ui, Pane::Lower, "below again");

    // Only the one that does not pass.
    ui.mark_off(9_991);
    ui.assert_ticks(Pane::Upper, Mark, &[line(5_005)], "above, one mark");
    ui.assert_ticks(Pane::Lower, Mark, &[], "below, one mark");
    assert!(!ui.ticks(Pane::Upper, Pass).is_empty(), "no Pass ticks");
}

trait MarkOff {
    fn mark_off(&mut self, number: u64);
}

impl MarkOff for Ui {
    /// Takes a mark away in the upper pane.
    fn mark_off(&mut self, number: u64) {
        self.scroll_in(Pane::Upper, number - 4, 0.0);
        self.press_margin(Pane::Upper, number);
        assert!(!self.is_marked(number), "line {number} is still marked");
    }
}

// AC-4

#[gpui_kit::test]
async fn ac4_the_tick_of_a_line_on_screen_is_under_the_thumb(cx: &mut TestAppContext) {
    for (lines, numbers) in [
        (2_000, [1, 60, 700, 1_650, 2_000]),
        (1_000_000, [1, 30_000, 500_000, 960_000, 1_000_000]),
    ] {
        let mut ui = log_of(lines, cx).await;
        for number in numbers {
            ui.mark_at(Pane::Upper, number);
        }
        let marked = numbers.map(line);
        for number in numbers {
            ui.go_to(&number.to_string());
            ui.assert_went_to(Pane::Upper, number, "Go to Line");
            ui.assert_ticks(Pane::Upper, Mark, &marked, "five marks");
            let place = ui.place_of(Pane::Upper, Mark, number - 1).y;
            let ticks = ui.ticks(Pane::Upper, Mark);
            assert_eq!(ticks.len(), 5, "{lines} lines: the ticks {ticks:?}");
            let off = |y: gpui_kit::Pixels| f32::from(y - place).abs();
            let tick = ticks
                .iter()
                .map(|tick| tick.bounds)
                .min_by(|a, b| off(a.center().y).total_cmp(&off(b.center().y)))
                .expect("a tick");
            let thumb = ui.thumb(Pane::Upper);
            if lines == 1_000_000 {
                assert_near(thumb.size.height, 24.0, "the smallest thumb");
            }
            assert!(
                tick.top() >= thumb.top() - px(2.0) && tick.bottom() <= thumb.bottom() + px(2.0),
                "{lines} lines: at line {number} the tick {tick:?} is not in the thumb {thumb:?}"
            );
        }
    }
}
