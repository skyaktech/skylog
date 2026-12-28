//! Which lines the chips show, where the log is after they changed, scans
//! that run, other logs, and Cmd-L. Spec M3-2, AC-10 to AC-14 and AC-29 to
//! AC-41.
//!
//! Most tests use a file of 1,000 lines `keep N` and `drop N`: every third
//! line, from the first, is kept by the chip `keep`. Line numbers are those
//! on screen, counted from 1.

use std::{fs, path::PathBuf, time::Instant};

use gpui_kit::{
    MouseButton, Role, TestAppContext, point,
    test::{TestEventExt as _, TestQueryExt as _},
};
use skylog::{main_view::STATUS_RIGHT, status};
use skylog_core::{
    selection::TextPosition,
    source::{LineSource, SyntheticLog},
};

use crate::files::{GUARD, file_id, huge_file, is_open, numbered, temp_dir, write_file};
use crate::filter_ui::{
    Chip, NO_MATCH, TABLE, Ui, Way, count_of, cut, file, generated, grouped, is_final, keep_drop,
    keep_drop_line, lines_file, status_text,
};
use crate::scan_ui::count_in;

/// Lines of the file of 20 MB at most.
const BIG_LINES: u64 = 1_500_000;

/// The numbers of the lines that the chip `keep` shows, of `lines` lines.
fn kept(lines: u64) -> Vec<u64> {
    (0..lines).step_by(3).map(|index| index + 1).collect()
}

/// A file of 1,500,000 lines of `keep_drop_line`, under 20 MB.
fn big_file(dir: &tempfile::TempDir) -> PathBuf {
    let bytes = keep_drop(BIG_LINES);
    assert!(bytes.len() <= 20_000_000, "{} bytes", bytes.len());
    write_file(dir, "big.log", &bytes)
}

/// The numbers of the first `count` lines of the generated log that `text`
/// matches in any case.
fn generated_matches(text: &str, count: usize) -> Vec<u64> {
    let log = SyntheticLog::new(u64::MAX);
    let text = text.to_lowercase();
    (0..)
        .filter(|&index| {
            log.line(index)
                .expect("a generated line")
                .to_lowercase()
                .contains(&text)
        })
        .take(count)
        .map(|index| index + 1)
        .collect()
}

// Which lines are shown

/// The rows of the table of AC-10: chips, with whether each is on, and the
/// shown lines.
type TableRow = (Vec<(Chip, bool)>, Vec<u64>);

fn table_rows() -> Vec<TableRow> {
    let on = |chip: Chip| (chip, true);
    vec![
        (vec![on(Chip::include("error"))], vec![2, 4, 5]),
        (vec![on(Chip::include("ERROR").case())], vec![2, 4]),
        (vec![on(Chip::include("a.b"))], vec![2]),
        (vec![on(Chip::include("a.b").regex())], vec![2, 3]),
        (vec![on(Chip::include("^error").regex())], vec![2]),
        (
            vec![on(Chip::include("error")), on(Chip::include("debug"))],
            vec![2, 3, 4, 5, 6],
        ),
        (
            vec![on(Chip::include("error")), on(Chip::exclude("disk"))],
            vec![4],
        ),
        (vec![on(Chip::exclude("debug"))], vec![1, 2, 4, 5]),
        (
            vec![on(Chip::exclude("debug")), on(Chip::exclude("disk"))],
            vec![1, 4],
        ),
        (
            vec![(Chip::include("error"), false), on(Chip::exclude("debug"))],
            vec![1, 2, 4, 5],
        ),
        (
            vec![(Chip::include("error"), false)],
            vec![1, 2, 3, 4, 5, 6],
        ),
        (vec![on(Chip::include("nothing"))], vec![]),
    ]
}

async fn check_table(reversed: bool, cx: &mut TestAppContext) {
    let (_dir, mut ui) = Ui::table(cx).await;
    for (mut chips, expected) in table_rows() {
        if reversed {
            chips.reverse();
        }
        let what: Vec<String> = chips
            .iter()
            .map(|(chip, on)| format!("{}{}", chip.label(), if *on { "" } else { " off" }))
            .collect();
        for (chip, _) in &chips {
            ui.add(chip);
        }
        for (n, (_, on)) in chips.iter().enumerate() {
            if !on {
                ui.click_chip(n);
            }
        }
        let expected_count = expected.len() as u64;
        ui.wait_for(
            &format!("the shown lines for {what:?}"),
            (expected_count, expected),
            Ui::shown,
        )
        .await;
        ui.remove_all();
        ui.wait_for_shown(&[1, 2, 3, 4, 5, 6]).await;
    }
}

#[gpui_kit::test]
async fn ac10_every_row_of_the_table(cx: &mut TestAppContext) {
    check_table(false, cx).await;
}

#[gpui_kit::test]
async fn ac10_every_row_with_the_chips_in_another_order(cx: &mut TestAppContext) {
    check_table(true, cx).await;
}

#[gpui_kit::test]
async fn ac10_the_texts_of_the_rows(cx: &mut TestAppContext) {
    let (_dir, mut ui) = Ui::table(cx).await;
    ui.add(&Chip::include("error"));
    ui.wait_for_shown(&[2, 4, 5]).await;
    let rows = ui.rows();
    let expected: Vec<(u64, u64, String)> = [2u64, 4, 5]
        .iter()
        .enumerate()
        .map(|(row, &number)| (row as u64, number, TABLE[number as usize - 1].to_string()))
        .collect();
    assert_eq!(rows, expected);
}

#[gpui_kit::test]
async fn ac11_the_text_does_not_move_sideways(cx: &mut TestAppContext) {
    let dir = temp_dir();
    let mut bytes = Vec::new();
    for index in 0..100_000 {
        let line = if index < 10 {
            format!("match {index} {}\n", "x".repeat(500))
        } else {
            format!("other {index}\n")
        };
        bytes.extend_from_slice(line.as_bytes());
    }
    let path = write_file(&dir, "early.log", &bytes);
    let mut ui = Ui::start(file(&path), cx).await;
    ui.wait_until_indexed("100,000 lines", &path).await;
    let left = ui.text_left();
    for _ in 0..3 {
        ui.press("right");
    }
    let column = ui.column();
    assert_ne!(column, Default::default(), "not scrolled sideways");

    ui.add(&Chip::include("match"));
    ui.wait_for_shown(&(1..=10).collect::<Vec<_>>()).await;
    let now = ui.text_left();
    assert!(
        (now - left).abs() < 0.01,
        "the text starts at {now} px with the chip, at {left} px without"
    );
    assert_eq!(ui.column(), column, "the sideways position");

    ui.click_chip(0);
    ui.wait_for_line_count(100_000).await;
    let now = ui.text_left();
    assert!((now - left).abs() < 0.01, "the text starts at {now} px");
    assert_eq!(ui.column(), column, "the sideways position");
}

#[gpui_kit::test]
async fn ac12_the_log_stays_the_same_view(cx: &mut TestAppContext) {
    let (_dir, _path, mut ui) = Ui::keep_drop(1_000, cx).await;
    let id = ui.view().entity_id();
    ui.add(&Chip::include("keep"));
    ui.wait_for_line_count(334).await;
    assert_eq!(ui.view().entity_id(), id, "after adding a chip");
    ui.click_chip(0);
    ui.wait_for_line_count(1_000).await;
    assert_eq!(ui.view().entity_id(), id, "after switching it off");
    ui.click_chip(0);
    ui.wait_for_line_count(334).await;
    ui.remove_chip(0);
    ui.wait_for_line_count(1_000).await;
    assert_eq!(ui.view().entity_id(), id, "after removing it");
}

/// A file of 1,000 lines with the chip `keep`, and the keys in the log.
async fn kept_log(cx: &mut TestAppContext) -> (tempfile::TempDir, Ui) {
    let (dir, _path, mut ui) = Ui::keep_drop(1_000, cx).await;
    ui.add(&Chip::include("keep"));
    ui.press("escape");
    ui.wait_for_log_focus().await;
    ui.wait_for_line_count(334).await;
    (dir, ui)
}

#[track_caller]
fn assert_all_kept(numbers: &[u64], when: &str) {
    assert!(!numbers.is_empty(), "{when}: no rows");
    for number in numbers {
        assert_eq!((number - 1) % 3, 0, "{when}: line {number} is shown");
    }
}

#[gpui_kit::test]
async fn ac12_keys_scroll_the_shown_lines(cx: &mut TestAppContext) {
    let (_dir, mut ui) = kept_log(cx).await;
    ui.press("end");
    assert_eq!(ui.position(), ui.end(), "End");
    let (_, numbers) = ui.shown();
    assert_eq!(numbers.last(), Some(&1_000), "End: the last row");
    assert_all_kept(&numbers, "End");

    ui.press("home");
    ui.press("pagedown");
    let (line, _) = ui.position();
    assert!(line > 0, "Page Down did not scroll");
    let (_, numbers) = ui.shown();
    assert_eq!(numbers[0], line * 3 + 1, "Page Down: the top row");
    assert_all_kept(&numbers, "Page Down");
}

#[gpui_kit::test]
async fn ac12_the_scrollbar_scrolls_the_shown_lines(cx: &mut TestAppContext) {
    let (_dir, mut ui) = kept_log(cx).await;
    let view = ui.view();
    let (thumb, track) = ui.read(|_, cx| {
        let frame = view.read(cx).frame().expect("no frame yet");
        (frame.thumb.expect("no thumb"), frame.track)
    });
    let bottom = point(thumb.center().x, track.bottom());
    ui.act(|window, cx| window.pointer_down(thumb.center(), MouseButton::Left, cx));
    ui.act(|window, cx| window.pointer_move(bottom, Some(MouseButton::Left), cx));
    ui.act(|window, cx| window.pointer_up(bottom, MouseButton::Left, cx));
    assert_eq!(ui.position(), ui.end(), "the thumb was dragged to the end");
    let (_, numbers) = ui.shown();
    assert_eq!(numbers.last(), Some(&1_000));
}

#[gpui_kit::test]
async fn ac12_cmd_a_and_cmd_c_copy_only_shown_lines(cx: &mut TestAppContext) {
    let (_dir, mut ui) = kept_log(cx).await;
    ui.press("secondary-a");
    let expected: Vec<String> = (0..1_000).step_by(3).map(keep_drop_line).collect();
    assert_eq!(ui.copy().await, expected.join("\n"));
}

#[gpui_kit::test]
async fn ac12_selecting_works_on_the_shown_lines(cx: &mut TestAppContext) {
    let (_dir, mut ui) = kept_log(cx).await;
    ui.click_number(10);
    assert_eq!(ui.selection(), Some(TextPosition::whole_line(3)));
    assert_eq!(ui.copy().await, "keep 9");
}

#[test]
fn ac13_the_status_text_with_chips() {
    for (shown, lines, text) in [
        (1_234, 64_000_000, "1,234 of 64,000,000 lines"),
        (0, 1_000, "0 of 1,000 lines"),
        (1, 1_000, "1 of 1,000 lines"),
        (1_000, 1_000, "1,000 of 1,000 lines"),
        (0, 1, "0 of 1 line"),
        (1, 1, "1 of 1 line"),
        (0, 0, "0 of 0 lines"),
    ] {
        assert_eq!(status::filtered(shown, lines), text, "{shown} of {lines}");
    }
}

#[gpui_kit::test]
async fn ac13_the_status_bar_counts_shown_and_all_lines(cx: &mut TestAppContext) {
    let dir = temp_dir();
    let path = write_file(&dir, "lines.log", &numbered("line", 1_000));
    let size = status::size(fs::metadata(&path).unwrap().len());
    let mut ui = Ui::start(file(&path), cx).await;
    ui.wait_until_indexed("1,000 lines", &path).await;
    for (text, left) in [
        ("nothing", "0 of 1,000 lines"),
        ("line 999", "1 of 1,000 lines"),
        ("line", "1,000 of 1,000 lines"),
    ] {
        ui.add(&Chip::include(text));
        ui.wait_for("the left status", left.to_string(), Ui::left_status)
            .await;
        ui.wait_until_scanned().await;
        assert_eq!(ui.status().1, size, "the right text");
        ui.remove_all();
    }
    ui.add(&Chip::include("line 5"));
    ui.click_chip(0);
    ui.wait_for("no chip on", "1,000 lines".to_string(), Ui::left_status)
        .await;
}

#[gpui_kit::test]
async fn ac13_the_status_bar_for_one_line(cx: &mut TestAppContext) {
    let dir = temp_dir();
    let path = lines_file(&dir, "one.log", &["only"]);
    let mut ui = Ui::start(file(&path), cx).await;
    ui.wait_until_indexed("1 line", &path).await;
    ui.add(&Chip::include("only"));
    ui.wait_for("one shown", "1 of 1 line".to_string(), Ui::left_status)
        .await;
    ui.remove_all();
    ui.add(&Chip::include("nothing"));
    ui.wait_for("none shown", "0 of 1 line".to_string(), Ui::left_status)
        .await;
}

#[gpui_kit::test]
async fn ac13_the_status_bar_for_no_lines(cx: &mut TestAppContext) {
    let dir = temp_dir();
    let path = write_file(&dir, "empty.log", b"");
    let mut ui = Ui::start(file(&path), cx).await;
    ui.wait_until_indexed("0 lines", &path).await;
    ui.add(&Chip::include("x"));
    ui.wait_for("no lines", "0 of 0 lines".to_string(), Ui::left_status)
        .await;
    assert_eq!(ui.status().1, "0 bytes");
}

#[gpui_kit::test]
async fn ac14_no_matching_lines(cx: &mut TestAppContext) {
    let (_dir, mut ui) = Ui::table(cx).await;
    assert!(!ui.shows(NO_MATCH), "without chips");
    ui.add(&Chip::include("nothing"));
    ui.wait_for("the message", true, |ui| ui.shows(NO_MATCH))
        .await;
    ui.click_chip(0);
    ui.wait_for_line_count(6).await;
    assert!(!ui.shows(NO_MATCH), "with the chip off");
    ui.remove_all();
    ui.add(&Chip::include("start"));
    ui.wait_for_shown(&[1]).await;
    assert!(!ui.shows(NO_MATCH), "with one match");
}

#[gpui_kit::test]
async fn ac14_not_for_an_empty_file(cx: &mut TestAppContext) {
    let dir = temp_dir();
    let path = write_file(&dir, "empty.log", b"");
    let mut ui = Ui::start(file(&path), cx).await;
    ui.wait_until_indexed("0 lines", &path).await;
    ui.add(&Chip::include("x"));
    ui.wait_until_scanned().await;
    ui.idle(10).await;
    assert!(!ui.shows(NO_MATCH));
}

#[gpui_kit::test]
async fn ac14_not_during_an_endless_scan(cx: &mut TestAppContext) {
    let mut ui = Ui::start(generated(u64::MAX), cx).await;
    ui.wait_for_lines(1).await;
    ui.add(&Chip::include("no such text"));
    ui.wait_for_chip(0, |count| !count.is_empty()).await;
    ui.idle(50).await;
    assert_eq!(ui.shown(), (0, vec![]));
    assert!(!ui.shows(NO_MATCH));
    ui.close();
}

// Where the log is after the chips changed

#[gpui_kit::test]
async fn ac29_a_top_line_partly_above_the_log_that_is_shown(cx: &mut TestAppContext) {
    let (_dir, _path, mut ui) = Ui::keep_drop(1_000, cx).await;
    ui.scroll_to(300, 7.0);
    ui.assert_height(301, -7.0, "before");
    ui.add(&Chip::include("keep"));
    ui.wait_for_line_count(334).await;
    ui.assert_height(301, -7.0, "with the chip");
}

#[gpui_kit::test]
async fn ac29_a_top_line_that_is_not_shown(cx: &mut TestAppContext) {
    let (_dir, _path, mut ui) = Ui::keep_drop(1_000, cx).await;
    ui.scroll_to(301, 7.0);
    ui.add(&Chip::include("keep"));
    ui.wait_for_line_count(334).await;
    ui.assert_height(304, -7.0, "the next shown line");
}

#[gpui_kit::test]
async fn ac29_a_selected_line_that_is_shown(cx: &mut TestAppContext) {
    let (_dir, _path, mut ui) = Ui::keep_drop(1_000, cx).await;
    ui.scroll_to(300, 0.0);
    ui.click_number(316);
    let height = ui.height_of(316).expect("line 316 is drawn");
    assert!(height > 100.0, "line 316 is {height} px down");
    ui.add(&Chip::include("keep"));
    ui.wait_for_line_count(334).await;
    ui.assert_height(316, height, "with the chip");
}

#[gpui_kit::test]
async fn ac29_a_selected_line_that_is_not_shown(cx: &mut TestAppContext) {
    let (_dir, _path, mut ui) = Ui::keep_drop(1_000, cx).await;
    ui.scroll_to(300, 0.0);
    ui.click_number(317);
    let height = ui.height_of(317).expect("line 317 is drawn");
    ui.add(&Chip::include("keep"));
    ui.wait_for_line_count(334).await;
    ui.assert_height(319, height, "the next shown line");
}

#[gpui_kit::test]
async fn ac29_a_selected_line_off_screen_leaves_the_top_line(cx: &mut TestAppContext) {
    let (_dir, _path, mut ui) = Ui::keep_drop(1_000, cx).await;
    ui.scroll_to(300, 0.0);
    ui.click_number(316);
    ui.scroll_to(600, 0.0);
    assert_eq!(ui.height_of(316), None, "line 316 is still drawn");
    ui.add(&Chip::include("keep"));
    ui.wait_for_line_count(334).await;
    ui.assert_height(601, 0.0, "the top line");
}

#[gpui_kit::test]
async fn ac29_near_the_end_the_log_goes_as_far_as_it_can(cx: &mut TestAppContext) {
    let (_dir, _path, mut ui) = Ui::keep_drop(1_000, cx).await;
    ui.press("end");
    assert_eq!(ui.position(), ui.end());
    ui.add(&Chip::include("keep"));
    ui.wait_for_line_count(334).await;
    assert_eq!(ui.position(), ui.end(), "not at the end");
}

#[gpui_kit::test]
async fn ac29_near_the_start_the_log_goes_as_far_as_it_can(cx: &mut TestAppContext) {
    let (_dir, _path, mut ui) = Ui::keep_drop(1_000, cx).await;
    ui.click_number(22);
    assert!(ui.height_of(22).expect("line 22 is drawn") > 300.0);
    ui.add(&Chip::include("keep"));
    ui.wait_for_line_count(334).await;
    assert_eq!(ui.position(), (0, 0.0), "not at the start");
    assert!(ui.height_of(22).is_some(), "line 22 is not drawn");
}

#[gpui_kit::test]
async fn ac30_off_and_on_puts_the_log_back(cx: &mut TestAppContext) {
    let (_dir, _path, mut ui) = Ui::keep_drop(1_000, cx).await;
    ui.scroll_to(301, 7.0);
    let before = ui.position();
    ui.add(&Chip::include("keep"));
    ui.wait_for_line_count(334).await;
    ui.assert_height(304, -7.0, "with the chip");
    ui.click_chip(0);
    ui.wait_for_line_count(1_000).await;
    assert_eq!(ui.position(), before, "with the chip off");
    ui.click_chip(0);
    ui.wait_for_line_count(334).await;
    ui.assert_height(304, -7.0, "with the chip on again");
}

#[gpui_kit::test]
async fn ac30_two_chips_removed_in_another_order(cx: &mut TestAppContext) {
    let (_dir, _path, mut ui) = Ui::keep_drop(1_000, cx).await;
    ui.scroll_to(301, 7.0);
    let before = ui.position();
    ui.add(&Chip::include("keep"));
    ui.add(&Chip::exclude("5"));
    ui.wait_until_scanned().await;
    ui.remove_chip(0);
    ui.wait_until_scanned().await;
    ui.remove_chip(0);
    ui.wait_for_line_count(1_000).await;
    assert_eq!(ui.position(), before);
}

#[gpui_kit::test]
async fn ac30_after_scrolling_the_new_place_counts(cx: &mut TestAppContext) {
    let (_dir, _path, mut ui) = Ui::keep_drop(1_000, cx).await;
    ui.scroll_to(301, 7.0);
    ui.add(&Chip::include("keep"));
    ui.wait_for_line_count(334).await;
    ui.scroll_to(50, 3.0);
    ui.assert_height(151, -3.0, "after scrolling");
    ui.remove_chip(0);
    ui.wait_for_line_count(1_000).await;
    ui.assert_height(151, -3.0, "without the chip");
}

#[gpui_kit::test]
async fn ac31_from_the_middle_of_a_big_file(cx: &mut TestAppContext) {
    let dir = temp_dir();
    let path = big_file(&dir);
    let mut ui = Ui::start(file(&path), cx).await;
    ui.wait_until_indexed("1,500,000 lines", &path).await;
    ui.scroll_to(750_001, 5.0);
    ui.add(&Chip::include("keep"));
    ui.wait_for_line_count(500_000).await;
    ui.assert_height(750_004, -5.0, "at the end of the scan");
}

#[gpui_kit::test]
async fn ac31_from_the_end_of_a_big_file(cx: &mut TestAppContext) {
    let dir = temp_dir();
    let path = big_file(&dir);
    let mut ui = Ui::start(file(&path), cx).await;
    ui.wait_until_indexed("1,500,000 lines", &path).await;
    ui.press("end");
    ui.add(&Chip::include("keep"));
    ui.wait_for_line_count(500_000).await;
    assert_eq!(ui.position(), ui.end(), "not at the end");
    let (_, numbers) = ui.shown();
    assert_eq!(numbers.last(), Some(&(BIG_LINES - 2)));
}

/// The generated log of `u64::MAX` lines with the chip `INFO`, at least
/// `lines` lines shown, and the keys in the log.
async fn endless(lines: u64, cx: &mut TestAppContext) -> Ui {
    let mut ui = Ui::start(generated(u64::MAX), cx).await;
    ui.wait_for_lines(1).await;
    ui.add(&Chip::include("INFO"));
    ui.press("escape");
    ui.wait_for_log_focus().await;
    let view = ui.view();
    ui.wait(move |_, cx| view.read(cx).viewport().line_count >= lines)
        .await;
    ui
}

#[gpui_kit::test]
async fn ac31_after_scrolling_during_a_scan_lines_found_later_do_not_move_it(
    cx: &mut TestAppContext,
) {
    let mut ui = endless(1_000, cx).await;
    ui.press("pagedown");
    ui.press("down");
    let position = ui.position();
    let (count, numbers) = ui.shown();
    let view = ui.view();
    ui.wait(move |_, cx| view.read(cx).viewport().line_count > count + 1_000)
        .await;
    assert_eq!(ui.position(), position);
    assert_eq!(ui.shown().1, numbers);
    ui.close();
}

#[gpui_kit::test]
async fn ac32_a_selected_word_on_a_shown_line_stays(cx: &mut TestAppContext) {
    let (_dir, _path, mut ui) = Ui::keep_drop(1_000, cx).await;
    ui.scroll_to(290, 0.0);
    ui.double_click_word(301, 6);
    assert_eq!(
        ui.selection(),
        Some(
            TextPosition {
                line: 300,
                column: 5
            }..TextPosition {
                line: 300,
                column: 8
            }
        )
    );
    assert_eq!(ui.copy().await, "300");
    ui.add(&Chip::include("keep"));
    ui.wait_for_line_count(334).await;
    assert_eq!(
        ui.selection(),
        Some(
            TextPosition {
                line: 100,
                column: 5
            }..TextPosition {
                line: 100,
                column: 8
            }
        )
    );
    ui.press("escape");
    ui.wait_for_log_focus().await;
    assert_eq!(ui.copy().await, "300");
}

#[gpui_kit::test]
async fn ac32_a_selected_whole_line_that_is_shown_stays(cx: &mut TestAppContext) {
    let (_dir, _path, mut ui) = Ui::keep_drop(1_000, cx).await;
    ui.scroll_to(290, 0.0);
    ui.click_number(301);
    ui.add(&Chip::include("keep"));
    ui.wait_for_line_count(334).await;
    assert_eq!(ui.selection(), Some(TextPosition::whole_line(100)));
    ui.press("escape");
    ui.wait_for_log_focus().await;
    assert_eq!(ui.copy().await, "keep 300");
}

#[gpui_kit::test]
async fn ac32_a_selection_on_a_line_not_shown_goes(cx: &mut TestAppContext) {
    let (_dir, _path, mut ui) = Ui::keep_drop(1_000, cx).await;
    ui.scroll_to(290, 0.0);
    ui.double_click_word(302, 6);
    assert!(ui.selection().is_some(), "nothing selected");
    ui.add(&Chip::include("keep"));
    ui.wait_for_line_count(334).await;
    assert_eq!(ui.selection(), None);
}

#[gpui_kit::test]
async fn ac32_a_selection_of_two_lines_goes(cx: &mut TestAppContext) {
    let (_dir, _path, mut ui) = Ui::keep_drop(1_000, cx).await;
    ui.scroll_to(290, 0.0);
    ui.click_number(301);
    ui.shift_click_number(304);
    assert_eq!(
        ui.selection(),
        Some(TextPosition::whole_line(300).start..TextPosition::whole_line(303).end)
    );
    ui.add(&Chip::include("keep"));
    ui.wait_for_line_count(334).await;
    assert_eq!(ui.selection(), None);
}

#[gpui_kit::test]
async fn ac32_lines_found_later_do_not_change_a_selection(cx: &mut TestAppContext) {
    let mut ui = endless(100, cx).await;
    let first = generated_matches("INFO", 1)[0];
    ui.double_click_word(first, 0);
    let selection = ui.selection();
    assert!(selection.is_some(), "nothing selected");
    let count = ui.line_count();
    let view = ui.view();
    ui.wait(move |_, cx| view.read(cx).viewport().line_count > count + 1_000)
        .await;
    assert_eq!(ui.selection(), selection);
    ui.close();
}

// While a scan runs

#[gpui_kit::test]
async fn ac33_lines_come_in_order_and_only_after_the_last(cx: &mut TestAppContext) {
    let mut ui = Ui::start(generated(u64::MAX), cx).await;
    ui.wait_for_lines(1).await;
    ui.add(&Chip::include("INFO"));
    let expected = generated_matches("INFO", 100);
    let log = SyntheticLog::new(u64::MAX);
    let start = Instant::now();
    let mut last = (0, Vec::new());
    loop {
        ui.idle(1).await;
        let rows = ui.rows();
        let count = ui.line_count();
        assert!(count >= last.0, "{count} lines shown after {}", last.0);
        let numbers: Vec<u64> = rows.iter().map(|row| row.1).collect();
        assert!(
            numbers.len() >= last.1.len() && numbers[..last.1.len()] == last.1[..],
            "the rows {numbers:?} after {:?}",
            last.1
        );
        assert!(
            numbers.len() <= expected.len(),
            "more rows than expected: {}",
            numbers.len()
        );
        assert_eq!(numbers, expected[..numbers.len()], "the rows");
        for (index, (line, number, text)) in rows.iter().enumerate() {
            assert_eq!(*line, index as u64, "row {index}");
            assert_eq!(Some(text.clone()), log.line(number - 1), "line {number}");
        }
        last = (count, numbers);
        if count > 10_000 && !last.1.is_empty() {
            break;
        }
        assert!(
            start.elapsed() < GUARD,
            "only {count} lines after {GUARD:?}"
        );
    }
    let count = ui.chip(0).count;
    assert!(count.ends_with('…'), "the scan ended: {count}");
    ui.close();
}

/// Waits until the number of chip 0, which scans, gets no other comma soon.
/// With one it is so much wider that the × of the chip, and every chip after
/// it, may move away from under a click.
fn wait_until_the_bar_is_steady(ui: &mut Ui) {
    ui.wait_in_scan(|window, _| {
        let found = count_of(&count_in(window, 0));
        (1_000..500_000).contains(&found) || found >= 1_000_000
    });
}

#[gpui_kit::test]
async fn ac34_the_window_works_during_an_endless_scan(cx: &mut TestAppContext) {
    let mut ui = endless(100, cx).await;

    ui.press("pagedown");
    assert!(ui.position().0 > 0, "Page Down did not scroll");

    // Nothing here calls `Ui::settle`: during this scan it may never end.
    ui.add_now(&Chip::include("ERROR"));
    assert_eq!(
        ui.labels(),
        [
            Chip::include("INFO").label(),
            Chip::include("ERROR").label()
        ],
        "adding"
    );
    ui.click_chip_now(1);
    assert!(!ui.chip(1).on, "switching");
    ui.double_click_chip_now(1);
    // No line matches, so its own number stays as wide as it is.
    ui.enter_now("no such text", false, false, Way::Enter);
    assert_eq!(ui.chip(1).label, "Include no such text", "changing");
    wait_until_the_bar_is_steady(&mut ui);
    ui.remove_chip_now(1);
    assert_eq!(ui.chip_count(), 1, "removing");

    ui.click_chip_now(0);
    ui.wait_for_line_count(u64::MAX).await;
    ui.click_chip_now(0);
    let view = ui.view();
    ui.wait_in_scan(|_, cx| view.read(cx).viewport().line_count < u64::MAX);
    wait_until_the_bar_is_steady(&mut ui);
    ui.remove_chip_now(0);
    ui.wait_for_line_count(u64::MAX).await;
    ui.close();
}

#[gpui_kit::test]
async fn ac35_a_chip_added_while_the_file_is_indexed(cx: &mut TestAppContext) {
    let dir = temp_dir();
    let path = big_file(&dir);
    let size = status::size(fs::metadata(&path).unwrap().len());
    let mut ui = Ui::start(file(&path), cx).await;
    ui.wait_for_lines(1).await;
    ui.add(&Chip::include("keep"));
    ui.wait(move |window, _| status_text(window, STATUS_RIGHT) == size)
        .await;
    ui.wait_for(
        "the left status",
        "500,000 of 1,500,000 lines".to_string(),
        Ui::left_status,
    )
    .await;
    ui.wait_for_line_count(500_000).await;
    assert_eq!(ui.chip(0).count, "500,000");
    let (_, numbers) = ui.shown();
    assert_eq!(numbers, kept(BIG_LINES)[..numbers.len()]);
}

#[gpui_kit::test]
async fn ac35_lines_are_shown_while_the_file_is_indexed(cx: &mut TestAppContext) {
    let huge = huge_file();
    let mut ui = Ui::start(file(&huge.path), cx).await;
    ui.wait_for_lines(1).await;
    ui.add(&Chip::include("first"));
    ui.wait_for_chip(0, |count| count == "300…").await;
    ui.wait_for_status("300 of 601 lines").await;
    let rows = ui.rows();
    assert!(rows.len() > 10, "only {} rows", rows.len());
    for (index, (line, number, text)) in rows.iter().enumerate() {
        assert_eq!((*line, *number), (index as u64, index as u64 + 1));
        assert_eq!(*text, format!("first {index}"));
    }
    let (_, right) = ui.status();
    assert!(right.starts_with("Indexing"), "right text '{right}'");
    ui.close();
}

#[gpui_kit::test]
async fn ac36_a_file_cut_to_nothing(cx: &mut TestAppContext) {
    let (dir, mut ui) = Ui::table(cx).await;
    cut(&dir.path().join("table.log"), 0);
    ui.add(&Chip::include("error"));
    ui.wait_for_chip(0, is_final).await;
    assert_eq!(ui.chip(0).count, "0 (incomplete)");
    ui.idle(10).await;
    assert_eq!(ui.shown(), (0, vec![]));
    assert!(!ui.shows(NO_MATCH), "'{NO_MATCH}' is shown");
}

#[gpui_kit::test]
async fn ac36_a_file_cut_in_the_middle(cx: &mut TestAppContext) {
    let lines = 300_000;
    let (_dir, path, mut ui) = Ui::keep_drop(lines, cx).await;
    let len = fs::metadata(&path).unwrap().len();
    cut(&path, len / 2);
    ui.add(&Chip::include("keep"));
    ui.wait_for_chip(0, is_final).await;
    let count = ui.chip(0).count;
    assert!(count.ends_with(" (incomplete)"), "the number {count:?}");
    let found = count_of(&count);
    let before_cut = keep_drop(lines)[..(len / 2) as usize]
        .split(|byte| *byte == b'\n')
        .filter(|line| line.starts_with(b"keep"))
        .count() as u64;
    assert!(found <= before_cut, "{found} found of {before_cut}");
    ui.wait_for_line_count(found).await;
    let (_, numbers) = ui.shown();
    assert_eq!(numbers, kept(lines)[..numbers.len()], "the rows");
    assert!(!ui.shows(NO_MATCH), "'{NO_MATCH}' is shown");
}

// Other logs and lines

#[gpui_kit::test]
async fn ac37_chips_stay_and_filter_another_file(cx: &mut TestAppContext) {
    let (dir, mut ui) = Ui::table(cx).await;
    let second = lines_file(
        &dir,
        "second.log",
        &["ok", "error one", "idle two", "error three"],
    );
    ui.add(&Chip::include("error"));
    ui.add(&Chip::include("idle"));
    ui.click_chip(1);
    ui.wait_for_shown(&[2, 4, 5]).await;
    let labels = ui.labels();

    ui.choose(&second);
    ui.wait_for_status("2 of 4 lines").await;
    ui.wait_for_shown(&[2, 4]).await;
    assert_eq!(ui.labels(), labels);
    let chips = ui.chips();
    assert!(chips[0].on && !chips[1].on, "on and off changed: {chips:?}");
    assert_eq!(chips[0].count, "2");
    assert_eq!(chips[1].count, "");
    assert_eq!(ui.rows()[0].2, "error one");
    ui.wait_for_log_focus().await;

    ui.click_chip(1);
    ui.wait_for_shown(&[2, 3, 4]).await;
    assert_eq!(ui.chip(1).count, "1");
}

#[gpui_kit::test]
async fn ac38_another_file_closes_the_one_being_scanned(cx: &mut TestAppContext) {
    let huge = huge_file();
    let id = file_id(&huge.path);
    let dir = temp_dir();
    let small = write_file(&dir, "small.log", &numbered("small", 50));
    let mut ui = Ui::start(file(&huge.path), cx).await;
    ui.wait_for_lines(1).await;
    ui.add(&Chip::include("first"));
    ui.wait_for_chip(0, |count| count == "300…").await;

    ui.choose(&small);
    ui.wait_for_status("0 of 50 lines").await;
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

#[gpui_kit::test]
async fn ac39_a_file_that_cannot_be_opened_changes_nothing(cx: &mut TestAppContext) {
    let (dir, mut ui) = Ui::table(cx).await;
    ui.add(&Chip::include("error"));
    ui.wait_for_shown(&[2, 4, 5]).await;
    let chips = ui.chips();
    let status = ui.status();
    ui.choose(&dir.path().join("missing.log"));
    ui.wait_for_alert().await;
    ui.idle(10).await;
    assert_eq!(ui.chips(), chips);
    assert_eq!(ui.shown(), (3, vec![2, 4, 5]));
    assert_eq!(ui.status(), status);
}

#[gpui_kit::test]
async fn ac40_chips_filter_a_generated_log(cx: &mut TestAppContext) {
    let mut ui = Ui::start(generated(1_000), cx).await;
    ui.wait_for_status("1,000 lines").await;
    let log = SyntheticLog::new(1_000);
    let expected: Vec<String> = (0..1_000)
        .filter_map(|index| log.line(index))
        .filter(|line| line.to_lowercase().contains("error"))
        .collect();
    assert!(!expected.is_empty());
    ui.add(&Chip::include("ERROR"));
    ui.wait_for_line_count(expected.len() as u64).await;
    assert_eq!(ui.chip(0).count, grouped(expected.len() as u64));
    ui.press("escape");
    ui.wait_for_log_focus().await;
    ui.press("secondary-a");
    assert_eq!(ui.copy().await, expected.join("\n"));
}

/// How many dialogs `Go to Line` are shown.
fn go_to_line_dialogs(ui: &mut Ui) -> usize {
    ui.read(|window, _| {
        window
            .find_all_by_role(Role::Dialog)
            .into_iter()
            .filter(|dialog| dialog.label() == Some("Go to Line"))
            .count()
    })
}

/// Types `typed` into the empty field of `Go to Line` and presses Enter.
fn go_to(ui: &mut Ui, typed: &str) {
    if go_to_line_dialogs(ui) == 0 {
        ui.press("secondary-l");
        ui.settle();
    }
    ui.press("secondary-a");
    ui.press("backspace");
    ui.type_text(typed);
    ui.press("enter");
    ui.settle();
}

#[gpui_kit::test]
async fn ac41_go_to_a_line_of_the_whole_log(cx: &mut TestAppContext) {
    let (_dir, _path, mut ui) = Ui::keep_drop(2_000, cx).await;
    ui.add(&Chip::include("keep"));
    ui.press("escape");
    ui.wait_for_line_count(667).await;

    go_to(&mut ui, "1,200");
    assert_eq!(go_to_line_dialogs(&mut ui), 1, "the dialog was closed");
    assert!(ui.shows("Line 1,200 is hidden by the filters."));

    go_to(&mut ui, "2,001");
    assert_eq!(go_to_line_dialogs(&mut ui), 1, "the dialog was closed");
    assert!(ui.shows("There are only 2,000 lines."));

    go_to(&mut ui, "1,201");
    ui.wait(|window, _| {
        !window
            .find_all_by_role(Role::Dialog)
            .into_iter()
            .any(|dialog| dialog.label() == Some("Go to Line"))
    })
    .await;
    assert_eq!(ui.selection(), Some(TextPosition::whole_line(400)));
    let view = ui.view();
    let (top, middle) = ui.read(|_, cx| {
        let frame = view.read(cx).frame().expect("no frame yet");
        (frame.bounds.top(), frame.bounds.center().y)
    });
    let height = ui.height_of(1_201).expect("line 1,201 is not drawn");
    let line_height = ui.read(|_, cx| view.read(cx).viewport().line_height);
    let off = f32::from(top) + height + line_height / 2.0 - f32::from(middle);
    assert!(off.abs() <= 1.0, "line 1,201 is {off} px from the middle");
    ui.wait_for_log_focus().await;
}

#[gpui_kit::test]
async fn ac41_a_line_not_filtered_yet(cx: &mut TestAppContext) {
    let mut ui = endless(10, cx).await;
    let line = u64::MAX - 5;
    go_to(&mut ui, &line.to_string());
    assert_eq!(go_to_line_dialogs(&mut ui), 1, "the dialog was closed");
    let message = format!("Line {} is not filtered yet.", grouped(line));
    assert!(ui.shows(&message), "'{message}' is not shown");
    ui.press("escape");
    ui.settle();
    ui.close();
}
