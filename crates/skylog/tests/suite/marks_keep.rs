//! What keeps the marks, what does not, and that the window comes to rest.
//! Spec M6-1, AC-24 to AC-28.

use std::{fs::OpenOptions, os::unix::fs::FileExt as _};

use gpui_kit::{TestAppContext, px, size};
use skylog::app::{MIN_WINDOW_HEIGHT, MIN_WINDOW_WIDTH};

use crate::chip_ui::{rest, table};
use crate::filter_ui::{Chip, TABLE, Ui, Way, cut, lines_file};
use crate::find_ui::{Find as _, WATCH};
use crate::follow_ui::{
    Log, MODES, init, init_unwatched, wait_for_text, wait_until_shown, watched, window_on,
};
use crate::marks_ui::{
    CLEAR, MENU, Marks as _, NEXT_KEY, PREVIOUS_KEY, TOGGLE_KEY, in_place_disk, split_disk,
};
use crate::scan_ui::Mode;
use crate::split_ui::{Pane, Split as _};

const MARKS: [u64; 3] = [2, 3, 5];

fn mark(ui: &mut Ui, numbers: &[u64]) {
    for &number in numbers {
        ui.press_margin(Pane::Upper, number);
    }
    ui.assert_marked(numbers, "marked");
}

// AC-24

#[gpui_kit::test]
async fn ac24_marks_stay_when_chips_change(cx: &mut TestAppContext) {
    for mode in MODES {
        let (_dir, mut ui) = table(mode, cx).await;
        mark(&mut ui, &MARKS);
        let shown = async |ui: &mut Ui, numbers: &[u64], when: &str| {
            let when = format!("{mode:?}: {when}");
            rest(ui).await;
            let pane = if ui.has_lower() {
                Pane::Lower
            } else {
                Pane::Upper
            };
            assert_eq!(ui.numbers_in(pane), numbers, "{when}: the lines");
            ui.assert_marked(&MARKS, &when);
        };
        ui.add(&Chip::include("disk"));
        shown(&mut ui, &[2, 5], "an include").await;
        ui.add(&Chip::exclude("info"));
        shown(&mut ui, &[2], "an exclude").await;
        ui.click_chip(1);
        shown(&mut ui, &[2, 5], "the exclude off").await;
        ui.click_chip(1);
        shown(&mut ui, &[2], "the exclude on").await;
        ui.double_click_chip(0);
        ui.enter("debug", false, false, Way::Enter);
        shown(&mut ui, &[3, 6], "the include changed").await;
        ui.remove_chip(1);
        shown(&mut ui, &[3, 6], "the exclude removed").await;
        ui.remove_chip(0);
        shown(&mut ui, &[1, 2, 3, 4, 5, 6], "without chips").await;
    }
}

#[gpui_kit::test]
async fn ac24_marks_stay_when_the_mode_is_switched(cx: &mut TestAppContext) {
    let (_dir, mut ui) = split_disk(cx).await;
    mark(&mut ui, &MARKS);
    for round in 0..2 {
        ui.switch();
        rest(&mut ui).await;
        assert!(ui.is_in_place());
        ui.assert_marked(&MARKS, &format!("in place, round {round}"));
        ui.switch();
        rest(&mut ui).await;
        assert!(ui.has_lower());
        ui.assert_marked(&MARKS, &format!("split, round {round}"));
    }
}

#[gpui_kit::test]
async fn ac24_marks_stay_when_the_find_bar_comes_and_goes(cx: &mut TestAppContext) {
    let (_dir, mut ui) = split_disk(cx).await;
    mark(&mut ui, &MARKS);
    ui.open_find();
    ui.assert_marked(&MARKS, "with the find bar");
    ui.type_find("error");
    ui.wait_hit(Pane::Upper, 2, 0..5, "typed").await;
    ui.assert_marked(&MARKS, "with a hit");
    ui.press("escape");
    ui.settle();
    assert!(!ui.bar_open(), "the find bar is open");
    ui.assert_marked(&MARKS, "without the find bar");
}

#[gpui_kit::test]
async fn ac24_marks_stay_when_the_window_is_resized(cx: &mut TestAppContext) {
    let (_dir, mut ui) = split_disk(cx).await;
    mark(&mut ui, &MARKS);
    for (width, height) in [
        (MIN_WINDOW_WIDTH, MIN_WINDOW_HEIGHT),
        (1_300.0, 900.0),
        (1_100.0, 760.0),
    ] {
        ui.cx
            .simulate_window_resize(ui.window, size(px(width), px(height)));
        ui.settle();
        ui.assert_marked(&MARKS, &format!("{width} x {height}"));
    }
}

// AC-25

#[gpui_kit::test]
async fn ac25_marks_stay_when_lines_are_appended(cx: &mut TestAppContext) {
    init(cx);
    let chips = [Chip::include("disk")];
    for mode in MODES {
        let mut log = Log::table();
        let mut ui = window_on(mode, &log.path, &[], cx).await;
        mark(&mut ui, &[2, 3, 6]);
        log.append("INFO disk\n");
        wait_for_text(&mut ui, Pane::Upper, 7, "INFO disk").await;
        ui.assert_marked(&[2, 3, 6], &format!("{mode:?}: one line"));

        ui.add(&chips[0]);
        rest(&mut ui).await;
        log.append(&"WARN disk\nDEBUG more\n".repeat(1_000));
        wait_until_shown(&mut ui, &log.path, &crate::follow_ui::on(&chips)).await;
        rest(&mut ui).await;
        ui.assert_marked(&[2, 3, 6], &format!("{mode:?}: 2,000 lines"));
    }
}

#[gpui_kit::test]
async fn ac25_the_mark_of_a_last_line_that_goes_on(cx: &mut TestAppContext) {
    init(cx);
    for mode in MODES {
        let mut log = Log::table();
        let mut ui = window_on(mode, &log.path, &[], cx).await;
        log.append("WARN ha");
        wait_for_text(&mut ui, Pane::Upper, 7, "WARN ha").await;
        mark(&mut ui, &[7]);
        log.append("lf\n");
        wait_for_text(&mut ui, Pane::Upper, 7, "WARN half").await;
        ui.assert_marked(&[7], &format!("{mode:?}: the line went on"));
        log.append("INFO next\n");
        wait_for_text(&mut ui, Pane::Upper, 8, "INFO next").await;
        ui.assert_marked(&[7], &format!("{mode:?}: one more line"));
    }
}

// AC-26

/// Asserts that no line is marked, for some frames, that there is no mark to
/// go to, and that lines can be marked anew.
async fn assert_marks_went(ui: &mut Ui, when: &str) {
    ui.assert_marked(&[], when);
    let states = ui.states();
    for key in [NEXT_KEY, PREVIOUS_KEY] {
        ui.press(key);
        ui.assert_states_stay(&states, &format!("{when}: {key}"))
            .await;
    }
    ui.assert_marked(&[], &format!("{when}, later"));
    ui.press_margin(Pane::Upper, 1);
    ui.assert_marked(&[1], &format!("{when}, a new mark"));
}

#[gpui_kit::test]
async fn ac26_a_file_cut_to_nothing(cx: &mut TestAppContext) {
    let mut log = Log::table();
    let chips = [Chip::include("disk")];
    let mut ui = watched(Mode::Split, &log.path, &chips, cx).await;
    mark(&mut ui, &MARKS);
    cut(&log.path, 0);
    ui.wait_until("the lines of the log", 0, |ui| ui.count_in(Pane::Upper))
        .await;
    ui.assert_marked(&[], "cut to nothing");
    // The new lines have the numbers of the marked ones.
    log.append("new disk\nnew disk\nnew disk\n");
    wait_for_text(&mut ui, Pane::Upper, 3, "new disk").await;
    ui.wait_for_lower_count(3).await;
    assert_marks_went(&mut ui, "new lines after a cut to nothing").await;
}

/// Lines 2 and 3 are still there, as they were.
#[gpui_kit::test]
async fn ac26_a_file_cut_after_line_3(cx: &mut TestAppContext) {
    let log = Log::table();
    let mut ui = watched(Mode::Split, &log.path, &[], cx).await;
    mark(&mut ui, &MARKS);
    let len: usize = TABLE[..3].iter().map(|line| line.len() + 1).sum();
    cut(&log.path, len as u64);
    ui.wait_until("the lines of the log", 3, |ui| ui.count_in(Pane::Upper))
        .await;
    assert_marks_went(&mut ui, "cut after line 3").await;
}

#[gpui_kit::test]
async fn ac26_a_file_rewritten_in_place(cx: &mut TestAppContext) {
    let log = Log::table();
    let mut ui = watched(Mode::Split, &log.path, &[], cx).await;
    mark(&mut ui, &MARKS);
    OpenOptions::new()
        .write(true)
        .open(&log.path)
        .expect("open the test file to write in place")
        .write_all_at(b"x", 0)
        .expect("write in place");
    wait_for_text(&mut ui, Pane::Upper, 1, "xNFO start").await;
    assert_marks_went(&mut ui, "rewritten").await;
}

#[gpui_kit::test]
async fn ac26_another_file_renamed_over_the_path(cx: &mut TestAppContext) {
    init(cx);
    let chips = [Chip::include("disk")];
    for mode in MODES {
        let log = Log::table();
        let mut ui = window_on(mode, &log.path, &[], cx).await;
        mark(&mut ui, &MARKS);
        ui.add(&chips[0]);
        rest(&mut ui).await;
        log.replace(&b"other disk\n".repeat(8));
        let pane = Pane::Upper;
        wait_for_text(&mut ui, pane, 8, "other disk").await;
        wait_until_shown(&mut ui, &log.path, &crate::follow_ui::on(&chips)).await;
        rest(&mut ui).await;
        assert_marks_went(&mut ui, &format!("{mode:?}: replaced")).await;
    }
}

#[gpui_kit::test]
async fn ac26_another_file_is_opened(cx: &mut TestAppContext) {
    let (dir, mut ui) = split_disk(cx).await;
    mark(&mut ui, &MARKS);
    let second = lines_file(&dir, "second.log", &["disk"; 9]);
    ui.choose(&second);
    ui.wait_until("the lines of the log", 9, |ui| ui.count_in(Pane::Upper))
        .await;
    ui.wait_for_lower_count(9).await;
    ui.wait_for_log_focus().await;
    assert_marks_went(&mut ui, "another file").await;

    // The marks do not come back with the first file.
    ui.choose(&dir.path().join("table.log"));
    ui.wait_until("the lines of the log", 6, |ui| ui.count_in(Pane::Upper))
        .await;
    ui.wait_for_lower_count(2).await;
    ui.idle(WATCH).await;
    ui.assert_marked(&[], "the first file again");
}

// AC-27

#[gpui_kit::test]
async fn ac27_each_window_has_marks_of_its_own(cx: &mut TestAppContext) {
    init_unwatched(cx);
    let log = Log::table();
    let mut first = window_on(Mode::Split, &log.path, &[], cx).await;
    let mut second = window_on(Mode::Split, &log.path, &[], cx).await;
    mark(&mut first, &[2, 5]);
    second.assert_marked(&[], "the second window");
    second.click_number(3);
    second.press(TOGGLE_KEY);
    second.assert_marked(&[3], "the second window, after Cmd-D");
    first.assert_marked(&[2, 5], "the first window");
    second.menu(MENU, CLEAR);
    second.assert_marked(&[], "the second window, cleared");
    first.assert_marked(&[2, 5], "the first window, later");
}

// AC-28

#[gpui_kit::test]
async fn ac28_the_window_comes_to_rest(cx: &mut TestAppContext) {
    for mode in MODES {
        let (_dir, mut ui) = match mode {
            Mode::Split => split_disk(cx).await,
            Mode::InPlace => in_place_disk(cx).await,
        };
        type Change = (&'static str, fn(&mut Ui), &'static [u64]);
        let changes: [Change; 6] = [
            ("a press", |ui| ui.press_margin(Pane::Upper, 2), &[2]),
            ("one more press", |ui| ui.press_margin(Pane::Upper, 2), &[]),
            (
                "Cmd-D",
                |ui| {
                    ui.click_number(5);
                    ui.press(TOGGLE_KEY);
                },
                &[5],
            ),
            ("Cmd-D once more", |ui| ui.press(TOGGLE_KEY), &[]),
            (
                "all lines",
                |ui| {
                    ui.click_number(2);
                    ui.shift_click_number(5);
                    ui.press(TOGGLE_KEY);
                },
                match mode {
                    Mode::Split => &[2, 3, 4, 5],
                    Mode::InPlace => &[2, 5],
                },
            ),
            (CLEAR, |ui| ui.menu(MENU, CLEAR), &[]),
        ];
        for (what, change, marks) in changes {
            change(&mut ui);
            let when = format!("{mode:?}: {what}");
            ui.assert_marked(marks, &when);
            ui.assert_draws_no_more(&when);
            ui.assert_marked(marks, &format!("{when}, at rest"));
        }
    }
}
