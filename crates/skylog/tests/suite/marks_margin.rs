//! The margin and the dots in it. Spec M6-1, AC-1 to AC-6.

use gpui_kit::{TestAppContext, component::ThemeMode};

use crate::chip_ui::{panes, table};
use crate::filter_ui::{Chip, Ui, generated};
use crate::find_ui::Find as _;
use crate::marks_ui::{
    CLEAR, MARGIN, MENU, Marks as _, TOGGLE_KEY, assert_dots, assert_near, in_place_disk,
    split_disk,
};
use crate::match_ui::{Colors as _, GUTTER_PADDING};
use crate::scan_ui::{Mode, open};
use crate::split_ui::{Pane, Split as _, theme_colors, wide_kept};

// AC-1

/// Checks the margin of a pane, and where its numbers and its text start.
/// `widest` is the width of the last line number of the log.
#[track_caller]
fn assert_margin(ui: &mut Ui, pane: Pane, widest: f32, when: &str) {
    let when = format!("{when}, the {pane:?} pane");
    let view = ui.pane(pane);
    let (bounds, margin, text) = ui.read(|_, cx| {
        let frame = view.read(cx).frame().expect("no frame yet");
        (frame.bounds, frame.marks, frame.text)
    });
    let left = f32::from(bounds.left());
    assert_near(margin.left(), left, &format!("{when}: its left edge"));
    assert_near(margin.size.width, MARGIN, &format!("{when}: its width"));
    assert_near(
        margin.top(),
        bounds.top().into(),
        &format!("{when}: its top"),
    );
    assert_near(
        margin.bottom(),
        bounds.bottom().into(),
        &format!("{when}: its bottom"),
    );
    assert_near(
        text.left(),
        left + MARGIN + widest + GUTTER_PADDING,
        &format!("{when}: where the text starts"),
    );
    let right = f32::from(margin.right());
    for row in ui.margin_rows(pane) {
        assert!(
            row.number_left >= right - 0.1,
            "{when}: the number of line {} starts at {}, within the margin, which ends at {right}",
            row.number,
            row.number_left
        );
    }
}

/// The width of the last line number of the log, from the upper pane, which
/// shows the whole log. Leaves the pane at its start.
fn widest_number(ui: &mut Ui) -> f32 {
    let (line, offset) = ui.end_in(Pane::Upper);
    ui.scroll_in(Pane::Upper, line, offset);
    let view = ui.pane(Pane::Upper);
    let width = ui.read(|_, cx| {
        let frame = view.read(cx).frame().expect("no frame yet");
        f32::from(frame.rows.last().expect("a row").number.width())
    });
    ui.scroll_in(Pane::Upper, 0, 0.0);
    width
}

#[gpui_kit::test]
async fn ac1_the_margin_of_a_file_split_and_in_place(cx: &mut TestAppContext) {
    let (_dir, mut ui) = table(Mode::Split, cx).await;
    let widest = widest_number(&mut ui);
    assert_margin(&mut ui, Pane::Upper, widest, "without chips");
    ui.add(&Chip::include("disk"));
    ui.wait_for_lower_count(2).await;
    for pane in Pane::BOTH {
        assert_margin(&mut ui, pane, widest, "split");
    }
    ui.press_margin(Pane::Upper, 2);
    ui.assert_marked(&[2], "a press");
    for pane in Pane::BOTH {
        assert_margin(&mut ui, pane, widest, "split, with a mark");
    }
    ui.switch();
    ui.wait_for_shown(&[2, 5]).await;
    assert_margin(&mut ui, Pane::Upper, widest, "in place, with a mark");
    ui.press_margin(Pane::Upper, 2);
    ui.assert_marked(&[], "a press in place");
    assert_margin(&mut ui, Pane::Upper, widest, "in place");
}

#[gpui_kit::test]
async fn ac1_the_margin_of_a_generated_log(cx: &mut TestAppContext) {
    const LINES: u64 = 1_000_000_000;
    let mut ui = open(Mode::Split, generated(LINES), cx).await;
    ui.wait_for_lines(LINES).await;
    let widest = widest_number(&mut ui);
    assert_margin(&mut ui, Pane::Upper, widest, "at the start");
    let (line, offset) = ui.end_in(Pane::Upper);
    ui.scroll_in(Pane::Upper, line, offset);
    assert_margin(&mut ui, Pane::Upper, widest, "at the end");
    ui.press_margin(Pane::Upper, LINES);
    ui.assert_marked(&[LINES], "a press");
    assert_margin(&mut ui, Pane::Upper, widest, "at the end, with a mark");
}

/// Marks move no number and no text.
#[gpui_kit::test]
async fn ac1_numbers_and_text_are_the_same_with_marks(cx: &mut TestAppContext) {
    let (_dir, mut ui) = split_disk(cx).await;
    let drawn = |ui: &mut Ui| {
        Pane::BOTH.map(|pane| {
            let numbers: Vec<_> = ui
                .margin_rows(pane)
                .into_iter()
                .map(|row| (row.number, row.top, row.number_left))
                .collect();
            (numbers, ui.rows_in(pane), ui.text_left_in(pane))
        })
    };
    let before = drawn(&mut ui);
    for number in [1, 2, 5] {
        ui.press_margin(Pane::Upper, number);
    }
    ui.assert_marked(&[1, 2, 5], "three presses");
    assert_eq!(drawn(&mut ui), before);
}

// AC-2

#[gpui_kit::test]
async fn ac2_a_new_log_has_no_marks(cx: &mut TestAppContext) {
    let (_dir, mut ui) = split_disk(cx).await;
    ui.assert_marked(&[], "a new log");
}

#[gpui_kit::test]
async fn ac2_the_dots_of_marked_lines(cx: &mut TestAppContext) {
    let (_dir, mut ui) = split_disk(cx).await;
    for number in [1, 4, 5] {
        ui.press_margin(Pane::Upper, number);
    }
    ui.assert_marked(&[1, 4, 5], "three presses");
    assert_eq!(assert_dots(&mut ui, Pane::Upper, "split"), [1, 4, 5]);
    assert_eq!(assert_dots(&mut ui, Pane::Lower, "split"), [5]);
}

#[gpui_kit::test]
async fn ac2_the_dot_of_a_row_partly_hidden_at_the_top(cx: &mut TestAppContext) {
    let mut ui = open(Mode::Split, generated(1_000), cx).await;
    ui.wait_for_lines(1_000).await;
    for number in [101, 102] {
        ui.mark_at(Pane::Upper, number);
    }
    // All of the dot is still on screen: the row is 18 pixels high.
    ui.scroll_in(Pane::Upper, 100, 4.0);
    assert_eq!(ui.position_in(Pane::Upper), (100, 4.0));
    ui.assert_marked(&[101, 102], "partly hidden");
    assert_eq!(
        assert_dots(&mut ui, Pane::Upper, "partly hidden"),
        [101, 102]
    );
}

// AC-3

#[gpui_kit::test]
async fn ac3_the_dot_is_in_every_pane_that_shows_the_line(cx: &mut TestAppContext) {
    let (_dir, mut ui) = split_disk(cx).await;
    ui.press_margin(Pane::Upper, 2);
    assert_eq!(assert_dots(&mut ui, Pane::Upper, "split"), [2]);
    assert_eq!(assert_dots(&mut ui, Pane::Lower, "split"), [2]);
    ui.switch();
    ui.wait_for_shown(&[2, 5]).await;
    assert_eq!(assert_dots(&mut ui, Pane::Upper, "in place"), [2]);
    ui.assert_marked(&[2], "in place");
}

// AC-4

#[gpui_kit::test]
async fn ac4_the_dot_and_the_strip_leave_each_other_alone(cx: &mut TestAppContext) {
    let (_dir, mut ui) = split_disk(cx).await;
    assert_eq!(ui.striped_in(Pane::Upper), [2, 5], "the strips");
    let strips = ui.strips_in(Pane::Upper);
    for number in [2, 3] {
        ui.press_margin(Pane::Upper, number);
    }
    assert_eq!(ui.strips_in(Pane::Upper), strips, "the strips with marks");
    let rows = ui.margin_rows(Pane::Upper);
    let row = &rows[1];
    assert_eq!(row.number, 2);
    let (mark, strip) = (
        row.mark.expect("line 2 has no dot"),
        row.strip.expect("line 2 has no strip"),
    );
    assert!(
        strip.right() <= mark.left(),
        "the strip {strip:?} and the dot {mark:?} overlap"
    );
    assert_eq!(assert_dots(&mut ui, Pane::Upper, "with strips"), [2, 3]);

    let dots = |ui: &mut Ui| {
        let rows = ui.margin_rows(Pane::Upper);
        rows.into_iter().map(|row| row.mark).collect::<Vec<_>>()
    };
    let with_strips = dots(&mut ui);
    ui.click_chip(0);
    ui.wait_until_scanned().await;
    assert!(
        ui.striped_in(Pane::Upper).is_empty(),
        "strips without chips"
    );
    assert_eq!(dots(&mut ui), with_strips, "the dots without strips");
}

// AC-5

#[gpui_kit::test]
async fn ac5_the_color_of_the_dots_is_foreground(cx: &mut TestAppContext) {
    let (_dir, mut ui) = split_disk(cx).await;
    ui.press_margin(Pane::Upper, 2);
    let mut seen = Vec::new();
    for mode in [ThemeMode::Light, ThemeMode::Dark, ThemeMode::Light] {
        ui.set_theme(mode);
        for pane in Pane::BOTH {
            let view = ui.pane(pane);
            let (color, foreground) = ui.read(|_, cx| {
                let [_, foreground, ..] = theme_colors(cx);
                let frame = view.read(cx).frame().expect("no frame yet");
                (frame.mark_color, foreground)
            });
            assert_eq!(color, foreground, "{mode:?}, the {pane:?} pane");
            seen.push(color);
        }
        ui.assert_marked(&[2], &format!("{mode:?}"));
    }
    assert_ne!(seen[0], seen[2], "light and dark have the same color");
}

// AC-6

#[gpui_kit::test]
async fn ac6_marks_move_nothing(cx: &mut TestAppContext) {
    let (_dir, mut ui) = wide_kept(1_000, cx).await;
    // Line 4 passes, so the lower pane selects it, too.
    ui.double_click_in(Pane::Upper, 4, 1);
    ui.scroll_in(Pane::Upper, 400, 5.0);
    ui.scroll_in(Pane::Lower, 100, 7.0);
    ui.scroll_column_in(Pane::Upper, 30);
    ui.scroll_column_in(Pane::Lower, 40);
    let before = (ui.states(), ui.status());
    assert!(
        before.0.iter().all(|state| state.selection.is_some()),
        "nothing is selected: {:?}",
        before.0
    );
    let check = |ui: &mut Ui, marks: &[u64], when: &str| {
        ui.settle();
        ui.assert_marked(marks, when);
        assert_eq!((ui.states(), ui.status()), before, "{when}");
    };
    let upper = ui.numbers_in(Pane::Upper)[5];
    let lower = ui.numbers_in(Pane::Lower)[2];
    ui.press_margin(Pane::Upper, upper);
    check(&mut ui, &[upper], "a press in the upper margin");
    ui.press_margin(Pane::Lower, lower);
    check(&mut ui, &[upper, lower], "a press in the lower margin");
    ui.press_margin(Pane::Lower, lower);
    check(&mut ui, &[upper], "one more press");
    for pane in Pane::BOTH {
        ui.keys_to(pane);
        ui.press(TOGGLE_KEY);
        check(&mut ui, &[upper, 4], &format!("Cmd-D in the {pane:?} pane"));
        ui.press(TOGGLE_KEY);
        check(&mut ui, &[upper], &format!("again in the {pane:?} pane"));
    }
    ui.menu(MENU, CLEAR);
    check(&mut ui, &[], CLEAR);
}

#[gpui_kit::test]
async fn ac6_marks_move_nothing_in_place(cx: &mut TestAppContext) {
    let (_dir, mut ui) = in_place_disk(cx).await;
    ui.double_click_in(Pane::Upper, 5, 6);
    let before = (ui.states(), ui.status());
    assert!(before.0[0].selection.is_some(), "nothing is selected");
    ui.press_margin(Pane::Upper, 2);
    ui.press(TOGGLE_KEY);
    ui.assert_marked(&[2, 5], "marked");
    assert_eq!((ui.states(), ui.status()), before, "marked");
    ui.menu(MENU, CLEAR);
    ui.assert_marked(&[], CLEAR);
    assert_eq!((ui.states(), ui.status()), before, "{CLEAR}");
    assert_eq!(panes(&mut ui), [Pane::Upper]);
}
