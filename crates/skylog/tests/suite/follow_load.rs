//! A file that was cut, rewritten or replaced is loaded again. Spec M5-3,
//! AC-23 to AC-25.

use std::{
    fs::{self, OpenOptions},
    os::unix::fs::FileExt as _,
};

use gpui_kit::TestAppContext;
use skylog::go_to_line;

use crate::chip_ui::panes;
use crate::files::huge_file;
use crate::filter_ui::{Chip, Ui, count_of, cut, file, keep_drop, keep_drop_line, text_field};
use crate::find_ui::{Find as _, NOT_FOUND, NOTHING, WATCH};
use crate::follow_ui::{
    Log, MODES, assert_as_fresh, assert_at_ends, assert_follow, assert_stays_at_ends, drawn_status,
    filtered_pane, follow, init, left_for, off_end, on, rest, wait_until_shown, watched, window,
    window_on,
};
use crate::scan_ui::{Mode, count_in};
use crate::split_ui::{Pane, Split as _, wide};

const LINES: u64 = 2_000;

fn two_chips() -> [Chip; 2] {
    [Chip::include("keep"), Chip::exclude("[37]$").regex()]
}

// AC-23

#[derive(Clone, Copy, Debug)]
enum Change {
    CutInALine,
    CutToNothing,
    FirstByte,
    Replaced,
}

impl Change {
    fn apply(self, log: &mut Log) {
        match self {
            Self::CutInALine => {
                let before: usize = (0..700).map(|index| keep_drop_line(index).len() + 1).sum();
                cut(&log.path, before as u64 + 3);
            }
            Self::CutToNothing => {
                cut(&log.path, 0);
                let lines: String = (5_000..5_400)
                    .map(|index| format!("{}\n", keep_drop_line(index)))
                    .collect();
                log.append(&lines);
            }
            // `keep 0` no longer passes, and the length stays.
            Self::FirstByte => OpenOptions::new()
                .write(true)
                .open(&log.path)
                .expect("open the test file to write in place")
                .write_all_at(b"x", 0)
                .expect("write in place"),
            Self::Replaced => {
                let bytes: String = (10_000..13_000)
                    .map(|index| format!("other {}\n", keep_drop_line(index)))
                    .collect();
                log.replace(bytes.as_bytes());
            }
        }
    }
}

async fn assert_loaded_as_fresh(mode: Mode, change: Change, cx: &mut TestAppContext) {
    let chips = on(&two_chips());
    // A window that stays, so that closing the others does not end the app.
    for following in [false, true] {
        let when = format!("{mode:?}, {change:?}, Follow {following}");
        let mut log = Log::new("keep.log", &keep_drop(LINES));
        let mut ui = window_on(mode, &log.path, &two_chips(), cx).await;
        ui.open_find();
        ui.set_find_toggles(false, true);
        ui.paste_find("drop 1");
        ui.idle(WATCH).await;
        if mode == Mode::Split {
            ui.drag_border_to(300.0);
        }
        let border = (mode == Mode::Split).then(|| ui.upper_height());
        if following {
            follow(&mut ui);
        } else {
            ui.scroll_in(Pane::Upper, 100, 3.0);
        }

        change.apply(&mut log);
        wait_until_shown(&mut ui, &log.path, &chips).await;
        rest(&mut ui).await;
        assert_eq!(ui.is_in_place(), mode == Mode::InPlace, "{when}: the mode");
        assert!(ui.bar_open(), "{when}: the find bar closed");
        assert_eq!(ui.find_text(), "drop 1", "{when}: the find field");
        assert_eq!(ui.find_toggles(), (false, true), "{when}: its toggles");
        assert_follow(&mut ui, following, &when);
        if let Some(border) = border {
            let now = ui.upper_height();
            assert!(
                (now - border).abs() <= 1.0,
                "{when}: the upper pane is {now} px high, and was {border}"
            );
        }
        ui.press("escape");
        assert_as_fresh(&mut ui, &log.path, &chips, &when).await;

        // It goes on from there.
        log_goes_on(&mut ui, &log, &chips, &when).await;
    }
}

/// Appends to the file that is at the path now.
async fn log_goes_on(ui: &mut Ui, log: &Log, chips: &[(Chip, bool)], when: &str) {
    let mut bytes = fs::read(&log.path).expect("read the test file");
    let piece = b" goes on\nkeep 1\nkeep 3\ndrop 2\nkeep";
    let handle = OpenOptions::new()
        .write(true)
        .open(&log.path)
        .expect("open the file at the path");
    handle
        .write_all_at(piece, bytes.len() as u64)
        .expect("append to the file at the path");
    bytes.extend_from_slice(piece);
    wait_until_shown(ui, &log.path, chips).await;
    let when = format!("{when}, and lines came");
    assert_eq!(ui.left_status(), left_for(&bytes, chips), "{when}");
    assert_as_fresh(ui, &log.path, chips, &when).await;
}

#[gpui_kit::test]
async fn ac23_cut_to_the_middle_of_a_line(cx: &mut TestAppContext) {
    init(cx);
    for mode in MODES {
        assert_loaded_as_fresh(mode, Change::CutInALine, cx).await;
    }
}

#[gpui_kit::test]
async fn ac23_cut_to_nothing_and_lines_appended(cx: &mut TestAppContext) {
    init(cx);
    for mode in MODES {
        assert_loaded_as_fresh(mode, Change::CutToNothing, cx).await;
    }
}

#[gpui_kit::test]
async fn ac23_the_first_byte_written_over(cx: &mut TestAppContext) {
    init(cx);
    for mode in MODES {
        assert_loaded_as_fresh(mode, Change::FirstByte, cx).await;
    }
}

#[gpui_kit::test]
async fn ac23_another_file_renamed_over_the_path(cx: &mut TestAppContext) {
    init(cx);
    for mode in MODES {
        assert_loaded_as_fresh(mode, Change::Replaced, cx).await;
    }
}

// AC-24

/// 1,000 lines, no line of the first file among them. The chip `keep` keeps
/// 100 of them.
fn new_lines() -> String {
    (0..1_000)
        .map(|index| {
            let word = if index % 10 == 0 { "keep" } else { "skip" };
            format!("new {word} {index} {}\n", "y".repeat(300))
        })
        .collect()
}

async fn assert_starts_anew(mode: Mode, following: bool, cx: &mut TestAppContext) {
    let when = format!("{mode:?}, Follow {following}");
    let log = Log::new("wide.log", &wide(LINES));
    let chips = [Chip::include("keep")];
    let mut ui = window_on(mode, &log.path, &chips, cx).await;
    let pane = filtered_pane(mode);
    ui.scroll_in(pane, 60, 3.0);
    let number = ui.numbers_in(pane)[4];
    ui.double_click_in(pane, number, 20);
    ui.scroll_in(Pane::Upper, 100, 5.0);
    if following {
        follow(&mut ui);
    }
    for pane in panes(&mut ui) {
        ui.scroll_column_in(pane, 20);
    }
    let before = ui.states();
    assert!(
        before
            .iter()
            .all(|state| state.selection.is_some() && state.column.column == 20),
        "{when}: before: {before:?}"
    );

    log.replace(new_lines().as_bytes());
    // From the first frame with the new load on.
    let main = ui.main.clone();
    let mut new_frames = 0;
    for _ in 0..60_000 {
        let (is_new, is_done) = ui.read(|window, cx| {
            let (left, _) = drawn_status(window);
            if left.ends_with(" of 2,000 lines") {
                return (false, false);
            }
            let count = count_in(window, 0);
            assert!(
                count.is_empty() || count_of(&count) <= 100,
                "{when}: the number {count} of the earlier file"
            );
            let main_view = main.read(cx);
            let views = [main_view.log_view(), main_view.matches_view()];
            for view in views.into_iter().flatten() {
                let view = view.read(cx);
                for row in &view.frame().expect("a frame").rows {
                    let text: String = row
                        .text
                        .iter()
                        .map(|piece| piece.text.text.to_string())
                        .collect();
                    assert!(
                        text.starts_with("new "),
                        "{when}: '{text}' of the earlier file with '{left}'"
                    );
                }
                assert_eq!(view.selection(), None, "{when}: something is selected");
                let column = view.column_position();
                assert_eq!((column.column, column.offset), (0, 0.0), "{when}: sideways");
                if !following {
                    let position = view.position();
                    assert_eq!((position.line, position.offset), (0, 0.0), "{when}");
                }
            }
            if following {
                let off = off_end(&main, cx);
                assert!(off.is_empty(), "{when}: {off:?}");
            }
            (true, left == "100 of 1,000 lines" && count == "100")
        });
        new_frames += u32::from(is_new);
        if is_done && new_frames > 30 {
            break;
        }
        ui.idle(1).await;
    }
    assert_eq!(ui.left_status(), "100 of 1,000 lines", "{when}");
    assert_eq!(ui.chip(0).count, "100", "{when}");
    assert_follow(&mut ui, following, &when);
    if following {
        assert_stays_at_ends(&mut ui, WATCH, &when).await;
        assert_eq!(ui.numbers_in(pane).last(), Some(&991), "{when}");
    } else {
        assert_eq!(ui.numbers_in(pane)[0], 1, "{when}");
    }
}

#[gpui_kit::test]
async fn ac24_every_pane_starts_anew(cx: &mut TestAppContext) {
    init(cx);
    for mode in MODES {
        assert_starts_anew(mode, false, cx).await;
    }
}

#[gpui_kit::test]
async fn ac24_every_pane_is_at_its_end_with_follow(cx: &mut TestAppContext) {
    init(cx);
    for mode in MODES {
        assert_starts_anew(mode, true, cx).await;
    }
}

// AC-25

/// Replaces the file with one of three lines, and waits for it.
async fn load_three_lines(ui: &mut Ui, log: &Log) {
    log.replace(b"new keep\nnew\nnew keep\n");
    ui.wait(|window, _| drawn_status(window).0.ends_with("3 lines"))
        .await;
}

#[gpui_kit::test]
async fn ac25_the_keys_stay_in_a_pane(cx: &mut TestAppContext) {
    init(cx);
    for (pane, key) in [
        (Pane::Upper, "secondary-alt-up"),
        (Pane::Lower, "secondary-alt-down"),
    ] {
        let log = Log::new("keep.log", &keep_drop(LINES));
        let mut ui = window_on(Mode::Split, &log.path, &two_chips(), cx).await;
        ui.press(key);
        assert!(ui.focused(pane), "the {pane:?} pane, before");
        load_three_lines(&mut ui, &log).await;
        for _ in 0..WATCH {
            assert!(ui.focused(pane), "the {pane:?} pane lost the keys");
            ui.idle(1).await;
        }
    }
}

#[gpui_kit::test]
async fn ac25_the_keys_stay_in_the_filter_field(cx: &mut TestAppContext) {
    let log = Log::new("keep.log", &keep_drop(LINES));
    let mut ui = watched(Mode::Split, &log.path, &two_chips(), cx).await;
    ui.focus_field();
    ui.type_text("half");
    load_three_lines(&mut ui, &log).await;
    for _ in 0..WATCH {
        assert!(ui.field_focused(), "the filter field lost the keys");
        assert_eq!(ui.field(), "half");
        ui.idle(1).await;
    }
    ui.type_text(" typed");
    assert_eq!(ui.field(), "half typed");
}

#[gpui_kit::test]
async fn ac25_the_keys_stay_in_the_find_field_and_the_notice_goes(cx: &mut TestAppContext) {
    let log = Log::new("keep.log", &keep_drop(LINES));
    let mut ui = watched(Mode::Split, &log.path, &two_chips(), cx).await;
    ui.type_find("zebra");
    ui.wait_notice(NOT_FOUND, "zebra").await;
    load_three_lines(&mut ui, &log).await;
    for _ in 0..WATCH {
        assert!(ui.find_focused(), "the find field lost the keys");
        assert_eq!(ui.find_text(), "zebra");
        assert_eq!(ui.notice(), "", "the notice");
        ui.idle(1).await;
    }
    ui.type_find("new");
    ui.wait_hit(Pane::Upper, 1, 0..3, "a search in the new load")
        .await;
}

#[gpui_kit::test]
async fn ac25_go_to_line_stays_open(cx: &mut TestAppContext) {
    let log = Log::new("keep.log", &keep_drop(LINES));
    let mut ui = watched(Mode::Split, &log.path, &two_chips(), cx).await;
    ui.press("secondary-l");
    ui.settle();
    ui.type_text("3");
    load_three_lines(&mut ui, &log).await;
    for _ in 0..WATCH {
        assert_eq!(ui.dialogs(), 1, "the dialog");
        let field = ui.read(|window, _| text_field(window, go_to_line::FIELD));
        assert_eq!(field, Some(("3".to_string(), true)));
        ui.idle(1).await;
    }
    ui.press("enter");
    ui.wait_until("the dialog closes", 0, |ui| ui.dialogs())
        .await;
    assert_eq!(
        ui.selection_in(Pane::Upper).map(|range| range.start.line),
        Some(2),
        "it goes to a line of the new load"
    );
}

/// The text is not in the huge file, whose first gap takes a while to search.
#[gpui_kit::test]
async fn ac25_a_search_that_runs_is_stopped(cx: &mut TestAppContext) {
    let huge = huge_file();
    init(cx);
    let mut ui = window(Mode::Split, file(&huge.path), cx).await;
    ui.wait_for_status("601 lines").await;
    ui.paste_find(NOTHING);
    let new = huge.path.with_file_name("new.log");
    fs::write(&new, format!("one\n{NOTHING}\nthree\n")).expect("write the new file");
    fs::rename(&new, &huge.path).expect("rename it over the path");
    ui.wait_for_status("3 lines").await;
    for _ in 0..WATCH {
        assert_eq!(ui.notice(), "", "the notice");
        assert_eq!(ui.hit_in(Pane::Upper), None, "something was selected");
        assert!(ui.find_focused(), "the find field lost the keys");
        assert_eq!(ui.find_text(), NOTHING);
        ui.idle(1).await;
    }
    ui.press("enter");
    ui.wait_hit(Pane::Upper, 2, 0..12, "a search in the new load")
        .await;
    assert_follow(&mut ui, false, "all the time");
    ui.close();
}

#[gpui_kit::test]
async fn ac25_follow_and_the_keys_stay_through_loads_in_a_row(cx: &mut TestAppContext) {
    let log = Log::new("keep.log", &keep_drop(LINES));
    let mut ui = watched(Mode::Split, &log.path, &two_chips(), cx).await;
    follow(&mut ui);
    ui.focus_field();
    ui.type_text("half typed");
    for round in 0..10u64 {
        log.replace(&keep_drop(100 + round * 100));
        ui.idle(round as usize % 3 * 5).await;
    }
    wait_until_shown(&mut ui, &log.path, &on(&two_chips())).await;
    assert_at_ends(&mut ui, "after the loads");
    assert_follow(&mut ui, true, "after the loads");
    assert!(ui.field_focused(), "the filter field lost the keys");
    assert_eq!(ui.field(), "half typed");
    assert_as_fresh(&mut ui, &log.path, &on(&two_chips()), "after the loads").await;
}
