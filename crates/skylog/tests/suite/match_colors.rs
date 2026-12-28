//! What chips color in the log, in every pane. Spec M3-5, AC-7 to AC-14,
//! AC-16 to AC-20.
//!
//! Most tests use the file of the table of AC-10 of spec M3-2. Line numbers
//! are those on screen, counted from 1. Chip `n` is the `n`-th chip of the
//! bar, counted from 0.

use std::fs;

use gpui_kit::{TestAppContext, component::ThemeMode};
use skylog_core::source::{LineSource, SyntheticLog};

use crate::filter_ui::{
    Chip, TABLE, Ui, Way, count_of, cut, generated, is_final, keep_drop, keep_drop_line, lines_file,
};
use crate::match_ui::{
    Colors as _, by_chip, expected_rows, painted, pattern_of, split_table, visible_columns,
};
use crate::scan_ui::{Mode, Scans as _, endless, is_stopped};
use crate::split_ui::{Pane, Split as _, split, split_file};

/// A line far past what a scan of the generated log of `u64::MAX` lines
/// looks at in a test.
const FAR: u64 = 1_000_000_000_000_000;

fn generated_line(number: u64) -> Option<String> {
    SyntheticLog::new(u64::MAX).line(number.checked_sub(1)?)
}

// AC-7

#[gpui_kit::test]
async fn ac7_the_example_column_by_column(cx: &mut TestAppContext) {
    let (_dir, mut ui) = split_table(cx).await;
    ui.add(&Chip::include("error"));
    assert_eq!(ui.numbers_in(Pane::Upper), [1, 2, 3, 4, 5, 6]);
    ui.assert_colored(
        Pane::Upper,
        &[(2, &[(0..5, 0)]), (4, &[(10..15, 0)]), (5, &[(5..10, 0)])],
        "include error",
    );
    ui.wait_for_lower_count(3).await;
    ui.assert_colored(
        Pane::Upper,
        &[(2, &[(0..5, 0)]), (4, &[(10..15, 0)]), (5, &[(5..10, 0)])],
        "include error, after the scan",
    );
}

#[gpui_kit::test]
async fn ac7_the_color_is_that_of_the_chip(cx: &mut TestAppContext) {
    let (_dir, mut ui) = split_table(cx).await;
    ui.add(&Chip::include("error"));
    let chip = ui.chip_color(0).expect("the chip has no color");
    let painted = ui.painted_in(Pane::Upper);
    let colors: Vec<_> = painted
        .iter()
        .flat_map(|(_, runs)| runs.iter().map(|(_, color)| *color))
        .collect();
    assert_eq!(colors.len(), 3, "the colored runs: {painted:?}");
    for color in colors {
        assert_eq!(
            (color.h, color.s, color.l),
            (chip.h, chip.s, chip.l),
            "hue, saturation and lightness"
        );
        assert!(color.a > 0.0 && color.a < 1.0, "the opacity of {color:?}");
    }
}

#[gpui_kit::test]
async fn ac7_two_chips_two_colors_the_same_opacity(cx: &mut TestAppContext) {
    let (_dir, mut ui) = split_table(cx).await;
    ui.add(&Chip::include("error"));
    ui.add(&Chip::include("disk"));
    ui.assert_colored(
        Pane::Upper,
        &[
            (2, &[(0..5, 0), (6..10, 1)]),
            (4, &[(10..15, 0)]),
            (5, &[(5..10, 0), (11..15, 1)]),
        ],
        "include error and include disk",
    );
    let painted = ui.painted_in(Pane::Upper);
    let (_, line_2) = painted
        .iter()
        .find(|(number, _)| *number == 2)
        .expect("line 2 is drawn");
    let (first, second) = (line_2[0].1, line_2[1].1);
    assert!(
        (first.h, first.s, first.l) != (second.h, second.s, second.l),
        "both chips color in {first:?}"
    );
    assert_eq!(first.a, second.a, "the opacity of the two chips");
}

// AC-8

#[gpui_kit::test]
async fn ac8_the_lower_pane(cx: &mut TestAppContext) {
    let (_dir, mut ui) = split_table(cx).await;
    ui.add(&Chip::include("error"));
    ui.wait_for_lower_count(3).await;
    assert_eq!(ui.numbers_in(Pane::Lower), [2, 4, 5]);
    ui.assert_colored(
        Pane::Lower,
        &[(2, &[(0..5, 0)]), (4, &[(10..15, 0)]), (5, &[(5..10, 0)])],
        "include error",
    );
}

#[gpui_kit::test]
async fn ac8_in_place(cx: &mut TestAppContext) {
    let (_dir, mut ui) = Ui::table(cx).await;
    ui.add(&Chip::include("error"));
    ui.wait_for_shown(&[2, 4, 5]).await;
    ui.assert_colored(
        Pane::Upper,
        &[(2, &[(0..5, 0)]), (4, &[(10..15, 0)]), (5, &[(5..10, 0)])],
        "include error, in place",
    );
}

#[gpui_kit::test]
async fn ac8_the_upper_pane_colors_lines_that_do_not_pass(cx: &mut TestAppContext) {
    let (_dir, mut ui) = split_table(cx).await;
    ui.add(&Chip::exclude("error"));
    ui.wait_for_lower_count(3).await;
    assert_eq!(ui.numbers_in(Pane::Lower), [1, 3, 6]);
    ui.assert_colored(
        Pane::Upper,
        &[(2, &[(0..5, 0)]), (4, &[(10..15, 0)]), (5, &[(5..10, 0)])],
        "exclude error, upper pane",
    );
    ui.assert_colored(Pane::Lower, &[], "exclude error, lower pane");
}

// AC-9

#[gpui_kit::test]
async fn ac9_an_include_and_an_exclude_split(cx: &mut TestAppContext) {
    let (_dir, mut ui) = split_table(cx).await;
    ui.add(&Chip::include("error"));
    ui.add(&Chip::exclude("disk"));
    ui.wait_for_lower_count(1).await;
    ui.assert_colored(
        Pane::Upper,
        &[
            (2, &[(0..5, 0), (6..10, 1)]),
            (4, &[(10..15, 0)]),
            (5, &[(5..10, 0), (11..15, 1)]),
        ],
        "upper pane",
    );
    assert_eq!(ui.numbers_in(Pane::Lower), [4]);
    ui.assert_colored(Pane::Lower, &[(4, &[(10..15, 0)])], "lower pane");
}

#[gpui_kit::test]
async fn ac9_in_place(cx: &mut TestAppContext) {
    let (_dir, mut ui) = Ui::table(cx).await;
    ui.add(&Chip::include("error"));
    ui.add(&Chip::exclude("disk"));
    ui.wait_for_shown(&[4]).await;
    ui.assert_colored(Pane::Upper, &[(4, &[(10..15, 0)])], "in place");
}

// AC-10

#[gpui_kit::test]
async fn ac10_the_later_chip_lies_over_the_earlier(cx: &mut TestAppContext) {
    let (_dir, mut ui) = split_table(cx).await;
    ui.add(&Chip::include("error"));
    ui.add(&Chip::include("or d"));
    ui.assert_colored(
        Pane::Upper,
        &[
            (2, &[(0..3, 0), (3..7, 1)]),
            (4, &[(10..15, 0)]),
            (5, &[(5..8, 0), (8..12, 1)]),
        ],
        "error, then or d",
    );
    ui.wait_for_lower_count(3).await;
    ui.assert_colored(
        Pane::Lower,
        &[
            (2, &[(0..3, 0), (3..7, 1)]),
            (4, &[(10..15, 0)]),
            (5, &[(5..8, 0), (8..12, 1)]),
        ],
        "error, then or d, lower pane",
    );
}

#[gpui_kit::test]
async fn ac10_the_same_chips_in_the_other_order(cx: &mut TestAppContext) {
    let (_dir, mut ui) = split_table(cx).await;
    ui.add(&Chip::include("or d"));
    ui.add(&Chip::include("error"));
    ui.assert_colored(
        Pane::Upper,
        &[
            (2, &[(0..5, 1), (5..7, 0)]),
            (4, &[(10..15, 1)]),
            (5, &[(5..10, 1), (10..12, 0)]),
        ],
        "or d, then error",
    );
}

// AC-11

#[gpui_kit::test]
async fn ac11_the_first_frame_colors_lines_not_looked_at(cx: &mut TestAppContext) {
    let mut ui = split(generated(u64::MAX), cx).await;
    ui.wait_for_lines(1).await;
    ui.scroll_in(Pane::Upper, FAR, 0.0);
    ui.focus_field();
    ui.type_text("INFO");
    ui.press("enter");
    // The frame that Enter drew, without another one.
    let view = ui.view();
    let chips = [Chip::include("INFO")];
    let patterns = [pattern_of(&chips[0])];
    let (expected, painted) = ui.cx.read(|cx| {
        let view = view.read(cx);
        (
            expected_rows(view, &patterns, generated_line),
            painted(view),
        )
    });
    assert!(
        painted.iter().all(|(number, _)| *number > FAR),
        "the upper pane moved"
    );
    assert!(!expected.is_empty(), "no line on screen has INFO");
    let colors = ui.chip_colors();
    assert_eq!(by_chip(&painted, &colors), expected, "the first frame");
    ui.close();
}

#[gpui_kit::test]
async fn ac11_lines_far_past_the_scan(cx: &mut TestAppContext) {
    let mut ui = endless(Mode::Split, cx).await;
    for line in [FAR, u64::MAX - 100] {
        ui.scroll_in(Pane::Upper, line, 0.0);
        let colored = ui.assert_rows_follow(
            Pane::Upper,
            &[Chip::include("INFO")],
            generated_line,
            &format!("at line {line}"),
        );
        assert!(colored > 0, "no row is colored at line {line}");
    }
    ui.close();
}

#[gpui_kit::test]
async fn ac11_a_stopped_chip(cx: &mut TestAppContext) {
    let mut ui = endless(Mode::Split, cx).await;
    ui.wait_for_count_above(0, 20).await;
    ui.stop_key();
    let count = ui.count_text(0);
    assert!(is_stopped(&count), "the chip is not stopped: {count:?}");
    ui.wait_for_lower_count(count_of(&count)).await;
    for line in [0, FAR] {
        ui.scroll_in(Pane::Upper, line, 0.0);
        let colored = ui.assert_rows_follow(
            Pane::Upper,
            &[Chip::include("INFO")],
            generated_line,
            &format!("stopped, at line {line}"),
        );
        assert!(colored > 0, "no row is colored at line {line}");
    }
    ui.scroll_in(Pane::Lower, 0, 0.0);
    let colored = ui.assert_rows_follow(
        Pane::Lower,
        &[Chip::include("INFO")],
        generated_line,
        "stopped, lower pane",
    );
    assert!(colored > 0, "no row is colored in the lower pane");
    ui.close();
}

#[gpui_kit::test]
async fn ac11_a_chip_that_shows_incomplete(cx: &mut TestAppContext) {
    let lines = 300_000;
    let (dir, mut ui) = split_file("keep.log", &keep_drop(lines), lines, cx).await;
    let path = dir.path().join("keep.log");
    let len = fs::metadata(&path).unwrap().len();
    cut(&path, len / 2);
    ui.add(&Chip::include("keep"));
    ui.wait_for_chip(0, is_final).await;
    let count = ui.count_text(0);
    assert!(count.ends_with(" (incomplete)"), "the number {count:?}");
    ui.scroll_in(Pane::Upper, 0, 0.0);
    let colored = ui.assert_rows_follow(
        Pane::Upper,
        &[Chip::include("keep")],
        |number| Some(keep_drop_line(number - 1)),
        "incomplete",
    );
    assert!(colored > 0, "no row is colored");
}

// AC-12

#[gpui_kit::test]
async fn ac12_a_chip_that_is_off_colors_nothing(cx: &mut TestAppContext) {
    let (_dir, mut ui) = split_table(cx).await;
    assert!(!ui.any_highlight_in(Pane::Upper), "without chips");
    ui.add(&Chip::include("error"));
    ui.add(&Chip::include("disk"));
    ui.click_chip(1);
    assert!(!ui.chip(1).on, "chip 1 is on");
    ui.assert_colored(
        Pane::Upper,
        &[(2, &[(0..5, 0)]), (4, &[(10..15, 0)]), (5, &[(5..10, 0)])],
        "disk off",
    );
    ui.wait_for_lower_count(3).await;
    ui.assert_colored(
        Pane::Lower,
        &[(2, &[(0..5, 0)]), (4, &[(10..15, 0)]), (5, &[(5..10, 0)])],
        "disk off, lower pane",
    );
    ui.click_chip(0);
    assert!(!ui.chip(0).on, "chip 0 is on");
    assert!(!ui.has_lower(), "a lower pane without a chip on");
    assert!(!ui.any_highlight_in(Pane::Upper), "both off");
}

#[gpui_kit::test]
async fn ac12_in_place(cx: &mut TestAppContext) {
    let (_dir, mut ui) = Ui::table(cx).await;
    ui.add(&Chip::include("error"));
    ui.add(&Chip::include("disk"));
    ui.click_chip(0);
    ui.wait_for_shown(&[2, 5]).await;
    ui.assert_colored(
        Pane::Upper,
        &[(2, &[(6..10, 1)]), (5, &[(11..15, 1)])],
        "error off, in place",
    );
    ui.click_chip(1);
    ui.wait_for_shown(&[1, 2, 3, 4, 5, 6]).await;
    assert!(!ui.any_highlight_in(Pane::Upper), "both off, in place");
}

// AC-13

#[gpui_kit::test]
async fn ac13_added_switched_and_removed(cx: &mut TestAppContext) {
    let (_dir, mut ui) = split_table(cx).await;
    ui.add(&Chip::include("disk"));
    ui.assert_colored(
        Pane::Upper,
        &[(2, &[(6..10, 0)]), (5, &[(11..15, 0)])],
        "added",
    );
    ui.click_chip(0);
    assert!(!ui.any_highlight_in(Pane::Upper), "switched off");
    ui.click_chip(0);
    ui.assert_colored(
        Pane::Upper,
        &[(2, &[(6..10, 0)]), (5, &[(11..15, 0)])],
        "switched on",
    );
    ui.add(&Chip::include("idle"));
    ui.assert_colored(
        Pane::Upper,
        &[(2, &[(6..10, 0)]), (5, &[(11..15, 0)]), (6, &[(6..10, 1)])],
        "a second chip added",
    );
    ui.remove_chip(0);
    ui.assert_colored(Pane::Upper, &[(6, &[(6..10, 0)])], "the first removed");
    ui.remove_chip(0);
    assert!(!ui.any_highlight_in(Pane::Upper), "both removed");
}

#[gpui_kit::test]
async fn ac13_a_changed_chip_keeps_its_color(cx: &mut TestAppContext) {
    let (_dir, mut ui) = split_table(cx).await;
    ui.add(&Chip::include("error"));
    ui.assert_colored(
        Pane::Upper,
        &[(2, &[(0..5, 0)]), (4, &[(10..15, 0)]), (5, &[(5..10, 0)])],
        "before the change",
    );
    let before = ui
        .painted_in(Pane::Upper)
        .into_iter()
        .find(|(number, _)| *number == 2)
        .expect("line 2 is drawn")
        .1[0]
        .1;
    ui.double_click_chip(0);
    ui.enter("disk", false, false, Way::Enter);
    assert_eq!(ui.chip(0).label, Chip::include("disk").label());
    ui.assert_colored(
        Pane::Upper,
        &[(2, &[(6..10, 0)]), (5, &[(11..15, 0)])],
        "after the change",
    );
    let painted = ui.painted_in(Pane::Upper);
    let (_, line_2) = painted
        .iter()
        .find(|(number, _)| *number == 2)
        .expect("line 2 is drawn");
    assert_eq!(line_2[0].1, before, "the color after the change");
}

#[gpui_kit::test]
async fn ac13_another_file(cx: &mut TestAppContext) {
    let (dir, mut ui) = split_table(cx).await;
    let second = lines_file(
        &dir,
        "second.log",
        &["ok", "error one", "idle two", "the error three"],
    );
    ui.add(&Chip::include("error"));
    ui.wait_for_lower_count(3).await;
    ui.choose(&second);
    ui.wait_for_status("2 of 4 lines").await;
    ui.assert_colored(
        Pane::Upper,
        &[(2, &[(0..5, 0)]), (4, &[(4..9, 0)])],
        "the other file",
    );
    ui.wait_for_lower_count(2).await;
    ui.assert_colored(
        Pane::Lower,
        &[(2, &[(0..5, 0)]), (4, &[(4..9, 0)])],
        "the other file, lower pane",
    );
}

// AC-14

/// Number, and text and left edge of each piece, of each row of `pane`.
type Drawn = Vec<(String, Vec<(String, f32)>)>;

fn drawn_rows(ui: &mut Ui, pane: Pane) -> Drawn {
    let view = ui.pane(pane);
    ui.read(|_, cx| {
        view.read(cx)
            .frame()
            .expect("no frame yet")
            .rows
            .iter()
            .map(|row| {
                (
                    row.number.text.to_string(),
                    row.text
                        .iter()
                        .map(|piece| (piece.text.text.to_string(), f32::from(piece.left)))
                        .collect(),
                )
            })
            .collect()
    })
}

#[gpui_kit::test]
async fn ac14_colors_change_nothing_else_in_a_row(cx: &mut TestAppContext) {
    let mut ui = split(generated(1_000), cx).await;
    ui.wait_for_lines(1_000).await;
    let positions = [0, 300, 600];
    let mut before = Vec::new();
    for line in positions {
        ui.scroll_in(Pane::Upper, line, 0.0);
        before.push(drawn_rows(&mut ui, Pane::Upper));
    }
    ui.add(&Chip::include("info"));
    ui.add(&Chip::include(r"worker-\d+").regex());
    ui.add(&Chip::exclude("took"));
    ui.press("escape");
    for (line, before) in positions.into_iter().zip(before) {
        ui.scroll_in(Pane::Upper, line, 0.0);
        assert!(
            ui.any_highlight_in(Pane::Upper),
            "nothing colored at {line}"
        );
        // The upper pane is lower now: it shows the first of its rows.
        let after = drawn_rows(&mut ui, Pane::Upper);
        assert!(after.len() > 3, "only {} rows at {line}", after.len());
        assert_eq!(after[..], before[..after.len()], "at line {line}");
    }
}

// AC-16

#[gpui_kit::test]
async fn ac16_a_selection_over_a_colored_word(cx: &mut TestAppContext) {
    let (_dir, mut ui) = split_table(cx).await;
    ui.double_click_in(Pane::Upper, 5, 6);
    let selection = ui.selection_in(Pane::Upper);
    assert!(selection.is_some(), "nothing selected");
    let view = ui.pane(Pane::Upper);
    let selected = |ui: &mut Ui| {
        ui.read(|_, cx| {
            view.read(cx)
                .frame()
                .expect("no frame yet")
                .rows
                .iter()
                .map(|row| {
                    // The pane moves down when the bar grows.
                    let selected = row.selected.map(|bounds| {
                        (
                            bounds.left(),
                            bounds.right(),
                            bounds.top() - row.top,
                            bounds.bottom() - row.top,
                        )
                    });
                    (row.line, selected)
                })
                .collect::<Vec<_>>()
        })
    };
    let without = selected(&mut ui);
    assert!(
        without
            .iter()
            .any(|(line, bounds)| *line == 4 && bounds.is_some()),
        "line 5 has no selection color"
    );
    ui.add(&Chip::include("error"));
    assert_eq!(ui.selection_in(Pane::Upper), selection, "the selection");
    assert_eq!(selected(&mut ui), without, "Row::selected with the chip");
    ui.assert_colored(
        Pane::Upper,
        &[(2, &[(0..5, 0)]), (4, &[(10..15, 0)]), (5, &[(5..10, 0)])],
        "under the selection",
    );
}

#[gpui_kit::test]
async fn ac16_copying_gives_the_same_text(cx: &mut TestAppContext) {
    let (_dir, mut ui) = split_table(cx).await;
    ui.click_text_in(Pane::Upper, 1, 0);
    ui.press("secondary-a");
    let without = ui.copy_with(|ui| ui.press("secondary-c")).await;
    assert_eq!(without, TABLE.join("\n"), "without chips");
    ui.add(&Chip::include("error"));
    ui.add(&Chip::exclude("a"));
    ui.press("escape");
    ui.wait_for_focus(Pane::Upper).await;
    ui.press("secondary-a");
    assert!(ui.any_highlight_in(Pane::Upper), "nothing colored");
    let with = ui.copy_with(|ui| ui.press("secondary-c")).await;
    assert_eq!(with, without, "with chips");
}

// AC-17

/// One line of 2,000,000 columns: `start `, then `x`, with `needle` at
/// column 1,000,020.
fn long_line() -> Vec<u8> {
    let mut line = vec![b'x'; 2_000_000];
    line[..6].copy_from_slice(b"start ");
    line[1_000_020..1_000_026].copy_from_slice(b"needle");
    line.push(b'\n');
    line
}

#[gpui_kit::test]
async fn ac17_a_line_of_two_million_columns(cx: &mut TestAppContext) {
    let (_dir, mut ui) = split_file("long.log", &long_line(), 1, cx).await;
    ui.add(&Chip::include("needle"));
    ui.add(&Chip::include("^start x+").regex());
    ui.press("escape");
    ui.wait_for_lower_count(1).await;
    for pane in Pane::BOTH {
        ui.scroll_column_in(pane, 0);
        let view = ui.pane(pane);
        let visible = ui.read(|_, cx| visible_columns(view.read(cx)));
        assert!(visible.end > 30, "only {visible:?} on screen");
        ui.assert_colored(pane, &[(1, &[(visible.clone(), 1)])], "at column 0");

        ui.scroll_column_in(pane, 1_000_000);
        assert_eq!(
            ui.column_in(pane).column,
            1_000_000,
            "{pane:?}: not scrolled"
        );
        ui.assert_colored(
            pane,
            &[(1, &[(1_000_020..1_000_026, 0)])],
            "at column 1,000,000",
        );
    }
}

// AC-18

/// Lines of the file of AC-18: about 18 MB, more than the first chunks of
/// a `FileLog`, so that lines near its end are read only when drawn.
const CUT_LINES: u64 = 1_500_000;

#[gpui_kit::test]
async fn ac18_lines_after_a_cut(cx: &mut TestAppContext) {
    let bytes = keep_drop(CUT_LINES);
    assert!(bytes.len() <= 20_000_000, "{} bytes", bytes.len());
    let (dir, mut ui) = split_file("keep.log", &bytes, CUT_LINES, cx).await;
    let path = dir.path().join("keep.log");
    let len = fs::metadata(&path).unwrap().len();
    cut(&path, len / 2);
    ui.add(&Chip::include("keep"));
    ui.wait_for_chip(0, is_final).await;
    for line in [1_400_000, CUT_LINES] {
        ui.scroll_in(Pane::Upper, line, 0.0);
        let view = ui.pane(Pane::Upper);
        let (unread, colored) = ui.read(|_, cx| {
            let frame = view.read(cx).frame().expect("no frame yet");
            let unread: Vec<_> = frame
                .rows
                .iter()
                .filter(|row| row.text.is_empty())
                .collect();
            (
                unread.len(),
                unread
                    .iter()
                    .filter(|row| !row.highlights.is_empty())
                    .map(|row| row.line)
                    .collect::<Vec<_>>(),
            )
        });
        assert!(
            unread > 3,
            "at line {line}: only {unread} rows cannot be read"
        );
        assert_eq!(
            colored,
            Vec::<u64>::new(),
            "at line {line}: colored rows without text"
        );
    }
    ui.scroll_in(Pane::Upper, 0, 0.0);
    assert!(ui.any_highlight_in(Pane::Upper), "no color before the cut");
}

// AC-19

#[gpui_kit::test]
async fn ac19_a_generated_log(cx: &mut TestAppContext) {
    let lines = 1_000;
    let mut ui = split(generated(lines), cx).await;
    ui.wait_for_lines(lines).await;
    let chips = [Chip::include("info"), Chip::include(r"user=\d+").regex()];
    for chip in &chips {
        ui.add(chip);
    }
    ui.press("escape");
    let log = SyntheticLog::new(lines);
    let line = |number: u64| log.line(number.checked_sub(1)?);
    let mut seen = 0;
    let mut colored = 0;
    while seen < lines {
        ui.scroll_in(Pane::Upper, seen, 0.0);
        colored += ui.assert_rows_follow(Pane::Upper, &chips, line, &format!("at line {seen}"));
        let numbers = ui.numbers_in(Pane::Upper);
        let last = *numbers.last().expect("no rows");
        assert!(last > seen, "the pane did not scroll to {seen}");
        seen = last - 1;
        if last == lines {
            break;
        }
    }
    assert!(colored > 300, "only {colored} rows colored");
}

#[gpui_kit::test]
async fn ac19_in_place(cx: &mut TestAppContext) {
    let lines = 1_000;
    let mut ui = Ui::start(generated(lines), cx).await;
    ui.wait_for_lines(lines).await;
    let chips = [Chip::include("info")];
    ui.add(&chips[0]);
    let log = SyntheticLog::new(lines);
    let shown = (0..lines)
        .filter(|&index| log.line(index).unwrap().contains("INFO"))
        .count() as u64;
    ui.wait_for_line_count(shown).await;
    assert!(ui.rows().len() > 10, "only {} rows drawn", ui.rows().len());
    let colored = ui.assert_rows_follow(
        Pane::Upper,
        &chips,
        |number| log.line(number.checked_sub(1)?),
        "in place",
    );
    assert!(colored > 10, "only {colored} rows colored");
}

// AC-20

#[gpui_kit::test]
async fn ac20_light_and_dark(cx: &mut TestAppContext) {
    let (_dir, mut ui) = split_table(cx).await;
    ui.add(&Chip::include("error"));
    ui.add(&Chip::include("disk"));
    ui.wait_for_lower_count(3).await;
    let expected = [
        (2, &[(0..5, 0), (6..10, 1)][..]),
        (4, &[(10..15, 0)][..]),
        (5, &[(5..10, 0), (11..15, 1)][..]),
    ];
    let before = ui.painted_in(Pane::Upper);
    for mode in [ThemeMode::Dark, ThemeMode::Light, ThemeMode::Dark] {
        ui.set_theme(mode);
        ui.assert_colored(Pane::Upper, &expected, &format!("{mode:?}"));
        ui.assert_colored(
            Pane::Lower,
            &[
                (4, &[(10..15, 0)]),
                (5, &[(5..10, 0), (11..15, 1)]),
                (2, &[(0..5, 0), (6..10, 1)]),
            ],
            &format!("{mode:?}, lower pane"),
        );
        assert_eq!(ui.painted_in(Pane::Upper), before, "{mode:?}");
    }
}

#[gpui_kit::test]
async fn ac20_in_place(cx: &mut TestAppContext) {
    let (_dir, mut ui) = Ui::table(cx).await;
    ui.add(&Chip::include("error"));
    ui.wait_for_shown(&[2, 4, 5]).await;
    let before = ui.painted_in(Pane::Upper);
    for mode in [ThemeMode::Dark, ThemeMode::Light] {
        ui.set_theme(mode);
        assert_eq!(ui.painted_in(Pane::Upper), before, "{mode:?}");
    }
}
