//! Closing tabs and the window. Spec M7-1, AC-22 to AC-25.

use std::{
    fs::{self, OpenOptions},
    io::Write as _,
    path::Path,
    slice, thread,
};

use gpui_kit::{
    MouseButton, TestAppContext,
    test::{TestEventExt as _, TestWindowExt as _},
};
use skylog::{
    args::Options,
    main_view::{TAB, TAB_CLOSE},
};

use crate::files::{file_id, huge_file, surely_open, temp_dir, write_file};
use crate::filter_ui::{Chip, Ui, file, generated, keep_drop};
use crate::find_ui::{Find as _, NOTHING};
use crate::follow_ui::{
    A_SECOND, Log, init, init_unwatched, look, rest, wait_for_handles, window, window_on,
};
use crate::marks_ui::Marks as _;
use crate::scan_ui::{Mode, count_in};
use crate::split_ui::Split as _;
use crate::tabs_ui::{CLOSE, CLOSE_KEY, FILE, Tabs as _, park, tabs, window_with_tabs};

const FOUR: [&str; 4] = ["a.log", "b.log", "c.log", "d.log"];

/// [`FOUR`] without tab `n`.
fn without(n: usize) -> Vec<&'static str> {
    let mut titles = FOUR.to_vec();
    titles.remove(n);
    titles
}

// AC-22

#[gpui_kit::test]
async fn ac22_the_key_and_the_item_close_the_tab_in_front(cx: &mut TestAppContext) {
    let (_dir, _, mut ui) = tabs(4, cx).await;
    ui.go_to_tab(1);
    ui.press(CLOSE_KEY);
    ui.assert_tabs(&["a.log", "c.log", "d.log"], 1, "Cmd-W");
    ui.menu(FILE, CLOSE);
    ui.assert_tabs(&["a.log", "d.log"], 1, "the item");
}

#[gpui_kit::test]
async fn ac22_the_button_closes_its_tab(cx: &mut TestAppContext) {
    let (_dir, _, mut ui) = tabs(4, cx).await;
    ui.go_to_tab(1);
    let log = ui.view().entity_id();
    for (n, left, front) in [
        (3usize, vec!["a.log", "b.log", "c.log"], 1),
        (0, vec!["b.log", "c.log"], 0),
    ] {
        // Neither the press nor the release brings the tab to the front.
        let at = ui.read(|window, _| {
            let button = window.within((TAB, n)).find(TAB_CLOSE);
            button.bounds().center()
        });
        ui.act(|window, cx| window.pointer_move(at, None, cx));
        ui.act(|window, cx| window.pointer_down(at, MouseButton::Left, cx));
        assert_eq!(ui.title(), "b.log", "the press on the button of tab {n}");
        assert_eq!(ui.view().entity_id(), log, "tab {n}: the press");
        ui.act(|window, cx| window.pointer_up(at, MouseButton::Left, cx));
        ui.assert_tabs(&left, front, &format!("the button of tab {n}"));
        assert_eq!(ui.view().entity_id(), log, "tab {n}: the log in front");
        ui.wait_for_log_focus().await;
    }
    ui.click_close(0);
    ui.assert_tabs(&["c.log"], 0, "the button of the tab in front");
}

// AC-23

#[gpui_kit::test]
async fn ac23_the_tab_in_front_closes(cx: &mut TestAppContext) {
    init_unwatched(cx);
    for n in 0..4 {
        for by_key in [true, false] {
            let (_dir, _, mut ui) = window_with_tabs(4, cx).await;
            ui.go_to_tab(n);
            if by_key {
                ui.press(CLOSE_KEY);
            } else {
                ui.click_close(n);
            }
            // The one after it has its place now.
            let front = n.min(2);
            ui.assert_tabs(&without(n), front, &format!("tab {n}, key: {by_key}"));
            let after = if n == 3 { 2 } else { n + 1 };
            assert_eq!(ui.title(), FOUR[after], "tab {n}");
            let lines = format!("1,00{after} lines");
            ui.wait_for_status(&lines).await;
            ui.close();
        }
    }
}

#[gpui_kit::test]
async fn ac23_another_tab_closes(cx: &mut TestAppContext) {
    init_unwatched(cx);
    for (front, title) in FOUR.iter().enumerate() {
        for n in (0..4).filter(|n| *n != front) {
            let (_dir, _, mut ui) = window_with_tabs(4, cx).await;
            ui.go_to_tab(front);
            ui.scroll_to(200, 3.0);
            let before = look(&mut ui);
            ui.click_close(n);
            let when = format!("tab {n} with tab {front} in front");
            let now = if n < front { front - 1 } else { front };
            ui.assert_tabs(&without(n), now, &when);
            assert_eq!(ui.title(), *title, "{when}");
            assert_eq!(look(&mut ui), before, "{when}: what is shown");
            ui.close();
        }
    }
}

// AC-24

fn append(path: &Path, text: &str) {
    OpenOptions::new()
        .append(true)
        .open(path)
        .and_then(|mut file| file.write_all(text.as_bytes()))
        .expect("append to the test file");
}

/// Two tabs on watched files. One closes, in front or not.
async fn assert_file_is_let_go(in_front: bool, cx: &mut TestAppContext) {
    init(cx);
    let dir = temp_dir();
    let path = write_file(&dir, "keep.log", &keep_drop(1_000));
    let mut table = Log::table();
    let mut ui = window_on(Mode::Split, &path, &[Chip::include("keep")], cx).await;
    ui.open_tabs(slice::from_ref(&table.path)).await;
    append(&path, "keep late\n");
    ui.idle(50).await;
    assert!(surely_open(file_id(&path)), "its tab is there");
    if in_front {
        ui.go_to_tab(0);
        ui.press(CLOSE_KEY);
    } else {
        ui.click_close(0);
    }
    ui.assert_tabs(&["table.log"], 0, "closed");
    wait_for_handles(&mut ui.cx, file_id(&path), 0);
    rest(&mut ui).await;
    let before = look(&mut ui);
    assert_eq!(ui.left_status(), "6 lines");

    append(&path, "keep later\n");
    thread::sleep(A_SECOND);
    ui.assert_draws_no_more("after lines for the closed tab");
    assert_eq!(look(&mut ui), before);
    wait_for_handles(&mut ui.cx, file_id(&path), 0);

    table.append("INFO late\n");
    ui.wait_for_status("7 lines").await;
}

#[gpui_kit::test]
async fn ac24_the_file_of_the_tab_in_front_is_let_go(cx: &mut TestAppContext) {
    assert_file_is_let_go(true, cx).await;
}

#[gpui_kit::test]
async fn ac24_the_file_of_another_tab_is_let_go(cx: &mut TestAppContext) {
    assert_file_is_let_go(false, cx).await;
}

/// It has a handle to the file while it is indexed, scanned or searched.
#[gpui_kit::test]
async fn ac24_a_busy_tab_lets_go_of_its_file(cx: &mut TestAppContext) {
    init_unwatched(cx);
    for in_front in [true, false] {
        let huge = huge_file();
        let id = file_id(&huge.path);
        let table = Log::table();
        let mut ui = window(Mode::Split, file(&huge.path), cx).await;
        ui.wait_for_status("601 lines").await;
        ui.open_tabs(slice::from_ref(&table.path)).await;
        ui.go_to_tab(0);
        ui.add(&Chip::include("first"));
        ui.wait_for_chip(0, |count| count == "300…").await;
        ui.paste_find(NOTHING);
        assert!(surely_open(id), "the huge file is not open");
        if in_front {
            ui.press(CLOSE_KEY);
        } else {
            ui.go_to_tab(1);
            ui.click_close(0);
        }
        ui.assert_tabs(&["table.log"], 0, "closed");
        wait_for_handles(&mut ui.cx, id, 0);
        ui.assert_rests("the busy tab is gone").await;
        ui.close();
    }
}

/// The scan and the search of the generated log never end by themselves.
#[gpui_kit::test]
async fn ac24_a_scan_and_a_search_without_end_stop(cx: &mut TestAppContext) {
    init_unwatched(cx);
    let table = Log::table();
    for search in [false, true] {
        for in_front in [true, false] {
            let when = format!("search: {search}, in front: {in_front}");
            let mut ui = window(Mode::Split, generated(u64::MAX), cx).await;
            ui.wait_for_lines(1).await;
            ui.open_tabs(slice::from_ref(&table.path)).await;
            ui.go_to_tab(0);
            if search {
                ui.paste_find(NOTHING);
            } else {
                ui.add_now(&Chip::include("INFO"));
                ui.wait_in_scan(|window, _| !count_in(window, 0).is_empty());
            }
            if in_front {
                ui.press(CLOSE_KEY);
            } else {
                ui.go_to_tab(1);
                ui.click_close(0);
            }
            ui.assert_tabs(&["table.log"], 0, &when);
            park(&mut ui, &when);
            ui.assert_rests(&when).await;
            assert_eq!(ui.left_status(), "6 lines", "{when}");
            ui.close();
        }
    }
}

// AC-25

/// Another window, so that the app does not quit with the last one.
async fn one_more(cx: &mut TestAppContext) -> Ui {
    window(Mode::Split, Options::default(), cx).await
}

#[gpui_kit::test]
async fn ac25_the_window_closes_with_its_last_tab(cx: &mut TestAppContext) {
    init_unwatched(cx);
    for by_key in [true, false] {
        let (_dir, paths, mut ui) = window_with_tabs(2, cx).await;
        let mut stays = one_more(cx).await;
        let ids = [file_id(&paths[0]), file_id(&paths[1])];
        for left in [1, 0] {
            assert!(ui.is_window_open(), "{left} tabs are left to close");
            if by_key {
                ui.press(CLOSE_KEY);
            } else {
                let action = ui
                    .cx
                    .update(|cx| crate::filter_ui::menu_item(FILE, CLOSE, cx));
                ui.act(|window, cx| window.dispatch_action(action, cx));
            }
            if left == 1 {
                ui.assert_tabs(&["a.log"], 0, "the first of two closed");
            }
        }
        assert!(!ui.is_window_open(), "the window is there, key: {by_key}");
        assert!(stays.is_window_open(), "the other window closed");
        // The test held the view. The app lets go of it with its next work.
        drop(ui);
        stays.act(|_, _| {});
        for id in ids {
            wait_for_handles(&mut stays.cx, id, 0);
        }
        stays.close();
    }
}

#[gpui_kit::test]
async fn ac25_the_window_closes_with_an_empty_tab(cx: &mut TestAppContext) {
    init_unwatched(cx);
    let mut stays = one_more(cx).await;
    let mut ui = one_more(cx).await;
    assert!(ui.is_window_open());
    ui.press(CLOSE_KEY);
    assert!(!ui.is_window_open(), "the window is there");
    assert!(stays.is_window_open(), "the other window closed");
}

/// Each tab has a watched file. One of them is still written to.
#[gpui_kit::test]
async fn ac25_closing_the_window_closes_all_tabs(cx: &mut TestAppContext) {
    init(cx);
    let dir = temp_dir();
    let paths: Vec<_> = (0..3)
        .map(|n| write_file(&dir, &format!("{n}.log"), &keep_drop(1_000 + n)))
        .collect();
    let mut stays = one_more(cx).await;
    let mut ui = window_on(Mode::Split, &paths[0], &[Chip::include("keep")], cx).await;
    ui.open_tabs(&paths[1..]).await;
    for path in &paths {
        assert!(surely_open(file_id(path)), "{path:?} is not open");
    }
    ui.close();
    append(&paths[0], "keep late\n");
    for path in &paths {
        wait_for_handles(&mut stays.cx, file_id(path), 0);
        let len = fs::metadata(path).expect("stat the test file").len();
        assert!(len > 0);
    }
    stays.assert_tabs(&["Skylog"], 0, "the other window");
    assert!(!stays.has_lower());
}
