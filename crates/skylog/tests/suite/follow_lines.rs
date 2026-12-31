//! Watching, and the lines that come. Spec M5-3, AC-1 to AC-8. Then lines
//! drawn while a program saves the file.

use std::{
    cell::Cell,
    fs,
    rc::Rc,
    thread,
    time::{Duration, Instant},
};

use gpui_kit::{AppContext as _, TestAppContext};
use skylog::{main_view::STATUS_RIGHT, status};

use crate::files::{GUARD, huge_file};
use crate::filter_ui::{Chip, Ui, cut, file, generated, keep_drop, keep_drop_line, status_text};
use crate::find_ui::Find as _;
use crate::follow_ui::{
    A_SECOND, Log, MODES, WATCH, Writer, drawn_status, filtered_pane, init, init_polled,
    init_unwatched, look, on, texts_in, wait_for_text, wait_until_it_draws, wait_until_shown,
    watch, watched, window, window_on,
};
use crate::scan_ui::{Mode, Scans as _, size_of};
use crate::split_ui::{Pane, Split as _, wide, wide_line};

// AC-1

#[gpui_kit::test]
async fn ac1_without_watching_nothing_that_is_appended_shows(cx: &mut TestAppContext) {
    let mut log = Log::table();
    init_unwatched(cx);
    let mut ui = window_on(Mode::Split, &log.path, &[], cx).await;
    let before = ui.status();
    log.append("ERROR late\n");
    thread::sleep(A_SECOND);
    ui.idle(WATCH).await;
    assert_eq!(ui.status(), before);
    assert_eq!(ui.left_status(), "6 lines");
    assert_eq!(ui.numbers_in(Pane::Upper), [1, 2, 3, 4, 5, 6]);
}

#[gpui_kit::test]
async fn ac1_without_watching_a_cut_leaves_a_chip_incomplete(cx: &mut TestAppContext) {
    let log = Log::table();
    init_unwatched(cx);
    let mut ui = window_on(Mode::Split, &log.path, &[], cx).await;
    cut(&log.path, 0);
    ui.add(&Chip::include("disk"));
    ui.wait_for_chip(0, |count| count == "0 (incomplete)").await;
    thread::sleep(A_SECOND);
    ui.idle(WATCH).await;
    assert_eq!(ui.chip(0).count, "0 (incomplete)");
    assert!(ui.left_status().ends_with(" of 6 lines"), "the lines went");
}

// AC-2

#[gpui_kit::test]
async fn ac2_files_opened_after_the_call_are_watched(cx: &mut TestAppContext) {
    let (mut early, mut late, mut third) = (Log::table(), Log::table(), Log::table());
    init_unwatched(cx);
    let mut first = window_on(Mode::Split, &early.path, &[], cx).await;
    watch(cx);
    let mut second = window_on(Mode::Split, &late.path, &[], cx).await;

    early.append("ERROR late\n");
    late.append("ERROR late\n");
    second.wait_for_status("7 lines").await;
    thread::sleep(A_SECOND);
    first.idle(WATCH).await;
    assert_eq!(first.left_status(), "6 lines", "opened before the call");

    // Another file in the window that was there before the call.
    first.choose(&third.path);
    first.wait_for_status("6 lines").await;
    third.append("ERROR late\nlater\n");
    first.wait_for_status("8 lines").await;
    late.append("later\nand later\n");
    second.wait_for_status("9 lines").await;
    assert_eq!(first.left_status(), "8 lines", "the first window");
}

#[gpui_kit::test]
async fn ac2_two_windows_on_the_same_file(cx: &mut TestAppContext) {
    let mut log = Log::table();
    init(cx);
    let mut first = window_on(Mode::Split, &log.path, &[], cx).await;
    let mut second = window_on(Mode::Split, &log.path, &[], cx).await;
    log.append("ERROR late\n");
    for ui in [&mut first, &mut second] {
        ui.wait_for_status("7 lines").await;
        wait_for_text(ui, Pane::Upper, 7, "ERROR late").await;
    }
}

#[gpui_kit::test]
async fn ac2_a_generated_log_is_as_before(cx: &mut TestAppContext) {
    init(cx);
    let mut ui = window(Mode::Split, generated(1_000), cx).await;
    ui.wait_for_status("1,000 lines").await;
    assert_eq!(ui.right(), "");
    ui.add(&Chip::include("INFO"));
    ui.wait_until_scanned().await;
    ui.idle(WATCH).await;
    assert!(ui.left_status().ends_with(" of 1,000 lines"));
    assert_eq!(ui.right(), "");
}

// AC-3

#[gpui_kit::test]
async fn ac3_an_appended_line_shows(cx: &mut TestAppContext) {
    let mut log = Log::table();
    let mut ui = watched(Mode::Split, &log.path, &[], cx).await;
    log.append("ERROR late\n");
    ui.wait_for_status("7 lines").await;
    wait_for_text(&mut ui, Pane::Upper, 7, "ERROR late").await;
    assert_eq!(ui.numbers_in(Pane::Upper), [1, 2, 3, 4, 5, 6, 7]);
}

/// The other tests draw frame after frame while they wait. Here only the app
/// itself makes the window draw, as when nobody touches it.
#[gpui_kit::test]
async fn ac3_an_appended_line_shows_in_a_window_that_draws_only_when_asked(
    cx: &mut TestAppContext,
) {
    let mut log = Log::table();
    let mut ui = watched(Mode::Split, &log.path, &[], cx).await;
    ui.settle();
    for (round, left) in ["7 lines", "8 lines", "9 lines"].into_iter().enumerate() {
        log.append(&format!("ERROR late {round}\n"));
        let start = Instant::now();
        loop {
            ui.cx.run_until_parked();
            let drawn = ui
                .cx
                .update_window(ui.window, |_, window, cx| {
                    window.simulate_next_frame(cx);
                    drawn_status(window)
                })
                .expect("the window is open");
            if drawn.0 == left {
                break;
            }
            assert!(
                start.elapsed() < GUARD,
                "the window still shows '{}' after {GUARD:?}, not '{left}'",
                drawn.0
            );
            thread::sleep(Duration::from_millis(1));
        }
    }
}

#[gpui_kit::test]
async fn ac3_two_hundred_lines_one_at_a_time(cx: &mut TestAppContext) {
    let mut log = Log::table();
    let mut ui = watched(Mode::Split, &log.path, &[], cx).await;
    for added in 1..=200 {
        log.append(&format!("late {added}\n"));
        ui.wait_for_status(&status::lines(6 + added)).await;
    }
    let (line, offset) = ui.end_in(Pane::Upper);
    ui.scroll_in(Pane::Upper, line, offset);
    let texts = texts_in(&mut ui, Pane::Upper);
    assert_eq!(texts.keys().last(), Some(&206), "the last line");
    for (number, text) in texts {
        assert_eq!(text, format!("late {}", number - 6), "line {number}");
    }
}

// AC-4

#[gpui_kit::test]
async fn ac4_a_last_line_without_a_line_ending(cx: &mut TestAppContext) {
    let mut log = Log::table();
    let mut ui = watched(Mode::Split, &log.path, &[], cx).await;
    log.append("WARN ha");
    ui.wait_for_status("7 lines").await;
    wait_for_text(&mut ui, Pane::Upper, 7, "WARN ha").await;
    log.append("lf\n");
    wait_for_text(&mut ui, Pane::Upper, 7, "WARN half").await;
    assert_eq!(ui.left_status(), "7 lines");
}

#[gpui_kit::test]
async fn ac4_a_last_line_that_comes_in_twenty_pieces(cx: &mut TestAppContext) {
    let mut log = Log::table();
    let mut ui = watched(Mode::Split, &log.path, &[], cx).await;
    let mut text = String::new();
    for piece in 0..20 {
        let piece = format!("<{piece}>");
        log.append(&piece);
        text.push_str(&piece);
        wait_for_text(&mut ui, Pane::Upper, 7, &text).await;
        assert_eq!(ui.left_status(), "7 lines", "after {piece}");
    }
    log.append("\n");
    wait_until_shown(&mut ui, &log.path, &[]).await;
    assert_eq!(texts_in(&mut ui, Pane::Upper).remove(&7), Some(text));
    assert_eq!(ui.left_status(), "7 lines", "after the line ending");
}

// AC-5

#[gpui_kit::test]
async fn ac5_the_top_row_stays(cx: &mut TestAppContext) {
    let mut log = Log::new("keep.log", &keep_drop(1_000));
    let mut ui = watched(Mode::Split, &log.path, &[], cx).await;
    // Line 400, then the end of the log.
    for (position, when) in [
        ((399, 0.0), "line 400"),
        (ui.end_in(Pane::Upper), "the end"),
    ] {
        ui.scroll_in(Pane::Upper, position.0, position.1);
        let before = (ui.states(), ui.numbers_in(Pane::Upper));
        assert_eq!(before.0[0].position, position, "{when}");
        let lines = ui.count_in(Pane::Upper);
        let added: String = (lines..lines + 1_000)
            .map(|index| format!("{}\n", keep_drop_line(index)))
            .collect();
        log.append(&added);
        wait_until_shown(&mut ui, &log.path, &[]).await;
        ui.idle(WATCH).await;
        assert_eq!(ui.count_in(Pane::Upper), lines + 1_000, "{when}");
        assert_eq!((ui.states(), ui.numbers_in(Pane::Upper)), before, "{when}");
        if when == "line 400" {
            assert_eq!(before.1[0], 400, "the top row");
        }
    }
}

/// Where the keys are.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Keys {
    Pane(Pane),
    Filter,
}

fn keys_are(ui: &mut Ui, keys: Keys) -> bool {
    match keys {
        Keys::Pane(pane) => ui.focused(pane),
        Keys::Filter => ui.field_focused() && ui.field() == "half typed",
    }
}

async fn assert_nothing_moves(mode: Mode, keys: Keys, cx: &mut TestAppContext) {
    let mut log = Log::new("wide.log", &wide(1_000));
    let chips = [Chip::include("keep")];
    let mut ui = watched(mode, &log.path, &chips, cx).await;
    for (pane, line, column) in [(Pane::Upper, 200, 20), (Pane::Lower, 60, 10)] {
        if pane == Pane::Lower && mode == Mode::InPlace {
            continue;
        }
        ui.scroll_in(pane, line, 5.0);
        ui.scroll_column_in(pane, column);
    }
    // The words of a line of the last pane, and what that selects above.
    let pane = filtered_pane(mode);
    let number = ui.numbers_in(pane)[5];
    ui.double_click_in(pane, number, 30);
    ui.scroll_in(Pane::Upper, 210, 3.0);
    match keys {
        Keys::Pane(Pane::Upper) if mode == Mode::Split => ui.press("secondary-alt-up"),
        Keys::Pane(_) => {}
        Keys::Filter => {
            ui.focus_field();
            ui.type_text("half typed");
        }
    }
    assert!(keys_are(&mut ui, keys), "{keys:?} before");
    let states = ui.states();
    let rows: Vec<_> = crate::chip_ui::panes(&mut ui)
        .into_iter()
        .map(|pane| ui.rows_in(pane))
        .collect();
    assert!(
        states
            .iter()
            .all(|state| state.selection.is_some() && state.column.column > 0),
        "nothing to keep: {states:?}"
    );

    let added: String = (1_000..2_000)
        .map(|index| format!("{}\n", wide_line(index)))
        .collect();
    log.append(&added);
    wait_until_shown(&mut ui, &log.path, &on(&chips)).await;
    ui.wait_until("the lines that pass", 667, |ui| ui.count_in(pane))
        .await;
    ui.assert_states_stay(&states, "after 1,000 lines came")
        .await;
    assert!(keys_are(&mut ui, keys), "{keys:?} after");
    let now: Vec<_> = crate::chip_ui::panes(&mut ui)
        .into_iter()
        .map(|pane| ui.rows_in(pane))
        .collect();
    assert_eq!(now, rows, "the rows");
}

#[gpui_kit::test]
async fn ac5_nothing_moves_with_the_keys_in_the_upper_pane(cx: &mut TestAppContext) {
    assert_nothing_moves(Mode::Split, Keys::Pane(Pane::Upper), cx).await;
}

#[gpui_kit::test]
async fn ac5_nothing_moves_with_the_keys_in_the_lower_pane(cx: &mut TestAppContext) {
    assert_nothing_moves(Mode::Split, Keys::Pane(Pane::Lower), cx).await;
}

#[gpui_kit::test]
async fn ac5_nothing_moves_with_the_keys_in_the_filter_field(cx: &mut TestAppContext) {
    assert_nothing_moves(Mode::Split, Keys::Filter, cx).await;
}

#[gpui_kit::test]
async fn ac5_nothing_moves_in_place(cx: &mut TestAppContext) {
    assert_nothing_moves(Mode::InPlace, Keys::Pane(Pane::Upper), cx).await;
}

// AC-6

#[gpui_kit::test]
async fn ac6_the_size_grows_with_the_file(cx: &mut TestAppContext) {
    let mut log = Log::table();
    let mut ui = watched(Mode::Split, &log.path, &[], cx).await;
    assert_eq!(ui.right(), size_of(&log.path));
    for round in 0..5 {
        log.append(&format!("ERROR late {round}\n"));
        let size = size_of(&log.path);
        ui.wait(move |window, _| {
            let right = status_text(window, STATUS_RIGHT);
            assert!(!right.starts_with("Indexing"), "after an append: {right}");
            right == size
        })
        .await;
    }
}

#[gpui_kit::test]
async fn ac6_indexing_until_the_file_was_indexed_once(cx: &mut TestAppContext) {
    fn is_indexing(right: &str) -> bool {
        right
            .strip_prefix("Indexing ")
            .and_then(|rest| rest.strip_suffix('%'))
            .is_some_and(|percent| percent.parse::<u8>().is_ok_and(|percent| percent < 100))
    }
    let huge = huge_file();
    init(cx);
    let mut ui = window(Mode::Split, file(&huge.path), cx).await;
    ui.wait_for_status("601 lines").await;
    for _ in 0..WATCH {
        let right = ui.right();
        assert!(is_indexing(&right), "opened: {right}");
        ui.idle(1).await;
    }
    ui.close();

    // Loaded again: the huge file comes to the path of a small one.
    let log = Log::table();
    let mut ui = window_on(Mode::Split, &log.path, &[], cx).await;
    fs::rename(&huge.path, &log.path).expect("rename the huge file over the path");
    ui.wait_for_status("601 lines").await;
    for _ in 0..WATCH {
        let right = ui.right();
        assert!(is_indexing(&right), "loaded again: {right}");
        ui.idle(1).await;
    }
    ui.close();
}

#[gpui_kit::test]
async fn ac6_never_indexing_for_what_is_appended(cx: &mut TestAppContext) {
    let log = Log::new("keep.log", &keep_drop(20_000));
    let mut ui = watched(Mode::Split, &log.path, &[], cx).await;
    let first = ui.right();
    let writer = Writer::start(&log, Duration::from_millis(1), |n| {
        (n < 5_000).then(|| format!("late {n}\n").repeat(20))
    });
    let mut grew = false;
    for frame in 0..300 {
        let right = ui.right();
        assert!(!right.starts_with("Indexing"), "frame {frame}: {right}");
        grew |= right != first;
        ui.idle(1).await;
    }
    writer.stop();
    assert!(grew, "the size did not grow while lines came");
    wait_until_shown(&mut ui, &log.path, &[]).await;
}

/// Its length is 4,096, and it has some dozen bytes, as all files in `/sys` of
/// Linux. macOS has no such file.
#[cfg(target_os = "linux")]
#[gpui_kit::test]
async fn a_file_that_is_shorter_than_its_length_tells_is_indexed(cx: &mut TestAppContext) {
    let path = std::path::Path::new("/sys/class/net/lo/uevent");
    let chips = [Chip::include("INTERFACE=lo")];
    let mut ui = watched(Mode::Split, path, &chips, cx).await;
    let size = fs::read(path).expect("read the file").len() as u64;
    assert_eq!(ui.status(), ("1 of 2 lines".into(), status::size(size)));
    assert_eq!(ui.chip(0).count, "1");
}

// AC-7

/// Asserts that the window asks for no frame and changes nothing by itself.
fn assert_at_rest(ui: &mut Ui, when: &str) {
    ui.settle();
    let before = look(ui);
    // Reading drew frames of its own.
    ui.settle();
    let notified = Rc::new(Cell::new(0));
    let watched: Vec<_> = {
        let main = ui.main.clone();
        let panes = [ui.log(), ui.lower()];
        ui.cx.update(|cx| {
            let count = Rc::clone(&notified);
            let of_main = cx.observe(&main, move |_, _| count.set(count.get() + 1));
            panes
                .into_iter()
                .flatten()
                .map(|pane| {
                    let count = Rc::clone(&notified);
                    cx.observe(&pane, move |_, _| count.set(count.get() + 1))
                })
                .chain([of_main])
                .collect()
        })
    };
    ui.cx.run_until_parked();
    // A callback of the frames drawn above may be left.
    ui.cx
        .update_window(ui.window, |_, window, cx| window.simulate_next_frame(cx))
        .expect("the window is open");
    ui.cx.run_until_parked();
    notified.set(0);
    for frame in 0..WATCH {
        thread::sleep(Duration::from_millis(2));
        ui.cx.executor().advance_clock(Duration::from_millis(10));
        ui.cx.run_until_parked();
        let asked = ui
            .cx
            .update_window(ui.window, |_, window, cx| window.simulate_next_frame(cx))
            .expect("the window is open");
        assert_eq!(asked, 0, "{when}: a frame was asked for in frame {frame}");
        assert_eq!(notified.get(), 0, "{when}: drawn again in frame {frame}");
    }
    drop(watched);
    assert_eq!(look(ui), before, "{when}: later");
}

#[gpui_kit::test]
async fn ac7_the_window_comes_to_rest(cx: &mut TestAppContext) {
    init(cx);
    for mode in MODES {
        for chips in [vec![], vec![Chip::include("keep"), Chip::exclude("5")]] {
            let when = format!("{mode:?} with {} chips", chips.len());
            let mut log = Log::new("keep.log", &keep_drop(500));
            let mut ui = window_on(mode, &log.path, &chips, cx).await;
            for round in 0..3 {
                log.append(&format!("keep late {round}\ndrop late\n"));
                wait_until_shown(&mut ui, &log.path, &on(&chips)).await;
                assert_at_rest(&mut ui, &format!("{when}, append {round}"));
            }
            log.append("keep without a line ending");
            wait_until_shown(&mut ui, &log.path, &on(&chips)).await;
            assert_at_rest(&mut ui, &format!("{when}, an open line"));
        }
    }
}

// AC-8

/// Nothing here calls `Ui::settle`: with lines that come without end it may
/// never come back.
#[gpui_kit::test]
async fn ac8_the_window_works_while_lines_come(cx: &mut TestAppContext) {
    const LIMIT: u64 = 20_000_000;
    let log = Log::new("keep.log", &keep_drop(1_000));
    let mut ui = watched(Mode::Split, &log.path, &[], cx).await;
    let mut written = keep_drop(1_000).len() as u64;
    let writer = Writer::start(&log, Duration::from_millis(1), move |n| {
        let first = 1_000 + n * 100;
        let piece: String = (first..first + 100)
            .map(|index| format!("{}\n", keep_drop_line(index)))
            .collect();
        written += piece.len() as u64;
        (written < LIMIT).then_some(piece)
    });
    ui.wait_for_lines(2_000).await;

    for key in ["down", "pagedown", "end", "pageup"] {
        let before = ui.position_in(Pane::Upper);
        ui.press(key);
        assert_ne!(ui.position_in(Pane::Upper), before, "{key}");
    }
    ui.press("home");
    assert_eq!(ui.position_in(Pane::Upper), (0, 0.0), "Home");
    ui.wheel_in(Pane::Upper, 0.0, -180.0);
    assert_eq!(ui.position_in(Pane::Upper), (10, 0.0), "the wheel");
    ui.click_number_in(Pane::Upper, 14);
    let selected = |ui: &mut Ui, pane| ui.selection_in(pane).map(|range| range.start.line);
    assert_eq!(selected(&mut ui, Pane::Upper), Some(13), "a click");

    ui.add_now(&Chip::include("keep"));
    ui.wait_for_lower_at_least(300).await;
    ui.scroll_in(Pane::Lower, 0, 0.0);
    assert_eq!(ui.numbers_in(Pane::Lower)[..3], [1, 4, 7], "the chip");
    ui.wheel_in(Pane::Lower, 0.0, -180.0);
    assert_eq!(ui.position_in(Pane::Lower), (10, 0.0), "the wheel below");
    ui.click_number_in(Pane::Lower, 40);
    assert_eq!(selected(&mut ui, Pane::Lower), Some(13), "a click below");
    assert_eq!(selected(&mut ui, Pane::Upper), Some(39), "the pane above");

    ui.paste_find("keep 1500");
    ui.wait_hit(Pane::Lower, 1_501, 0..9, "the find bar").await;
    ui.press("escape");

    // The number on the chip grows, and may move the × from under a click.
    for _ in 0..50 {
        if ui.chip_count() > 0 {
            ui.remove_chip_now(0);
        }
    }
    assert_eq!(ui.chip_count(), 0, "removing the chip");
    ui.wait_until("the lower pane went", false, |ui| ui.has_lower())
        .await;
    ui.wait(|window, _| !drawn_status(window).0.contains(" of "))
        .await;
    writer.stop();
    wait_until_shown(&mut ui, &log.path, &[]).await;
}

// A file that is emptied and written again, with nothing changed

#[gpui_kit::test]
async fn lines_drawn_while_the_file_is_empty_come_back(cx: &mut TestAppContext) {
    let mut bytes = keep_drop(2_000);
    let mut log = Log::new("a.log", &bytes);
    init_polled(cx);
    let mut ui = window_on(Mode::Split, &log.path, &[], cx).await;
    // It shows right after a look, so that the next one is far off.
    log.append("drop late\n");
    bytes.extend_from_slice(b"drop late\n");
    ui.wait_for_status("2,001 lines").await;

    // A place that was not read yet.
    let middle = 1_000;
    cut(&log.path, 0);
    ui.scroll_to(middle, 0.);
    let texts = texts_in(&mut ui, Pane::Upper);
    assert_eq!(texts.get(&(middle + 1)).map(String::as_str), Some(""));
    fs::write(&log.path, &bytes).expect("write the file again");

    // Nothing was loaded again: the pane is where it was.
    let (view, line) = (ui.view(), keep_drop_line(middle));
    wait_until_it_draws(&mut ui, "the line", |_, cx| {
        let rows = view.read(cx).frame().map_or(&[][..], |frame| &frame.rows);
        rows.iter()
            .any(|row| row.text.iter().any(|piece| *piece.text.text == *line))
    });
    assert_eq!(ui.position(), (middle, 0.));
    assert_at_rest(&mut ui, "after the file was saved");
}
