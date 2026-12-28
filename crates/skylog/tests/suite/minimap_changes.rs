//! What ticks of both kinds have in common: how many there are, when they come
//! and go, and what they leave alone. Spec M6-3, AC-14 to AC-19.

use gpui_kit::{Bounds, MouseButton, Pixels, TestAppContext, px, size, test::TestEventExt as _};
use skylog::{
    app::{MIN_WINDOW_HEIGHT, MIN_WINDOW_WIDTH},
    log_view::TickKind::{Mark, Pass},
};
use skylog_core::selection::TextPosition;

use crate::filter_ui::{Chip, Ui, Way, cut, keep_drop, keep_drop_line};
use crate::find_ui::Find as _;
use crate::follow_ui::{Log, assert_follow, on, wait_until_shown, watched};
use crate::marks_ui::{
    CLEAR, MENU, Marks as _, TOGGLE_KEY, assert_near, in_place_disk, split_disk,
};
use crate::minimap_ui::{Minimap as _, kept_where, line, lines_where, log_of, runs, span};
use crate::scan_ui::Mode;
use crate::split_ui::{Pane, Split as _, split_file, wide};

// AC-14

#[gpui_kit::test]
async fn ac14_every_line_of_a_billion_is_marked(cx: &mut TestAppContext) {
    const LINES: u64 = 1_000_000_000;
    let mut ui = log_of(LINES, cx).await;
    ui.press("secondary-a");
    ui.press(TOGGLE_KEY);
    assert_eq!(ui.mark_count(), LINES, "the marks");
    let track = ui.track(Pane::Upper);
    let tick = ui.tick(Pane::Upper, Mark).bounds;
    for (found, expected) in [(tick.top(), track.top()), (tick.bottom(), track.bottom())] {
        assert_near(found, expected.into(), "an edge of the tick");
    }
    ui.assert_ticks(Pane::Upper, Mark, &[span(0..LINES)], "all lines");
}

#[gpui_kit::test]
async fn ac14_two_lines_next_to_each_other_are_one_tick(cx: &mut TestAppContext) {
    let mut ui = log_of(1_000_000, cx).await;
    ui.mark_at(Pane::Upper, 400_000);
    ui.press_margin(Pane::Upper, 400_001);
    ui.assert_ticks(Pane::Upper, Mark, &[span(399_999..400_001)], "two marks");
    ui.tick(Pane::Upper, Mark);
}

/// Marked through the lower pane, which shows every second line.
#[gpui_kit::test]
async fn ac14_every_second_line(cx: &mut TestAppContext) {
    let (_dir, mut ui) = kept_where(100_000, |index| index.is_multiple_of(2), cx).await;
    ui.keys_to(Pane::Lower);
    ui.press("secondary-a");
    ui.press(TOGGLE_KEY);
    assert_eq!(ui.mark_count(), 50_000, "the marks");
    let every_second = runs((0..50_000).map(|n| n * 2));
    for kind in [Mark, Pass] {
        ui.assert_ticks(Pane::Upper, kind, &every_second, "above");
        ui.tick(Pane::Upper, kind);
    }
    ui.assert_ticks(Pane::Lower, Mark, &[span(0..50_000)], "below");
    ui.tick(Pane::Lower, Mark);
}

/// The cubes: at the start of the log their parts overlap, further down they
/// are far apart, and in between anything.
#[gpui_kit::test]
async fn ac14_lines_that_get_further_apart(cx: &mut TestAppContext) {
    let cubes: Vec<u64> = (0..100).map(|n| n * n * n).collect();
    let is_cube = |index: u64| cubes.binary_search(&index).is_ok();
    let (_dir, mut ui) = kept_where(100_000, is_cube, cx).await;
    ui.keys_to(Pane::Lower);
    ui.press("secondary-a");
    ui.press(TOGGLE_KEY);
    let lines = runs(cubes.iter().copied().take_while(|&index| index < 100_000));
    for kind in [Mark, Pass] {
        // This looks at overlaps, and at the number of ticks.
        ui.assert_ticks(Pane::Upper, kind, &lines, "the cubes");
        assert!(ui.ticks(Pane::Upper, kind).len() > 10, "too few ticks");
    }
}

// AC-15

#[gpui_kit::test]
async fn ac15_a_log_that_fits_has_no_ticks(cx: &mut TestAppContext) {
    for mode in [Mode::Split, Mode::InPlace] {
        let (_dir, mut ui) = match mode {
            Mode::Split => split_disk(cx).await,
            Mode::InPlace => in_place_disk(cx).await,
        };
        ui.press_margin(Pane::Upper, 2);
        ui.press_margin(Pane::Upper, 5);
        ui.assert_marked(&[2, 5], "marked");
        for pane in crate::chip_ui::panes(&mut ui) {
            for kind in [Mark, Pass] {
                let ticks = ui.ticks(pane, kind);
                assert_eq!(ticks, [], "{mode:?}: the {pane:?} pane");
            }
        }
    }
}

/// The lower pane fits, the upper one does not.
#[gpui_kit::test]
async fn ac15_each_pane_for_itself(cx: &mut TestAppContext) {
    let (_dir, mut ui) = kept_where(10_000, |index| index == 4_000, cx).await;
    ui.mark_at(Pane::Upper, 4_001);
    assert_eq!(ui.dots_in(Pane::Lower), [4_001], "the dots below");
    for kind in [Mark, Pass] {
        ui.assert_ticks(Pane::Upper, kind, &[line(4_001)], "above");
        assert_eq!(ui.ticks(Pane::Lower, kind), [], "below");
    }
}

#[gpui_kit::test]
async fn ac15_a_new_log_has_no_ticks(cx: &mut TestAppContext) {
    let mut ui = log_of(10_000, cx).await;
    for kind in [Mark, Pass] {
        ui.assert_ticks(Pane::Upper, kind, &[], "a new log");
    }
}

// AC-16

#[gpui_kit::test]
async fn ac16_marks_made_and_taken_away(cx: &mut TestAppContext) {
    let (_dir, mut ui) = kept_where(10_000, |index| index.is_multiple_of(10), cx).await;
    // One event, one frame, and only that frame is read.
    let press = |ui: &mut Ui, pane: Pane, number: u64, marks: &[u64], when: &str| {
        let at = ui.in_margin(pane, number);
        ui.act(|window, cx| window.pointer_down(at, MouseButton::Left, cx));
        ui.assert_step_drawn(marks, when);
        ui.act(|window, cx| window.pointer_up(at, MouseButton::Left, cx));
    };
    ui.assert_step_drawn(&[], "no marks");
    ui.scroll_in(Pane::Upper, 2_000, 0.0);
    ui.scroll_in(Pane::Lower, 600, 0.0);
    press(&mut ui, Pane::Upper, 2_011, &[2_011], "a press above");
    press(&mut ui, Pane::Lower, 6_021, &[2_011, 6_021], "one below");
    press(&mut ui, Pane::Upper, 2_011, &[6_021], "one more above");

    ui.keys_to(Pane::Upper);
    ui.press("secondary-a");
    ui.press(TOGGLE_KEY);
    ui.assert_step_drawn(&(1..=10_000).collect::<Vec<_>>(), "Cmd-D");
    ui.press(TOGGLE_KEY);
    ui.assert_step_drawn(&[], "Cmd-D once more");

    press(&mut ui, Pane::Lower, 6_021, &[6_021], "marked anew");
    ui.menu(MENU, CLEAR);
    ui.assert_step_drawn(&[], CLEAR);
}

/// Line `index` is of the block `b0`, `b1` and so on, of 1,000 lines each.
fn blocks() -> Vec<u8> {
    (0..10_000)
        .flat_map(|index| format!("b{} {index}\n", index / 1_000).into_bytes())
        .collect()
}

#[gpui_kit::test]
async fn ac16_chips_and_the_lower_pane(cx: &mut TestAppContext) {
    let (_dir, mut ui) = split_file("blocks.log", &blocks(), 10_000, cx).await;
    ui.mark_at(Pane::Upper, 2_500);
    ui.mark_at(Pane::Upper, 7_001);
    let marks = [2_500, 7_001];
    let whole = ui.track(Pane::Upper);
    ui.assert_step_drawn(&marks, "no chips");
    let block = |n: u64| n * 1_000..(n + 1) * 1_000;

    ui.add_now(&Chip::include("b2"));
    ui.wait_in_step(&marks, Some(&[block(2)]), "a chip").await;
    let split = ui.track(Pane::Upper).size.height;
    assert!(split < whole.size.height, "the pane has its height");
    ui.assert_ticks(Pane::Upper, Pass, &[block(2)], "a chip");
    ui.add_now(&Chip::include("b7"));
    ui.wait_in_step(&marks, Some(&[block(2), block(7)]), "two chips")
        .await;
    ui.assert_ticks(Pane::Upper, Pass, &[block(2), block(7)], "two chips");
    ui.click_chip_now(0);
    ui.wait_in_step(&marks, Some(&[block(7)]), "the first is off")
        .await;
    ui.click_chip_now(0);
    ui.wait_in_step(&marks, Some(&[block(2), block(7)]), "it is on")
        .await;

    ui.double_click_chip_now(1);
    ui.enter_now("b4", false, false, Way::Enter);
    ui.wait_in_step(&marks, Some(&[block(2), block(4)]), "one changed")
        .await;
    ui.remove_chip_now(0);
    ui.wait_in_step(&marks, Some(&[block(4)]), "one removed")
        .await;
    ui.assert_ticks(Pane::Upper, Pass, &[block(4)], "one removed");

    ui.click_chip_now(0);
    ui.wait_in_step(&marks, None, "no chip is on").await;
    let off = ui.track(Pane::Upper).size.height;
    assert!(
        off > split,
        "{off:?} without a lower pane, {split:?} with one"
    );
    ui.click_chip_now(0);
    ui.wait_in_step(&marks, Some(&[block(4)]), "on again").await;
    ui.remove_chip_now(0);
    ui.wait_in_step(&marks, None, "all removed").await;
    ui.assert_ticks(Pane::Upper, Pass, &[], "all removed");
    let marked = marks.map(line);
    ui.assert_ticks(Pane::Upper, Mark, &marked, "all removed");
}

#[gpui_kit::test]
async fn ac16_the_mode(cx: &mut TestAppContext) {
    let (_dir, mut ui) = kept_where(10_000, |index| index.is_multiple_of(10), cx).await;
    let marks = [2_001, 5_005, 9_991];
    for number in marks {
        ui.mark_at(Pane::Upper, number);
    }
    let passing = runs((0..1_000).map(|n| n * 10));
    for round in 0..2 {
        let when = format!("round {round}");
        ui.press("secondary-alt-s");
        ui.assert_step_drawn(&marks, &format!("{when}: the frame in place"));
        ui.wait_for_line_count(1_000).await;
        ui.assert_step_drawn(&marks, &format!("{when}: in place"));
        ui.assert_ticks(Pane::Upper, Mark, &[line(201), line(1_000)], &when);
        ui.assert_ticks(Pane::Upper, Pass, &[], &when);

        ui.press("secondary-alt-s");
        ui.assert_step_drawn(&marks, &format!("{when}: the frame split"));
        ui.wait_in_step(&marks, Some(&passing), &when).await;
        ui.assert_ticks(Pane::Upper, Mark, &marks.map(line), &when);
        ui.assert_ticks(Pane::Lower, Mark, &[line(201), line(1_000)], &when);
        ui.assert_ticks(Pane::Upper, Pass, &passing, &when);
    }
}

#[gpui_kit::test]
async fn ac16_the_size_of_the_window(cx: &mut TestAppContext) {
    let (_dir, mut ui) = kept_where(5_000, |index| index % 500 < 50, cx).await;
    let marks = [51, 2_501, 5_000];
    for number in marks {
        ui.mark_at(Pane::Upper, number);
    }
    let passing: Vec<_> = (0..10).map(|n| n * 500..n * 500 + 50).collect();
    let mut last = ui.track(Pane::Upper);
    for (width, height) in [
        (1_300.0, 1_100.0),
        (MIN_WINDOW_WIDTH, MIN_WINDOW_HEIGHT),
        (1_100.0, 760.0),
    ] {
        let when = format!("{width} x {height}");
        ui.cx
            .simulate_window_resize(ui.window, size(px(width), px(height)));
        ui.act(|_, _| {});
        ui.assert_step_drawn(&marks, &when);
        let track = ui.track(Pane::Upper);
        assert!(track.size.height != last.size.height, "{when}: the track");
        last = track;
        ui.assert_ticks(Pane::Upper, Mark, &marks.map(line), &when);
        ui.assert_ticks(Pane::Upper, Pass, &passing, &when);
    }
}

#[gpui_kit::test]
async fn ac16_a_watched_file_loaded_again(cx: &mut TestAppContext) {
    let chips = [Chip::include("keep")];
    let mut log = Log::new("map.log", &lines_where(2_000, |index| index < 200));
    let mut ui = watched(Mode::Split, &log.path, &chips, cx).await;
    ui.mark_at(Pane::Upper, 101);
    ui.mark_at(Pane::Upper, 1_500);
    ui.assert_step_drawn(&[101, 1_500], "before");
    cut(&log.path, 0);
    ui.wait_until("the lines of the log", 0, |ui| ui.count_in(Pane::Upper))
        .await;
    ui.assert_step_drawn(&[], "cut to nothing");

    let passes = |index| (3_000..3_500).contains(&index);
    log.append(&String::from_utf8(lines_where(5_000, passes)).expect("text"));
    wait_until_shown(&mut ui, &log.path, &on(&chips)).await;
    ui.wait_in_step(&[], Some(&[span(3_000..3_500)]), "loaded again")
        .await;
    for pane in Pane::BOTH {
        ui.assert_ticks(pane, Mark, &[], "loaded again");
    }
    ui.assert_ticks(Pane::Upper, Pass, &[span(3_000..3_500)], "loaded again");
}

// AC-17

#[gpui_kit::test]
async fn ac17_ticks_follow_the_lines_that_come(cx: &mut TestAppContext) {
    let mut log = Log::new("keep.log", &keep_drop(2_000));
    let mut ui = watched(Mode::Split, &log.path, &[], cx).await;
    assert_follow(&mut ui, false, "a new window");
    ui.mark_at(Pane::Upper, 2_000);
    ui.assert_ticks(Pane::Upper, Mark, &[line(2_000)], "2,000 lines");
    let track = ui.track(Pane::Upper);
    let bottom = ui.tick(Pane::Upper, Mark).bounds.bottom();
    assert_near(bottom, track.bottom().into(), "the last line");

    let more: String = (2_000..4_000)
        .map(|index| format!("{}\n", keep_drop_line(index)))
        .collect();
    log.append(&more);
    wait_until_shown(&mut ui, &log.path, &[]).await;
    ui.assert_ticks(Pane::Upper, Mark, &[line(2_000)], "4,000 lines");
    let tick = ui.tick(Pane::Upper, Mark).bounds;
    let off = f32::from(tick.center().y - track.center().y);
    assert!(off.abs() <= 2.0, "{off} px from the middle of the track");
    assert_follow(&mut ui, false, "later");
}

// AC-18

/// A row without its dot, its strip and its colors.
#[derive(Clone, Debug, PartialEq)]
struct PlainRow {
    line: u64,
    top: Pixels,
    number: (String, Pixels),
    text: Vec<(u64, Pixels, String)>,
    selected: Option<Bounds<Pixels>>,
}

/// All of a frame but the ticks, the dots, the strips and the colors.
#[derive(Clone, Debug, PartialEq)]
struct Plain {
    bounds: Bounds<Pixels>,
    marks: Bounds<Pixels>,
    text: Bounds<Pixels>,
    track: Bounds<Pixels>,
    thumb: Option<Bounds<Pixels>>,
    bottom_track: Bounds<Pixels>,
    bottom_thumb: Option<Bounds<Pixels>>,
    rows: Vec<PlainRow>,
}

fn plain(ui: &mut Ui) -> Plain {
    let view = ui.view();
    ui.read(|_, cx| {
        let frame = view.read(cx).frame().expect("no frame yet");
        let row = |row: &skylog::log_view::Row| PlainRow {
            line: row.line,
            top: row.top,
            number: (row.number.text.to_string(), row.number.width()),
            text: row
                .text
                .iter()
                .map(|piece| (piece.column, piece.left, piece.text.text.to_string()))
                .collect(),
            selected: row.selected,
        };
        Plain {
            bounds: frame.bounds,
            marks: frame.marks,
            text: frame.text,
            track: frame.track,
            thumb: frame.thumb,
            bottom_track: frame.bottom_track,
            bottom_thumb: frame.bottom_thumb,
            rows: frame.rows.iter().map(row).collect(),
        }
    })
}

/// The upper pane at some places of a log of 3,000 lines.
fn plain_places(ui: &mut Ui) -> Vec<Plain> {
    [(0, 0), (700, 0), (1_500, 60), (2_990, 0)]
        .into_iter()
        .map(|(line, column)| {
            ui.scroll_in(Pane::Upper, line, 5.0);
            ui.scroll_column_in(Pane::Upper, column);
            let plain = plain(ui);
            assert!(plain.thumb.is_some(), "no thumb");
            assert!(plain.bottom_thumb.is_some(), "no thumb at the bottom");
            plain
        })
        .collect()
}

#[gpui_kit::test]
async fn ac18_marks_change_nothing_else(cx: &mut TestAppContext) {
    let (_dir, mut ui) = split_file("wide.log", &wide(3_000), 3_000, cx).await;
    let before = plain_places(&mut ui);
    ui.scroll_column_in(Pane::Upper, 0);
    for number in [1, 710, 1_505, 3_000] {
        ui.mark_at(Pane::Upper, number);
    }
    assert_eq!(ui.ticks(Pane::Upper, Mark).len(), 4, "the ticks");
    assert_eq!(plain_places(&mut ui), before, "with four marks");
    ui.wait_for_log_focus().await;
    ui.menu(MENU, CLEAR);
    ui.press("secondary-a");
    ui.press(TOGGLE_KEY);
    assert_eq!(ui.mark_count(), 3_000, "the marks");
    // Selects nothing in line 1, at the start of the log.
    ui.scroll_in(Pane::Upper, 0, 0.0);
    ui.scroll_column_in(Pane::Upper, 0);
    ui.click_text_in(Pane::Upper, 1, 0);
    assert_eq!(ui.selection(), None::<std::ops::Range<TextPosition>>);
    ui.tick(Pane::Upper, Mark);
    assert_eq!(plain_places(&mut ui), before, "with all lines marked");
}

/// Against a chip that no line passes, which has a lower pane too.
#[gpui_kit::test]
async fn ac18_lines_that_pass_change_nothing_else(cx: &mut TestAppContext) {
    let (_dir, mut ui) = split_file("wide.log", &wide(3_000), 3_000, cx).await;
    ui.add(&Chip::include("zzzz"));
    ui.wait_for_lower_count(0).await;
    ui.assert_ticks(Pane::Upper, Pass, &[], "no line passes");
    let before = plain_places(&mut ui);
    ui.double_click_chip(0);
    ui.enter("keep", false, false, Way::Enter);
    ui.wait_for_lower_count(1_000).await;
    let passing = runs((0..1_000).map(|n| n * 3));
    ui.assert_ticks(Pane::Upper, Pass, &passing, "every third passes");
    assert_eq!(plain_places(&mut ui), before, "with lines that pass");
}

// AC-19

#[gpui_kit::test]
async fn ac19_the_window_comes_to_rest(cx: &mut TestAppContext) {
    let bytes = lines_where(10_000, |index| index.is_multiple_of(100));
    let (_dir, mut ui) = split_file("map.log", &bytes, 10_000, cx).await;
    ui.mark_at(Pane::Upper, 5_001);
    ui.tick(Pane::Upper, Mark);
    ui.assert_draws_no_more("after a mark");

    ui.add(&Chip::include("keep"));
    ui.press("escape");
    ui.wait_for_log_focus().await;
    ui.wait_for_lower_count(100).await;
    let passing: Vec<_> = (0..100).map(|n| line(n * 100 + 1)).collect();
    ui.assert_ticks(Pane::Upper, Pass, &passing, "a chip");
    ui.assert_draws_no_more("after a chip has scanned");

    ui.press_margin(Pane::Upper, 5_001);
    ui.assert_ticks(Pane::Upper, Mark, &[], "taken away");
    ui.assert_draws_no_more("after a mark was taken away");
}
