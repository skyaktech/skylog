//! A large copy from a log gives way to a later `Copy` or `Cut` in a text
//! field that comes without a key: from the menu of the field, or from the
//! menu `Edit`. Spec 85, AC-1 to AC-7.
//!
//! The menu of a field is one of the system, which no test can click. The
//! tests send the actions that its items send.
//!
//! Spec 92 exercises Cmd-X itself, including when the menu disables Cut.

use gpui_kit::{Role, TestAppContext, component::input, test::TestQueryExt as _};
use skylog::highlighters::PATTERN;
use skylog_core::rules::RuleColor;

use crate::copy_ui::{BEFORE, Copies as _, LINES, large_copy, log_of};
use crate::filter_ui::{Ui, text_field};
use crate::find_ui::Find as _;
use crate::rules_ui::{self, Rules as _, rule};

/// Frames a dialog gets to show and to take the keys.
const FRAMES: usize = 3;

/// The large copy runs, and the find field has the keys and `typed`, with the
/// cursor at its end.
async fn typed_in_find(cx: &mut TestAppContext) -> Ui {
    let mut ui = large_copy(cx).await;
    ui.open_find();
    ui.type_text("typed");
    assert_eq!(ui.find_text(), "typed");
    ui
}

/// The same with all of `typed` selected.
async fn selected_in_find(cx: &mut TestAppContext) -> Ui {
    let mut ui = typed_in_find(cx).await;
    ui.press("secondary-a");
    ui
}

/// The cursor is at the end of `typed` in the filter bar.
async fn typed_in_filter(cx: &mut TestAppContext) -> Ui {
    let mut ui = large_copy(cx).await;
    ui.focus_field();
    ui.type_text("typed");
    assert_eq!(ui.field(), "typed");
    ui
}

async fn selected_in_filter(cx: &mut TestAppContext) -> Ui {
    let mut ui = typed_in_filter(cx).await;
    ui.press("secondary-a");
    ui
}

/// The text of the field of `Go to Line`, which is there.
#[track_caller]
fn go_to_line_text(ui: &mut Ui) -> String {
    let field = ui.read(|window, _| text_field(window, "Line"));
    field.expect("no field of `Go to Line`").0
}

/// The cursor is at the end of `123` in `Go to Line`.
async fn typed_in_go_to_line(cx: &mut TestAppContext) -> Ui {
    let mut ui = large_copy(cx).await;
    ui.press("secondary-l");
    for _ in 0..FRAMES {
        ui.act(|_, _| {});
    }
    let shown = ui.read(|window, _| {
        let dialogs = window.find_all_by_role(Role::Dialog);
        dialogs
            .iter()
            .any(|dialog| dialog.label() == Some("Go to Line"))
    });
    assert!(shown, "Cmd-L shows no dialog");
    ui.type_text("123");
    assert_eq!(go_to_line_text(&mut ui), "123");
    ui
}

async fn selected_in_go_to_line(cx: &mut TestAppContext) -> Ui {
    let mut ui = typed_in_go_to_line(cx).await;
    ui.press("secondary-a");
    ui
}

/// The cursor is at the end of `typed` in a pattern of `Highlighters`.
async fn typed_in_pattern(cx: &mut TestAppContext) -> Ui {
    let mut ui = log_of(LINES, cx).await;
    ui.set_rules(&[rule("", RuleColor::Red)]);
    ui.settle();
    ui.start_copy(LINES);
    ui.press(rules_ui::KEY);
    for _ in 0..FRAMES {
        ui.act(|_, _| {});
    }
    assert_eq!(ui.highlighters(), 1, "Cmd-Shift-H shows no dialog");
    ui.click_in_rule(0, PATTERN);
    assert!(ui.pattern_focused(0), "a click gave the pattern no keys");
    ui.type_text("typed");
    assert_eq!(ui.rules()[0].text, "typed");
    ui
}

async fn selected_in_pattern(cx: &mut TestAppContext) -> Ui {
    let mut ui = typed_in_pattern(cx).await;
    ui.press("secondary-a");
    ui
}

// AC-1, AC-2

#[gpui_kit::test]
async fn ac1_copy_from_the_menu_of_the_find_field_counts(cx: &mut TestAppContext) {
    let mut ui = selected_in_find(cx).await;
    ui.assert_still_runs();
    ui.send(input::Copy);
    ui.assert_dropped("typed");
}

#[gpui_kit::test]
async fn ac2_cut_from_the_menu_of_the_find_field_counts(cx: &mut TestAppContext) {
    let mut ui = selected_in_find(cx).await;
    ui.assert_still_runs();
    ui.send(input::Cut);
    ui.assert_dropped("typed");
    assert_eq!(ui.find_text(), "", "the find field after Cut");
}

// AC-3

#[gpui_kit::test]
async fn ac3_edit_copy_in_the_find_field_counts(cx: &mut TestAppContext) {
    let mut ui = selected_in_find(cx).await;
    ui.assert_still_runs();
    ui.send_edit_copy();
    ui.assert_dropped("typed");
}

#[gpui_kit::test]
async fn ac3_edit_copy_in_the_filter_field_counts(cx: &mut TestAppContext) {
    let mut ui = selected_in_filter(cx).await;
    ui.assert_still_runs();
    ui.send_edit_copy();
    ui.assert_dropped("typed");
}

// AC-4

#[gpui_kit::test]
async fn ac4_edit_copy_with_nothing_selected_does_not_count(cx: &mut TestAppContext) {
    let mut ui = typed_in_find(cx).await;
    ui.assert_still_runs();
    ui.send_edit_copy();
    ui.assert_lands();
}

#[gpui_kit::test]
async fn ac4_the_action_copy_with_nothing_selected_does_not_count(cx: &mut TestAppContext) {
    let mut ui = typed_in_find(cx).await;
    ui.assert_still_runs();
    ui.send(input::Copy);
    ui.assert_lands();
}

// AC-5

#[gpui_kit::test]
async fn ac5_paste_and_select_all_do_not_count(cx: &mut TestAppContext) {
    let mut ui = selected_in_find(cx).await;
    ui.assert_still_runs();
    ui.send(input::Paste);
    assert_eq!(ui.find_text(), BEFORE, "Paste did not replace the text");
    ui.send(input::SelectAll);
    ui.assert_lands();
    // All was selected: a key replaces it.
    ui.type_text("x");
    assert_eq!(ui.find_text(), "x", "Select All did not select the text");
}

// AC-6

#[gpui_kit::test]
async fn ac6_copy_from_the_menu_of_the_filter_field_counts(cx: &mut TestAppContext) {
    let mut ui = selected_in_filter(cx).await;
    ui.assert_still_runs();
    ui.send(input::Copy);
    ui.assert_dropped("typed");
}

#[gpui_kit::test]
async fn ac6_cut_from_the_menu_of_the_filter_field_counts(cx: &mut TestAppContext) {
    let mut ui = selected_in_filter(cx).await;
    ui.assert_still_runs();
    ui.send(input::Cut);
    ui.assert_dropped("typed");
    assert_eq!(ui.field(), "", "the filter field after Cut");
}

#[gpui_kit::test]
async fn ac6_copy_from_the_menu_of_go_to_line_counts(cx: &mut TestAppContext) {
    let mut ui = selected_in_go_to_line(cx).await;
    ui.assert_still_runs();
    ui.send(input::Copy);
    ui.assert_dropped("123");
}

#[gpui_kit::test]
async fn ac6_cut_from_the_menu_of_go_to_line_counts(cx: &mut TestAppContext) {
    let mut ui = selected_in_go_to_line(cx).await;
    ui.assert_still_runs();
    ui.send(input::Cut);
    ui.assert_dropped("123");
    assert_eq!(go_to_line_text(&mut ui), "", "the field after Cut");
}

#[gpui_kit::test]
async fn ac6_copy_from_the_menu_of_a_pattern_counts(cx: &mut TestAppContext) {
    let mut ui = selected_in_pattern(cx).await;
    ui.assert_still_runs();
    ui.send(input::Copy);
    ui.assert_dropped("typed");
}

#[gpui_kit::test]
async fn ac6_cut_from_the_menu_of_a_pattern_counts(cx: &mut TestAppContext) {
    let mut ui = selected_in_pattern(cx).await;
    ui.assert_still_runs();
    ui.send(input::Cut);
    ui.assert_dropped("typed");
    assert_eq!(ui.rules()[0].text, "", "the pattern after Cut");
}

// AC-7

#[gpui_kit::test]
async fn ac7_a_copy_from_the_log_after_such_a_step_lands(cx: &mut TestAppContext) {
    let mut ui = selected_in_find(cx).await;
    ui.assert_still_runs();
    ui.send(input::Copy);
    ui.press("escape");
    assert!(!ui.bar_open(), "Escape did not close the find bar");
    ui.assert_all_selected(LINES, "after Escape");
    // The first copy has not ended: it would have written its lines, or given
    // way, only when something runs.
    assert_eq!(ui.clipboard(), "typed", "before the second Cmd-C");
    ui.press("secondary-c");
    ui.assert_lands();
}

// Spec 92

fn cut_in_empty_find(ui: &mut Ui) {
    ui.open_find();
    assert_eq!(ui.find_text(), "");
    ui.assert_still_runs();
    ui.press("secondary-x");
    assert_eq!(ui.find_text(), "");
    assert_eq!(ui.clipboard(), BEFORE);
}

#[gpui_kit::test]
async fn ac1_cmd_x_in_empty_find_keeps_the_copy(cx: &mut TestAppContext) {
    let mut ui = large_copy(cx).await;
    cut_in_empty_find(&mut ui);
    ui.assert_lands();
}

#[gpui_kit::test]
async fn ac2_cmd_x_at_the_end_of_find_keeps_the_copy(cx: &mut TestAppContext) {
    let mut ui = typed_in_find(cx).await;
    assert!(ui.find_focused());
    ui.assert_still_runs();
    ui.press("secondary-x");
    assert_eq!(ui.find_text(), "typed");
    assert_eq!(ui.clipboard(), BEFORE);
    ui.assert_lands();
}

#[gpui_kit::test]
async fn ac2_cmd_x_at_the_end_of_filter_keeps_the_copy(cx: &mut TestAppContext) {
    let mut ui = typed_in_filter(cx).await;
    assert!(ui.field_focused());
    ui.assert_still_runs();
    ui.press("secondary-x");
    assert_eq!(ui.field(), "typed");
    assert_eq!(ui.clipboard(), BEFORE);
    ui.assert_lands();
}

#[gpui_kit::test]
async fn ac2_cmd_x_at_the_end_of_a_pattern_keeps_the_copy(cx: &mut TestAppContext) {
    let mut ui = typed_in_pattern(cx).await;
    assert!(ui.pattern_focused(0));
    ui.assert_still_runs();
    ui.press("secondary-x");
    assert_eq!(ui.rules()[0].text, "typed");
    assert_eq!(ui.clipboard(), BEFORE);
    ui.assert_lands();
}

#[gpui_kit::test]
async fn ac2_cmd_x_at_the_end_of_go_to_line_keeps_the_copy(cx: &mut TestAppContext) {
    let mut ui = typed_in_go_to_line(cx).await;
    assert_eq!(
        ui.read(|window, _| text_field(window, "Line")),
        Some(("123".to_string(), true))
    );
    ui.assert_still_runs();
    ui.press("secondary-x");
    assert_eq!(go_to_line_text(&mut ui), "123");
    assert_eq!(ui.clipboard(), BEFORE);
    ui.assert_lands();
}

#[gpui_kit::test]
async fn ac3_cmd_x_on_selected_find_text_replaces_the_copy(cx: &mut TestAppContext) {
    let mut ui = selected_in_find(cx).await;
    assert!(ui.find_focused());
    assert_eq!(ui.find_text(), "typed");
    ui.assert_still_runs();
    ui.press("secondary-x");
    assert_eq!(ui.find_text(), "");
    assert_eq!(ui.clipboard(), "typed");
    ui.assert_dropped("typed");
}

#[gpui_kit::test]
async fn ac4_cmd_x_in_empty_find_keeps_the_copy_error(cx: &mut TestAppContext) {
    let mut ui = log_of(2_000_000, cx).await;
    ui.start_copy(2_000_000);
    cut_in_empty_find(&mut ui);
    ui.settle();
    assert_eq!(
        ui.alert(),
        Some((
            "Cannot copy".into(),
            "The selection is larger than 100 MB.".into()
        ))
    );
    assert_eq!(ui.clipboard(), BEFORE);
}
