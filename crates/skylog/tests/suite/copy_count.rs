//! A large copy from a log gives way to what another app copies, which the
//! change count of the clipboard tells. Spec 85, AC-8 to AC-14.
//!
//! The count is a cell that the test changes. Another app that copies is a
//! text on the clipboard of the test platform and a new number in the cell.

use std::{cell::Cell, rc::Rc};

use gpui_kit::TestAppContext;
use skylog::app;

use crate::copy_ui::{BEFORE, Copies as _, LINES, large_copy, log_of};
use crate::filter_ui::Ui;

const OTHER: &str = "from another app";
/// Lines of a generated log with more than 100 MB, the limit of a copy.
const TOO_MANY: u64 = 2_000_000;

type Count = Rc<Cell<Option<u64>>>;

/// The generated log of `lines` lines. The app asks the count that comes with
/// it, and the large copy has started while that gave `at_start`.
async fn copy_with_count(
    lines: u64,
    at_start: Option<u64>,
    cx: &mut TestAppContext,
) -> (Ui, Count) {
    let mut ui = log_of(lines, cx).await;
    let count: Count = Rc::new(Cell::new(at_start));
    let asked = count.clone();
    ui.cx
        .update(|cx| app::watch_clipboard(move || asked.get(), cx));
    ui.start_copy(lines);
    (ui, count)
}

/// Another app copies [`OTHER`], and the count is `after` from then on.
#[track_caller]
fn copy_elsewhere(ui: &mut Ui, count: &Count, after: u64) {
    ui.assert_still_runs();
    ui.set_clipboard(OTHER);
    count.set(Some(after));
}

#[gpui_kit::test]
async fn ac8_a_copy_is_dropped_if_the_count_has_changed(cx: &mut TestAppContext) {
    let (mut ui, count) = copy_with_count(LINES, Some(7), cx).await;
    copy_elsewhere(&mut ui, &count, 8);
    ui.assert_dropped(OTHER);
}

#[gpui_kit::test]
async fn ac9_a_copy_lands_if_the_count_is_the_same(cx: &mut TestAppContext) {
    let (mut ui, _count) = copy_with_count(LINES, Some(7), cx).await;
    ui.assert_lands();
}

#[gpui_kit::test]
async fn ac10_a_copy_lands_if_the_count_is_never_known(cx: &mut TestAppContext) {
    let (mut ui, _count) = copy_with_count(LINES, None, cx).await;
    ui.assert_lands();
}

#[gpui_kit::test]
async fn ac10_a_copy_lands_if_the_count_is_no_longer_known(cx: &mut TestAppContext) {
    let (mut ui, count) = copy_with_count(LINES, Some(7), cx).await;
    ui.assert_still_runs();
    count.set(None);
    ui.assert_lands();
}

#[gpui_kit::test]
async fn ac10_a_copy_lands_if_the_count_was_not_known_at_cmd_c(cx: &mut TestAppContext) {
    let (mut ui, count) = copy_with_count(LINES, None, cx).await;
    ui.assert_still_runs();
    count.set(Some(8));
    ui.assert_lands();
}

#[gpui_kit::test]
async fn ac11_a_copy_that_starts_after_a_change_lands(cx: &mut TestAppContext) {
    let (mut ui, count) = copy_with_count(LINES, Some(7), cx).await;
    copy_elsewhere(&mut ui, &count, 8);
    ui.assert_all_selected(LINES, "before the second Cmd-C");
    ui.press("secondary-c");
    ui.assert_lands();
}

#[gpui_kit::test]
async fn ac12_a_dropped_copy_that_fails_says_nothing(cx: &mut TestAppContext) {
    let (mut ui, count) = copy_with_count(TOO_MANY, Some(7), cx).await;
    copy_elsewhere(&mut ui, &count, 8);
    ui.assert_dropped(OTHER);
    assert_eq!(ui.alert(), None, "a dialog after a dropped copy");
}

#[gpui_kit::test]
async fn ac12_a_copy_that_fails_with_the_same_count_says_so(cx: &mut TestAppContext) {
    let (mut ui, _count) = copy_with_count(TOO_MANY, Some(7), cx).await;
    ui.settle();
    let expected = ("Cannot copy", "The selection is larger than 100 MB.");
    let alert = ui.alert();
    assert_eq!(
        alert.as_ref().map(|(title, text)| (&title[..], &text[..])),
        Some(expected)
    );
    assert_eq!(ui.clipboard(), BEFORE);
}

#[gpui_kit::test]
async fn ac13_without_watch_clipboard_another_app_does_not_count(cx: &mut TestAppContext) {
    let mut ui = large_copy(cx).await;
    ui.assert_still_runs();
    ui.set_clipboard(OTHER);
    ui.assert_lands();
}

/// Only reads the count of the system, never its clipboard.
#[cfg(target_os = "macos")]
#[test]
fn ac14_macos_gives_a_change_count() {
    assert!(app::clipboard_count().is_some());
}

#[cfg(target_os = "linux")]
#[test]
fn ac14_linux_gives_no_change_count() {
    assert_eq!(app::clipboard_count(), None);
}
