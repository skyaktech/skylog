//! What Cmd-L says in place of a line that a scan never looked at, because
//! the log could not be read that far. Spec 23-2, AC-16 and AC-17.
//!
//! The file has 1,500,000 lines of `keep_drop_line` and is cut in the middle:
//! a scan reads some of its pieces of 4 MiB and then fails. Line numbers are
//! those on screen, counted from 1.

use gpui_kit::TestAppContext;
use skylog::go_to_line::could_not_filter;
use tempfile::TempDir;

use crate::chip_ui::rest;
use crate::files::{temp_dir, write_file};
use crate::filter_ui::{Chip, Ui, count_of, cut, file, grouped, is_final, keep_drop};
use crate::scan_ui::{Scans as _, is_stopped};
use crate::split_ui::Split as _;

const LINES: u64 = 1_500_000;

/// The file in place, indexed, and how long it is.
async fn big(cx: &mut TestAppContext) -> (TempDir, Ui, u64) {
    let bytes = keep_drop(LINES);
    assert!(bytes.len() <= 20_000_000, "{} bytes", bytes.len());
    let dir = temp_dir();
    let path = write_file(&dir, "big.log", &bytes);
    let mut ui = Ui::start(file(&path), cx).await;
    ui.wait_until_indexed("1,500,000 lines", &path).await;
    (dir, ui, bytes.len() as u64)
}

/// Adds the chip `keep`, whose scan fails, as chip `n`. Returns the number of
/// the last line it found.
async fn add_failing(ui: &mut Ui, n: usize) -> u64 {
    ui.add(&Chip::include("keep"));
    ui.wait_for_chip(n, is_final).await;
    let count = ui.count_text(n);
    assert!(count.ends_with(" (incomplete)"), "chip {n} shows {count:?}");
    let found = count_of(&count);
    assert!(found > 1_000, "only {found} lines before the cut");
    rest(ui).await;
    3 * found - 2
}

/// Asks for `line`, and asserts that the dialog stays open with `message`.
#[track_caller]
fn assert_refused(ui: &mut Ui, line: u64, message: &str) {
    ui.go_to(&line.to_string());
    assert_eq!(ui.dialogs(), 1, "line {line}: the dialog was closed");
    assert!(ui.shows(message), "line {line}: '{message}' is not shown");
}

fn not_filtered_yet(line: u64) -> String {
    format!("Line {} is not filtered yet.", grouped(line))
}

fn not_read(line: u64) -> String {
    format!(
        "Line {} was not filtered: the log could not be read that far.",
        grouped(line)
    )
}

#[test]
fn ac16_the_message() {
    for (line, number) in [
        (1, "1"),
        (1_234, "1,234"),
        (u64::MAX, "18,446,744,073,709,551,615"),
    ] {
        assert_eq!(
            could_not_filter(line),
            format!("Line {number} was not filtered: the log could not be read that far.")
        );
    }
}

#[gpui_kit::test]
async fn ac16_a_line_after_the_one_that_could_not_be_read(cx: &mut TestAppContext) {
    let (dir, mut ui, len) = big(cx).await;
    cut(&dir.path().join("big.log"), len / 2);
    add_failing(&mut ui, 0).await;
    for line in [LINES, LINES - 1, LINES - 2] {
        assert_refused(&mut ui, line, &not_read(line));
    }
}

#[gpui_kit::test]
async fn ac16_a_file_of_which_nothing_could_be_read(cx: &mut TestAppContext) {
    let (dir, mut ui) = Ui::table(cx).await;
    cut(&dir.path().join("table.log"), 0);
    ui.add(&Chip::include("error"));
    ui.wait_for_chip(0, is_final).await;
    assert_eq!(ui.count_text(0), "0 (incomplete)");
    rest(&mut ui).await;
    for line in [1, 6] {
        assert_refused(&mut ui, line, &not_read(line));
    }
}

#[gpui_kit::test]
async fn ac16_beside_a_chip_that_has_looked_at_all_lines(cx: &mut TestAppContext) {
    let (dir, mut ui, len) = big(cx).await;
    ui.add(&Chip::include("drop"));
    ui.wait_until_scanned().await;
    assert_eq!(ui.count_text(0), "1,000,000");
    cut(&dir.path().join("big.log"), len / 2);
    add_failing(&mut ui, 1).await;
    // The first chip finds this line: the second never looked at it.
    assert_refused(&mut ui, LINES, &not_read(LINES));
}

#[gpui_kit::test]
async fn ac17_other_messages_with_a_chip_that_failed(cx: &mut TestAppContext) {
    let (dir, mut ui, len) = big(cx).await;
    cut(&dir.path().join("big.log"), len / 2);
    let last = add_failing(&mut ui, 0).await;
    let hidden = last - 1;
    let message = format!("Line {} is hidden by the filters.", grouped(hidden));
    assert_refused(&mut ui, hidden, &message);
    assert_refused(&mut ui, LINES + 1, "There are only 1,500,000 lines.");
    assert_refused(&mut ui, 0, "Enter a line number, such as 1200.");
    ui.go_to(&last.to_string());
    ui.wait(|window, _| crate::split_ui::go_to_line_dialogs(window) == 0)
        .await;
    assert!(ui.height_of(last).is_some(), "line {last} is not drawn");
}

/// The chip `drop`, stopped before the middle of the file, and the chip
/// `keep`, which failed there. Also returns the last line that `keep` found.
async fn stopped_and_failed(cx: &mut TestAppContext) -> (TempDir, Ui, u64) {
    let (dir, mut ui, len) = big(cx).await;
    // Stopped right after the frame that started it.
    ui.focus_field();
    ui.type_text("drop");
    ui.press("enter");
    ui.stop_key();
    let stopped = ui.count_text(0);
    assert!(is_stopped(&stopped), "chip 0 shows {stopped:?}");
    cut(&dir.path().join("big.log"), len / 2);
    let last = add_failing(&mut ui, 1).await;
    assert_eq!(ui.count_text(0), stopped, "the stopped chip went on");
    assert!(
        2 * (count_of(&stopped) + 2) < last,
        "the chip was stopped at {stopped:?}, after line {last}"
    );
    (dir, ui, last)
}

#[gpui_kit::test]
async fn ac16_a_line_that_a_stopped_chip_has_not_looked_at_either(cx: &mut TestAppContext) {
    let (_dir, mut ui, _) = stopped_and_failed(cx).await;
    assert_refused(&mut ui, LINES, &not_read(LINES));
}

#[gpui_kit::test]
async fn ac17_a_line_only_the_stopped_chip_has_not_looked_at(cx: &mut TestAppContext) {
    let (_dir, mut ui, last) = stopped_and_failed(cx).await;
    assert_refused(&mut ui, last, &not_filtered_yet(last));
}

#[gpui_kit::test]
async fn ac17_a_chip_that_failed_and_is_off_does_not_count(cx: &mut TestAppContext) {
    let (_dir, mut ui, _) = stopped_and_failed(cx).await;
    ui.click_chip(1);
    rest(&mut ui).await;
    assert_refused(&mut ui, LINES, &not_filtered_yet(LINES));
}
