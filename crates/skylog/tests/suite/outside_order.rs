//! Files that are asked for while others are still being opened, and tabs
//! and windows that close meanwhile. Spec M7-3, AC-17, AC-18 and AC-20.
//!
//! Each iteration of a test has another seed, so the background work of the
//! app runs in another order.

use std::{
    os::unix::fs::symlink,
    path::{Path, PathBuf},
};

use gpui_kit::{AppContext as _, TestAppContext};
use skylog::{app, args::Options};

use crate::files::{HugeFile, huge_file, numbered, write_file};
use crate::filter_ui::{Ui, file};
use crate::follow_ui::{init_unwatched, wait_until_shown, window, window_on};
use crate::outside_ui::{
    LATER, MISSING, Outside as _, files, key, missing, one_line, open_in_tab, refs, submit,
};
use crate::scan_ui::Mode;
use crate::session_ui::open;
use crate::tabs_ui::{CLOSE_KEY, OPEN_KEY, Tabs as _, log_files};

/// Asks for each of `paths` with a call of its own, all in one frame.
fn ask_in_one_frame(ui: &mut Ui, paths: &[&Path]) {
    let asks: Vec<_> = paths.iter().map(|path| open_in_tab(ui, path)).collect();
    ui.act(|window, cx| {
        for ask in asks {
            ask(window, cx);
        }
    });
}

/// A window with one tab, on `a.log`.
async fn on_a(paths: &[PathBuf], cx: &mut TestAppContext) -> Ui {
    init_unwatched(cx);
    window_on(Mode::Split, &paths[0], &[], cx).await
}

// AC-17

#[gpui_kit::test(iterations = 10)]
async fn ac17_two_calls_in_one_frame(cx: &mut TestAppContext) {
    let huge = huge_file();
    let (dir, paths) = log_files(1);
    let one = one_line(&dir);
    let mut ui = on_a(&paths, cx).await;
    ask_in_one_frame(&mut ui, &[&huge.path, &one]);
    ui.assert_gets_tabs(&["a.log", "huge.log", "one.log"], 2, "after a.log")
        .await;
    wait_until_shown(&mut ui, &one, &[]).await;
    ui.close();

    let mut ui = window(Mode::Split, Options::default(), cx).await;
    ask_in_one_frame(&mut ui, &[&huge.path, &one]);
    ui.assert_gets_tabs(&["huge.log", "one.log"], 1, "an empty window")
        .await;
    wait_until_shown(&mut ui, &one, &[]).await;
    ui.close();
}

#[gpui_kit::test(iterations = 10)]
async fn ac17_three_calls(cx: &mut TestAppContext) {
    let (dir, paths) = log_files(3);
    let large = write_file(&dir, "large.log", &numbered("large", 300_000));
    let mut ui = on_a(&paths, cx).await;
    ask_in_one_frame(&mut ui, &[&large, &paths[2], &paths[1]]);
    let titles = ["a.log", "large.log", "c.log", "b.log"];
    ui.assert_gets_tabs(&titles, 3, "in one frame").await;
    ui.close();

    // A frame between them, but nothing was opened yet.
    let mut ui = window(Mode::Split, Options::default(), cx).await;
    for path in [&paths[2], &large, &paths[1]] {
        ask_in_one_frame(&mut ui, &[path]);
    }
    ui.assert_gets_tabs(&["c.log", "large.log", "b.log"], 2, "three frames")
        .await;
}

#[gpui_kit::test(iterations = 5)]
async fn ac17_the_last_one_cannot_be_opened(cx: &mut TestAppContext) {
    let (dir, paths) = log_files(3);
    let gone = missing(&dir, "missing.log");
    let mut ui = on_a(&paths, cx).await;
    ask_in_one_frame(&mut ui, &[&paths[2], &paths[1], &gone]);
    let (title, text) = ui.only_dialog("the last is missing").await;
    assert_eq!((&*title, &*text), ("Cannot open missing.log", MISSING));
    let titles = ["a.log", "c.log", "b.log"];
    ui.assert_gets_tabs(&titles, 2, "the last is missing").await;
}

#[gpui_kit::test(iterations = 10)]
async fn ac17_a_drop_and_then_open(cx: &mut TestAppContext) {
    let (dir, paths) = log_files(3);
    let large = write_file(&dir, "large.log", &numbered("large", 300_000));
    let mut ui = on_a(&paths, cx).await;
    let at = ui.middle();
    ui.drag_files(&[&large, &paths[2]], at);
    // Both before the next frame.
    ui.cx
        .update_window(ui.window, |_, window, cx| {
            submit(at, window, cx);
            key(OPEN_KEY, window, cx);
        })
        .expect("the window is open");
    ui.answer(&[&paths[1]]);
    let titles = ["a.log", "large.log", "c.log", "b.log"];
    ui.assert_gets_tabs(&titles, 3, "a drop, then Cmd-O").await;
    wait_until_shown(&mut ui, &paths[1], &[]).await;
}

#[gpui_kit::test(iterations = 10)]
async fn ac17_a_call_and_then_a_drop(cx: &mut TestAppContext) {
    let (dir, paths) = log_files(3);
    let large = write_file(&dir, "large.log", &numbered("large", 300_000));
    let mut ui = on_a(&paths, cx).await;
    let at = ui.middle();
    ui.drag_files(&[&paths[2], &paths[1]], at);
    let ask = open_in_tab(&ui, &large);
    ui.act(|window, cx| {
        ask(window, cx);
        submit(at, window, cx);
    });
    let titles = ["a.log", "large.log", "c.log", "b.log"];
    ui.assert_gets_tabs(&titles, 3, "a call, then a drop").await;
}

/// Opens a window with `options`, and asks for `path` before its first frame.
async fn start_and_ask(options: Options, path: &Path, cx: &mut TestAppContext) -> Ui {
    let opened = cx.update(|cx| app::open(options, cx));
    let (window, main) = opened.await.expect("the window did not open");
    let mut ui = Ui {
        cx: cx.clone(),
        window,
        main,
    };
    ask_in_one_frame(&mut ui, &[path]);
    ui
}

#[gpui_kit::test(iterations = 10)]
async fn ac17_a_start_and_then_a_call(cx: &mut TestAppContext) {
    let huge = huge_file();
    let (dir, paths) = log_files(2);
    let one = one_line(&dir);
    init_unwatched(cx);
    let several = files(&[&huge.path, &paths[1], &paths[0]]);
    let mut ui = start_and_ask(several, &one, cx).await;
    let titles = ["huge.log", "b.log", "a.log", "one.log"];
    ui.assert_gets_tabs(&titles, 3, "a start with three").await;
    ui.close();

    let mut ui = start_and_ask(file(&huge.path), &one, cx).await;
    ui.assert_gets_tabs(&["huge.log", "one.log"], 1, "a start with one")
        .await;
    ui.close();
}

// AC-18

#[gpui_kit::test(iterations = 10)]
async fn ac18_two_calls_with_one_file(cx: &mut TestAppContext) {
    let (dir, paths) = log_files(3);
    let link = dir.path().join("link.log");
    symlink(&paths[1], &link).expect("make a link");
    init_unwatched(cx);
    for second in [&paths[1], &link] {
        let when = format!("b.log and {second:?}");
        let mut ui = window_on(Mode::Split, &paths[0], &[], cx).await;
        ask_in_one_frame(&mut ui, &[&paths[1], second]);
        ui.assert_gets_tabs(&["a.log", "b.log"], 1, &when).await;
        wait_until_shown(&mut ui, &paths[1], &[]).await;
        // With another one between them.
        ui.click_close(1);
        ui.assert_tabs(&["a.log"], 0, "closed");
        ask_in_one_frame(&mut ui, &[&paths[1], &paths[2], second]);
        ui.assert_gets_tabs(&["a.log", "b.log", "c.log"], 1, &when)
            .await;
        ui.close();

        let mut ui = window(Mode::Split, Options::default(), cx).await;
        ask_in_one_frame(&mut ui, &[&paths[1], second]);
        ui.assert_gets_tabs(&["b.log"], 0, &when).await;
        ui.close();
    }
}

#[gpui_kit::test(iterations = 10)]
async fn ac18_two_drops_of_one_file(cx: &mut TestAppContext) {
    let (dir, paths) = log_files(2);
    let link = dir.path().join("link.log");
    symlink(&paths[1], &link).expect("make a link");
    init_unwatched(cx);
    for second in [&paths[1], &link] {
        let when = format!("b.log and {second:?}");
        let mut ui = window_on(Mode::Split, &paths[0], &[], cx).await;
        let at = ui.middle();
        ui.drag_files(&[&paths[1]], at);
        ui.act(|window, cx| {
            submit(at, window, cx);
            // No frame between this drop and the next one.
            crate::outside_ui::enter(&[second], at, window, cx);
        });
        ui.let_go(at);
        ui.assert_gets_tabs(&["a.log", "b.log"], 1, &when).await;
        wait_until_shown(&mut ui, &paths[1], &[]).await;
        ui.close();
    }
}

// AC-20

/// Asks for the huge file and presses Cmd-W, in one frame.
fn ask_and_close_tab(ui: &mut Ui, huge: &HugeFile) {
    let ask = open_in_tab(ui, &huge.path);
    ui.cx
        .update_window(ui.window, |_, window, cx| {
            ask(window, cx);
            key(CLOSE_KEY, window, cx);
        })
        .expect("the window is open");
}

#[gpui_kit::test(iterations = 5)]
async fn ac20_a_tab_closes_while_a_file_is_opened(cx: &mut TestAppContext) {
    let huge = huge_file();
    let (_dir, paths) = log_files(2);
    let mut ui = on_a(&paths, cx).await;
    ui.open_tabs(&paths[1..]).await;
    ask_and_close_tab(&mut ui, &huge);
    ui.assert_gets_tabs(&["a.log", "huge.log"], 1, "one of two closed")
        .await;
    ui.go_to_tab(0);
    wait_until_shown(&mut ui, &paths[0], &[]).await;
    ui.close();
}

/// Lets come what may for a window that closed: no tab does.
async fn assert_stays_closed(mut ui: Ui, tabs: &[&str], when: &str) {
    let cx = ui.cx.clone();
    for _ in 0..LATER {
        assert!(!ui.is_window_open(), "{when}: the window is open");
        std::thread::sleep(std::time::Duration::from_millis(1));
        cx.run_until_parked();
    }
    // The test still holds the view of the window.
    assert_eq!(ui.tab_titles(), tabs, "{when}: the tabs");
    assert!(cx.windows().is_empty(), "{when}: a window");
}

#[gpui_kit::test(iterations = 5)]
async fn ac20_the_last_tab_closes_while_a_file_is_opened(cx: &mut TestAppContext) {
    let huge = huge_file();
    let (_dir, paths) = log_files(1);
    let mut ui = on_a(&paths, cx).await;
    ask_and_close_tab(&mut ui, &huge);
    assert_stays_closed(ui, &["a.log"], "a tab with a file").await;
}

#[gpui_kit::test(iterations = 5)]
async fn ac20_the_empty_tab_closes_while_a_file_is_opened(cx: &mut TestAppContext) {
    let huge = huge_file();
    init_unwatched(cx);
    let mut ui = window(Mode::Split, Options::default(), cx).await;
    ask_and_close_tab(&mut ui, &huge);
    assert_stays_closed(ui, &["Skylog"], "an empty tab").await;
}

#[gpui_kit::test(iterations = 5)]
async fn ac20_the_window_closes_right_after_a_drop(cx: &mut TestAppContext) {
    let huge = huge_file();
    let (_dir, paths) = log_files(3);
    let mut ui = on_a(&paths, cx).await;
    let at = ui.middle();
    let mut dropped = refs(&paths[1..]);
    dropped.insert(0, &huge.path);
    ui.drag_files(&dropped, at);
    ui.cx
        .update_window(ui.window, |_, window, cx| {
            submit(at, window, cx);
            window.remove_window();
        })
        .expect("the window is open");
    assert_stays_closed(ui, &["a.log"], "a drop of three files").await;
}

#[gpui_kit::test(iterations = 5)]
async fn ac20_the_window_closes_right_after_a_start(cx: &mut TestAppContext) {
    let huge = huge_file();
    let (_dir, paths) = log_files(2);
    init_unwatched(cx);
    let given = [&huge.path, &paths[0], &paths[1]];
    let mut ui = open(files(&given), cx).await;
    let before = ui.tab_titles();
    ui.cx
        .update_window(ui.window, |_, window, _| window.remove_window())
        .expect("the window is open");
    let before: Vec<&str> = before.iter().map(String::as_str).collect();
    assert_stays_closed(ui, &before, "a start with three files").await;
}
