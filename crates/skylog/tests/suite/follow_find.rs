//! The find bar with lines that come. Spec M5-3, AC-31 to AC-33.

use std::collections::BTreeSet;

use gpui_kit::TestAppContext;
use skylog::find_bar::NOTICE;

use crate::files::huge_file;
use crate::filter_ui::{Chip, Ui, file, is_final, keep_drop, keep_drop_line, status_text};
use crate::find_ui::{Find as _, NOT_FOUND, NOT_FOUND_SO_FAR};
use crate::follow_ui::{Log, MODES, init, on, wait_until_shown, watched, window, window_on};
use crate::scan_ui::Mode;
use crate::split_ui::{Pane, Split as _};

/// Waits for `Not found`, with no frame before it that shows
/// `Not found so far`.
async fn wait_for_not_found(ui: &mut Ui, when: &str) {
    ui.wait(|window, _| {
        let notice = status_text(window, NOTICE);
        assert_ne!(notice, NOT_FOUND_SO_FAR, "{when}");
        notice == NOT_FOUND
    })
    .await;
}

// AC-31

#[gpui_kit::test]
async fn ac31_a_search_finds_a_line_that_came(cx: &mut TestAppContext) {
    let mut log = Log::table();
    let mut ui = watched(Mode::Split, &log.path, &[], cx).await;
    log.append("ERROR late\n");
    ui.wait_for_status("7 lines").await;
    ui.type_find("late");
    ui.wait_hit(Pane::Upper, 7, 6..10, "late").await;
    ui.wait_notice("", "late").await;
}

#[gpui_kit::test]
async fn ac31_hits_in_lines_that_came_are_colored(cx: &mut TestAppContext) {
    init(cx);
    for mode in MODES {
        let mut log = Log::table();
        let mut ui = window_on(mode, &log.path, &[], cx).await;
        ui.type_find("disk");
        ui.wait_hit(Pane::Upper, 2, 6..10, "disk").await;
        for n in 0..20 {
            log.append(&format!("late {n:02} disk\n"));
        }
        ui.wait_for_status("26 lines").await;
        let (color, current) = ui.find_colors();
        let cells = ui.cells_in(Pane::Upper);
        // The current hit stays where it was.
        let expected: BTreeSet<(u64, u64)> = [(2, 6), (5, 11)]
            .into_iter()
            .chain((7..=26).map(|number| (number, 8)))
            .flat_map(|(number, first)| (first..first + 4).map(move |column| (number, column)))
            .collect();
        assert_eq!(cells.keys().copied().collect::<BTreeSet<_>>(), expected);
        for ((number, column), found) in cells {
            let wanted = if number == 2 { current } else { color };
            assert_eq!(found, wanted, "{mode:?}: line {number}, column {column}");
        }
        assert_eq!(ui.hit_in(Pane::Upper), Some((2, 6..10)), "{mode:?}");
        // The next search goes on into the lines that came.
        ui.press("enter");
        ui.wait_hit(Pane::Upper, 5, 11..15, "Enter").await;
        ui.press("enter");
        ui.wait_hit(Pane::Upper, 7, 8..12, "Enter again").await;
    }
}

#[gpui_kit::test]
async fn ac31_a_hit_among_the_lines_of_a_chip(cx: &mut TestAppContext) {
    let mut log = Log::new("keep.log", &keep_drop(300));
    let chips = [Chip::include("keep")];
    let mut ui = watched(Mode::Split, &log.path, &chips, cx).await;
    ui.press("secondary-alt-down");
    assert!(ui.focused(Pane::Lower));
    log.append("drop late\nkeep late\n");
    wait_until_shown(&mut ui, &log.path, &on(&chips)).await;
    ui.type_find("late");
    ui.wait_hit(Pane::Lower, 302, 5..9, "late below").await;
}

// AC-32

#[gpui_kit::test]
async fn ac32_while_the_file_was_not_indexed_once(cx: &mut TestAppContext) {
    let huge = huge_file();
    init(cx);
    let mut ui = window(Mode::Split, file(&huge.path), cx).await;
    ui.wait_for_status("601 lines").await;
    ui.paste_find("zebra");
    ui.wait_notice(NOT_FOUND_SO_FAR, "while indexed").await;
    ui.close();
}

#[gpui_kit::test]
async fn ac32_lines_that_came_since_do_not_bring_it_back(cx: &mut TestAppContext) {
    init(cx);
    for mode in MODES {
        let mut log = Log::new("keep.log", &keep_drop(2_000));
        let chips = [Chip::include("keep")];
        let mut ui = window_on(mode, &log.path, &chips, cx).await;
        if mode == Mode::Split {
            ui.press("secondary-alt-down");
            assert!(ui.focused(Pane::Lower));
        }
        for round in 0..20 {
            let first = 2_000 + round * 100;
            let lines: String = (first..first + 100)
                .map(|index| format!("{}\n", keep_drop_line(index)))
                .collect();
            log.append(&lines);
            wait_until_shown(&mut ui, &log.path, &on(&chips)).await;
            let when = format!("{mode:?}, round {round}");
            ui.paste_find("zebra");
            wait_for_not_found(&mut ui, &when).await;
            ui.empty_find();
            ui.wait_notice("", &when).await;
        }
    }
}

#[gpui_kit::test]
async fn ac32_without_chips(cx: &mut TestAppContext) {
    let mut log = Log::new("keep.log", &keep_drop(2_000));
    let mut ui = watched(Mode::Split, &log.path, &[], cx).await;
    for round in 0..20 {
        log.append("late\nand open");
        // The lines may come before, during or after the search.
        ui.idle(round % 4).await;
        ui.paste_find("zebra");
        wait_for_not_found(&mut ui, &format!("round {round}")).await;
        ui.empty_find();
        ui.wait_notice("", "emptied").await;
    }
    wait_until_shown(&mut ui, &log.path, &[]).await;
    ui.paste_find("zebra");
    wait_for_not_found(&mut ui, "all lines came").await;
}

// AC-33

#[gpui_kit::test]
async fn ac33_right_after_a_chip_shows_its_final_number_in_place(cx: &mut TestAppContext) {
    let log = Log::new("keep.log", &keep_drop(20_000));
    let mut ui = watched(Mode::InPlace, &log.path, &[], cx).await;
    for round in 0..50 {
        let when = format!("round {round}");
        ui.add_now(&Chip::include(&format!("nothing {round}")));
        ui.wait_for_chip(0, is_final).await;
        ui.paste_find("keep");
        wait_for_not_found(&mut ui, &when).await;
        assert_eq!(ui.chip(0).count, "0", "{when}");
        ui.empty_find();
        ui.remove_chip(0);
        ui.wait_notice("", &when).await;
    }
}

#[gpui_kit::test]
async fn ac33_right_after_a_chip_shows_its_final_number_below(cx: &mut TestAppContext) {
    let log = Log::new("keep.log", &keep_drop(20_000));
    let chips = [Chip::include("keep")];
    let mut ui = watched(Mode::Split, &log.path, &chips, cx).await;
    ui.press("secondary-alt-down");
    assert!(ui.focused(Pane::Lower));
    for round in 0..50 {
        let when = format!("round {round}");
        ui.add_now(&Chip::include(&format!("nothing {round}")));
        ui.wait_for_chip(1, is_final).await;
        // Only lines that do not pass have it.
        ui.paste_find("drop");
        wait_for_not_found(&mut ui, &when).await;
        ui.empty_find();
        ui.remove_chip(1);
        ui.wait_notice("", &when).await;
    }
}
