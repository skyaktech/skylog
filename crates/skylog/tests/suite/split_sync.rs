//! A press in one pane shows the line in the other. Spec M3-3, AC-16 to
//! AC-21.
//!
//! Most tests use a file of 100,000 lines in which the chip `hit` shows
//! line 1, every 1,000th line after it, and the last line. Line numbers are
//! those on screen, counted from 1.

use gpui_kit::{Modifiers, MouseButton, TestAppContext, point, px, test::TestEventExt as _};
use skylog_core::{scroll::ScrollPosition, selection::TextPosition};

use crate::filter_ui::{Chip, TABLE, Ui, file, grouped, lines_file};
use crate::split_ui::{
    Pane, Split as _, endless, generated_matches, hit, hit_numbers, split, wide_kept,
};
use crate::{files::temp_dir, split_ui::kept};

const SHIFT: Modifiers = Modifiers {
    shift: true,
    control: false,
    alt: false,
    platform: false,
    function: false,
};

/// Scrolls the lower pane of [`hit`] so that the line numbered `number` is
/// drawn, some rows down.
fn show_in_lower(ui: &mut Ui, number: u64) {
    let index = hit_numbers()
        .iter()
        .position(|found| *found == number)
        .unwrap_or_else(|| panic!("line {number} is not shown")) as u64;
    ui.scroll_in(Pane::Lower, index.saturating_sub(3), 0.0);
}

/// Scrolls the upper pane so that the line numbered `number` is drawn, some
/// rows down.
fn show_in_upper(ui: &mut Ui, number: u64) {
    ui.scroll_in(Pane::Upper, number.saturating_sub(6), 0.0);
}

/// Selects a word in the upper pane, on a line it shows.
#[track_caller]
fn select_word_above(ui: &mut Ui) {
    let number = ui.numbers_in(Pane::Upper)[2];
    ui.double_click_in(Pane::Upper, number, 0);
    let selection = ui.selection_in(Pane::Upper);
    assert!(
        selection
            .as_ref()
            .is_some_and(|range| range.start.line == range.end.line && range.start.column == 0),
        "no word selected above: {selection:?}"
    );
}

/// Presses `count` times at the line numbered `number` of `pane`.
fn press_at(ui: &mut Ui, pane: Pane, number: u64, count: usize, shift: bool, on_number: bool) {
    let at = if on_number {
        ui.on_number_in(pane, number)
    } else {
        ui.on_text_in(pane, number, 1)
    };
    let modifiers = if shift { SHIFT } else { Modifiers::default() };
    ui.click_at(at, count, modifiers);
}

// From the lower pane to the upper

#[gpui_kit::test]
async fn ac16_every_kind_of_press_below_shows_the_line_above(cx: &mut TestAppContext) {
    let (_dir, mut ui) = hit(cx).await;
    for (what, count, shift, on_number, number) in [
        ("a click on the text", 1, false, false, 10_001),
        ("a click on the number", 1, false, true, 20_001),
        ("a double click", 2, false, false, 30_001),
        ("a triple click", 3, false, false, 40_001),
        ("a click with Shift", 1, true, false, 50_001),
        ("a click with Shift on the number", 1, true, true, 60_001),
        ("a click near the start", 1, false, false, 1),
        ("a click near the end", 1, false, true, 100_000),
    ] {
        select_word_above(&mut ui);
        let column = ui.column_in(Pane::Upper);
        show_in_lower(&mut ui, number);
        press_at(&mut ui, Pane::Lower, number, count, shift, on_number);
        ui.assert_went_to(Pane::Upper, number, what);
        assert_eq!(
            ui.selection_in(Pane::Upper),
            Some(TextPosition::whole_line(number - 1)),
            "{what}: the selection above"
        );
        assert_eq!(ui.column_in(Pane::Upper), column, "{what}: moved sideways");
    }
}

#[gpui_kit::test]
async fn ac17_a_press_below_does_what_it_did_below(cx: &mut TestAppContext) {
    let (_dir, mut ui) = hit(cx).await;
    show_in_lower(&mut ui, 50_001);
    let position = ui.position_in(Pane::Lower);
    ui.click_number_in(Pane::Lower, 50_001);
    assert_eq!(ui.position_in(Pane::Lower), position, "a click scrolled");
    assert_eq!(
        ui.selection_in(Pane::Lower),
        Some(TextPosition::whole_line(50)),
        "a click on the number"
    );
    assert!(ui.focused(Pane::Lower), "the keys");

    ui.double_click_in(Pane::Lower, 48_001, 0);
    assert_eq!(
        ui.position_in(Pane::Lower),
        position,
        "a double click scrolled"
    );
    assert_eq!(
        ui.selection_in(Pane::Lower),
        Some(
            TextPosition {
                line: 48,
                column: 0
            }..TextPosition {
                line: 48,
                column: 3
            }
        ),
        "a double click on `hit`"
    );
    assert!(ui.focused(Pane::Lower), "the keys");
}

#[gpui_kit::test]
async fn ac17_a_drag_after_the_press_does_not_move_the_upper_pane_again(cx: &mut TestAppContext) {
    let (_dir, mut ui) = hit(cx).await;
    show_in_lower(&mut ui, 30_001);
    let from = ui.on_number_in(Pane::Lower, 30_001);
    let to = ui.on_number_in(Pane::Lower, 33_001);
    ui.act(|window, cx| window.pointer_move(from, None, cx));
    ui.act(|window, cx| window.pointer_down(from, MouseButton::Left, cx));
    ui.assert_went_to(Pane::Upper, 30_001, "the press");
    let upper = ui.state(Pane::Upper);
    ui.act(|window, cx| window.pointer_move(to, Some(MouseButton::Left), cx));
    ui.act(|window, cx| window.pointer_up(to, MouseButton::Left, cx));
    ui.settle();
    assert_eq!(
        ui.state(Pane::Upper),
        upper,
        "the drag moved the upper pane"
    );
    assert_eq!(
        ui.selection_in(Pane::Lower)
            .map(|range| (range.start.line, range.end.line)),
        Some((30, 33)),
        "the drag selected other lines below"
    );
}

#[gpui_kit::test]
async fn ac17_a_press_below_the_last_line_changes_nothing_above(cx: &mut TestAppContext) {
    let dir = temp_dir();
    let path = lines_file(&dir, "table.log", &TABLE);
    let mut ui = split(file(&path), cx).await;
    ui.wait_until_indexed("6 lines", &path).await;
    ui.add(&Chip::include("INFO"));
    ui.press("escape");
    ui.wait_for_lower_count(2).await;
    ui.click_number_in(Pane::Upper, 3);
    let upper = ui.state(Pane::Upper);
    let rows = ui.frame_bounds(Pane::Lower);
    let at = point(rows.center().x, rows.bottom() - px(20.));
    ui.click_at(at, 1, Modifiers::default());
    assert_eq!(ui.state(Pane::Upper), upper);
}

#[gpui_kit::test]
async fn ac17_scrollbars_and_border_below_change_nothing_above(cx: &mut TestAppContext) {
    let (_dir, mut ui) = wide_kept(1_000, cx).await;
    ui.scroll_in(Pane::Upper, 400, 0.0);
    ui.click_number_in(Pane::Upper, 410);
    let upper = ui.state(Pane::Upper);
    let lower = ui.pane(Pane::Lower);
    let (thumb, bottom_thumb) = ui.read(|_, cx| {
        let frame = lower.read(cx).frame().expect("no frame yet");
        (
            frame.thumb.expect("no thumb below"),
            frame.bottom_thumb.expect("no thumb at the bottom below"),
        )
    });
    let before = ui.position_in(Pane::Lower);
    ui.drag(thumb.center(), thumb.center() + point(px(0.), px(40.)));
    assert_ne!(
        ui.position_in(Pane::Lower),
        before,
        "the thumb did not scroll"
    );
    assert_eq!(ui.state(Pane::Upper), upper, "the thumb on the right");

    let before = ui.column_in(Pane::Lower);
    ui.drag(
        bottom_thumb.center(),
        bottom_thumb.center() + point(px(40.), px(0.)),
    );
    assert_ne!(
        ui.column_in(Pane::Lower),
        before,
        "the thumb did not scroll"
    );
    assert_eq!(ui.state(Pane::Upper), upper, "the thumb at the bottom");

    let top = f32::from(ui.bounds_of(Pane::Lower).top());
    ui.drag_border_to(top - 30.0);
    assert_eq!(ui.state(Pane::Upper), upper, "the border");
}

// From the upper pane to the lower

#[gpui_kit::test]
async fn ac18_every_row_of_the_table(cx: &mut TestAppContext) {
    let dir = temp_dir();
    let path = lines_file(&dir, "table.log", &TABLE);
    let mut ui = split(file(&path), cx).await;
    ui.wait_until_indexed("6 lines", &path).await;
    ui.add(&Chip::include("error"));
    ui.press("escape");
    ui.wait_for_lower_count(3).await;
    ui.double_click_in(Pane::Lower, 4, 0);
    assert!(
        ui.selection_in(Pane::Lower).is_some(),
        "nothing selected below"
    );
    for (pressed, goes_to, selected) in [
        (2, 2, Some(TextPosition::whole_line(0))),
        (3, 4, None),
        (5, 5, Some(TextPosition::whole_line(2))),
        (6, 5, None),
    ] {
        ui.click_number_in(Pane::Upper, pressed);
        let when = format!("a press on line {pressed}");
        ui.assert_went_to(Pane::Lower, goes_to, &when);
        assert_eq!(ui.selection_in(Pane::Lower), selected, "{when}");
        assert_eq!(
            ui.selection_in(Pane::Upper),
            Some(TextPosition::whole_line(pressed - 1)),
            "{when}: above"
        );
    }
}

#[gpui_kit::test]
async fn ac18_where_the_lower_pane_goes(cx: &mut TestAppContext) {
    let (_dir, mut ui) = hit(cx).await;
    show_in_upper(&mut ui, 50_001);
    ui.click_number_in(Pane::Upper, 50_001);
    ui.assert_went_to(Pane::Lower, 50_001, "a press on a shown line");
    assert_eq!(
        ui.selection_in(Pane::Lower),
        Some(TextPosition::whole_line(50))
    );

    show_in_upper(&mut ui, 50_500);
    ui.click_text_in(Pane::Upper, 50_500, 1);
    ui.assert_went_to(Pane::Lower, 51_001, "a press between two");
    assert_eq!(ui.selection_in(Pane::Lower), None, "a press between two");

    show_in_upper(&mut ui, 5_000);
    ui.click_number_in(Pane::Upper, 5_000);
    ui.assert_went_to(Pane::Lower, 5_001, "a press near the start");
    assert_eq!(ui.selection_in(Pane::Lower), None, "a press near the start");
}

#[gpui_kit::test]
async fn ac18_after_the_last_shown_line_the_last_line(cx: &mut TestAppContext) {
    let (_dir, mut ui) = hit(cx).await;
    ui.remove_all();
    // Lines 1,001 and 10,001 to 19,001.
    ui.add(&Chip::include("hit 1"));
    ui.press("escape");
    ui.wait_for_lower_count(11).await;
    ui.double_click_in(Pane::Lower, 10_001, 0);
    show_in_upper(&mut ui, 50_001);
    ui.click_number_in(Pane::Upper, 50_001);
    ui.assert_went_to(Pane::Lower, 19_001, "a press after the last");
    assert_eq!(ui.position_in(Pane::Lower), ui.end_in(Pane::Lower));
    assert_eq!(ui.selection_in(Pane::Lower), None);
}

#[gpui_kit::test]
async fn ac18_a_chip_that_matches_nothing(cx: &mut TestAppContext) {
    let dir = temp_dir();
    let path = lines_file(&dir, "table.log", &TABLE);
    let mut ui = split(file(&path), cx).await;
    ui.wait_until_indexed("6 lines", &path).await;
    ui.add(&Chip::include("nothing"));
    ui.press("escape");
    ui.wait_for_lower_count(0).await;
    ui.click_number_in(Pane::Upper, 3);
    assert_eq!(ui.position_in(Pane::Lower), (0, 0.0));
    assert_eq!(ui.selection_in(Pane::Lower), None);
    assert_eq!(
        ui.selection_in(Pane::Upper),
        Some(TextPosition::whole_line(2))
    );
}

#[gpui_kit::test]
async fn ac19_a_press_above_does_what_it_did_above(cx: &mut TestAppContext) {
    let (_dir, mut ui) = hit(cx).await;
    show_in_upper(&mut ui, 50_001);
    let position = ui.position_in(Pane::Upper);
    ui.click_number_in(Pane::Upper, 50_003);
    assert_eq!(
        ui.position_in(Pane::Upper),
        position,
        "the upper pane scrolled"
    );
    assert_eq!(
        ui.selection_in(Pane::Upper),
        Some(TextPosition::whole_line(50_002))
    );
    assert!(ui.focused(Pane::Upper), "the keys");
    ui.double_click_in(Pane::Upper, 50_004, 0);
    assert_eq!(
        ui.position_in(Pane::Upper),
        position,
        "the upper pane scrolled"
    );
    assert_eq!(
        ui.selection_in(Pane::Upper),
        Some(
            TextPosition {
                line: 50_003,
                column: 0
            }..TextPosition {
                line: 50_003,
                column: 4
            }
        ),
        "a double click on `miss`"
    );
}

#[gpui_kit::test]
async fn ac19_lines_found_later_do_not_move_the_lower_pane(cx: &mut TestAppContext) {
    let mut ui = endless(200, cx).await;
    ui.scroll_in(Pane::Upper, 1_000_000_000_000, 0.0);
    let number = ui.numbers_in(Pane::Upper)[3];
    let position = ui.position_in(Pane::Upper);
    ui.click_number_in(Pane::Upper, number);
    assert_eq!(
        ui.position_in(Pane::Upper),
        position,
        "the upper pane scrolled"
    );
    assert_eq!(
        ui.selection_in(Pane::Upper),
        Some(TextPosition::whole_line(number - 1))
    );
    assert!(ui.focused(Pane::Upper), "the keys");
    let lower = ui.state(Pane::Lower);
    assert_eq!(
        lower.position,
        ui.end_in(Pane::Lower),
        "not at the last line"
    );
    assert_eq!(lower.selection, None);
    let count = ui.lower_count().unwrap();
    ui.wait_for_lower_at_least(count + 1_000).await;
    assert_eq!(ui.state(Pane::Lower), lower, "lines found later moved it");
    ui.close();
}

#[gpui_kit::test]
async fn ac20_cmd_l_goes_to_any_line_above_and_the_lower_pane_follows(cx: &mut TestAppContext) {
    let (_dir, mut ui) = kept(2_000, cx).await;
    ui.double_click_in(Pane::Lower, 7, 0);

    ui.go_to("1,200");
    assert_eq!(ui.dialogs(), 0, "1,200: the dialog stayed");
    assert!(!ui.shows("Line 1,200 is hidden by the filters."));
    ui.assert_went_to(Pane::Upper, 1_200, "1,200");
    assert_eq!(
        ui.selection_in(Pane::Upper),
        Some(TextPosition::whole_line(1_199))
    );
    ui.assert_went_to(Pane::Lower, 1_201, "1,200");
    assert_eq!(ui.selection_in(Pane::Lower), None, "1,200");

    ui.go_to("301");
    assert_eq!(ui.dialogs(), 0, "301: the dialog stayed");
    ui.assert_went_to(Pane::Upper, 301, "301");
    assert_eq!(
        ui.selection_in(Pane::Upper),
        Some(TextPosition::whole_line(300))
    );
    ui.assert_went_to(Pane::Lower, 301, "301");
    assert_eq!(
        ui.selection_in(Pane::Lower),
        Some(TextPosition::whole_line(100))
    );
}

#[gpui_kit::test]
async fn ac20_cmd_l_to_a_line_not_filtered_yet(cx: &mut TestAppContext) {
    let mut ui = endless(200, cx).await;
    let line = u64::MAX - 5;
    ui.press("secondary-l");
    ui.settle();
    ui.press("secondary-a");
    ui.press("backspace");
    ui.type_text(&line.to_string());
    // The lines the lower pane has at the press: lines found later do not
    // move it (AC-19), so its last line then is where it goes.
    let lower = ui.pane(Pane::Lower);
    let at_press = ui.read(|_, cx| lower.read(cx).viewport());
    let expected = at_press.end();
    assert_ne!(
        expected,
        ScrollPosition::TOP,
        "the lower pane has too few lines to tell"
    );
    ui.press("enter");
    ui.settle();
    assert_eq!(ui.dialogs(), 0, "the dialog stayed");
    let message = format!("Line {} is not filtered yet.", grouped(line));
    assert!(!ui.shows(&message), "'{message}' is shown");
    ui.assert_went_to(Pane::Upper, line, "the line");
    assert_eq!(
        ui.selection_in(Pane::Upper),
        Some(TextPosition::whole_line(line - 1))
    );
    assert_eq!(
        ui.position_in(Pane::Lower),
        (expected.line, expected.offset),
        "not at the last line the lower pane had at the press, of {}",
        at_press.line_count
    );
    ui.close();
}

// Nothing else moves the other pane

/// Gives the keys to `pane` with a press on a line it shows.
fn press_in(ui: &mut Ui, pane: Pane) {
    let number = ui.numbers_in(pane)[3];
    ui.click_text_in(pane, number, 2);
}

#[gpui_kit::test]
async fn ac21_wheel_and_scrollbars_move_only_their_pane(cx: &mut TestAppContext) {
    let (_dir, mut ui) = wide_kept(1_000, cx).await;
    ui.scroll_in(Pane::Upper, 400, 0.0);
    ui.scroll_in(Pane::Lower, 100, 0.0);
    for pane in Pane::BOTH {
        press_in(&mut ui, pane);
        let other = ui.state(pane.other());

        let before = ui.position_in(pane);
        ui.wheel_in(pane, 0.0, -100.0);
        assert_ne!(
            ui.position_in(pane),
            before,
            "the wheel did not scroll the {pane:?} pane"
        );
        assert_eq!(
            ui.state(pane.other()),
            other,
            "the wheel in the {pane:?} pane"
        );

        let before = ui.column_in(pane);
        ui.wheel_in(pane, -80.0, 0.0);
        assert_ne!(
            ui.column_in(pane),
            before,
            "the wheel did not move the {pane:?} pane"
        );
        assert_eq!(
            ui.state(pane.other()),
            other,
            "the wheel sideways in the {pane:?} pane"
        );

        let view = ui.pane(pane);
        let (thumb, bottom_thumb) = ui.read(|_, cx| {
            let frame = view.read(cx).frame().expect("no frame yet");
            (
                frame.thumb.expect("no thumb"),
                frame.bottom_thumb.expect("no thumb at the bottom"),
            )
        });
        let before = ui.position_in(pane);
        ui.drag(thumb.center(), thumb.center() + point(px(0.), px(30.)));
        assert_ne!(
            ui.position_in(pane),
            before,
            "the thumb of the {pane:?} pane"
        );
        assert_eq!(
            ui.state(pane.other()),
            other,
            "the thumb of the {pane:?} pane"
        );

        let before = ui.column_in(pane);
        ui.drag(
            bottom_thumb.center(),
            bottom_thumb.center() - point(px(20.), px(0.)),
        );
        assert_ne!(
            ui.column_in(pane),
            before,
            "the bottom thumb of the {pane:?} pane"
        );
        assert_eq!(
            ui.state(pane.other()),
            other,
            "the bottom thumb of the {pane:?} pane"
        );
    }
}

#[gpui_kit::test]
async fn ac21_a_selection_that_scrolls_by_itself_moves_only_its_pane(cx: &mut TestAppContext) {
    let (_dir, mut ui) = wide_kept(1_000, cx).await;
    ui.scroll_in(Pane::Upper, 400, 0.0);
    ui.scroll_in(Pane::Lower, 100, 0.0);
    for pane in Pane::BOTH {
        let number = ui.numbers_in(pane)[3];
        let from = ui.on_text_in(pane, number, 2);
        ui.act(|window, cx| window.pointer_move(from, None, cx));
        ui.act(|window, cx| window.pointer_down(from, MouseButton::Left, cx));
        let other = ui.state(pane.other());
        let before = ui.position_in(pane);
        let above = point(from.x, ui.bounds_of(pane).top() - px(60.));
        ui.act(|window, cx| window.pointer_move(above, Some(MouseButton::Left), cx));
        let view = ui.pane(pane);
        ui.wait(move |_, cx| {
            let position = view.read(cx).position();
            (position.line, position.offset) != before
        })
        .await;
        ui.idle(10).await;
        ui.act(|window, cx| window.pointer_up(above, MouseButton::Left, cx));
        ui.settle();
        assert_eq!(
            ui.state(pane.other()),
            other,
            "a selection that scrolled the {pane:?} pane"
        );
    }
}

#[gpui_kit::test]
async fn ac21_a_press_does_not_move_the_other_pane_sideways(cx: &mut TestAppContext) {
    let (_dir, mut ui) = wide_kept(1_000, cx).await;
    ui.scroll_in(Pane::Upper, 400, 0.0);
    ui.scroll_column_in(Pane::Upper, 20);
    let upper_column = ui.column_in(Pane::Upper);
    assert_ne!(upper_column, Default::default(), "not sideways above");
    ui.click_number_in(Pane::Upper, 403);
    ui.assert_went_to(Pane::Lower, 403, "a press above");
    assert_eq!(ui.column_in(Pane::Lower), Default::default(), "below");

    ui.scroll_column_in(Pane::Lower, 30);
    let lower_column = ui.column_in(Pane::Lower);
    let number = ui.numbers_in(Pane::Lower)[2];
    ui.click_number_in(Pane::Lower, number);
    ui.assert_went_to(Pane::Upper, number, "a press below");
    assert_eq!(ui.column_in(Pane::Upper), upper_column, "above");
    assert_eq!(
        ui.column_in(Pane::Lower),
        lower_column,
        "below, by its own press"
    );
}

#[gpui_kit::test]
async fn ac16_a_generated_endless_log_too(cx: &mut TestAppContext) {
    let mut ui = endless(100, cx).await;
    let numbers = generated_matches("INFO", 50);
    let number = numbers[20];
    ui.scroll_in(Pane::Lower, 18, 0.0);
    ui.click_number_in(Pane::Lower, number);
    ui.assert_went_to(Pane::Upper, number, "a press below");
    assert_eq!(
        ui.selection_in(Pane::Upper),
        Some(TextPosition::whole_line(number - 1))
    );
    ui.close();
}
