//! The ticks for the lines that pass the chips. Spec M6-3, AC-10 to AC-13.

use gpui_kit::TestAppContext;
use skylog::log_view::TickKind::{Mark, Pass};

use crate::filter_ui::Chip;
use crate::follow_ui::{FOLLOW_KEY, Log, assert_follow, draw_until, watched};
use crate::marks_ui::{Marks as _, assert_near};
use crate::minimap_ui::{
    Minimap as _, assert_step, check, kept_where, line, lines_where, runs, span,
};
use crate::scan_ui::{LINES, Mode, growing, stop_growing};
use crate::split_ui::{Pane, Split as _, endless};

// AC-10

#[gpui_kit::test]
async fn ac10_the_example(cx: &mut TestAppContext) {
    let (_dir, mut ui) = kept_where(10_000, |index| (2_000..3_000).contains(&index), cx).await;
    ui.assert_ticks(Pane::Upper, Pass, &[span(2_000..3_000)], "the example");
    let track = ui.track(Pane::Upper);
    let height = f32::from(track.size.height);
    let tick = ui.tick(Pane::Upper, Pass).bounds;
    for (found, expected) in [(tick.top(), 0.2), (tick.bottom(), 0.3)] {
        let off = f32::from(found - track.top()) - height * expected;
        assert!(off.abs() <= 1.0, "{tick:?} is {off} px from {expected}");
    }
    assert_eq!(ui.ticks(Pane::Upper, Mark), [], "ticks for marks");
}

#[gpui_kit::test]
async fn ac10_every_hundredth_line(cx: &mut TestAppContext) {
    let (_dir, mut ui) = kept_where(5_000, |index| index % 100 == 99, cx).await;
    let lines: Vec<_> = (1..=50).map(|n| line(n * 100)).collect();
    ui.assert_ticks(Pane::Upper, Pass, &lines, "every hundredth line");
    let ticks = ui.ticks(Pane::Upper, Pass);
    assert_eq!(ticks.len(), 50, "the ticks {ticks:?}");
}

/// The ticks are those of the lines of the lower pane, not of what one chip
/// matches.
#[gpui_kit::test]
async fn ac10_the_lines_of_more_than_one_chip(cx: &mut TestAppContext) {
    let (_dir, mut ui) = kept_where(10_000, |index| (2_000..6_000).contains(&index), cx).await;
    // The lines `keep 3000` to `keep 3999`, and one of `keep 5000`.
    ui.add(&Chip::exclude("^keep 3").regex());
    ui.add(&Chip::include("drop 9000"));
    ui.wait_for_lower_count(3_001).await;
    let lines = [2_000..3_000, 4_000..6_000, line(9_001)];
    ui.assert_ticks(Pane::Upper, Pass, &lines, "three chips");
}

// AC-11

#[gpui_kit::test]
async fn ac11_the_right_half_and_the_left_half(cx: &mut TestAppContext) {
    let passes = |index| [0, 4_999, 9_999].contains(&index);
    let (_dir, mut ui) = kept_where(10_000, passes, cx).await;
    for number in [1, 5_000, 10_000] {
        ui.mark_at(Pane::Upper, number);
    }
    let track = ui.track(Pane::Upper);
    let marks = ui.ticks(Pane::Upper, Mark);
    let passing = ui.ticks(Pane::Upper, Pass);
    assert_eq!((marks.len(), passing.len()), (3, 3), "the ticks");
    let middle = f32::from(track.center().x);
    for (mark, pass) in marks.iter().zip(&passing) {
        let (mark, pass) = (mark.bounds, pass.bounds);
        assert_near(mark.left(), track.left().into(), "the left edge of a mark");
        assert_near(mark.right(), middle, "the right edge of a mark");
        assert_near(pass.left(), middle, "the left edge of a line that passes");
        let right = track.right().into();
        assert_near(pass.right(), right, "the right edge of a line that passes");
        assert_near(pass.top(), mark.top().into(), "the same place");
        assert_near(pass.size.height, 2.0, "the height");
    }
    let lines = [line(1), line(5_000), line(10_000)];
    ui.assert_ticks(Pane::Upper, Mark, &lines, "marks");
    ui.assert_ticks(Pane::Upper, Pass, &lines, "lines that pass");
}

// AC-12

/// Every line passes, so the lower pane shows the lines up to where the scan
/// is.
#[gpui_kit::test]
async fn ac12_ticks_come_with_the_lines_of_the_lower_pane(cx: &mut TestAppContext) {
    let mut ui = growing(Mode::Split, cx).await;
    let main = ui.main.clone();
    let mut parts = Vec::new();
    ui.wait_in_scan(|_, cx| {
        let lines = assert_step(&main, &[], "while it scans", cx);
        let count = lines.map_or(0, |lines| {
            lines.iter().map(|run| run.end).max().unwrap_or(0)
        });
        if count > 0 && count < LINES && parts.last() != Some(&count) {
            parts.push(count);
        }
        parts.len() == 3 || count == LINES
    });
    assert!(!parts.is_empty(), "no frame showed a part of the scan");
    ui.close();
}

#[gpui_kit::test]
async fn ac12_no_tick_after_the_stop(cx: &mut TestAppContext) {
    let mut ui = growing(Mode::Split, cx).await;
    let found = stop_growing(&mut ui);
    ui.wait_for_lower_count(found).await;
    let lines = [span(0..found)];
    for frame in 0..10 {
        let when = format!("frame {frame} after the stop at {found}");
        ui.assert_ticks(Pane::Upper, Pass, &lines, &when);
        ui.idle(1).await;
    }
    ui.close();
}

/// A log of `u64::MAX` lines: what a scan finds is at the top of the track.
#[gpui_kit::test]
async fn ac12_the_endless_scan(cx: &mut TestAppContext) {
    let mut ui = endless(100, cx).await;
    ui.assert_ticks(Pane::Upper, Pass, &[line(1)], "at the top");
    ui.close();
}

#[gpui_kit::test]
async fn ac12_a_line_that_came_has_its_tick_with_its_strip(cx: &mut TestAppContext) {
    let first = lines_where(1_000, |index| index == 300);
    let mut log = Log::new("map.log", &first);
    let chips = [Chip::include("keep")];
    let mut ui = watched(Mode::Split, &log.path, &chips, cx).await;
    ui.press(FOLLOW_KEY);
    assert_follow(&mut ui, true, "switched on");
    ui.assert_ticks(Pane::Upper, Pass, &[line(301)], "before");
    let main = ui.main.clone();
    for (n, passing) in [
        vec![line(301), line(1_001)],
        vec![line(301), line(1_001), line(1_002)],
    ]
    .into_iter()
    .enumerate()
    {
        let last = 1_000 + n as u64;
        log.append("keep, a new line\n");
        draw_until(&mut ui, "the strip of the new line", |_, cx| {
            assert_step(&main, &[], "while the line comes", cx);
            let main = main.read(cx);
            let view = main.log_view().expect("a log is open").read(cx);
            let frame = view.frame().expect("no frame yet");
            let has_strip = frame
                .rows
                .iter()
                .any(|row| row.line == last && row.strip.is_some());
            if has_strip {
                check(view, Pass, &passing).expect("the frame with the strip");
            }
            has_strip
        });
    }
}

// AC-13

#[gpui_kit::test]
async fn ac13_only_in_the_upper_pane_of_a_split_window(cx: &mut TestAppContext) {
    let (_dir, mut ui) = kept_where(10_000, |index| index.is_multiple_of(2), cx).await;
    let every_second = runs((0..5_000).map(|n| n * 2));
    ui.assert_ticks(Pane::Upper, Pass, &every_second, "split");
    ui.assert_ticks(Pane::Lower, Pass, &[], "the lower pane");

    ui.switch();
    ui.wait_for_line_count(5_000).await;
    ui.assert_ticks(Pane::Upper, Pass, &[], "in place");
    ui.switch();
    ui.wait_for_lower_count(5_000).await;
    ui.assert_ticks(Pane::Upper, Pass, &every_second, "split again");

    ui.click_chip(0);
    assert!(!ui.has_lower(), "a lower pane without a chip on");
    ui.assert_ticks(Pane::Upper, Pass, &[], "the chip is off");
    ui.click_chip(0);
    ui.wait_for_lower_count(5_000).await;
    ui.assert_ticks(Pane::Upper, Pass, &every_second, "on again");
    ui.remove_all();
    ui.assert_ticks(Pane::Upper, Pass, &[], "the chip was removed");
}
