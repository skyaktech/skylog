//! The colors of the hits on screen. Spec M4-2, AC-21 to AC-23.
//!
//! What the chips color is taken from a frame without the bar.

use std::collections::BTreeSet;

use gpui_kit::{Hsla, TestAppContext, component::ThemeMode};
use skylog::find_bar::CLOSE;

use crate::chip_ui::table;
use crate::filter_ui::{Chip, Ui};
use crate::find_ui::{Cells, Find as _, Hit, NOTHING, endless_search, generated_hits, over};
use crate::match_ui::{Colors as _, split_table};
use crate::scan_ui::Mode;
use crate::split_ui::{Pane, Split as _};

/// The hits of `error` in the table.
fn errors() -> [Hit; 3] {
    [(2, 0..5), (4, 10..15), (5, 5..10)]
}

/// `below` with `hits` over it, `current` among them in its own color.
fn expected(ui: &mut Ui, below: &Cells, hits: &[Hit], current: Option<&Hit>) -> Cells {
    let (find, current_color) = ui.find_colors();
    let cells = over(below.clone(), hits, find);
    match current {
        Some(hit) => over(cells, std::slice::from_ref(hit), current_color),
        None => cells,
    }
}

/// Asserts that just the columns of `hits` are colored, in one of the two
/// colors: the hit may have been found by now. Until it is, the hit of the
/// text before is still selected, and may have the color of the current hit.
#[track_caller]
fn assert_all_colored(ui: &mut Ui, pane: Pane, hits: &[Hit], when: &str) {
    let (find, current) = ui.find_colors();
    let before = ui.hit_in(pane);
    let mut cells = ui.cells_in(pane);
    let wanted: BTreeSet<_> = over(Cells::new(), hits, find).into_keys().collect();
    if let Some((number, columns)) = before {
        cells.retain(|at, color| {
            let selected = at.0 == number && columns.contains(&at.1);
            wanted.contains(at) || !selected || *color != current
        });
    }
    let columns: BTreeSet<_> = cells.keys().copied().collect();
    assert_eq!(columns, wanted, "{when}: the columns with a color");
    for (at, color) in cells {
        assert!(
            color == find || color == current,
            "{when}: {at:?} has the color {color:?}"
        );
    }
}

// AC-21

#[gpui_kit::test]
async fn ac21_the_first_frame_after_a_change_has_all_hits(cx: &mut TestAppContext) {
    let (_dir, mut ui) = split_table(cx).await;
    ui.open_find();
    assert!(ui.cells_in(Pane::Upper).is_empty(), "an empty field");
    ui.paste_find("error");
    assert_all_colored(&mut ui, Pane::Upper, &errors(), "typed");
    ui.set_find_toggles(false, true);
    assert_all_colored(&mut ui, Pane::Upper, &errors()[2..], "Match case");
    ui.set_find_toggles(true, true);
    ui.paste_find("a.b");
    let hits = [(2, 11..14), (3, 6..9)];
    assert_all_colored(&mut ui, Pane::Upper, &hits, "a regex");
    ui.set_find_toggles(false, true);
    assert_all_colored(&mut ui, Pane::Upper, &hits[..1], "Regex off");
    ui.empty_find();
    assert!(ui.cells_in(Pane::Upper).is_empty(), "emptied");
}

#[gpui_kit::test]
async fn ac21_during_a_search_that_never_ends(cx: &mut TestAppContext) {
    let mut ui = endless_search(Mode::Split, cx).await;
    assert!(ui.cells_in(Pane::Upper).is_empty(), "{NOTHING}");
    ui.paste_find("INFO");
    let last = *ui.numbers_in(Pane::Upper).last().expect("no rows");
    let hits: Vec<Hit> = generated_hits("INFO", 1)
        .take_while(|(number, _)| *number <= last)
        .collect();
    assert!(hits.len() > 5, "only {} hits on screen", hits.len());
    assert_all_colored(&mut ui, Pane::Upper, &hits, "INFO");
    ui.close();
}

#[gpui_kit::test]
async fn ac21_both_panes_and_the_current_hit_only_in_its_pane(cx: &mut TestAppContext) {
    let (_dir, mut ui) = split_table(cx).await;
    ui.add(&Chip::include("disk"));
    ui.press("escape");
    ui.wait_for_lower_count(2).await;
    let shown_below = [(2, 0..5), (5, 5..10)];
    for pane in Pane::BOTH {
        ui.click_number_in(pane, 2);
        let before = Pane::BOTH.map(|pane| ui.cells_in(pane));
        assert!(!before[1].is_empty(), "the chip colors nothing below");
        ui.type_find("error");
        ui.wait_hit(pane, 2, 0..5, "error").await;
        let current = (2, 0..5);
        let of = |each: Pane| (each == pane).then_some(&current);
        let above = expected(&mut ui, &before[0], &errors(), of(Pane::Upper));
        let below = expected(&mut ui, &before[1], &shown_below, of(Pane::Lower));
        assert_eq!(
            ui.cells_in(Pane::Upper),
            above,
            "above, the hit in {pane:?}"
        );
        assert_eq!(
            ui.cells_in(Pane::Lower),
            below,
            "below, the hit in {pane:?}"
        );

        if pane == Pane::Upper {
            ui.press("escape");
        } else {
            ui.click(CLOSE);
        }
        for (each, before) in Pane::BOTH.into_iter().zip(&before) {
            assert_eq!(&ui.cells_in(each), before, "{each:?}: after closing");
        }
    }
}

// AC-22

#[gpui_kit::test]
async fn ac22_the_two_colors_and_those_of_eight_chips(cx: &mut TestAppContext) {
    let (_dir, mut ui) = split_table(cx).await;
    for text in [
        "info", "error", "debug", "warn", "disk", "idle", "slow", "start",
    ] {
        ui.add(&Chip::include(text));
    }
    ui.press("escape");
    ui.wait_until_scanned().await;
    for mode in [ThemeMode::Dark, ThemeMode::Light] {
        ui.set_theme(mode);
        let (find, current) = ui.find_colors();
        assert_ne!(find, current, "{mode:?}: the two colors");
        let mut drawn: Vec<Hsla> = Vec::new();
        for color in ui.cells_in(Pane::Upper).into_values() {
            if !drawn.contains(&color) {
                drawn.push(color);
            }
        }
        assert_eq!(drawn.len(), 8, "{mode:?}: the colors of the chips");
        for (what, color) in [("find_color", find), ("current_hit_color", current)] {
            assert!(
                !drawn.contains(&color),
                "{mode:?}: {what} is that of a chip"
            );
            assert!(color.a > 0.0, "{mode:?}: {what} cannot be seen");
        }
    }
}

#[gpui_kit::test]
async fn ac22_a_hit_lies_over_a_chip(cx: &mut TestAppContext) {
    let (_dir, mut ui) = split_table(cx).await;
    ui.add(&Chip::include("error"));
    ui.press("escape");
    ui.wait_for_lower_count(3).await;
    let before = Pane::BOTH.map(|pane| ui.cells_in(pane));
    let strips = Pane::BOTH.map(|pane| ui.striped_in(pane));
    assert_eq!(strips[0], [2, 4, 5], "the strips before");

    ui.type_find("or d");
    ui.wait_hit(Pane::Upper, 2, 3..7, "or d").await;
    let hits = [(2, 3..7), (5, 8..12)];
    let above = expected(&mut ui, &before[0], &hits, Some(&hits[0]));
    let below = expected(&mut ui, &before[1], &hits, None);
    assert_eq!(ui.cells_in(Pane::Upper), above, "above");
    assert_eq!(ui.cells_in(Pane::Lower), below, "below");
    // Left of the hit, the chip.
    assert_eq!(above[&(2, 2)], before[0][&(2, 2)]);
    assert_eq!(
        Pane::BOTH.map(|pane| ui.striped_in(pane)),
        strips,
        "the strips"
    );
}

// AC-23

#[gpui_kit::test]
async fn ac23_another_selection_takes_the_color_of_the_current_hit(cx: &mut TestAppContext) {
    let (_dir, mut ui) = table(Mode::Split, cx).await;
    ui.type_find("error");
    let none = Cells::new();
    let hits = errors();
    ui.wait_hit(Pane::Upper, 2, 0..5, "typed").await;
    let first = expected(&mut ui, &none, &hits, Some(&hits[0]));
    assert_eq!(ui.cells_in(Pane::Upper), first, "typed");
    ui.press("enter");
    ui.wait_hit(Pane::Upper, 4, 10..15, "Enter").await;
    let second = expected(&mut ui, &none, &hits, Some(&hits[1]));
    assert_eq!(ui.cells_in(Pane::Upper), second, "Enter");

    ui.click_number(6);
    let without = expected(&mut ui, &none, &hits, None);
    assert_eq!(ui.cells_in(Pane::Upper), without, "a click elsewhere");
    ui.press("secondary-shift-g");
    ui.wait_hit(Pane::Upper, 5, 5..10, "Cmd-Shift-G").await;
    let third = expected(&mut ui, &none, &hits, Some(&hits[2]));
    assert_eq!(ui.cells_in(Pane::Upper), third, "Cmd-Shift-G");
}
