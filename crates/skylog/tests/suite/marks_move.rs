//! Going to the next and the previous mark. Spec M6-1, AC-18 to AC-23.

use gpui_kit::{Modifiers, TestAppContext};
use skylog_core::selection::TextPosition;

use crate::chip_ui::{table, thousand};
use crate::filter_ui::{Chip, Ui, keep_drop};
use crate::find_ui::Find as _;
use crate::follow_ui::{
    Log, MODES, assert_at_ends, assert_follow, assert_stays_at_ends, follow, init, window_on,
};
use crate::marks_ui::{
    MENU, Marks as _, NEXT, NEXT_KEY, PREVIOUS, PREVIOUS_KEY, TOGGLE_KEY, in_place_disk, split_disk,
};
use crate::scan_ui::Mode;
use crate::split_ui::{Pane, Split as _, wide_kept};

/// Lines of the long logs.
const LINES: u64 = 10_000;

/// Marks the lines, which are on screen in the upper pane.
fn mark(ui: &mut Ui, numbers: &[u64]) {
    for &number in numbers {
        ui.press_margin(Pane::Upper, number);
    }
    ui.assert_marked(numbers, "marked");
}

// AC-18

#[gpui_kit::test]
async fn ac18_the_example(cx: &mut TestAppContext) {
    let (_dir, mut ui) = table(Mode::Split, cx).await;
    mark(&mut ui, &[2, 5]);
    assert_eq!(ui.selection(), None, "something is selected");
    for number in [2, 5] {
        ui.press(NEXT_KEY);
        ui.assert_at_mark(Pane::Upper, number, "Cmd-]");
    }
    ui.assert_marked(&[2, 5], "later");
}

#[gpui_kit::test]
async fn ac18_from_a_selection(cx: &mut TestAppContext) {
    let (_dir, mut ui) = table(Mode::Split, cx).await;
    mark(&mut ui, &[2, 3, 5]);
    for (number, next) in [(1, 2), (2, 3), (4, 5)] {
        ui.click_number(number);
        ui.press(NEXT_KEY);
        ui.assert_at_mark(Pane::Upper, next, &format!("from line {number}"));
    }
    // The place of whole lines is the start of the first one.
    ui.click_number(2);
    ui.shift_click_number(4);
    ui.press(NEXT_KEY);
    ui.assert_at_mark(Pane::Upper, 3, "from the lines 2 to 4");
    ui.double_click_word(3, 7);
    assert!(ui.selection().is_some(), "no word is selected");
    ui.press(NEXT_KEY);
    ui.assert_at_mark(Pane::Upper, 5, "from a word in line 3");
}

#[gpui_kit::test]
async fn ac18_from_a_click(cx: &mut TestAppContext) {
    let (_dir, mut ui) = table(Mode::Split, cx).await;
    mark(&mut ui, &[1, 2, 5]);
    for (number, next) in [(2, 5), (3, 5), (1, 2)] {
        ui.click_text_in(Pane::Upper, number, 2);
        assert_eq!(ui.selection(), None, "the click selected something");
        ui.press(NEXT_KEY);
        ui.assert_at_mark(Pane::Upper, next, &format!("a click in line {number}"));
    }
    // A click at the start of the top line counts as any other.
    let at = ui.at_line_start(Pane::Upper, 1);
    ui.click_at(at, 1, Modifiers::default());
    ui.press(NEXT_KEY);
    ui.assert_at_mark(Pane::Upper, 2, "a click at the start of line 1");
}

#[gpui_kit::test]
async fn ac18_the_top_line_counts_with_nothing_selected(cx: &mut TestAppContext) {
    let (_dir, mut ui) = table(Mode::Split, cx).await;
    mark(&mut ui, &[1, 4]);
    for number in [1, 4] {
        ui.press(NEXT_KEY);
        ui.assert_at_mark(Pane::Upper, number, "Cmd-]");
    }
}

#[gpui_kit::test]
async fn ac18_from_the_top_line_of_a_scrolled_log(cx: &mut TestAppContext) {
    let (_dir, mut ui) = thousand(Mode::Split, cx).await;
    for number in [3, 501, 700] {
        ui.mark_at(Pane::Upper, number);
    }
    ui.scroll_to(500, 0.0);
    ui.press(NEXT_KEY);
    ui.assert_at_mark(Pane::Upper, 501, "without a click");

    // A click in a line that is off screen counts no longer.
    ui.scroll_to(0, 0.0);
    ui.click_text_in(Pane::Upper, 2, 2);
    ui.scroll_to(500, 0.0);
    ui.press(NEXT_KEY);
    ui.assert_at_mark(Pane::Upper, 501, "after a click far above");

    // And no selection that is.
    ui.scroll_to(0, 0.0);
    ui.click_number(2);
    ui.scroll_to(600, 0.0);
    ui.press(NEXT_KEY);
    ui.assert_at_mark(Pane::Upper, 700, "after a selection far above");
}

// AC-19

#[gpui_kit::test]
async fn ac19_the_example(cx: &mut TestAppContext) {
    let (_dir, mut ui) = table(Mode::Split, cx).await;
    mark(&mut ui, &[2, 5]);
    ui.click_number(5);
    ui.press(PREVIOUS_KEY);
    ui.assert_at_mark(Pane::Upper, 2, "from line 5");
    ui.click_text_in(Pane::Upper, 5, 3);
    ui.press(PREVIOUS_KEY);
    ui.assert_at_mark(Pane::Upper, 2, "from a click in line 5");
    ui.click_number(6);
    ui.press(PREVIOUS_KEY);
    ui.assert_at_mark(Pane::Upper, 5, "from line 6");
}

/// The top line is not before itself, so it goes on from the end.
#[gpui_kit::test]
async fn ac19_with_the_log_at_its_start(cx: &mut TestAppContext) {
    let (_dir, mut ui) = table(Mode::Split, cx).await;
    mark(&mut ui, &[1, 2, 5]);
    ui.press(PREVIOUS_KEY);
    ui.assert_at_mark(Pane::Upper, 5, "Cmd-[");
}

// AC-20

#[gpui_kit::test]
async fn ac20_past_the_last_and_before_the_first(cx: &mut TestAppContext) {
    let (_dir, mut ui) = table(Mode::Split, cx).await;
    mark(&mut ui, &[2, 5]);
    ui.click_number(5);
    for number in [2, 5, 2] {
        ui.press(NEXT_KEY);
        ui.assert_at_mark(Pane::Upper, number, "Cmd-]");
    }
    for number in [5, 2, 5] {
        ui.press(PREVIOUS_KEY);
        ui.assert_at_mark(Pane::Upper, number, "Cmd-[");
    }
}

#[gpui_kit::test]
async fn ac20_with_one_mark(cx: &mut TestAppContext) {
    let (_dir, mut ui) = thousand(Mode::Split, cx).await;
    ui.mark_at(Pane::Upper, 500);
    for from in [1, 900] {
        for key in [NEXT_KEY, PREVIOUS_KEY] {
            ui.scroll_to(from - 1, 0.0);
            let when = format!("{key} from line {from}");
            for _ in 0..3 {
                ui.press(key);
                ui.assert_at_mark(Pane::Upper, 500, &when);
            }
        }
    }
}

// AC-21

#[gpui_kit::test]
async fn ac21_going_there_is_as_go_to_line(cx: &mut TestAppContext) {
    let (_dir, mut ui) = wide_kept(LINES, cx).await;
    // The first and the last are too near to an end to be in the middle.
    let numbers = [2, 5_000, 5_004, LINES - 1];
    for number in numbers {
        ui.mark_at(Pane::Upper, number);
    }
    ui.scroll_in(Pane::Upper, 0, 0.0);
    ui.scroll_column_in(Pane::Upper, 40);
    let column = ui.column_in(Pane::Upper);
    assert_eq!(column.column, 40, "not scrolled");
    // A word, in place of which the line is selected. Of line 1, so that the
    // next mark is line 2.
    ui.double_click_in(Pane::Upper, 1, 60);
    assert!(ui.selection().is_some(), "no word is selected");
    let round = numbers.into_iter().map(|number| (NEXT_KEY, number));
    let back = [5_004, 5_000, 2]
        .into_iter()
        .map(|number| (PREVIOUS_KEY, number));
    for (key, number) in round.chain(back) {
        ui.press(key);
        ui.settle();
        let when = format!("{key} to line {number}");
        ui.assert_at_mark(Pane::Upper, number, &when);
        assert_eq!(ui.column_in(Pane::Upper), column, "{when}: sideways");
        assert!(ui.focused(Pane::Upper), "{when}: the keys");
    }
    ui.assert_marked(&numbers, "later");
}

/// Line 5,002 passes the chip `keep`. Line 8,000 does not, and 8,002 is the
/// first one after it that does.
#[gpui_kit::test]
async fn ac21_the_lower_pane_follows_the_upper(cx: &mut TestAppContext) {
    let (_dir, mut ui) = wide_kept(LINES, cx).await;
    for number in [5_002, 8_000] {
        ui.mark_at(Pane::Upper, number);
    }
    ui.scroll_in(Pane::Upper, 0, 0.0);
    ui.scroll_in(Pane::Lower, 0, 0.0);
    ui.press(NEXT_KEY);
    ui.settle();
    ui.assert_at_mark(Pane::Upper, 5_002, "a line shown below");
    ui.assert_at_mark(Pane::Lower, 5_002, "a line shown below");
    ui.press(NEXT_KEY);
    ui.settle();
    ui.assert_at_mark(Pane::Upper, 8_000, "a line not shown below");
    ui.assert_went_to(Pane::Lower, 8_002, "a line not shown below");
    assert_eq!(
        ui.selection_in(Pane::Lower),
        None,
        "a line not shown below: something is selected"
    );
    assert!(ui.focused(Pane::Upper), "the upper pane lost the keys");
}

#[gpui_kit::test]
async fn ac21_the_upper_pane_follows_the_lower(cx: &mut TestAppContext) {
    let (_dir, mut ui) = wide_kept(LINES, cx).await;
    for number in [5_002, 8_002] {
        ui.mark_at(Pane::Upper, number);
    }
    ui.scroll_in(Pane::Upper, 0, 0.0);
    ui.scroll_column_in(Pane::Lower, 40);
    let column = ui.column_in(Pane::Lower);
    ui.keys_to(Pane::Lower);
    for (key, number) in [(NEXT_KEY, 5_002), (NEXT_KEY, 8_002), (PREVIOUS_KEY, 5_002)] {
        ui.press(key);
        ui.settle();
        let when = format!("{key} to line {number}");
        ui.assert_at_mark(Pane::Lower, number, &when);
        ui.assert_at_mark(Pane::Upper, number, &when);
        assert_eq!(ui.column_in(Pane::Lower), column, "{when}: sideways");
        assert!(ui.focused(Pane::Lower), "{when}: the keys");
    }
}

#[gpui_kit::test]
async fn ac21_the_keys_stay_in_the_filter_field(cx: &mut TestAppContext) {
    let (_dir, mut ui) = wide_kept(LINES, cx).await;
    for number in [2_000, 5_002] {
        ui.mark_at(Pane::Upper, number);
    }
    ui.click_number(5_002);
    ui.focus_field();
    ui.type_text("half typed");
    for (item, number) in [(PREVIOUS, 2_000), (NEXT, 5_002)] {
        ui.menu(MENU, item);
        ui.assert_at_mark(Pane::Upper, number, item);
        assert!(ui.field_focused(), "{item} took the keys");
        assert_eq!(ui.field(), "half typed", "{item}");
    }
}

// AC-22

#[gpui_kit::test]
async fn ac22_the_example(cx: &mut TestAppContext) {
    let (_dir, mut ui) = split_disk(cx).await;
    mark(&mut ui, &[2, 3, 5]);
    ui.click_number_in(Pane::Lower, 2);
    for (key, number) in [
        (NEXT_KEY, 5),
        (NEXT_KEY, 2),
        (PREVIOUS_KEY, 5),
        (PREVIOUS_KEY, 2),
    ] {
        ui.press(key);
        ui.assert_at_mark(Pane::Lower, number, &format!("{key} below"));
    }
    ui.click_number_in(Pane::Upper, 2);
    for number in [3, 5] {
        ui.press(NEXT_KEY);
        ui.assert_at_mark(Pane::Upper, number, "Cmd-] above");
    }
    ui.press(PREVIOUS_KEY);
    ui.assert_at_mark(Pane::Upper, 3, "Cmd-[ above");
}

#[gpui_kit::test]
async fn ac22_in_place(cx: &mut TestAppContext) {
    let (_dir, mut ui) = table(Mode::InPlace, cx).await;
    mark(&mut ui, &[2, 3, 5]);
    ui.add(&Chip::include("disk"));
    ui.press("escape");
    ui.wait_for_shown(&[2, 5]).await;
    ui.click_number(2);
    for (key, number) in [(NEXT_KEY, 5), (NEXT_KEY, 2), (PREVIOUS_KEY, 5)] {
        ui.press(key);
        ui.assert_at_mark(Pane::Upper, number, &format!("{key} in place"));
    }
}

/// Runs both keys, and asserts that no pane moves or selects anything else.
fn assert_goes_nowhere(ui: &mut Ui, marks: &[u64], when: &str) {
    let states = ui.states();
    for key in [NEXT_KEY, PREVIOUS_KEY] {
        ui.press(key);
        ui.settle();
        assert_eq!(ui.states(), states, "{when}: {key}");
        ui.assert_marked(marks, &format!("{when}: {key}"));
    }
}

#[gpui_kit::test]
async fn ac22_no_marked_line_is_shown(cx: &mut TestAppContext) {
    // `idle` shows line 6, `zebra` none.
    for (text, lines) in [("idle", 1), ("zebra", 0)] {
        let (_dir, mut ui) = table(Mode::Split, cx).await;
        mark(&mut ui, &[2, 3, 5]);
        ui.click_number(4);
        ui.add(&Chip::include(text));
        ui.press("escape");
        ui.wait_for_lower_count(lines).await;
        ui.wait_for_log_focus().await;
        ui.keys_to(Pane::Lower);
        assert_goes_nowhere(&mut ui, &[2, 3, 5], &format!("{text}, the lower pane"));

        ui.switch();
        ui.wait_for_line_count(lines).await;
        ui.wait_for_log_focus().await;
        assert_goes_nowhere(&mut ui, &[2, 3, 5], &format!("{text}, in place"));
    }
}

#[gpui_kit::test]
async fn ac22_without_marks(cx: &mut TestAppContext) {
    let (_dir, mut ui) = in_place_disk(cx).await;
    assert_goes_nowhere(&mut ui, &[], "with nothing selected");
    ui.click_number(5);
    assert_goes_nowhere(&mut ui, &[], "with a line selected");
}

// AC-23

#[gpui_kit::test]
async fn ac23_going_away_from_the_end_switches_follow_off(cx: &mut TestAppContext) {
    init(cx);
    let chips = [Chip::include("keep")];
    for mode in MODES {
        let log = Log::new("keep.log", &keep_drop(LINES));
        let mut ui = window_on(mode, &log.path, &chips, cx).await;
        // Of the lines shown in place, it is number 1,668.
        ui.scroll_in(
            Pane::Upper,
            if mode == Mode::Split { 4_998 } else { 1_665 },
            0.0,
        );
        ui.press_margin(Pane::Upper, 5_002);
        assert!(ui.is_marked(5_002), "{mode:?}: line 5,002 has no mark");
        for key in [NEXT_KEY, PREVIOUS_KEY] {
            let when = format!("{mode:?}: {key}");
            follow(&mut ui);
            ui.press(key);
            ui.idle(2).await;
            ui.assert_at_mark(Pane::Upper, 5_002, &when);
            assert_ne!(ui.position(), ui.end(), "{when}: it stayed at the end");
            assert_follow(&mut ui, false, &when);
        }
    }
}

/// The last line passes the chip, so both panes stay at their ends.
#[gpui_kit::test]
async fn ac23_a_mark_at_the_end_leaves_follow_on(cx: &mut TestAppContext) {
    init(cx);
    let chips = [Chip::include("keep")];
    for mode in MODES {
        let log = Log::new("keep.log", &keep_drop(LINES));
        let mut ui = window_on(mode, &log.path, &chips, cx).await;
        follow(&mut ui);
        ui.press_margin(Pane::Upper, LINES);
        ui.assert_marked(&[LINES], "a press");
        assert_follow(&mut ui, true, "a press");
        for key in [NEXT_KEY, PREVIOUS_KEY] {
            let when = format!("{mode:?}: {key} to the last line");
            ui.press(key);
            assert_eq!(ui.whole_line_in(Pane::Upper), Some(LINES), "{when}");
            assert_follow(&mut ui, true, &when);
            assert_stays_at_ends(&mut ui, 3, &when).await;
        }
        for marks in [&[][..], &[LINES]] {
            let when = format!("{mode:?}: Cmd-D at the end, for {marks:?}");
            ui.press(TOGGLE_KEY);
            ui.assert_marked(marks, &when);
            assert_follow(&mut ui, true, &when);
            assert_at_ends(&mut ui, &when);
        }
        // Lines far above it.
        ui.press("secondary-a");
        let selection = ui.selection();
        assert_eq!(
            selection.map(|range| range.start),
            Some(TextPosition { line: 0, column: 0 })
        );
        ui.press(TOGGLE_KEY);
        assert_eq!(ui.mark_count(), ui.line_count(), "{mode:?}: all lines");
        assert_follow(&mut ui, true, "all lines");
        assert_stays_at_ends(&mut ui, 3, "all lines").await;
    }
}
