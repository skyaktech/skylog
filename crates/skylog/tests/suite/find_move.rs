//! Where the panes go for a hit, and in which lines it can be. Spec M4-2,
//! AC-17 to AC-20.

use gpui_kit::TestAppContext;
use skylog_core::{scroll::ColumnPosition, selection::TextPosition};

use crate::chip_ui::table;
use crate::files::numbered;
use crate::filter_ui::{Chip, NO_MATCH, Ui};
use crate::find_ui::{Find as _, NOT_FOUND, columns_of};
use crate::match_ui::left_of;
use crate::scan_ui::Mode;
use crate::split_ui::{Pane, Split as _, hit, split_file};

// AC-17

/// A file of 100,000 lines. Line `n` is `row n-1`.
async fn rows(cx: &mut TestAppContext) -> (tempfile::TempDir, Ui) {
    split_file("rows.log", &numbered("row", 100_000), 100_000, cx).await
}

#[gpui_kit::test]
async fn ac17_a_hit_on_screen_does_not_scroll(cx: &mut TestAppContext) {
    let (_dir, mut ui) = rows(cx).await;
    ui.open_find();
    ui.scroll_in(Pane::Upper, 200, 5.0);
    ui.paste_find("row 210");
    ui.wait_hit(Pane::Upper, 211, 0..7, "row 210").await;
    assert_eq!(
        ui.selection_in(Pane::Upper),
        Some(columns_of(210, 0..7)),
        "the columns of the hit"
    );
    assert_eq!(ui.position_in(Pane::Upper), (200, 5.0), "it scrolled");
    ui.paste_find("row 201");
    ui.wait_hit(Pane::Upper, 202, 0..7, "the second row").await;
    assert_eq!(ui.position_in(Pane::Upper), (200, 5.0), "it scrolled");
}

#[gpui_kit::test]
async fn ac17_a_hit_elsewhere_goes_to_the_middle(cx: &mut TestAppContext) {
    let (_dir, mut ui) = rows(cx).await;
    for (text, number) in [
        ("row 50000", 50_001),
        ("row 99997", 99_998),
        ("row 99", 100),
        ("row 3", 4),
        ("row 20202", 20_203),
    ] {
        ui.paste_find(text);
        let end = text.len() as u64;
        ui.wait_hit(Pane::Upper, number, 0..end, text).await;
        ui.assert_went_to(Pane::Upper, number, text);
        // The next search starts at the first line again.
        ui.scroll_in(Pane::Upper, 0, 0.0);
    }
}

#[gpui_kit::test]
async fn ac17_a_line_partly_on_screen_goes_to_the_middle(cx: &mut TestAppContext) {
    let (_dir, mut ui) = rows(cx).await;
    ui.open_find();
    ui.scroll_in(Pane::Upper, 500, 9.0);
    ui.paste_find("row 500");
    ui.wait_hit(Pane::Upper, 501, 0..7, "partly above").await;
    ui.assert_went_to(Pane::Upper, 501, "partly above");

    // Half of the last row is below the edge.
    let height = f32::from(ui.frame_bounds(Pane::Upper).size.height);
    let offset = (9.0 - height % 18.0).rem_euclid(18.0);
    ui.scroll_in(Pane::Upper, 700, offset);
    let last = *ui.numbers_in(Pane::Upper).last().expect("no rows");
    let top = ui.height_in(Pane::Upper, last).expect("the row is drawn");
    assert!(
        top + 18.0 > height + 1.0,
        "line {last} is at {top} px of {height}, and not cut"
    );
    let text = format!("row {}", last - 1);
    ui.paste_find(&text);
    ui.wait_hit(Pane::Upper, last, 0..7, "partly below").await;
    ui.assert_went_to(Pane::Upper, last, "partly below");
}

// AC-18

/// The number of the long line, which is not on the first screen.
const LONG: u64 = 100;

/// 200 lines of 10 columns, and line [`LONG`] with 2,000,000: `needle` at the
/// columns 5, 500 and 1,000,000, `target` at 1,200,000, and 5,000 `y` from
/// 1,500,000 on. Line 200 has `tail`.
fn sideways() -> Vec<u8> {
    let mut long = vec![b'x'; 2_000_000];
    for at in [5, 500, 1_000_000] {
        long[at..at + 6].copy_from_slice(b"needle");
    }
    long[1_200_000..1_200_006].copy_from_slice(b"target");
    long[1_500_000..1_505_000].fill(b'y');
    let mut bytes = Vec::new();
    for number in 1..=200 {
        match number {
            LONG => bytes.extend_from_slice(&long),
            200 => bytes.extend_from_slice(b"short tail"),
            _ => bytes.extend_from_slice(b"short line"),
        }
        bytes.push(b'\n');
    }
    bytes
}

const LEFT: ColumnPosition = ColumnPosition {
    column: 0,
    offset: 0.,
};

#[gpui_kit::test]
async fn ac18_hits_along_a_long_line_and_back(cx: &mut TestAppContext) {
    let (_dir, mut ui) = split_file("long.log", &sideways(), 200, cx).await;
    ui.paste_find("needle");
    ui.wait_hit(Pane::Upper, LONG, 5..11, "the first").await;
    assert_eq!(ui.column_in(Pane::Upper), LEFT, "the first");
    for (key, at) in [
        ("enter", 500),
        ("enter", 1_000_000),
        ("enter", 5),
        ("shift-enter", 1_000_000),
        ("shift-enter", 500),
        ("shift-enter", 5),
    ] {
        ui.press(key);
        let when = format!("{key} to column {at}");
        ui.wait_hit(Pane::Upper, LONG, at..at + 6, &when).await;
        ui.assert_visible_sideways(Pane::Upper, at..at + 6, &when);
        if at == 5 {
            assert_eq!(ui.column_in(Pane::Upper), LEFT, "{when}");
        }
    }
}

#[gpui_kit::test]
async fn ac18_straight_to_a_far_column_of_a_line_not_on_screen(cx: &mut TestAppContext) {
    let (_dir, mut ui) = split_file("long.log", &sideways(), 200, cx).await;
    assert!(!ui.numbers_in(Pane::Upper).contains(&LONG));
    let columns = 1_200_000..1_200_006;
    ui.paste_find("target");
    ui.wait_hit(Pane::Upper, LONG, columns.clone(), "target")
        .await;
    ui.assert_went_to(Pane::Upper, LONG, "target");
    ui.assert_visible_sideways(Pane::Upper, columns.clone(), "target");
    ui.idle(5).await;
    ui.assert_visible_sideways(Pane::Upper, columns, "target, later");

    ui.paste_find("tail");
    ui.wait_hit(Pane::Upper, 200, 6..10, "tail").await;
    assert_eq!(ui.column_in(Pane::Upper), LEFT, "a short line");
}

#[gpui_kit::test]
async fn ac18_a_hit_on_screen_does_not_move_sideways(cx: &mut TestAppContext) {
    let (_dir, mut ui) = split_file("long.log", &sideways(), 200, cx).await;
    ui.paste_find("needle");
    ui.wait_hit(Pane::Upper, LONG, 5..11, "the first").await;
    ui.scroll_column_in(Pane::Upper, 450);
    let column = ui.column_in(Pane::Upper);
    assert_eq!(column.column, 450, "not scrolled");
    ui.press("enter");
    ui.wait_hit(Pane::Upper, LONG, 500..506, "Enter").await;
    assert_eq!(ui.column_in(Pane::Upper), column, "it moved sideways");
}

#[gpui_kit::test]
async fn ac18_a_hit_wider_than_the_text_shows_its_first_column(cx: &mut TestAppContext) {
    let (_dir, mut ui) = split_file("long.log", &sideways(), 200, cx).await;
    ui.open_find();
    ui.set_find_toggles(true, false);
    ui.paste_find("y{5000}");
    let at = 1_500_000;
    ui.wait_hit(Pane::Upper, LONG, at..at + 5_000, "5,000 columns")
        .await;
    ui.assert_visible_sideways(Pane::Upper, at..at + 1, "the first column");
    let view = ui.pane(Pane::Upper);
    let (end, right) = ui.read(|_, cx| {
        let view = view.read(cx);
        let text = view.frame().expect("no frame yet").text;
        (left_of(view, at + 5_000), text.right())
    });
    assert!(end > right, "the hit is not wider than the text");
}

// AC-19

#[gpui_kit::test]
async fn ac19_from_the_upper_pane(cx: &mut TestAppContext) {
    let (_dir, mut ui) = hit(cx).await;
    ui.paste_find("hit 50000");
    ui.wait_hit(Pane::Upper, 50_001, 0..9, "a line shown below")
        .await;
    ui.assert_went_to(Pane::Upper, 50_001, "a line shown below");
    ui.assert_went_to(Pane::Lower, 50_001, "a line shown below");
    assert_eq!(
        ui.selection_in(Pane::Lower),
        Some(TextPosition::whole_line(50)),
        "a line shown below"
    );
    assert!(ui.find_focused(), "the field lost the keys");

    ui.paste_find("miss 60500");
    ui.wait_hit(Pane::Upper, 60_501, 0..10, "a line not shown below")
        .await;
    ui.assert_went_to(Pane::Lower, 61_001, "a line not shown below");
    assert_eq!(
        ui.selection_in(Pane::Lower),
        None,
        "a line not shown below: something is selected"
    );
    assert!(ui.find_focused(), "the field lost the keys");
}

#[gpui_kit::test]
async fn ac19_from_the_lower_pane(cx: &mut TestAppContext) {
    let (_dir, mut ui) = hit(cx).await;
    ui.click_number_in(Pane::Lower, 1);
    ui.type_find("hit");
    ui.wait_hit(Pane::Lower, 1, 0..3, "typed").await;
    ui.press("escape");
    assert!(ui.focused(Pane::Lower), "the lower pane has no keys");
    for number in [1_001, 2_001] {
        ui.press("secondary-g");
        ui.wait_hit(Pane::Lower, number, 0..3, "Cmd-G").await;
        ui.assert_went_to(Pane::Upper, number, "Cmd-G");
        assert_eq!(
            ui.selection_in(Pane::Upper),
            Some(TextPosition::whole_line(number - 1)),
            "the upper pane"
        );
        assert!(ui.focused(Pane::Lower), "the lower pane lost the keys");
        assert!(!ui.focused(Pane::Upper), "the upper pane got the keys");
    }
    ui.paste_find("hit 70000");
    ui.wait_hit(Pane::Lower, 70_001, 0..9, "far away").await;
    ui.assert_went_to(Pane::Lower, 70_001, "far away");
    ui.assert_went_to(Pane::Upper, 70_001, "far away");
}

// AC-20

/// Goes to each of `hits` with Enter and back with Shift-Enter. The first
/// one is found while typing `error`.
async fn check_hits(ui: &mut Ui, pane: Pane, hits: &[(u64, std::ops::Range<u64>)], what: &str) {
    ui.type_find("error");
    let round = [&hits[1..], &hits[..1]].concat();
    let (number, columns) = hits[0].clone();
    ui.wait_hit(pane, number, columns, what).await;
    for (number, columns) in round {
        ui.press("enter");
        ui.wait_hit(pane, number, columns, &format!("{what}, Enter"))
            .await;
    }
    for (number, columns) in hits.iter().rev().cloned() {
        ui.press("shift-enter");
        ui.wait_hit(pane, number, columns, &format!("{what}, Shift-Enter"))
            .await;
    }
    ui.press("escape");
}

#[gpui_kit::test]
async fn ac20_each_pane_while_split(cx: &mut TestAppContext) {
    let (_dir, mut ui) = table(Mode::Split, cx).await;
    ui.add(&Chip::include("disk"));
    ui.press("escape");
    ui.wait_for_lower_count(2).await;
    ui.click_number_in(Pane::Lower, 2);
    check_hits(&mut ui, Pane::Lower, &[(2, 0..5), (5, 5..10)], "below").await;
    ui.click_number_in(Pane::Upper, 1);
    check_hits(
        &mut ui,
        Pane::Upper,
        &[(2, 0..5), (4, 10..15), (5, 5..10)],
        "above",
    )
    .await;
}

#[gpui_kit::test]
async fn ac20_in_place(cx: &mut TestAppContext) {
    let (_dir, mut ui) = table(Mode::InPlace, cx).await;
    ui.add(&Chip::include("disk"));
    ui.press("escape");
    ui.wait_for_shown(&[2, 5]).await;
    check_hits(&mut ui, Pane::Upper, &[(2, 0..5), (5, 5..10)], "in place").await;
}

#[gpui_kit::test]
async fn ac20_a_chip_that_matches_nothing(cx: &mut TestAppContext) {
    let (_dir, mut ui) = table(Mode::InPlace, cx).await;
    ui.add(&Chip::include("zebra"));
    ui.press("escape");
    // No lines are shown before the chip has looked at any, too. The message
    // comes once what is shown is the result for the whole log.
    ui.wait_for("the message", true, |ui| ui.shows(NO_MATCH))
        .await;
    ui.wait_for_shown(&[]).await;
    ui.type_find("error");
    ui.wait_notice(NOT_FOUND, "in place").await;
    assert_eq!(ui.hit_in(Pane::Upper), None, "in place");
    ui.press("escape");

    ui.press("secondary-alt-s");
    ui.wait_for_lower_count(0).await;
    ui.wait_for_log_focus().await;
    ui.press("secondary-alt-down");
    assert!(ui.focused(Pane::Lower), "the lower pane has no keys");
    ui.type_find("error");
    ui.wait_notice(NOT_FOUND, "the lower pane").await;
    assert_eq!(ui.hit_in(Pane::Lower), None, "the lower pane");
    assert_eq!(ui.hit_in(Pane::Upper), None, "the upper pane");
}
