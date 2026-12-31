//! Chips take in the lines that come. Spec M5-3, AC-9 to AC-13. Then a chip
//! that scans while a program saves the file.

use std::fs;

use gpui_kit::{Keystroke, TestAppContext, test::TestWindowExt as _};
use skylog::filter_bar::PROGRESS;

use crate::filter_ui::{Chip, Ui, Way, count_of, cut, grouped, keep_drop, keep_drop_line};
use crate::follow_ui::{
    Log, MODES, WATCH, assert_as_fresh, draw_until, drawn_status, filtered_pane, init, init_polled,
    left_for, on, random, texts_in, wait_for_text, wait_until_it_draws, wait_until_shown, watched,
    window_on,
};
use crate::scan_ui::{Mode, STOP, Scans as _, count_in, is_stopped, size_of};
use crate::split_ui::Split as _;

// AC-9

#[gpui_kit::test]
async fn ac9_a_chip_takes_in_what_is_appended(cx: &mut TestAppContext) {
    init(cx);
    for mode in MODES {
        let mut log = Log::table();
        let mut ui = window_on(mode, &log.path, &[Chip::include("disk")], cx).await;
        let pane = filtered_pane(mode);
        assert_eq!(ui.left_status(), "2 of 6 lines", "{mode:?}");
        assert_eq!(ui.numbers_in(pane), [2, 5], "{mode:?}");
        log.append("DEBUG disk full\n");
        log.append("INFO ok\n");
        ui.wait_for_status("3 of 8 lines").await;
        ui.wait_for_chip(0, |count| count == "3").await;
        assert_eq!(ui.numbers_in(pane), [2, 5, 7], "{mode:?}");
        assert_eq!(
            texts_in(&mut ui, pane).remove(&7).as_deref(),
            Some("DEBUG disk full"),
            "{mode:?}"
        );
    }
}

// AC-10

#[gpui_kit::test]
async fn ac10_a_last_line_that_passes_no_longer(cx: &mut TestAppContext) {
    init(cx);
    for mode in MODES {
        let mut log = Log::table();
        let chip = Chip::include("full$|disk$").regex();
        let mut ui = window_on(mode, &log.path, &[chip], cx).await;
        let pane = filtered_pane(mode);
        assert_eq!(ui.left_status(), "1 of 6 lines", "{mode:?}");
        log.append("INFO disk full");
        ui.wait_for_status("2 of 7 lines").await;
        ui.wait_for_chip(0, |count| count == "2").await;
        assert_eq!(ui.numbers_in(pane), [5, 7], "{mode:?}");
        log.append(" again\n");
        ui.wait_for_status("1 of 7 lines").await;
        ui.wait_for_chip(0, |count| count == "1").await;
        assert_eq!(ui.numbers_in(pane), [5], "{mode:?}");
    }
}

#[gpui_kit::test]
async fn ac10_the_only_line_that_passes_goes(cx: &mut TestAppContext) {
    let mut log = Log::table();
    let chip = Chip::include("full$").regex();
    let mut ui = watched(Mode::Split, &log.path, &[chip], cx).await;
    log.append("INFO disk full");
    ui.wait_for_status("1 of 7 lines").await;
    assert_eq!(ui.numbers_in(filtered_pane(Mode::Split)), [7]);
    log.append(" again\n");
    ui.wait_for_status("0 of 7 lines").await;
    ui.wait_for_chip(0, |count| count == "0").await;
    assert_eq!(ui.numbers_in(filtered_pane(Mode::Split)), [0; 0]);
}

#[gpui_kit::test]
async fn ac10_a_last_line_that_passes_before_and_after(cx: &mut TestAppContext) {
    init(cx);
    for mode in MODES {
        let mut log = Log::table();
        let mut ui = window_on(mode, &log.path, &[Chip::include("full")], cx).await;
        let pane = filtered_pane(mode);
        log.append("INFO disk full");
        ui.wait_for_status("1 of 7 lines").await;
        wait_for_text(&mut ui, pane, 7, "INFO disk full").await;
        log.append(" again\n");
        wait_for_text(&mut ui, pane, 7, "INFO disk full again").await;
        ui.wait_for_chip(0, |count| count == "1").await;
        assert_eq!(ui.left_status(), "1 of 7 lines", "{mode:?}");
        assert_eq!(ui.numbers_in(pane), [7], "{mode:?}");
    }
}

// AC-11

/// What the user does while the lines come.
#[derive(Clone, Copy, Debug)]
enum Meanwhile {
    Nothing,
    /// Two of the chips are off until all lines have come.
    Off,
    /// A chip is added after half of the pieces.
    Added,
    /// A chip is changed by a double click after half of the pieces.
    Changed,
}

/// 2,000 lines of `keep_drop_line` in pieces of 1 to 300 lines. Every third
/// piece ends within a line.
fn pieces(seed: u64) -> Vec<String> {
    let mut state = seed;
    let mut pieces = Vec::new();
    let mut rest = String::new();
    let mut index = 2_000;
    while index < 4_000 {
        let count = (1 + random(&mut state, 300)).min(4_000 - index);
        let mut piece = rest;
        rest = String::new();
        for line in index..index + count {
            piece.push_str(&keep_drop_line(line));
            piece.push('\n');
        }
        index += count;
        if pieces.len() % 3 == 1 {
            let cut = piece.len() - 1 - random(&mut state, 5) as usize;
            rest = piece.split_off(cut);
        }
        pieces.push(piece);
    }
    pieces.push(rest);
    pieces
}

async fn assert_series(mode: Mode, meanwhile: Meanwhile, cx: &mut TestAppContext) {
    let mut log = Log::new("keep.log", &keep_drop(2_000));
    let mut chips = on(&[
        Chip::include("keep"),
        Chip::include("drop 1"),
        Chip::exclude("[37]$").regex(),
    ]);
    let all: Vec<Chip> = chips.iter().map(|(chip, _)| chip.clone()).collect();
    let mut ui = watched(mode, &log.path, &all, cx).await;
    if matches!(meanwhile, Meanwhile::Off) {
        for n in [0, 2] {
            ui.click_chip(n);
            chips[n].1 = false;
        }
        wait_until_shown(&mut ui, &log.path, &chips).await;
    }
    let pieces = pieces(mode as u64 + 7);
    for (n, piece) in pieces.iter().enumerate() {
        log.append(piece);
        // Some pieces come between two frames, others one by one.
        ui.idle(n % 4 * 4).await;
        if n != pieces.len() / 2 {
            continue;
        }
        match meanwhile {
            Meanwhile::Nothing | Meanwhile::Off => {}
            Meanwhile::Added => {
                let chip = Chip::exclude("20");
                ui.add_now(&chip);
                chips.push((chip, true));
            }
            Meanwhile::Changed => {
                ui.double_click_chip_now(1);
                assert_eq!(ui.field(), "drop 1", "a double click");
                ui.enter_now("drop 39", false, false, Way::Enter);
                assert_eq!(ui.chip_count(), 3, "the chip was changed");
                chips[1].0 = Chip::include("drop 39");
            }
        }
    }
    let when = format!("{mode:?}, {meanwhile:?}");
    wait_until_shown(&mut ui, &log.path, &chips).await;
    if matches!(meanwhile, Meanwhile::Off) {
        for n in [0, 2] {
            ui.click_chip(n);
            chips[n].1 = true;
        }
        wait_until_shown(&mut ui, &log.path, &chips).await;
    }
    assert_as_fresh(&mut ui, &log.path, &chips, &when).await;
}

#[gpui_kit::test]
async fn ac11_as_a_fresh_window_split(cx: &mut TestAppContext) {
    assert_series(Mode::Split, Meanwhile::Nothing, cx).await;
}

#[gpui_kit::test]
async fn ac11_as_a_fresh_window_in_place(cx: &mut TestAppContext) {
    assert_series(Mode::InPlace, Meanwhile::Nothing, cx).await;
}

#[gpui_kit::test]
async fn ac11_chips_that_were_off_split(cx: &mut TestAppContext) {
    assert_series(Mode::Split, Meanwhile::Off, cx).await;
}

#[gpui_kit::test]
async fn ac11_chips_that_were_off_in_place(cx: &mut TestAppContext) {
    assert_series(Mode::InPlace, Meanwhile::Off, cx).await;
}

#[gpui_kit::test]
async fn ac11_a_chip_added_meanwhile_split(cx: &mut TestAppContext) {
    assert_series(Mode::Split, Meanwhile::Added, cx).await;
}

#[gpui_kit::test]
async fn ac11_a_chip_added_meanwhile_in_place(cx: &mut TestAppContext) {
    assert_series(Mode::InPlace, Meanwhile::Added, cx).await;
}

#[gpui_kit::test]
async fn ac11_a_chip_changed_meanwhile_split(cx: &mut TestAppContext) {
    assert_series(Mode::Split, Meanwhile::Changed, cx).await;
}

#[gpui_kit::test]
async fn ac11_a_chip_changed_meanwhile_in_place(cx: &mut TestAppContext) {
    assert_series(Mode::InPlace, Meanwhile::Changed, cx).await;
}

/// A chip that has looked at a last line without a line ending, and is off
/// while that line goes on.
#[gpui_kit::test]
async fn ac11_an_open_line_that_goes_on_while_its_chip_is_off(cx: &mut TestAppContext) {
    init(cx);
    for mode in MODES {
        let mut log = Log::table();
        let chips = [Chip::include("full$").regex(), Chip::exclude("late")];
        let mut ui = window_on(mode, &log.path, &chips, cx).await;
        log.append("INFO disk full");
        let mut chips = on(&chips);
        wait_until_shown(&mut ui, &log.path, &chips).await;
        for n in [0, 1] {
            ui.click_chip(n);
            chips[n].1 = false;
        }
        wait_until_shown(&mut ui, &log.path, &chips).await;
        log.append(" too late\nWARN full\nopen");
        wait_until_shown(&mut ui, &log.path, &chips).await;
        for n in [1, 0] {
            ui.click_chip(n);
            chips[n].1 = true;
        }
        wait_until_shown(&mut ui, &log.path, &chips).await;
        assert_as_fresh(&mut ui, &log.path, &chips, &format!("{mode:?}")).await;
    }
}

// AC-12

/// The clock of the executor stands still here, so that what comes is never
/// scanned for longer than 0.2 s of its time, however slow the machine is.
#[gpui_kit::test]
async fn ac12_a_chip_that_is_done_stays_as_it_is(cx: &mut TestAppContext) {
    let mut log = Log::new("keep.log", &keep_drop(2_000));
    let chips = [Chip::include("keep"), Chip::exclude("5")];
    let mut ui = watched(Mode::Split, &log.path, &chips, cx).await;
    ui.settle();
    assert_eq!(ui.item(), (STOP.to_string(), true), "before");
    for n in 0..200 {
        let index = 2_000 + n;
        log.append(&format!("{}\n", keep_drop_line(index)));
        let bytes = fs::read(&log.path).expect("read the test file");
        let left = left_for(&bytes, &on(&chips));
        draw_until(&mut ui, &format!("append {n}"), |window, cx| {
            for chip in 0..chips.len() {
                let count = count_in(window, chip);
                assert!(!count.ends_with('…'), "append {n}: chip {chip}: {count}");
            }
            let bars = window.find_all(PROGRESS).len();
            assert_eq!(bars, 0, "append {n}: bars");
            let (now, right) = drawn_status(window);
            assert!(!right.starts_with("Filtering"), "append {n}: {right}");
            let filter = cx
                .get_menus()
                .expect("the app has menus")
                .into_iter()
                .find(|menu| menu.name.as_ref() == "Filter")
                .expect("no menu Filter");
            let is_grey = filter.items.iter().any(|item| {
                matches!(
                    item,
                    gpui_kit::OwnedMenuItem::Action { name, disabled: true, .. } if name == STOP
                )
            });
            assert!(is_grey, "append {n}: the item {STOP} is not grey");
            now == left
        });
    }
    let keeps = (0..2_200u64)
        .filter(|index| index.is_multiple_of(3))
        .count();
    ui.wait_for_chip(0, |count| count == grouped(keeps as u64))
        .await;
}

// AC-13

/// Adds a chip and stops it with Cmd-. right after the frame that shows it,
/// before it has looked at every line. Another try with another chip if the
/// scan was faster. Returns the number on it.
async fn stopped(ui: &mut Ui) -> u64 {
    let os = ui.read(|_, cx| cx.platform_info().os);
    let key = Keystroke::parse_with_os("secondary-.", os).expect("a keystroke");
    for attempt in 0..20 {
        // Every line has it.
        ui.add_now(&Chip::include(["line", "line line"][attempt % 2]));
        ui.act(|window, cx| window.dispatch_keystroke(key.clone(), cx));
        let count = ui.count_text(0);
        if is_stopped(&count) {
            return count_of(&count);
        }
        ui.remove_chip(0);
    }
    panic!("no scan could be stopped before its end");
}

#[gpui_kit::test]
async fn ac13_a_stopped_chip_stays_stopped(cx: &mut TestAppContext) {
    const LINES: u64 = 500_000;
    init(cx);
    for mode in MODES {
        let mut log = Log::new("line.log", "line line\n".repeat(LINES as usize).as_bytes());
        let mut ui = window_on(mode, &log.path, &[], cx).await;
        let found = stopped(&mut ui).await;
        assert!(found < LINES, "{mode:?}: stopped at its end");
        let before = ui.right();
        for round in 1..=3 {
            let text = format!("{} (stopped)", grouped(found));
            log.append(&"line line\n".repeat(100));
            let lines = format!(" of {} lines", grouped(LINES + 100 * round));
            ui.wait(|window, _| {
                assert_eq!(count_in(window, 0), text, "{mode:?}, append {round}");
                drawn_status(window).0.ends_with(&lines)
            })
            .await;
            for _ in 0..WATCH {
                assert_eq!(ui.count_text(0), text, "{mode:?}, after append {round}");
                ui.idle(1).await;
            }
            assert_eq!(ui.right(), before, "{mode:?}: the right text");
        }
        ui.menu("Filter", "Continue Filtering");
        let all = LINES + 300;
        ui.wait_for_chip(0, |count| count == grouped(all)).await;
        assert_eq!(ui.right(), size_of(&log.path), "{mode:?}: continued");
        ui.close();
    }
}

// A file that is emptied and written again, with nothing changed

#[gpui_kit::test]
async fn a_chip_added_while_the_file_is_empty_gets_its_count(cx: &mut TestAppContext) {
    let mut bytes = keep_drop(2_000);
    let mut log = Log::new("a.log", &bytes);
    init_polled(cx);
    let mut ui = window_on(Mode::Split, &log.path, &[], cx).await;
    // It shows right after a look, so that the next one is far off.
    log.append("keep late\n");
    bytes.extend_from_slice(b"keep late\n");
    ui.wait_for_status("2,001 lines").await;
    ui.scroll_to(1_000, 0.);

    cut(&log.path, 0);
    ui.add(&Chip::include("keep"));
    ui.wait_for_chip(0, |count| count == "0 (incomplete)").await;
    fs::write(&log.path, &bytes).expect("write the file again");

    wait_until_it_draws(&mut ui, "the lines that pass", |window, _| {
        drawn_status(window).0 == "668 of 2,001 lines"
    });
    assert_eq!(ui.chip(0).count, "668");
    assert_eq!(ui.position(), (1_000, 0.), "nothing was loaded again");
    assert_as_fresh(&mut ui, &log.path, &on(&[Chip::include("keep")]), "saved").await;
}
