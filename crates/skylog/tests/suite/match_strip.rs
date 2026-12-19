//! The strip at the left edge of the upper pane, which marks the lines that
//! pass. Spec M3-5, AC-21 to AC-25.
//!
//! Line numbers are those on screen, counted from 1.

use gpui_kit::{
    Bounds, Pixels, TestAppContext,
    component::{ActiveTheme as _, ThemeMode},
    px,
};
use skylog_core::source::{LineSource, SyntheticLog};

use crate::filter_ui::{Chip, Ui};
use crate::match_ui::{Colors as _, GUTTER_PADDING, STRIP_WIDTH, split_table};
use crate::scan_ui::{Mode, growing, stop_growing};
use crate::split_ui::{HIT_LINES, Pane, Split as _, endless, hit, hit_line};

/// A line far past what a scan of the generated log of `u64::MAX` lines
/// looks at in a test.
const FAR: u64 = 1_000_000_000_000_000;

/// Checks the strip of every row of the upper pane that has one: 3 px wide
/// at the left edge of the pane, as high as the row, left of the line
/// number without touching it. Gives the strips by line number.
#[track_caller]
fn assert_strips(ui: &mut Ui) -> Vec<(u64, Bounds<Pixels>)> {
    let view = ui.pane(Pane::Upper);
    ui.read(|_, cx| {
        let view = view.read(cx);
        let line_height = view.viewport().line_height;
        let frame = view.frame().expect("no frame yet");
        let near = |a: Pixels, b: f32| (f32::from(a) - b).abs() <= 1.0;
        frame
            .rows
            .iter()
            .filter_map(|row| {
                let strip = row.strip?;
                let number = crate::match_ui::number_of(row);
                let left = f32::from(frame.bounds.left());
                let top = f32::from(row.top);
                // A row partly outside the pane may have its strip cut.
                let whole = row.top >= frame.bounds.top()
                    && row.top + px(line_height) <= frame.bounds.bottom();
                assert!(
                    near(strip.left(), left)
                        && near(strip.right(), left + STRIP_WIDTH)
                        && (!whole
                            || near(strip.top(), top) && near(strip.bottom(), top + line_height)),
                    "the strip of line {number} is {strip:?}: the pane starts at {left}, the \
                     row at {top}, {line_height} px high"
                );
                let number_left = frame.text.left() - px(GUTTER_PADDING) - row.number.width();
                assert!(
                    strip.right() < number_left,
                    "the strip of line {number} ends at {:?}, its number starts at {number_left:?}",
                    strip.right()
                );
                Some((number, strip))
            })
            .collect()
    })
}

// AC-21

#[gpui_kit::test]
async fn ac21_the_example(cx: &mut TestAppContext) {
    let (_dir, mut ui) = split_table(cx).await;
    ui.add(&Chip::include("error"));
    ui.add(&Chip::exclude("disk"));
    ui.wait_for_lower_count(1).await;
    assert_eq!(ui.numbers_in(Pane::Upper), [1, 2, 3, 4, 5, 6]);
    assert_eq!(ui.striped_in(Pane::Upper), [4], "the rows with a strip");
    assert_eq!(assert_strips(&mut ui).len(), 1);
}

#[gpui_kit::test]
async fn ac21_two_lines_in_a_row_touch(cx: &mut TestAppContext) {
    let (_dir, mut ui) = split_table(cx).await;
    ui.add(&Chip::include("error"));
    ui.wait_for_lower_count(3).await;
    assert_eq!(
        ui.striped_in(Pane::Upper),
        [2, 4, 5],
        "the rows with a strip"
    );
    let strips = assert_strips(&mut ui);
    let (_, four) = strips[1];
    let (_, five) = strips[2];
    assert!(
        (f32::from(four.bottom()) - f32::from(five.top())).abs() <= 1.0,
        "the strips of lines 4 and 5 do not touch: {four:?} and {five:?}"
    );
}

#[gpui_kit::test]
async fn ac21_rows_with_a_strip_are_those_of_the_lower_pane(cx: &mut TestAppContext) {
    let (_dir, mut ui) = hit(cx).await;
    let mut striped = 0;
    for line in [0, 990, 4_995, 50_000, HIT_LINES - 3] {
        ui.scroll_in(Pane::Upper, line, 0.0);
        let numbers = ui.numbers_in(Pane::Upper);
        let expected: Vec<u64> = numbers
            .iter()
            .copied()
            .filter(|number| hit_line(number - 1).starts_with("hit"))
            .collect();
        assert_eq!(ui.striped_in(Pane::Upper), expected, "at line {line}");
        assert_eq!(assert_strips(&mut ui).len(), expected.len());
        striped += expected.len();
    }
    assert!(striped >= 4, "only {striped} rows with a strip");
}

// AC-22

#[gpui_kit::test]
async fn ac22_strips_come_only_with_the_lines_of_the_lower_pane(cx: &mut TestAppContext) {
    let mut ui = endless(100, cx).await;
    let log = SyntheticLog::new(u64::MAX);
    let info = |number: u64| {
        log.line(number - 1)
            .expect("a generated line")
            .contains("INFO")
    };
    ui.scroll_in(Pane::Upper, 0, 0.0);
    let numbers = ui.numbers_in(Pane::Upper);
    let expected: Vec<u64> = numbers.iter().copied().filter(|n| info(*n)).collect();
    assert!(!expected.is_empty(), "no line on screen has INFO");
    assert_eq!(ui.striped_in(Pane::Upper), expected, "at the start");

    ui.scroll_in(Pane::Upper, FAR, 0.0);
    let numbers = ui.numbers_in(Pane::Upper);
    assert!(
        numbers.iter().any(|n| info(*n)),
        "no line on screen has INFO"
    );
    assert_eq!(
        ui.striped_in(Pane::Upper),
        Vec::<u64>::new(),
        "far past the scan"
    );
    assert!(
        ui.any_highlight_in(Pane::Upper),
        "far past the scan the lines are colored"
    );
    ui.close();
}

#[gpui_kit::test]
async fn ac22_no_strip_after_the_stop(cx: &mut TestAppContext) {
    let mut ui = growing(Mode::Split, cx).await;
    let found = stop_growing(&mut ui).await;
    ui.wait_for_lower_count(found).await;
    // Every line passes, up to where the scan stopped.
    let first = found.saturating_sub(5);
    ui.scroll_in(Pane::Upper, first, 0.0);
    let numbers = ui.numbers_in(Pane::Upper);
    assert!(
        numbers.first() == Some(&(first + 1)) && numbers.len() > 10,
        "the rows {numbers:?}"
    );
    let expected: Vec<u64> = numbers.iter().copied().filter(|n| *n <= found).collect();
    assert_eq!(ui.striped_in(Pane::Upper), expected, "after {found} lines");
    for frame in 0..10 {
        ui.idle(1).await;
        assert_eq!(
            ui.striped_in(Pane::Upper),
            expected,
            "frame {frame} after the stop"
        );
    }
    ui.scroll_in(Pane::Upper, found + 100_000, 0.0);
    assert_eq!(
        ui.striped_in(Pane::Upper),
        Vec::<u64>::new(),
        "past the stop"
    );
    ui.close();
}

// AC-23

#[gpui_kit::test]
async fn ac23_no_strip_in_the_lower_pane_in_place_or_without_chips(cx: &mut TestAppContext) {
    let (_dir, mut ui) = split_table(cx).await;
    assert_eq!(ui.striped_in(Pane::Upper), Vec::<u64>::new(), "no chips");
    ui.add(&Chip::include("error"));
    ui.add(&Chip::exclude("disk"));
    ui.wait_for_lower_count(1).await;
    assert_eq!(ui.striped_in(Pane::Upper), [4], "split");
    assert_eq!(
        ui.striped_in(Pane::Lower),
        Vec::<u64>::new(),
        "the lower pane"
    );

    ui.switch();
    assert!(ui.is_in_place(), "Cmd-Option-S did not switch to in place");
    ui.wait_for_shown(&[4]).await;
    assert_eq!(ui.striped_in(Pane::Upper), Vec::<u64>::new(), "in place");

    ui.switch();
    assert!(!ui.is_in_place(), "Cmd-Option-S did not split");
    ui.wait_for_lower_count(1).await;
    assert_eq!(ui.striped_in(Pane::Upper), [4], "split again");
    assert_eq!(
        ui.striped_in(Pane::Lower),
        Vec::<u64>::new(),
        "the lower pane again"
    );

    ui.click_chip(0);
    ui.click_chip(1);
    assert!(!ui.has_lower(), "a lower pane without a chip on");
    assert_eq!(
        ui.striped_in(Pane::Upper),
        Vec::<u64>::new(),
        "both chips off"
    );
    ui.click_chip(0);
    ui.wait_for_lower_count(3).await;
    assert_eq!(ui.striped_in(Pane::Upper), [2, 4, 5], "error on again");
    ui.remove_all();
    assert_eq!(
        ui.striped_in(Pane::Upper),
        Vec::<u64>::new(),
        "chips removed"
    );
}

#[gpui_kit::test]
async fn ac23_in_place_from_the_start(cx: &mut TestAppContext) {
    let (_dir, mut ui) = Ui::table(cx).await;
    ui.add(&Chip::include("error"));
    ui.wait_for_shown(&[2, 4, 5]).await;
    assert_eq!(ui.striped_in(Pane::Upper), Vec::<u64>::new(), "in place");
}

// AC-24

#[gpui_kit::test]
async fn ac24_strips_move_nothing(cx: &mut TestAppContext) {
    let (_dir, mut ui) = split_table(cx).await;
    let drawn = |ui: &mut Ui, pane: Pane| {
        let view = ui.pane(pane);
        ui.read(|_, cx| {
            let frame = view.read(cx).frame().expect("no frame yet");
            (
                frame.text.left(),
                frame
                    .rows
                    .iter()
                    .map(|row| {
                        (
                            row.number.text.to_string(),
                            row.number.width(),
                            row.text
                                .iter()
                                .map(|piece| (piece.left, piece.text.text.to_string()))
                                .collect::<Vec<_>>(),
                        )
                    })
                    .collect::<Vec<_>>(),
            )
        })
    };
    let before = drawn(&mut ui, Pane::Upper);
    ui.add(&Chip::include("error"));
    ui.wait_for_lower_count(3).await;
    assert_eq!(ui.striped_in(Pane::Upper), [2, 4, 5]);
    assert_eq!(drawn(&mut ui, Pane::Upper), before, "the upper pane");
    let (lower_left, lower_rows) = drawn(&mut ui, Pane::Lower);
    assert_eq!(lower_left, before.0, "the text of the lower pane");
    let kept: Vec<_> = before
        .1
        .iter()
        .filter(|(number, _, _)| ["2", "4", "5"].contains(&number.trim()))
        .map(|(number, width, pieces)| {
            let pieces: Vec<_> = pieces.iter().map(|(_, text)| text.clone()).collect();
            (number.clone(), *width, pieces)
        })
        .collect();
    let lower: Vec<_> = lower_rows
        .iter()
        .map(|(number, width, pieces)| {
            let pieces: Vec<_> = pieces.iter().map(|(_, text)| text.clone()).collect();
            (number.clone(), *width, pieces)
        })
        .collect();
    assert_eq!(lower, kept, "the numbers and texts of the lower pane");
    for (number, _, pieces) in &lower_rows {
        if let Some((left, _)) = pieces.first() {
            assert_eq!(
                *left, lower_left,
                "the text of line {number} in the lower pane"
            );
        }
    }
}

// AC-25

#[gpui_kit::test]
async fn ac25_the_color_of_the_strips_is_primary(cx: &mut TestAppContext) {
    let (_dir, mut ui) = split_table(cx).await;
    ui.add(&Chip::include("error"));
    ui.wait_for_lower_count(3).await;
    let view = ui.pane(Pane::Upper);
    for mode in [ThemeMode::Light, ThemeMode::Dark, ThemeMode::Light] {
        ui.set_theme(mode);
        let (color, primary) = ui.read(|_, cx| {
            (
                view.read(cx).frame().expect("no frame yet").strip_color,
                cx.theme().primary,
            )
        });
        assert_eq!(color, primary, "{mode:?}");
        assert_eq!(ui.striped_in(Pane::Upper), [2, 4, 5], "{mode:?}");
    }
}
