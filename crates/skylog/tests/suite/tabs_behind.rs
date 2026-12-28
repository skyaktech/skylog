//! Tabs that are not in front go on: they are indexed, followed and filtered,
//! they do not disturb the tab in front, and they come to rest. Spec M7-1,
//! AC-18 to AC-21.

use std::{fs, path::Path, slice};

use gpui_kit::TestAppContext;
use skylog::main_view::STATUS_LEFT;

use crate::files::{huge_file, numbered, temp_dir, write_file};
use crate::filter_ui::{Chip, Ui, cut, is_final, keep_drop, status_text};
use crate::find_ui::Find as _;
use crate::follow_ui::{
    Log, MODES, WATCH, assert_follow, assert_stays_at_ends, follow, init, init_unwatched, on,
    wait_until_shown, window_on,
};
use crate::marks_ui::Marks as _;
use crate::scan_ui::{Mode, count_in};
use crate::split_ui::{Pane, Split as _};
use crate::tabs_ui::{Tabs as _, assert_as_fresh_window, log_files, off_end_in_first_frame};

/// Frames in which a tab behind has every chance to go on: at least as many
/// milliseconds of real time.
const LONG: usize = 2_000;

fn chips() -> [Chip; 2] {
    [Chip::include("keep"), Chip::exclude("7")]
}

// AC-18

/// A window in `mode` with `log` and `chips` in the first tab and the table
/// file in the second, which is in front.
async fn behind(mode: Mode, log: &Log, chips: &[Chip], table: &Log, cx: &mut TestAppContext) -> Ui {
    let mut ui = window_on(mode, &log.path, chips, cx).await;
    ui.open_tabs(slice::from_ref(&table.path)).await;
    ui
}

/// How many lines the left text counts: `5 of 1,000 lines` is `1,000 lines`.
fn all_lines(left: &str) -> &str {
    left.rsplit(" of ").next().unwrap_or(left)
}

#[gpui_kit::test]
async fn ac18_lines_were_appended(cx: &mut TestAppContext) {
    init(cx);
    let table = Log::table();
    for mode in MODES {
        for chips in [&chips()[..], &[]] {
            let when = format!("{mode:?}, {} chips", chips.len());
            let mut log = Log::new("keep.log", &keep_drop(1_000));
            let mut ui = behind(mode, &log, chips, &table, cx).await;
            for _ in 0..500 {
                log.append("keep late 7\nkeep late\n");
            }
            ui.idle(LONG).await;
            // It had them before it came to the front.
            let left = ui.first_frame_of(0, |window, _| status_text(window, STATUS_LEFT));
            assert_eq!(all_lines(&left), "2,000 lines", "{when}: the first frame");
            wait_until_shown(&mut ui, &log.path, &on(chips)).await;
            assert_as_fresh_window(&mut ui, &log.path, chips, &when).await;
            ui.close();
        }
    }
}

/// It comes to the front while lines are still appended.
#[gpui_kit::test]
async fn ac18_the_tab_goes_and_comes_while_lines_are_appended(cx: &mut TestAppContext) {
    init(cx);
    let (chips, table) = (chips(), Log::table());
    let mut log = Log::new("keep.log", &keep_drop(1_000));
    let mut ui = behind(Mode::Split, &log, &chips, &table, cx).await;
    for round in 0..20 {
        for _ in 0..50 {
            log.append("keep late 7\nkeep late\ndrop late\n");
        }
        ui.go_to_tab(round % 2);
        ui.idle(round % 5).await;
    }
    ui.go_to_tab(0);
    wait_until_shown(&mut ui, &log.path, &on(&chips)).await;
    assert_as_fresh_window(&mut ui, &log.path, &chips, "20 rounds").await;
}

type Change = fn(&Log);

#[gpui_kit::test]
async fn ac18_the_file_was_loaded_again(cx: &mut TestAppContext) {
    init(cx);
    let table = Log::table();
    let chips = chips();
    let changes: [(&str, Change); 3] = [
        ("replaced", |log| {
            let mut bytes = numbered("keep other", 700);
            bytes.extend(keep_drop(500));
            log.replace(&bytes);
        }),
        ("cut", |log| cut(&log.path, 4_000)),
        ("written anew", |log| {
            fs::write(&log.path, numbered("keep anew", 600)).expect("write the test file");
        }),
    ];
    for mode in MODES {
        for (what, change) in changes {
            let when = format!("{mode:?}, {what}");
            let log = Log::new("keep.log", &keep_drop(1_000));
            let mut ui = behind(mode, &log, &chips, &table, cx).await;
            change(&log);
            ui.idle(100).await;
            ui.go_to_tab(0);
            wait_until_shown(&mut ui, &log.path, &on(&chips)).await;
            assert_as_fresh_window(&mut ui, &log.path, &chips, &when).await;
            ui.close();
        }
    }
}

#[gpui_kit::test]
async fn ac18_a_chip_was_still_scanning(cx: &mut TestAppContext) {
    init_unwatched(cx);
    let table = Log::table();
    let log = Log::new("keep.log", &keep_drop(20_000));
    let chip = Chip::include("keep");
    for mode in MODES {
        for frames in [0, 1, LONG] {
            let when = format!("{mode:?}, {frames} frames away");
            let mut ui = behind(mode, &log, &[], &table, cx).await;
            ui.go_to_tab(0);
            ui.add_now(&chip);
            ui.go_to_tab(1);
            ui.idle(frames).await;
            let count = ui.first_frame_of(0, |window, _| count_in(window, 0));
            if frames == LONG {
                assert!(is_final(&count), "{when}: it shows {count:?} at once");
            }
            let chips = [chip.clone()];
            wait_until_shown(&mut ui, &log.path, &on(&chips)).await;
            assert_as_fresh_window(&mut ui, &log.path, &chips, &when).await;
            ui.close();
        }
    }
}

/// The file was opened, and another one before its first line was shown.
#[gpui_kit::test]
async fn ac18_a_file_that_never_was_in_front(cx: &mut TestAppContext) {
    init_unwatched(cx);
    let (dir, paths) = log_files(1);
    let big = write_file(&dir, "big.log", &keep_drop(300_000));
    let small = write_file(&dir, "small.log", &keep_drop(10));
    let mut ui = window_on(Mode::Split, &paths[0], &[], cx).await;
    ui.choose_with("secondary-o", &[&big, &small]);
    ui.wait_for_tabs(&["a.log", "big.log", "small.log"], 2)
        .await;
    wait_until_shown(&mut ui, &small, &[]).await;
    ui.go_to_tab(1);
    wait_until_shown(&mut ui, &big, &[]).await;
    assert_as_fresh_window(&mut ui, &big, &[], "opened behind").await;
}

// AC-19

#[gpui_kit::test]
async fn ac19_follow_holds_behind(cx: &mut TestAppContext) {
    init(cx);
    let table = Log::table();
    for mode in MODES {
        let chips = [Chip::include("keep")];
        let mut log = Log::new("keep.log", &keep_drop(1_000));
        let mut ui = window_on(mode, &log.path, &chips, cx).await;
        follow(&mut ui);
        ui.open_tabs(slice::from_ref(&table.path)).await;
        assert_follow(&mut ui, false, "the tab in front");
        for round in 1..=3 {
            let when = format!("{mode:?}, round {round}");
            for _ in 0..500 {
                log.append("keep late\ndrop late\n");
            }
            // Once with the lines just written, and then with all of them
            // looked at.
            ui.idle(if round == 1 { 0 } else { LONG }).await;
            let off = off_end_in_first_frame(&mut ui, 0);
            assert!(off.is_empty(), "{when}, the first frame: {off:?}");
            assert_stays_at_ends(&mut ui, WATCH, &when).await;
            assert_follow(&mut ui, true, &when);
            wait_until_shown(&mut ui, &log.path, &on(&chips)).await;
            assert_stays_at_ends(&mut ui, WATCH, &format!("{when}, at rest")).await;
            let last = ui.numbers_in(Pane::Upper).last().copied();
            let expected = 1_000 + round * 1_000;
            let expected = match mode {
                Mode::Split => expected,
                Mode::InPlace => expected - 1,
            };
            assert_eq!(last, Some(expected), "{when}: the last line");
            ui.go_to_tab(1);
        }
        ui.close();
    }
}

// AC-20

#[gpui_kit::test]
async fn ac20_the_window_works_while_a_tab_behind_is_busy(cx: &mut TestAppContext) {
    let huge = huge_file();
    let dir = temp_dir();
    let keep = write_file(&dir, "keep.log", &keep_drop(1_000));
    init_unwatched(cx);
    let mut ui =
        crate::follow_ui::window(Mode::Split, crate::filter_ui::file(&huge.path), cx).await;
    ui.wait_for_status("601 lines").await;
    ui.add(&Chip::include("first"));
    ui.wait_for_chip(0, |count| count == "300…").await;
    ui.open_tabs(slice::from_ref(&keep)).await;

    ui.press("pagedown");
    ui.press("down");
    let (line, _) = ui.position();
    assert!((2..200).contains(&line), "the keys: at line {line}");
    ui.wheel_in(Pane::Upper, 0.0, -1_800.0);
    assert!(ui.position().0 >= line + 90, "the wheel");
    let number = ui.numbers_in(Pane::Upper)[3];
    ui.click_number(number);
    assert_eq!(ui.whole_line_in(Pane::Upper), Some(number), "a click");
    ui.press_margin(Pane::Upper, number);
    ui.assert_marked(&[number], "the margin");
    ui.add(&Chip::include("keep"));
    ui.wait_for_lower_count(334).await;
    assert_eq!(ui.chip(0).count, "334", "a chip");
    ui.press("escape");
    ui.go_to("1");
    ui.paste_find("keep 600");
    ui.wait_hit(Pane::Upper, 601, 0..8, "a search").await;
    ui.go_to("900");
    ui.press("escape");
    ui.assert_went_to(Pane::Upper, 900, "Go to Line");
    assert_eq!(ui.status().0, "334 of 1,000 lines");

    ui.go_to_tab(0);
    let (left, right) = ui.status();
    assert!(left.ends_with(" of 601 lines"), "the busy tab: {left}");
    assert!(right.starts_with("Indexing"), "the test needs it: {right}");
    assert_eq!(ui.chip(0).count, "300…", "the busy chip");
    ui.press("down");
    ui.go_to_tab(1);
    assert_eq!(ui.status().0, "334 of 1,000 lines", "back");
    ui.close();
}

// AC-21

async fn assert_come_to_rest(count: usize, watched: bool, cx: &mut TestAppContext) {
    if watched {
        init(cx);
    } else {
        init_unwatched(cx);
    }
    let when = format!("{count} tabs, watched: {watched}");
    let (_dir, paths) = log_files(count);
    let mut ui = window_on(Mode::Split, &paths[0], &[Chip::include("1")], cx).await;
    ui.open_tabs(&paths[1..]).await;
    ui.assert_rests(&format!("{when}, opened")).await;
    if count > 1 {
        ui.go_to_tab(0);
        ui.assert_rests(&format!("{when}, switched")).await;
        ui.click_tab(count - 1);
        ui.assert_rests(&format!("{when}, a press on a tab")).await;
    }
    if watched {
        // The file of a tab behind, or of the only one.
        append(&paths[0], "a late\n");
        ui.idle(LONG).await;
        ui.assert_rests(&format!("{when}, after a line came")).await;
        if count > 1 {
            ui.go_to_tab(0);
        }
        ui.wait_until("the line that came", 1_001, |ui| ui.line_count())
            .await;
    }
}

fn append(path: &Path, text: &str) {
    use std::io::Write as _;
    fs::OpenOptions::new()
        .append(true)
        .open(path)
        .and_then(|mut file| file.write_all(text.as_bytes()))
        .expect("append to the test file");
}

#[gpui_kit::test]
async fn ac21_one_tab_comes_to_rest(cx: &mut TestAppContext) {
    assert_come_to_rest(1, false, cx).await;
}

#[gpui_kit::test]
async fn ac21_one_watched_tab_comes_to_rest(cx: &mut TestAppContext) {
    assert_come_to_rest(1, true, cx).await;
}

#[gpui_kit::test]
async fn ac21_two_tabs_come_to_rest(cx: &mut TestAppContext) {
    assert_come_to_rest(2, false, cx).await;
}

#[gpui_kit::test]
async fn ac21_two_watched_tabs_come_to_rest(cx: &mut TestAppContext) {
    assert_come_to_rest(2, true, cx).await;
}

#[gpui_kit::test]
async fn ac21_five_tabs_come_to_rest(cx: &mut TestAppContext) {
    assert_come_to_rest(5, false, cx).await;
}

#[gpui_kit::test]
async fn ac21_five_watched_tabs_come_to_rest(cx: &mut TestAppContext) {
    assert_come_to_rest(5, true, cx).await;
}
