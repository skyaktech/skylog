//! Every pane at its end while `Follow` is on. Spec M5-3, AC-18, AC-21 and
//! AC-22.

use std::time::Duration;

use gpui_kit::{Pixels, Size, TestAppContext, px, size};

use crate::files::huge_file;
use crate::filter_ui::{Chip, Ui, file, keep_drop, keep_drop_line};
use crate::find_ui::Find as _;
use crate::follow_ui::{
    Log, MODES, WATCH, Writer, assert_as_fresh, assert_at_ends, assert_follow,
    assert_stays_at_ends, drawn_status, follow, init, off_end, on, wait_until_shown, watched,
    window, window_on,
};
use crate::scan_ui::{Mode, endless_with};
use crate::split_ui::{Pane, Split as _};

// AC-18

/// Frames in a loop while a thread appends, with every pane at its end in
/// each of them.
async fn assert_at_ends_while_lines_come(mode: Mode, chips: &[Chip], cx: &mut TestAppContext) {
    let log = Log::new("keep.log", &keep_drop(1_000));
    let mut ui = window_on(mode, &log.path, chips, cx).await;
    follow(&mut ui);
    let lines = ui.count_in(Pane::Upper);
    let writer = Writer::start(&log, Duration::from_millis(1), |n| {
        // Every tenth piece has no line ending, and the next goes on.
        let end = if n % 10 == 9 { "" } else { "\n" };
        (n < 5_000).then(|| {
            let first = 1_000 + n * 7;
            let lines: Vec<String> = (first..first + 7).map(keep_drop_line).collect();
            lines.join("\n") + end
        })
    });
    let when = format!("{mode:?} with {} chips", chips.len());
    assert_stays_at_ends(&mut ui, 300, &when).await;
    writer.stop();
    wait_until_shown(&mut ui, &log.path, &on(chips)).await;
    assert_stays_at_ends(&mut ui, WATCH, &when).await;
    assert!(
        ui.count_in(Pane::Upper) > lines,
        "{when}: no lines came while it was watched"
    );
    assert_follow(&mut ui, true, &when);
    ui.close();
}

#[gpui_kit::test]
async fn ac18_at_the_end_in_every_frame_while_lines_come(cx: &mut TestAppContext) {
    init(cx);
    // A window that stays, so that closing the others does not end the app.
    let log = Log::table();
    let _first = window_on(Mode::Split, &log.path, &[], cx).await;
    for mode in MODES {
        for chips in [vec![], vec![Chip::include("keep"), Chip::exclude("5")]] {
            assert_at_ends_while_lines_come(mode, &chips, cx).await;
        }
    }
}

fn resize(ui: &mut Ui, to: Size<Pixels>) {
    ui.cx.simulate_window_resize(ui.window, to);
}

#[gpui_kit::test]
async fn ac18_after_the_window_or_the_panes_changed(cx: &mut TestAppContext) {
    init(cx);
    for mode in MODES {
        let mut log = Log::new("keep.log", &keep_drop(1_000));
        let chips = [Chip::include("keep")];
        let mut ui = window_on(mode, &log.path, &chips, cx).await;
        follow(&mut ui);
        type Change = (&'static str, fn(&mut Ui));
        let changes: [Change; 7] = [
            ("a smaller window", |ui| {
                resize(ui, size(px(700.), px(400.)))
            }),
            ("a larger window", |ui| {
                resize(ui, size(px(1300.), px(900.)))
            }),
            ("the find bar came", |ui| ui.open_find()),
            ("the find bar went", |ui| ui.press("escape")),
            ("the mode was switched", |ui| ui.press("secondary-alt-s")),
            ("the mode was switched back", |ui| {
                ui.press("secondary-alt-s")
            }),
            ("the window as at first", |ui| {
                resize(ui, size(px(1100.), px(760.)));
            }),
        ];
        for (n, (what, change)) in changes.into_iter().enumerate() {
            change(&mut ui);
            let when = format!("{mode:?}: {what}");
            assert_stays_at_ends(&mut ui, WATCH, &when).await;
            log.append(&format!("keep late {n}\n"));
            wait_until_shown(&mut ui, &log.path, &on(&chips)).await;
            assert_stays_at_ends(&mut ui, 5, &format!("{when}, and a line came")).await;
            assert_follow(&mut ui, true, &when);
        }
    }
}

#[gpui_kit::test]
async fn ac18_after_the_border_was_dragged(cx: &mut TestAppContext) {
    let log = Log::new("keep.log", &keep_drop(1_000));
    let mut ui = watched(Mode::Split, &log.path, &[Chip::include("keep")], cx).await;
    follow(&mut ui);
    let height = ui.upper_height();
    for y in [250.0, 500.0] {
        ui.drag_border_to(y);
        assert_ne!(ui.upper_height(), height, "the border did not move");
        assert_stays_at_ends(&mut ui, 5, &format!("the border at {y}")).await;
        assert_follow(&mut ui, true, "the border was dragged");
    }
}

#[gpui_kit::test]
async fn ac18_after_other_chips_are_on(cx: &mut TestAppContext) {
    init(cx);
    for mode in MODES {
        let mut log = Log::new("keep.log", &keep_drop(3_000));
        let mut ui = window_on(mode, &log.path, &[], cx).await;
        follow(&mut ui);
        let (keep, drop, five) = (
            Chip::include("keep"),
            Chip::include("drop 1"),
            Chip::exclude("5"),
        );
        // What is done, and the chips after it.
        type Change<'a> = (&'a str, Box<dyn Fn(&mut Ui) + 'a>, Vec<(Chip, bool)>);
        let changes: Vec<Change<'_>> = vec![
            (
                "an include was added",
                Box::new(|ui| ui.add_now(&keep)),
                vec![(keep.clone(), true)],
            ),
            (
                "another include was added",
                Box::new(|ui| ui.add_now(&drop)),
                on(&[keep.clone(), drop.clone()]),
            ),
            (
                "an exclude was added",
                Box::new(|ui| ui.add_now(&five)),
                on(&[keep.clone(), drop.clone(), five.clone()]),
            ),
            (
                "a chip was switched off",
                Box::new(|ui| ui.click_chip_now(0)),
                vec![
                    (keep.clone(), false),
                    (drop.clone(), true),
                    (five.clone(), true),
                ],
            ),
            (
                "a chip was switched on",
                Box::new(|ui| ui.click_chip_now(0)),
                on(&[keep.clone(), drop.clone(), five.clone()]),
            ),
            (
                "a chip was removed",
                Box::new(|ui| ui.remove_chip_now(1)),
                on(&[keep.clone(), five.clone()]),
            ),
            (
                "another chip was removed",
                Box::new(|ui| ui.remove_chip_now(1)),
                vec![(keep.clone(), true)],
            ),
            (
                "the last chip was removed",
                Box::new(|ui| ui.remove_chip_now(0)),
                vec![],
            ),
        ];
        for (what, change, chips) in &changes {
            let when = format!("{mode:?}: {what}");
            change(&mut ui);
            assert_stays_at_ends(&mut ui, WATCH, &when).await;
            wait_until_shown(&mut ui, &log.path, chips).await;
            assert_stays_at_ends(&mut ui, 5, &when).await;
            assert_eq!(
                ui.has_lower(),
                mode == Mode::Split && !chips.is_empty(),
                "{when}: the lower pane"
            );
            log.append("keep 11\ndrop 11\n");
            wait_until_shown(&mut ui, &log.path, chips).await;
            assert_stays_at_ends(&mut ui, 5, &format!("{when}, and lines came")).await;
            assert_follow(&mut ui, true, &when);
        }
    }
}

// AC-21

#[gpui_kit::test]
async fn ac21_a_generated_log_with_a_chip_that_scans(cx: &mut TestAppContext) {
    // One line in 256 has it. More would take ever longer with many threads.
    let mut ui = endless_with("request 00", Mode::Split, cx).await;
    let main = ui.main.clone();
    // One task of the app between two frames: until it has none left may be
    // never while the scan runs.
    ui.wait_in_scan(|_, cx| {
        let lower = main.read(cx).matches_view();
        lower.is_some_and(|view| view.read(cx).viewport().line_count > 0)
    });
    follow(&mut ui);
    let before = ui.count_in(Pane::Lower);
    let mut frame = 0;
    ui.wait_in_scan(|_, cx| {
        let off = off_end(&main, cx);
        assert!(off.is_empty(), "the endless scan, frame {frame}: {off:?}");
        frame += 1;
        frame == 300
    });
    assert!(
        ui.count_in(Pane::Lower) > before,
        "no lines were found meanwhile"
    );
    assert_follow(&mut ui, true, "the endless scan");
    ui.close();
}

// AC-22

#[gpui_kit::test]
async fn ac22_another_file_is_shown_at_its_end(cx: &mut TestAppContext) {
    init(cx);
    for mode in MODES {
        let log = Log::new("keep.log", &keep_drop(1_000));
        let mut other = Log::new("other.log", &keep_drop(10_000));
        let mut chips = on(&[Chip::include("keep"), Chip::include("drop 1")]);
        let mut ui = window_on(
            mode,
            &log.path,
            &[chips[0].0.clone(), chips[1].0.clone()],
            cx,
        )
        .await;
        ui.click_chip(1);
        chips[1].1 = false;
        ui.paste_find("keep 30");
        ui.wait_until("a hit", true, |ui| ui.hit_in(Pane::Upper).is_some())
            .await;
        follow(&mut ui);

        ui.choose(&other.path);
        let main = ui.main.clone();
        ui.wait(move |window, cx| {
            let (left, _) = drawn_status(window);
            let is_new = left.ends_with(" of 10,000 lines");
            // Frames of the log before may still be drawn.
            if is_new {
                let off = off_end(&main, cx);
                assert!(off.is_empty(), "{mode:?}, the new file: {off:?}");
            }
            is_new
        })
        .await;
        wait_until_shown(&mut ui, &other.path, &chips).await;
        let when = format!("{mode:?}: another file");
        assert_stays_at_ends(&mut ui, WATCH, &when).await;
        assert_follow(&mut ui, true, &when);
        assert!(
            ui.states().iter().all(|state| state.selection.is_none()),
            "{when}: something is selected"
        );
        ui.wait_for_log_focus().await;
        assert!(ui.bar_open(), "{when}: the find bar closed");
        assert_eq!(ui.find_text(), "keep 30", "{when}");
        assert_eq!(ui.notice(), "", "{when}");

        other.append("keep late\n");
        wait_until_shown(&mut ui, &other.path, &chips).await;
        assert_stays_at_ends(&mut ui, 5, &when).await;
        // The keys are in the pane: Escape does not close the bar.
        ui.open_find();
        ui.press("escape");
        assert_as_fresh(&mut ui, &other.path, &chips, &when).await;
    }
}

#[gpui_kit::test]
async fn ac22_a_file_that_is_being_indexed(cx: &mut TestAppContext) {
    let huge = huge_file();
    let log = Log::table();
    init(cx);
    let mut ui = window(Mode::Split, file(&log.path), cx).await;
    ui.wait_until_indexed("6 lines", &log.path).await;
    follow(&mut ui);
    ui.choose(&huge.path);
    for _ in 0..1_000_000 {
        assert_at_ends(&mut ui, "while the huge file comes");
        if ui.left_status() == "601 lines" {
            break;
        }
        ui.idle(1).await;
    }
    assert_eq!(ui.left_status(), "601 lines");
    assert_stays_at_ends(&mut ui, WATCH, "the huge file").await;
    assert_eq!(ui.numbers_in(Pane::Upper).last(), Some(&601));
    assert!(ui.status().1.starts_with("Indexing"), "it was indexed");
    assert_follow(&mut ui, true, "the huge file");
    ui.close();
}
