//! What is kept of a window, and when the file is written. Spec M7-2, AC-5 to
//! AC-9 and AC-11.

use std::{
    fs::{self, File, Permissions},
    os::{fd::AsRawFd as _, unix::fs::PermissionsExt as _},
    path::{Path, PathBuf},
};

use gpui_kit::TestAppContext;
use skylog::args::Options;
use skylog_core::session::{ChipSession, Session, TabSession, stamp};

use crate::files::{build_and_logs, make_current_folder_anew, run_in, temp_dir, write_file};
use crate::filter_ui::{Chip, Ui, Way, file, keep_drop};
use crate::find_ui::Find as _;
use crate::follow_ui::{
    FOLLOW_KEY, Log, WATCH, assert_follow, follow, init_unwatched, on, rest, wait_until_shown,
    watch, window_on,
};
use crate::marks_ui::{Marks as _, TOGGLE_KEY};
use crate::scan_ui::Mode;
use crate::session_ui::{
    Kept, Sessions as _, assert_stays_empty, chip, end, end_at_once, ended_process, first_app,
    init_kept, keep, names_in, off, open, session, start, tab,
};
use crate::split_ui::{Pane, Split as _};
use crate::tabs_ui::{CLOSE_KEY, OPEN_HERE_KEY, OPEN_KEY, Tabs as _, log_files};

/// `session` with the place that the window has now.
fn placed(ui: &mut Ui, session: &Session) -> Session {
    Session {
        window: Some(ui.place()),
        ..session.clone()
    }
}

// AC-5

#[gpui_kit::test]
async fn ac5_without_keep_session_nothing_is_read_or_written(cx: &mut TestAppContext) {
    let (dir, paths) = log_files(3);
    let logs = names_in(dir.path());
    let kept = Kept::with(&session(1, vec![tab(&paths[1]), tab(&paths[2])]));
    let before = kept.written();
    init_unwatched(cx);
    let mut ui = open(Options::default(), cx).await;
    assert_stays_empty(&mut ui, "a window without a file").await;

    let mut ui = window_on(Mode::Split, &paths[0], &[Chip::include("1")], cx).await;
    ui.press_margin(Pane::Upper, 3);
    ui.scroll_in(Pane::Upper, 300, 0.0);
    ui.open_tabs(&paths[1..2]).await;
    follow(&mut ui);
    ui.resize(900.0, 600.0);
    ui.assert_untouched(&kept, &before, "things were done")
        .await;
    ui.assert_tabs(&["a.log", "b.log"], 1, "things were done");
    end(ui);
    assert_eq!(kept.written(), before, "the window closed");
    assert_eq!(kept.names(), ["session.json"], "beside the session");
    assert_eq!(names_in(dir.path()), logs, "beside the logs");
}

// AC-6

#[gpui_kit::test]
async fn ac6_tabs(cx: &mut TestAppContext) {
    let (_dir, paths) = log_files(3);
    let kept = Kept::new();
    let mut ui = first_app(&kept.path, &paths[..1], cx).await;
    let mut expected = placed(&mut ui, &session(0, vec![tab(&paths[0])]));
    ui.assert_saved(&kept, &expected, "one file").await;

    ui.open_tabs(&paths[1..]).await;
    expected.tabs = paths.iter().map(|path| tab(path)).collect();
    expected.front = 2;
    ui.assert_saved(&kept, &expected, "two more").await;
    for front in [0, 1, 2, 1] {
        ui.go_to_tab(front);
        expected.front = front;
        let when = format!("tab {front} came to the front");
        ui.assert_saved(&kept, &expected, &when).await;
    }
    ui.click_close(0);
    expected.tabs.remove(0);
    expected.front = 0;
    ui.assert_saved(&kept, &expected, "the first one closed")
        .await;
}

/// What is done, and the chips then.
type Step = (&'static str, fn(&mut Ui), Vec<ChipSession>);

#[gpui_kit::test]
async fn ac6_chips(cx: &mut TestAppContext) {
    let (_dir, paths) = log_files(2);
    let kept = Kept::new();
    let mut ui = first_app(&kept.path, &paths, cx).await;
    ui.go_to_tab(0);
    let mut expected = placed(&mut ui, &session(0, vec![tab(&paths[0]), tab(&paths[1])]));

    let one = Chip::include("a 1");
    let nine = Chip::exclude(r"9\d").regex().case();
    let three = Chip::include("A 3").case();
    let steps: [Step; 6] = [
        (
            "an include",
            |ui| ui.add(&Chip::include("a 1")),
            vec![chip(&one, 0)],
        ),
        (
            "an exclude",
            |ui| ui.add(&Chip::exclude(r"9\d").regex().case()),
            vec![chip(&one, 0), chip(&nine, 1)],
        ),
        (
            "switched off",
            |ui| ui.click_chip(1),
            vec![chip(&one, 0), off(chip(&nine, 1))],
        ),
        (
            "changed",
            |ui| {
                ui.double_click_chip(0);
                ui.enter("A 3", false, true, Way::Enter);
            },
            vec![chip(&three, 0), off(chip(&nine, 1))],
        ),
        (
            "switched on",
            |ui| ui.click_chip(1),
            vec![chip(&three, 0), chip(&nine, 1)],
        ),
        (
            "the first removed",
            |ui| ui.remove_chip(0),
            vec![chip(&nine, 1)],
        ),
    ];
    for (when, act, chips) in steps {
        act(&mut ui);
        rest(&mut ui).await;
        // No line has `A 3`, so the lower pane has no first row.
        let has_rows = when != "changed" && when != "switched on";
        expected.tabs[0].chips = chips;
        if has_rows {
            let (top, lower_top) = ui.tops();
            (expected.tabs[0].top, expected.tabs[0].lower_top) = (top, lower_top);
            ui.assert_saved(&kept, &expected, when).await;
        } else {
            let chips = expected.tabs[0].chips.clone();
            ui.assert_saves(&kept, chips, |session| session.tabs[0].chips.clone(), when)
                .await;
        }
    }
    // They belong to their tab.
    ui.go_to_tab(1);
    expected.front = 1;
    ui.assert_saved(&kept, &expected, "the other tab").await;
}

#[gpui_kit::test]
async fn ac6_mode_and_follow(cx: &mut TestAppContext) {
    let (_dir, paths) = log_files(1);
    let kept = Kept::new();
    let mut ui = first_app(&kept.path, &paths, cx).await;
    let steps: [(&str, bool, bool); 4] = [
        ("secondary-alt-s", true, false),
        (FOLLOW_KEY, true, true),
        ("secondary-alt-s", false, true),
        (FOLLOW_KEY, false, false),
    ];
    for (key, in_place, follow) in steps {
        ui.press(key);
        rest(&mut ui).await;
        let expected = session(
            0,
            vec![TabSession {
                in_place,
                follow,
                top: ui.tops().0,
                ..tab(&paths[0])
            }],
        );
        let expected = placed(&mut ui, &expected);
        let when = format!("in place: {in_place}, Follow: {follow}");
        ui.assert_saved(&kept, &expected, &when).await;
    }
}

#[gpui_kit::test]
async fn ac6_marks(cx: &mut TestAppContext) {
    let (_dir, paths) = log_files(1);
    let kept = Kept::new();
    let mut ui = first_app(&kept.path, &paths, cx).await;
    for (number, marks) in [
        (3, vec![(3, 3)]),
        (7, vec![(3, 3), (7, 7)]),
        (4, vec![(3, 4), (7, 7)]),
        (3, vec![(4, 4), (7, 7)]),
    ] {
        ui.press_margin(Pane::Upper, number);
        let expected = TabSession {
            marks,
            ..tab(&paths[0])
        };
        let expected = placed(&mut ui, &session(0, vec![expected]));
        let when = format!("a press in the margin of line {number}");
        ui.assert_saved(&kept, &expected, &when).await;
    }
    ui.click_number(9);
    ui.press(TOGGLE_KEY);
    let observe = |session: Session| crate::session_ui::normal(session).tabs[0].marks.clone();
    ui.assert_saves(&kept, vec![(4, 4), (7, 7), (9, 9)], observe, "Cmd-D")
        .await;
}

#[gpui_kit::test]
async fn ac6_panes_that_scroll(cx: &mut TestAppContext) {
    let dir = temp_dir();
    let path = write_file(&dir, "keep.log", &keep_drop(1_000));
    let kept = Kept::new();
    let mut ui = first_app(&kept.path, &[path], cx).await;
    ui.add(&Chip::include("keep"));
    ui.press("escape");
    ui.wait_for_lower_count(334).await;
    rest(&mut ui).await;
    let places = |session: Session| (session.tabs[0].top, session.tabs[0].lower_top);
    ui.assert_saves(&kept, (1, Some(1)), places, "at first")
        .await;
    ui.scroll_in(Pane::Upper, 500, 0.0);
    ui.assert_saves(&kept, (501, Some(1)), places, "the upper pane")
        .await;
    // Every third line passes. The first row may be hidden in part.
    ui.scroll_in(Pane::Lower, 100, 5.0);
    ui.assert_saves(&kept, (501, Some(301)), places, "the lower pane")
        .await;
    ui.wheel_in(Pane::Upper, 0.0, -400.0);
    rest(&mut ui).await;
    let tops = ui.tops();
    assert!(tops.0 > 501, "the wheel did not scroll: {tops:?}");
    ui.assert_saves(&kept, tops, places, "the wheel").await;

    ui.switch();
    rest(&mut ui).await;
    ui.scroll_in(Pane::Upper, 200, 0.0);
    ui.assert_saves(&kept, (601, None), places, "in place")
        .await;
}

#[gpui_kit::test]
async fn ac6_the_size_of_the_window(cx: &mut TestAppContext) {
    let (_dir, paths) = log_files(1);
    let kept = Kept::new();
    let mut ui = first_app(&kept.path, &paths, cx).await;
    for (width, height) in [(900.0, 600.0), (1_200.0, 640.0)] {
        ui.resize(width, height);
        let place = ui.place();
        assert_eq!((place.width, place.height), (width, height));
        ui.assert_saves(&kept, Some(place), |session| session.window, "resized")
            .await;
    }
}

#[gpui_kit::test]
async fn ac6_folders_are_made(cx: &mut TestAppContext) {
    let (_dir, paths) = log_files(1);
    let mut kept = Kept::new();
    kept.path = kept.dir.path().join("one").join("two").join("session.json");
    let mut ui = first_app(&kept.path, &paths, cx).await;
    let expected = placed(&mut ui, &session(0, vec![tab(&paths[0])]));
    ui.assert_saved(&kept, &expected, "two folders on the way")
        .await;
    let folder = kept.path.parent().expect("a folder");
    assert_eq!(names_in(folder), ["session.json"], "what is there");
}

/// A test runs in the folder of the crate.
#[gpui_kit::test]
async fn ac6_a_path_is_kept_from_the_root(cx: &mut TestAppContext) {
    let kept = Kept::new();
    let relative = PathBuf::from("Cargo.toml");
    let mut ui = first_app(&kept.path, std::slice::from_ref(&relative), cx).await;
    ui.assert_saves(&kept, 1, |session| session.tabs.len(), "a relative path")
        .await;
    let path = PathBuf::from(&kept.read().tabs[0].path);
    assert!(path.is_absolute(), "not from the root: {path:?}");
    assert_eq!(
        fs::canonicalize(&path).expect("the file is there"),
        fs::canonicalize(&relative).unwrap()
    );
}

/// Opened in each way there is: with a start, in a new tab and in the tab in
/// front.
#[gpui_kit::test]
#[ignore = "run by logs_stay_in_the_session_when_the_folder_of_the_start_is_made_anew"]
async fn from_a_folder_that_is_made_anew(cx: &mut TestAppContext) {
    let paths = ["a", "b", "c"].map(|name| PathBuf::from(format!("../logs/{name}.log")));
    let kept = Kept::new();
    let mut ui = first_app(&kept.path, &paths[..2], cx).await;
    ui.choose_with(OPEN_KEY, &[&paths[2]]);
    ui.wait_for_tabs(&["a.log", "b.log", "c.log"], 2).await;
    ui.go_to_tab(1);
    ui.choose_with(OPEN_HERE_KEY, &[&paths[2]]);
    ui.wait_for_tabs(&["a.log", "c.log", "c.log"], 1).await;
    ui.go_to_tab(0);
    ui.press_margin(Pane::Upper, 5);
    let marks = |session: Session| {
        let tabs = session.tabs.into_iter();
        tabs.map(|tab| tab.marks).collect::<Vec<_>>()
    };
    let expected = vec![vec![(5, 5)], vec![], vec![]];
    ui.assert_saves(&kept, expected, marks, "a mark").await;

    let around = make_current_folder_anew();
    ui.press_margin(Pane::Upper, 7);
    let expected = vec![vec![(5, 5), (7, 7)], vec![], vec![]];
    ui.assert_saves(&kept, expected, marks, "the folder is another one")
        .await;
    end(ui);

    let logs = ["a", "c"].map(|name| around.join(format!("logs/{name}.log")));
    let mut ui = start(&kept.path, cx).await;
    ui.wait_until_back(&logs, 0, &[], "the next start").await;
    ui.assert_marked(&[5, 7], "the next start");
    end(ui);
}

/// `cd build; skylog ../logs/a.log`, and then `rm -rf build; mkdir build`.
#[test]
fn logs_stay_in_the_session_when_the_folder_of_the_start_is_made_anew() {
    let dir = build_and_logs();
    let test = "session_keep::from_a_folder_that_is_made_anew";
    run_in(&dir.path().join("build"), test);
}

/// The stamp is that of the file when the session is written, not when it was
/// opened.
#[gpui_kit::test]
async fn ac6_a_file_that_got_lines(cx: &mut TestAppContext) {
    let mut log = Log::new("a.log", &keep_drop(1_000));
    let kept = Kept::new();
    let mut ui = first_app(&kept.path, std::slice::from_ref(&log.path), cx).await;
    log.append("one more\n");
    ui.press_margin(Pane::Upper, 2);
    let expected = TabSession {
        marks: vec![(2, 2)],
        stamp: stamp(&log.path).expect("a stamp"),
        ..tab(&log.path)
    };
    let expected = placed(&mut ui, &session(0, vec![expected]));
    ui.assert_saved(&kept, &expected, "a mark after a line came")
        .await;
}

// AC-7

#[gpui_kit::test]
async fn ac7_a_tab_that_closes_is_out_but_not_those_of_a_closed_window(cx: &mut TestAppContext) {
    let (_dir, paths) = log_files(3);
    let kept = Kept::new();
    let mut ui = first_app(&kept.path, &paths, cx).await;
    ui.go_to_tab(1);
    ui.press(CLOSE_KEY);
    let expected = placed(&mut ui, &session(1, vec![tab(&paths[0]), tab(&paths[2])]));
    ui.assert_saved(&kept, &expected, "the middle one closed")
        .await;
    let before = kept.read();
    end(ui);
    assert_eq!(kept.read(), before, "the window closed");
}

#[gpui_kit::test]
async fn ac7_cmd_w_on_the_last_tab(cx: &mut TestAppContext) {
    let (_dir, paths) = log_files(1);
    let kept = Kept::new();
    let mut ui = first_app(&kept.path, &paths, cx).await;
    ui.press_margin(Pane::Upper, 4);
    let expected = TabSession {
        marks: vec![(4, 4)],
        ..tab(&paths[0])
    };
    let expected = placed(&mut ui, &session(0, vec![expected]));
    ui.assert_saved(&kept, &expected, "one tab").await;
    let before = kept.read();
    // No frame is drawn after it: the window is gone.
    ui.cx.simulate_keystrokes(ui.window, CLOSE_KEY);
    assert!(!ui.is_window_open(), "Cmd-W did not close the window");
    ui.cx
        .executor()
        .advance_clock(std::time::Duration::from_secs(5));
    ui.cx.run_until_parked();
    assert_eq!(kept.read(), before, "the window closed");
}

// AC-8

#[gpui_kit::test]
async fn ac8_an_empty_window_has_a_session_without_tabs(cx: &mut TestAppContext) {
    let kept = Kept::new();
    init_kept(&kept.path, cx);
    let mut ui = open(Options::default(), cx).await;
    ui.resize(900.0, 600.0);
    let expected = placed(&mut ui, &session(0, vec![]));
    ui.assert_saved(&kept, &expected, "an empty window").await;
}

fn show_generated(ui: &mut Ui) {
    let main = ui.main.clone();
    ui.act(|window, cx| {
        main.update(cx, |main, cx| main.show_generated(1_000, window, cx));
    });
    ui.settle();
}

fn paths_of(session: Session) -> Vec<String> {
    session.tabs.into_iter().map(|tab| tab.path).collect()
}

fn text(path: &Path) -> String {
    path.to_str().expect("UTF-8").to_string()
}

#[gpui_kit::test]
async fn ac8_a_generated_log_is_not_in_the_session(cx: &mut TestAppContext) {
    let (_dir, paths) = log_files(2);
    let kept = Kept::new();
    let mut ui = first_app(&kept.path, &paths, cx).await;
    let both = paths.iter().map(|path| text(path)).collect();
    ui.assert_saves(&kept, both, paths_of, "two files").await;
    show_generated(&mut ui);
    let first = vec![text(&paths[0])];
    ui.assert_saves(&kept, first, paths_of, "a generated log in a tab")
        .await;
    ui.click_close(0);
    ui.assert_saves(&kept, vec![], paths_of, "a generated log alone")
        .await;
}

#[gpui_kit::test]
async fn ac8_a_generated_log_in_a_second_window(cx: &mut TestAppContext) {
    let (_dir, paths) = log_files(1);
    let kept = Kept::new();
    let mut ui = first_app(&kept.path, &paths, cx).await;
    let mut other = open(Options::default(), cx).await;
    show_generated(&mut other);
    other.resize(900.0, 600.0);
    ui.press_margin(Pane::Upper, 2);
    ui.long_rest().await;
    other.long_rest().await;
    // It is the session of one of the two windows.
    let found = paths_of(kept.read());
    assert!(
        found.is_empty() || found == [text(&paths[0])],
        "the session has {found:?}"
    );
}

/// The next start would find another file there, or none.
#[gpui_kit::test]
async fn a_file_that_only_this_process_has_open_is_not_in_the_session(cx: &mut TestAppContext) {
    let (_dir, paths) = log_files(2);
    let kept = Kept::new();
    let mut ui = first_app(&kept.path, &paths[..1], cx).await;
    let file = File::open(&paths[1]).expect("open the second log");
    let path = PathBuf::from(format!("/dev/fd/{}", file.as_raw_fd()));
    ui.open_tabs(&[path]).await;
    let expected = placed(&mut ui, &session(0, vec![tab(&paths[0])]));
    ui.assert_saved(&kept, &expected, "two tabs").await;
}

// AC-9

#[gpui_kit::test]
async fn ac9_the_file_is_not_written_while_nothing_changes(cx: &mut TestAppContext) {
    let mut log = Log::new("keep.log", &keep_drop(1_000));
    let kept = Kept::new();
    init_unwatched(cx);
    watch(cx);
    keep(&kept.path, cx);
    let mut ui = open(file(&log.path), cx).await;
    wait_until_shown(&mut ui, &log.path, &[]).await;
    ui.wait_for_log_focus().await;
    let chips = [Chip::include("keep")];
    ui.add(&chips[0]);
    ui.press("escape");
    wait_until_shown(&mut ui, &log.path, &on(&chips)).await;
    rest(&mut ui).await;
    let of_chips = |session: Session| session.tabs[0].chips.clone();
    ui.assert_saves(&kept, vec![chip(&chips[0], 0)], of_chips, "a chip")
        .await;
    let before = kept.written();

    ui.idle(WATCH).await;
    ui.assert_untouched(&kept, &before, "30 more frames").await;

    for n in 0..5 {
        log.append(&format!("keep late {n}\n"));
        wait_until_shown(&mut ui, &log.path, &on(&chips)).await;
    }
    ui.wait_for_lower_count(339).await;
    ui.assert_untouched(&kept, &before, "lines came").await;

    // On screen already, so nothing scrolls.
    ui.paste_find("drop 4");
    ui.wait_hit(Pane::Upper, 5, 0..6, "the search").await;
    assert_eq!(ui.tops(), (1, Some(1)), "the test needs panes that stay");
    ui.assert_untouched(&kept, &before, "a search").await;
}

/// With `Follow` the top lines move with every line that comes, and no start
/// goes to them. In a tab in front and in one behind it.
#[gpui_kit::test]
async fn the_file_is_not_written_for_lines_that_come_with_follow(cx: &mut TestAppContext) {
    let mut logs = ["a.log", "b.log"].map(|name| Log::new(name, &keep_drop(1_000)));
    let kept = Kept::new();
    init_unwatched(cx);
    watch(cx);
    keep(&kept.path, cx);
    let mut ui = open(file(&logs[0].path), cx).await;
    wait_until_shown(&mut ui, &logs[0].path, &[]).await;
    ui.wait_for_log_focus().await;
    let chips = [Chip::include("keep")];
    ui.add(&chips[0]);
    ui.press("escape");
    follow(&mut ui);
    ui.open_tabs(&[logs[1].path.clone()]).await;
    ui.go_to_tab(0);
    ui.show(0, &logs[0].path, &on(&chips)).await;
    ui.long_rest().await;
    let before = kept.written();
    let tops = ui.tops();

    let lines = "keep late\n".repeat(20);
    logs[0].append(&lines);
    ui.show(0, &logs[0].path, &on(&chips)).await;
    let moved = ui.tops();
    assert!(moved.0 > tops.0 && moved.1 > tops.1, "both panes moved on");
    ui.assert_untouched(&kept, &before, "lines came in front")
        .await;

    // Everything else is still saved, and the top lines with it.
    ui.press_margin(Pane::Upper, moved.0 + 1);
    let marks = |session: Session| session.tabs[0].marks.clone();
    let mark = (moved.0 + 1, moved.0 + 1);
    ui.assert_saves(&kept, vec![mark], marks, "a mark").await;
    ui.go_to_tab(1);
    let front = |session: Session| session.front;
    ui.assert_saves(&kept, 1, front, "the other tab").await;
    let before = kept.written();
    logs[0].append(&lines);
    ui.idle(WATCH).await;
    ui.assert_untouched(&kept, &before, "lines came behind")
        .await;

    // Without `Follow` a start goes to the top lines.
    ui.go_to_tab(0);
    ui.show(0, &logs[0].path, &on(&chips)).await;
    ui.press(FOLLOW_KEY);
    assert_follow(&mut ui, false, "switched off");
    let (upper, lower) = ui.tops();
    assert!(upper > moved.0, "the pane went on behind the other tab");
    end_at_once(cx);
    let tab = &kept.read().tabs[0];
    let found = (tab.follow, tab.top, tab.lower_top);
    assert_eq!(found, (false, upper, lower), "switched off before the quit");
}

/// A log of last time that is shorter than that is another one.
#[gpui_kit::test]
async fn a_quit_saves_how_long_a_log_is_that_grew_with_follow(cx: &mut TestAppContext) {
    let mut log = Log::new("a.log", &keep_drop(1_000));
    let kept = Kept::new();
    init_unwatched(cx);
    watch(cx);
    keep(&kept.path, cx);
    let mut ui = open(file(&log.path), cx).await;
    wait_until_shown(&mut ui, &log.path, &[]).await;
    ui.wait_for_log_focus().await;
    follow(&mut ui);
    ui.long_rest().await;
    log.append(&"keep late\n".repeat(20));
    ui.show(0, &log.path, &[]).await;
    let (top, _) = ui.tops();
    end_at_once(cx);
    let expected = TabSession {
        follow: true,
        top,
        ..tab(&log.path)
    };
    assert_eq!(kept.read().tabs, [expected]);
}

/// Nor does a start change it, also for a tab that did not come to the front
/// since.
#[gpui_kit::test]
async fn ac9_a_start_changes_nothing(cx: &mut TestAppContext) {
    let (_dir, paths) = log_files(2);
    let kept = Kept::new();
    let mut ui = first_app(&kept.path, &paths, cx).await;
    ui.press_margin(Pane::Upper, 4);
    ui.scroll_in(Pane::Upper, 300, 0.0);
    ui.go_to_tab(0);
    ui.add(&Chip::include("a"));
    ui.press("escape");
    ui.wait_for_lower_count(1_000).await;
    rest(&mut ui).await;
    ui.press_margin(Pane::Upper, 2);
    ui.scroll_in(Pane::Upper, 500, 0.0);
    ui.scroll_in(Pane::Lower, 200, 0.0);
    ui.go_to_tab(1);
    let observe = |session: Session| {
        let of = |tab: &TabSession| (tab.marks.clone(), tab.top, tab.lower_top);
        let tabs: Vec<_> = session.tabs.iter().map(of).collect();
        (session.front, tabs)
    };
    let expected = vec![(vec![(2, 2)], 501, Some(201)), (vec![(4, 4)], 301, None)];
    ui.assert_saves(&kept, (1, expected), observe, "scrolled")
        .await;
    let before = kept.read();
    end(ui);
    for round in 0..2 {
        let mut ui = start(&kept.path, cx).await;
        let when = format!("start {round}");
        ui.wait_until_back(&paths, 1, &[], &when).await;
        let now = Session {
            window: Some(ui.place()),
            ..before.clone()
        };
        ui.assert_saved(&kept, &now, &when).await;
        // Something else changes.
        ui.resize(900.0 + round as f32, 600.0);
        let expected = Session {
            window: Some(ui.place()),
            ..before.clone()
        };
        ui.assert_saved(&kept, &expected, &when).await;
        end(ui);
    }
}

// AC-11

#[gpui_kit::test]
async fn ac11_a_file_that_cannot_be_written(cx: &mut TestAppContext) {
    let (_dir, paths) = log_files(2);
    let kept = Kept::new();
    fs::create_dir(&kept.path).expect("make a folder at the path");
    fs::write(kept.path.join("inside"), "x").expect("write into the folder");
    let mut ui = first_app(&kept.path, &paths, cx).await;
    ui.assert_no_dialog("files were opened").await;
    ui.go_to_tab(0);
    ui.add(&Chip::include("a 99"));
    ui.press("escape");
    ui.wait_for_lower_count(11).await;
    ui.press_margin(Pane::Upper, 5);
    ui.resize(900.0, 600.0);
    follow(&mut ui);
    ui.assert_no_dialog("things were done").await;
    ui.assert_marked(&[5], "the mark");
    ui.assert_tabs(&["a.log", "b.log"], 0, "the tabs");
    assert_eq!(ui.chip(0).count, "11", "the chip");
    assert_eq!(names_in(&kept.path), ["inside"], "the folder");
    assert_eq!(kept.names(), ["session.json"], "what is beside it");
}

#[gpui_kit::test]
async fn what_could_not_be_written_is_written_when_the_app_quits(cx: &mut TestAppContext) {
    let (_dir, paths) = log_files(1);
    let kept = Kept::new();
    let mode = |mode| fs::set_permissions(kept.dir.path(), Permissions::from_mode(mode)).unwrap();
    let mut ui = first_app(&kept.path, &paths, cx).await;
    ui.long_rest().await;
    let before = kept.written();

    mode(0o555);
    ui.press_margin(Pane::Upper, 5);
    ui.assert_untouched(&kept, &before, "the folder is read-only")
        .await;
    mode(0o755);
    end(ui);
    cx.quit();
    cx.run_until_parked();
    assert_eq!(kept.read().tabs[0].marks, [(5, 5)], "the marks");
    assert_eq!(kept.names(), ["session.json"], "what is beside it");
}

#[gpui_kit::test]
async fn the_last_change_is_in_the_file_before_the_app_ends(cx: &mut TestAppContext) {
    let (_dir, paths) = log_files(1);
    let kept = Kept::new();
    let mut ui = first_app(&kept.path, &paths, cx).await;
    ui.long_rest().await;
    ui.press_margin(Pane::Upper, 5);
    end_at_once(cx);
    assert_eq!(kept.read().tabs[0].marks, [(5, 5)], "the marks");
    assert_eq!(kept.names(), ["session.json"], "what is beside it");
}

/// It has the paths of the logs, which may be for the user alone.
#[gpui_kit::test]
async fn the_file_keeps_its_mode(cx: &mut TestAppContext) {
    let (_dir, paths) = log_files(1);
    let kept = Kept::new();
    let mode = || fs::metadata(&kept.path).unwrap().permissions().mode() & 0o777;
    let mut ui = first_app(&kept.path, &paths, cx).await;
    ui.long_rest().await;
    fs::set_permissions(&kept.path, Permissions::from_mode(0o600)).unwrap();
    ui.press_margin(Pane::Upper, 5);
    let marks = |session: Session| session.tabs[0].marks.clone();
    ui.assert_saves(&kept, vec![(5, 5)], marks, "a mark").await;
    assert_eq!(format!("{:o}", mode()), "600", "while the app runs");
    ui.press_margin(Pane::Upper, 7);
    end_at_once(cx);
    assert_eq!(kept.read().tabs[0].marks, [(5, 5), (7, 7)], "at the quit");
    assert_eq!(format!("{:o}", mode()), "600", "after the quit");
}

/// An app that was killed as it wrote the file leaves the new one behind.
#[gpui_kit::test]
async fn what_an_earlier_app_left_behind_is_removed(cx: &mut TestAppContext) {
    let kept = Kept::new();
    let ended = ended_process();
    let stay = [
        // The process with the number 1 always runs.
        "session.json.1.new".to_string(),
        "session.json.new".to_string(),
        "session.json.mine.new".to_string(),
        format!("other.json.{ended}.new"),
        format!("session.json.{ended}.new.log"),
    ];
    let left = [
        format!("session.json.{ended}.new"),
        format!("session.json.{ended}.7.new"),
    ];
    for name in stay.iter().chain(&left) {
        fs::write(kept.dir.path().join(name), "{").unwrap();
    }
    init_kept(&kept.path, cx);
    let mut expected = stay.to_vec();
    expected.sort();
    assert_eq!(kept.names(), expected);
}
