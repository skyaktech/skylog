//! Marking by a press in the margin. Spec M6-1, AC-7 to AC-11.

use gpui_kit::{
    AppContext as _, InputEvent as _, Modifiers, MouseButton, MouseDownEvent, MouseUpEvent, Pixels,
    Point, TestAppContext, point, px,
    test::{TestEventExt as _, TestWindowExt as _},
};
use skylog_core::selection::TextPosition;

use crate::chip_ui::{panes, table, thousand};
use crate::filter_ui::{Chip, Ui, keep_drop};
use crate::find_ui::Find as _;
use crate::follow_ui::{Log, assert_follow, assert_stays_at_ends, follow, watched};
use crate::marks_ui::{
    MARGIN, Marks as _, NEXT_KEY, TOGGLE_KEY, drag_along, in_place_disk, split_disk,
};
use crate::scan_ui::Mode;
use crate::split_ui::{Pane, Split as _, split_file, wide_kept};

/// Presses `button` at `at`, and releases it, with a frame after each.
fn press_button(ui: &mut Ui, button: MouseButton, at: Point<Pixels>) {
    ui.act(|window, cx| window.pointer_move(at, None, cx));
    ui.act(|window, cx| window.pointer_down(at, button, cx));
    ui.act(|window, cx| window.pointer_up(at, button, cx));
    ui.settle();
}

// AC-7

/// Presses in the margin and reads what is marked before a frame is drawn.
/// Then the next frame shows it in every pane.
#[track_caller]
fn assert_press_marks(ui: &mut Ui, pane: Pane, number: u64, marks: &[u64], when: &str) {
    let at = ui.in_margin(pane, number);
    ui.cx
        .update_window(ui.window, |_, window, cx| {
            let down = MouseDownEvent {
                button: MouseButton::Left,
                position: at,
                modifiers: Modifiers::default(),
                click_count: 1,
                first_mouse: false,
            };
            window.dispatch_event(down.to_platform_input(), cx);
        })
        .expect("the window is open");
    assert_eq!(ui.mark_count(), marks.len() as u64, "{when}: at once");
    assert_eq!(
        ui.is_marked(number),
        marks.contains(&number),
        "{when}: line {number} at once"
    );
    // One frame, then only what it left behind is read.
    ui.cx
        .update_window(ui.window, |_, window, cx| window.render_frame(cx))
        .expect("the window is open");
    let views = panes(ui).into_iter().map(|pane| ui.pane(pane));
    for view in views.collect::<Vec<_>>() {
        ui.cx.read(|cx| {
            let frame = view.read(cx).frame().expect("no frame yet");
            for row in &frame.rows {
                let shown = crate::match_ui::number_of(row);
                assert_eq!(
                    row.mark.is_some(),
                    marks.contains(&shown),
                    "{when}: the dot of line {shown} in the next frame"
                );
            }
        });
    }
    ui.act(|window, cx| {
        let up = MouseUpEvent {
            button: MouseButton::Left,
            position: at,
            modifiers: Modifiers::default(),
            click_count: 1,
        };
        window.dispatch_event(up.to_platform_input(), cx);
    });
    ui.assert_marked(marks, when);
}

#[gpui_kit::test]
async fn ac7_a_press_in_each_pane_marks_and_takes_away(cx: &mut TestAppContext) {
    let (_dir, mut ui) = split_disk(cx).await;
    assert_press_marks(&mut ui, Pane::Upper, 2, &[2], "above");
    assert_press_marks(&mut ui, Pane::Upper, 3, &[2, 3], "above, line 3");
    assert_press_marks(&mut ui, Pane::Lower, 5, &[2, 3, 5], "below");
    assert_press_marks(&mut ui, Pane::Lower, 2, &[3, 5], "below, marked above");
    assert_press_marks(&mut ui, Pane::Upper, 5, &[3], "above, marked below");
    assert_press_marks(&mut ui, Pane::Upper, 3, &[], "above, the last one");
}

#[gpui_kit::test]
async fn ac7_a_press_in_place_marks_and_takes_away(cx: &mut TestAppContext) {
    let (_dir, mut ui) = in_place_disk(cx).await;
    assert_press_marks(&mut ui, Pane::Upper, 5, &[5], "line 5");
    assert_press_marks(&mut ui, Pane::Upper, 2, &[2, 5], "line 2");
    assert_press_marks(&mut ui, Pane::Upper, 5, &[2], "line 5 again");
}

/// The whole width and the whole height of a row of the margin counts.
#[gpui_kit::test]
async fn ac7_a_press_near_each_edge_of_a_row(cx: &mut TestAppContext) {
    let (_dir, mut ui) = table(Mode::Split, cx).await;
    let margin = ui.margin_in(Pane::Upper);
    let row = ui.margin_rows(Pane::Upper)[2].clone();
    assert_eq!(row.number, 3);
    let marks: [&[u64]; 2] = [&[3], &[]];
    let mut presses = marks.iter().cycle();
    for x in [1.0, MARGIN - 1.0] {
        for y in [1.0, row.line_height - 1.0] {
            let at = point(margin.left() + px(x), px(row.top + y));
            ui.click_at(at, 1, Modifiers::default());
            let expected = presses.next().expect("they go round");
            ui.assert_marked(expected, &format!("at {x}, {y} of the row"));
        }
    }
    assert_eq!(ui.selection(), None, "something is selected");
}

// AC-8

#[gpui_kit::test]
async fn ac8_each_press_of_a_series_counts(cx: &mut TestAppContext) {
    let (_dir, mut ui) = table(Mode::Split, cx).await;
    ui.press_margin(Pane::Upper, 5);
    for (clicks, number, marks) in [
        (2, 3, &[5][..]),
        (2, 5, &[5]),
        (3, 3, &[3, 5]),
        (3, 5, &[3]),
    ] {
        let at = ui.in_margin(Pane::Upper, number);
        ui.click_at(at, clicks, Modifiers::default());
        let when = format!("{clicks} clicks at line {number}");
        ui.assert_marked(marks, &when);
        assert_eq!(ui.selection(), None, "{when}: the selection");
    }
}

#[gpui_kit::test]
async fn ac8_shift_changes_nothing(cx: &mut TestAppContext) {
    let (_dir, mut ui) = table(Mode::Split, cx).await;
    ui.press_margin(Pane::Upper, 2);
    let at = ui.in_margin(Pane::Upper, 5);
    ui.shift_click(at);
    ui.assert_marked(&[2, 5], "Shift");
    assert_eq!(ui.selection(), None, "Shift with nothing selected");

    ui.click_number(3);
    let selection = ui.selection();
    ui.shift_click(at);
    ui.assert_marked(&[2], "Shift, with a line selected");
    assert_eq!(ui.selection(), selection, "Shift with a line selected");
}

#[gpui_kit::test]
async fn ac8_a_drag_selects_nothing_and_marks_no_other_line(cx: &mut TestAppContext) {
    let (_dir, mut ui) = table(Mode::Split, cx).await;
    let mut path: Vec<_> = (2..=5)
        .map(|number| ui.in_margin(Pane::Upper, number))
        .collect();
    path.push(ui.on_number_in(Pane::Upper, 5));
    path.push(ui.on_text_in(Pane::Upper, 5, 4));
    path.push(ui.on_text_in(Pane::Upper, 6, 2));
    drag_along(&mut ui, &path);
    ui.assert_marked(&[2], "with nothing selected");
    assert_eq!(ui.selection(), None, "with nothing selected");

    ui.double_click_word(4, 6);
    let selection = ui.selection();
    assert!(selection.is_some(), "no word is selected");
    drag_along(&mut ui, &path);
    ui.assert_marked(&[], "with a word selected");
    assert_eq!(ui.selection(), selection, "with a word selected");
}

/// A selection scrolls by itself there.
#[gpui_kit::test]
async fn ac8_a_drag_out_of_the_pane_does_not_scroll(cx: &mut TestAppContext) {
    let (_dir, mut ui) = thousand(Mode::Split, cx).await;
    let from = ui.in_margin(Pane::Upper, 3);
    let below = point(
        ui.text_left_in(Pane::Upper).into(),
        ui.frame_bounds(Pane::Upper).bottom() + px(40.0),
    );
    ui.act(|window, cx| window.pointer_move(from, None, cx));
    ui.act(|window, cx| window.pointer_down(from, MouseButton::Left, cx));
    ui.act(|window, cx| window.pointer_move(below, Some(MouseButton::Left), cx));
    ui.idle(20).await;
    ui.act(|window, cx| window.pointer_up(below, MouseButton::Left, cx));
    ui.assert_marked(&[3], "a drag below the pane");
    assert_eq!(ui.position(), (0, 0.0), "it scrolled");
    assert_eq!(ui.selection(), None, "it selected");
}

// AC-9

#[gpui_kit::test]
async fn ac9_a_press_gives_the_keys_and_moves_no_pane(cx: &mut TestAppContext) {
    let (_dir, mut ui) = wide_kept(1_000, cx).await;
    ui.double_click_in(Pane::Upper, 4, 1);
    ui.scroll_in(Pane::Upper, 700, 5.0);
    ui.scroll_in(Pane::Lower, 100, 7.0);
    let states = ui.states();
    for pane in Pane::BOTH {
        let when = format!("a press in the {pane:?} pane");
        let number = ui.numbers_in(pane)[3];
        ui.keys_to(pane.other());
        ui.press_margin(pane, number);
        ui.settle();
        assert!(ui.is_marked(number), "{when}: line {number} has no mark");
        assert!(ui.focused(pane), "{when}: no keys");
        assert_eq!(ui.states(), states, "{when}");

        ui.focus_field();
        ui.type_text("half");
        ui.press_margin(pane, number);
        ui.settle();
        assert!(ui.focused(pane), "{when}: no keys after the filter field");
        assert_eq!(ui.states(), states, "{when}, after the filter field");
        assert_eq!(ui.mark_count(), 0, "{when}: the second one");
        ui.focus_field();
        ui.clear();
        ui.press("escape");
        assert_eq!(ui.states(), states, "{when}: back in the pane");
    }
}

#[gpui_kit::test]
async fn ac9_a_press_leaves_follow_on(cx: &mut TestAppContext) {
    let log = Log::new("keep.log", &keep_drop(1_000));
    let chips = [Chip::include("keep")];
    let mut ui = watched(Mode::Split, &log.path, &chips, cx).await;
    follow(&mut ui);
    let states = ui.states();
    let mut marks = 0;
    for pane in Pane::BOTH {
        let numbers = ui.numbers_in(pane);
        for number in [numbers[1], numbers[numbers.len() - 2]] {
            let when = format!("a press at line {number} of the {pane:?} pane");
            ui.press_margin(pane, number);
            marks += 1;
            assert_eq!(ui.mark_count(), marks, "{when}");
            assert_follow(&mut ui, true, &when);
            assert_stays_at_ends(&mut ui, 3, &when).await;
            assert_eq!(ui.states(), states, "{when}");
        }
    }
}

#[gpui_kit::test]
async fn ac9_a_shift_click_selects_from_where_it_would(cx: &mut TestAppContext) {
    let (_dir, mut ui) = table(Mode::Split, cx).await;
    for clicks in [1, 2] {
        let mut found = Vec::new();
        for with_press in [false, true] {
            let start = ui.on_text(2, 7);
            ui.click_at(start, clicks, Modifiers::default());
            if with_press {
                ui.press_margin(Pane::Upper, 5);
                assert!(ui.is_marked(5), "line 5 has no mark");
                ui.press_margin(Pane::Upper, 5);
            }
            let to = ui.on_text(4, 6);
            ui.shift_click(to);
            found.push(ui.selection().expect("nothing is selected"));
        }
        assert_eq!(found[1], found[0], "after {clicks} clicks");
        let lines = (found[0].start.line, found[0].end.line);
        assert_eq!(lines, (1, 3), "after {clicks} clicks: the lines");
    }
}

#[gpui_kit::test]
async fn ac9_a_press_is_no_click_for_cmd_d(cx: &mut TestAppContext) {
    let (_dir, mut ui) = table(Mode::Split, cx).await;
    ui.press_margin(Pane::Upper, 4);
    ui.press(TOGGLE_KEY);
    ui.assert_marked(&[4], "Cmd-D with no click but the press");
    ui.click_text_in(Pane::Upper, 2, 3);
    ui.press_margin(Pane::Upper, 5);
    ui.press(TOGGLE_KEY);
    ui.assert_marked(&[2, 4, 5], "Cmd-D after a click and a press");
}

#[gpui_kit::test]
async fn ac9_a_press_is_not_the_place(cx: &mut TestAppContext) {
    let (_dir, mut ui) = table(Mode::Split, cx).await;
    ui.press_margin(Pane::Upper, 5);
    ui.press_margin(Pane::Upper, 3);
    ui.press(NEXT_KEY);
    ui.assert_at_mark(Pane::Upper, 3, "from the start of the log");

    ui.click_text_in(Pane::Upper, 1, 2);
    ui.press_margin(Pane::Upper, 4);
    ui.press(NEXT_KEY);
    ui.assert_at_mark(Pane::Upper, 3, "from the click in line 1");
}

// AC-10

#[gpui_kit::test]
async fn ac10_a_press_below_the_last_row_does_nothing(cx: &mut TestAppContext) {
    let (_dir, mut ui) = split_file("three.log", b"one\ntwo\nthree\n", 3, cx).await;
    ui.press_margin(Pane::Upper, 2);
    ui.click_number(1);
    let states = ui.states();
    let margin = ui.margin_in(Pane::Upper);
    let last = ui.margin_rows(Pane::Upper)[2].clone();
    let end = last.top + last.line_height;
    let bottom = f32::from(margin.bottom());
    assert!(bottom > end + 100.0, "the log fills the window");
    for y in [end + 2.0, (end + bottom) / 2.0, bottom - 2.0] {
        ui.click_at(point(margin.center().x, px(y)), 1, Modifiers::default());
        ui.assert_marked(&[2], &format!("a press at {y}, with rows up to {end}"));
        assert_eq!(ui.states(), states, "a press at {y}");
    }
}

#[gpui_kit::test]
async fn ac10_other_buttons_do_nothing(cx: &mut TestAppContext) {
    let (_dir, mut ui) = split_disk(cx).await;
    ui.press_margin(Pane::Upper, 2);
    ui.click_number(3);
    let states = ui.states();
    for pane in Pane::BOTH {
        for number in [2, 5] {
            for button in [MouseButton::Right, MouseButton::Middle] {
                let at = ui.in_margin(pane, number);
                press_button(&mut ui, button, at);
                let when = format!("{button:?} at line {number} of the {pane:?} pane");
                ui.assert_marked(&[2], &when);
                assert_eq!(ui.states(), states, "{when}");
            }
        }
    }
}

// AC-11

#[gpui_kit::test]
async fn ac11_a_press_on_a_line_number_selects_the_line(cx: &mut TestAppContext) {
    let (_dir, mut ui) = split_disk(cx).await;
    for (pane, number, line) in [(Pane::Upper, 3, 2), (Pane::Lower, 5, 1)] {
        ui.click_number_in(pane, number);
        assert_eq!(
            ui.selection_in(pane),
            Some(TextPosition::whole_line(line)),
            "the {pane:?} pane"
        );
        ui.assert_marked(&[], &format!("a number of the {pane:?} pane"));
    }
    // The left edge of the number, right beside the margin.
    let row = ui.margin_rows(Pane::Upper)[3].clone();
    let at = point(
        px(row.number_left + 1.0),
        px(row.top + row.line_height / 2.0),
    );
    ui.click_at(at, 1, Modifiers::default());
    assert_eq!(ui.whole_line_in(Pane::Upper), Some(4), "the left edge");
    ui.assert_marked(&[], "the left edge of a number");
}
