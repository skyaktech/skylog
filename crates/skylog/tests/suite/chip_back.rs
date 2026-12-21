//! What the first frame shows after the only chip was switched off and on
//! again. Spec 23-2, AC-24 and AC-25.
//!
//! Nothing runs in the background between the click and that frame: what
//! these tests read has to be there without waiting.

use gpui_kit::{AppContext as _, TestAppContext, test::TestWindowExt as _};
use skylog::{
    filter_bar::{CHIP, SWITCH},
    main_view::MATCHES_PANE,
};

use crate::chip_ui::{assert_lines_as_before, looks, rest, table, thousand};
use crate::filter_ui::{Chip, TABLE, Ui};
use crate::scan_ui::Mode;
use crate::split_ui::{Pane, Split as _};

/// Clicks chip 0, and draws no frame.
fn click_only(ui: &mut Ui) {
    ui.cx
        .update_window(ui.window, |_, window, cx| {
            window.within((CHIP, 0usize)).click(SWITCH, cx);
        })
        .expect("the window is open");
}

fn table_rows(numbers: &[u64]) -> Vec<(u64, u64, String)> {
    numbers
        .iter()
        .enumerate()
        .map(|(row, &number)| (row as u64, number, TABLE[number as usize - 1].to_string()))
        .collect()
}

#[gpui_kit::test]
async fn ac24_the_lower_pane_comes_back_with_its_lines(cx: &mut TestAppContext) {
    let (_dir, mut ui) = table(Mode::Split, cx).await;
    ui.add(&Chip::include("error"));
    rest(&mut ui).await;
    let rows = table_rows(&[2, 4, 5]);
    assert_eq!(ui.rows_in(Pane::Lower), rows, "before");
    for round in 0..2 {
        ui.click_chip(0);
        rest(&mut ui).await;
        assert!(!ui.has_lower(), "the lower pane is still there");
        assert_eq!(ui.left_status(), "6 lines", "with the chip off");

        click_only(&mut ui);
        assert!(ui.has(MATCHES_PANE), "round {round}: no lower pane");
        assert_eq!(ui.rows_in(Pane::Lower), rows, "round {round}: its rows");
        assert_eq!(ui.left_status(), "3 of 6 lines", "round {round}");
        assert!(ui.chip(0).on, "the click did not switch the chip on");
        rest(&mut ui).await;
        assert_eq!(ui.rows_in(Pane::Lower), rows, "round {round}: at rest");
    }
}

#[gpui_kit::test]
async fn ac24_the_lower_pane_comes_back_where_it_was(cx: &mut TestAppContext) {
    let (_dir, mut ui) = thousand(Mode::Split, cx).await;
    ui.add(&Chip::include("keep"));
    rest(&mut ui).await;
    ui.scroll_in(Pane::Lower, 100, 7.0);
    let before = looks(&mut ui);
    ui.click_chip(0);
    rest(&mut ui).await;
    assert!(!ui.has_lower(), "the lower pane is still there");
    click_only(&mut ui);
    assert_lines_as_before(&looks(&mut ui), &before, "the first frame");
    assert_eq!(ui.left_status(), "334 of 1,000 lines");
}

#[gpui_kit::test]
async fn ac25_in_place_the_shown_lines_come_back(cx: &mut TestAppContext) {
    let (_dir, mut ui) = table(Mode::InPlace, cx).await;
    ui.add(&Chip::include("error"));
    ui.wait_for_shown(&[2, 4, 5]).await;
    for round in 0..2 {
        ui.click_chip(0);
        ui.wait_for_shown(&[1, 2, 3, 4, 5, 6]).await;
        rest(&mut ui).await;
        click_only(&mut ui);
        assert_eq!(ui.rows(), table_rows(&[2, 4, 5]), "round {round}: the rows");
        assert_eq!(ui.left_status(), "3 of 6 lines", "round {round}");
        assert!(ui.chip(0).on, "the click did not switch the chip on");
    }
}
