//! What a request does in a window: the tabs it gets, files that cannot be
//! opened, a request without files, and where the keys are then. Spec M7-4,
//! AC-11 to AC-13, AC-17 and AC-18.

use std::{
    os::unix::fs::symlink,
    path::{Path, PathBuf},
};

use gpui_kit::TestAppContext;
use skylog::args::Options;

use crate::chip_ui::press_in;
use crate::files::{numbered, write_file};
use crate::filter_ui::{Chip, Ui};
use crate::find_ui::Find as _;
use crate::follow_ui::{init_unwatched, on, rest, wait_until_shown, window, window_on};
use crate::instance_ui::{take, take_none};
use crate::marks_ui::Marks as _;
use crate::outside_ui::{FOLDER, LATER, MISSING, Outside as _, assert_lines, folder, missing};
use crate::scan_ui::Mode;
use crate::session_ui::{
    Kept, Sessions as _, assert_stays_empty, end, first_app, session, start, tab,
};
use crate::split_ui::{Pane, Split as _};
use crate::tabs_ui::{OPEN_KEY, Tabs as _, log_files, tabs};

// AC-11

#[gpui_kit::test]
async fn ac11_one_file_on_an_empty_window(cx: &mut TestAppContext) {
    let (_dir, paths) = log_files(1);
    init_unwatched(cx);
    let mut ui = window(Mode::Split, Options::default(), cx).await;
    take(&paths, cx);
    ui.assert_gets_tabs(&["a.log"], 0, "one file").await;
    wait_until_shown(&mut ui, &paths[0], &[]).await;
    ui.assert_clean("one file");
}

#[gpui_kit::test]
async fn ac11_several_files_on_an_empty_window(cx: &mut TestAppContext) {
    let (_dir, paths) = log_files(3);
    init_unwatched(cx);
    let mut ui = window(Mode::Split, Options::default(), cx).await;
    take(&[&paths[1], &paths[2], &paths[0]], cx);
    ui.assert_gets_tabs(&["b.log", "c.log", "a.log"], 2, "three files")
        .await;
    wait_until_shown(&mut ui, &paths[0], &[]).await;
}

#[gpui_kit::test]
async fn ac11_each_file_gets_a_clean_tab_at_the_end(cx: &mut TestAppContext) {
    let (_dir, paths) = log_files(4);
    init_unwatched(cx);
    let chips = [Chip::include("a"), Chip::exclude("7")];
    let mut ui = window_on(Mode::Split, &paths[0], &chips, cx).await;
    ui.mark_at(Pane::Upper, 5);
    ui.switch();
    rest(&mut ui).await;
    let before = ui.whole();
    let asked = [&paths[3], &paths[1], &paths[2]];
    take(&asked, cx);
    ui.assert_gets_tabs(&["a.log", "d.log", "b.log", "c.log"], 3, "three files")
        .await;
    for (n, path) in asked.into_iter().enumerate().rev() {
        ui.show(n + 1, path, &[]).await;
        ui.assert_clean(&format!("tab {}", n + 1));
    }

    ui.show(0, &paths[0], &on(&chips)).await;
    let after = ui.whole();
    assert_eq!(after.chips, before.chips, "the chips of the first tab");
    assert_eq!(after.marks, before.marks, "its marks");
    assert_eq!(after.status, before.status, "its status");
    assert!(after.in_place, "its mode");
}

#[gpui_kit::test]
async fn ac11_a_file_that_a_tab_has_brings_it_to_the_front(cx: &mut TestAppContext) {
    let (dir, paths, mut ui) = tabs(3, cx).await;
    let titles = ["a.log", "b.log", "c.log"];
    let link = dir.path().join("link.log");
    symlink(&paths[0], &link).expect("make a link");
    ui.go_to_tab(0);
    ui.scroll_to(300, 7.0);
    let before = ui.whole();
    for path in [&paths[0], &link] {
        let when = format!("{path:?}");
        ui.go_to_tab(2);
        take(&[path], cx);
        ui.assert_gets_tabs(&titles, 0, &when).await;
        assert_eq!(ui.whole(), before, "{when}");
    }
    // The last one is in front, also if a tab has it.
    let new = write_file(&dir, "new.log", &numbered("new", 10));
    take(&[&new, &paths[1]], cx);
    let titles = ["a.log", "b.log", "c.log", "new.log"];
    ui.assert_gets_tabs(&titles, 1, "a new one and an open one")
        .await;
}

#[gpui_kit::test]
async fn ac11_the_oldest_window_that_is_open_gets_them(cx: &mut TestAppContext) {
    let (_dir, paths) = log_files(5);
    init_unwatched(cx);
    let mut older = window_on(Mode::Split, &paths[0], &[], cx).await;
    let mut newer = window_on(Mode::Split, &paths[1], &[], cx).await;
    let mut newest = window(Mode::Split, Options::default(), cx).await;
    // The other window has the first of them.
    take(&[&paths[1], &paths[2]], cx);
    older
        .assert_gets_tabs(&["a.log", "b.log", "c.log"], 2, "the oldest")
        .await;
    newer
        .assert_gets_tabs(&["b.log"], 0, "the second window")
        .await;
    assert_stays_empty(&mut newest, "the third window").await;

    older.close();
    take(&[&paths[3], &paths[4]], cx);
    newer
        .assert_gets_tabs(&["b.log", "d.log", "e.log"], 2, "the oldest one left")
        .await;
    assert_stays_empty(&mut newest, "the third window, later").await;
}

// AC-12

#[gpui_kit::test]
async fn ac12_the_second_of_three_cannot_be_opened(cx: &mut TestAppContext) {
    let (dir, paths) = log_files(3);
    let gone = missing(&dir, "missing.log");
    init_unwatched(cx);
    let mut ui = window_on(Mode::Split, &paths[0], &[], cx).await;
    take(&[&paths[1], &gone, &paths[2]], cx);
    let when = "the second of three";
    let (title, text) = ui.only_dialog(when).await;
    assert_eq!((&*title, &*text), ("Cannot open missing.log", MISSING));
    ui.assert_gets_tabs(&["a.log", "b.log", "c.log"], 2, when)
        .await;
    wait_until_shown(&mut ui, &paths[2], &[]).await;
}

#[gpui_kit::test]
async fn ac12_two_of_three_cannot_be_opened(cx: &mut TestAppContext) {
    let (dir, paths) = log_files(2);
    let (gone, logs) = (missing(&dir, "missing.log"), folder(&dir, "logs"));
    init_unwatched(cx);
    let mut ui = window_on(Mode::Split, &paths[0], &[], cx).await;
    take(&[&gone, &paths[1], &logs], cx);
    let (title, text) = ui.only_dialog("two of three").await;
    assert_eq!(title, "Cannot open 2 files");
    assert_lines(&text, &[(&gone, MISSING), (&logs, FOLDER)]);
    ui.assert_gets_tabs(&["a.log", "b.log"], 1, "two of three")
        .await;
    wait_until_shown(&mut ui, &paths[1], &[]).await;
}

/// The last file that could be opened is one that a tab has.
#[gpui_kit::test]
async fn ac12_a_file_that_a_tab_has_before_one_that_fails(cx: &mut TestAppContext) {
    let (dir, paths, mut ui) = tabs(2, cx).await;
    let gone = missing(&dir, "missing.log");
    take(&[&paths[0], &gone], cx);
    let (title, text) = ui.only_dialog("the last of two").await;
    assert_eq!((&*title, &*text), ("Cannot open missing.log", MISSING));
    ui.assert_gets_tabs(&["a.log", "b.log"], 0, "the last of two")
        .await;
}

#[gpui_kit::test]
async fn ac12_none_of_three_can_be_opened(cx: &mut TestAppContext) {
    let (dir, _, mut ui) = tabs(3, cx).await;
    let gone = ["x.log", "y.log", "z.log"].map(|name| missing(&dir, name));
    ui.go_to_tab(1);
    ui.scroll_to(300, 7.0);
    let before = ui.whole();
    take(&gone, cx);
    let (title, text) = ui.only_dialog("all three").await;
    assert_eq!(title, "Cannot open 3 files");
    assert_lines(
        &text,
        &gone.each_ref().map(|path| (path.as_path(), MISSING)),
    );
    ui.assert_gets_tabs(&["a.log", "b.log", "c.log"], 1, "all three")
        .await;
    assert_eq!(ui.whole(), before, "the tab in front");
}

// AC-13

#[gpui_kit::test]
async fn ac13_a_request_without_files_changes_nothing(cx: &mut TestAppContext) {
    let (_dir, _, mut ui) = tabs(3, cx).await;
    let titles = ["a.log", "b.log", "c.log"];
    for (n, line) in [(0, 300), (2, 500), (1, 100)] {
        ui.go_to_tab(n);
        ui.scroll_to(line, 7.0);
    }
    ui.add(&Chip::include("b 1"));
    ui.focus_field();
    ui.type_text("not yet a chip");
    rest(&mut ui).await;
    let before = ui.whole();
    assert_eq!(before.field.0, "not yet a chip", "the test needs a text");

    take_none(cx);
    for frame in 0..LATER {
        ui.idle(1).await;
        assert!(ui.field_focused(), "frame {frame}: the keys are elsewhere");
        assert_eq!((ui.tab_count(), ui.front_tab()), (3, 1), "frame {frame}");
    }
    ui.assert_tabs(&titles, 1, "no files");
    assert_eq!(ui.whole(), before, "the tab in front");
    ui.assert_no_dialog("no files").await;
    ui.type_text("!");
    assert_eq!(ui.field(), "not yet a chip!", "the keys");
    for (n, line) in [(0, 300), (2, 500)] {
        ui.go_to_tab(n);
        assert_eq!(ui.position(), (line, 7.0), "tab {n}");
    }
}

#[gpui_kit::test]
async fn ac13_an_empty_window_stays_empty(cx: &mut TestAppContext) {
    init_unwatched(cx);
    let mut ui = window(Mode::Split, Options::default(), cx).await;
    take_none(cx);
    ui.assert_no_dialog("no files").await;
    assert_stays_empty(&mut ui, "no files").await;
    assert!(!ui.is_asking(), "it asks for files");
}

// AC-17

#[gpui_kit::test]
async fn ac17_the_keys_are_in_the_upper_pane(cx: &mut TestAppContext) {
    let (dir, paths, mut ui) = tabs(2, cx).await;
    let new = write_file(&dir, "new.log", &numbered("new", 1_000));
    ui.focus_field();
    take(&[&new], cx);
    let titles = ["a.log", "b.log", "new.log"];
    ui.assert_gets_tabs(&titles, 2, "a new file").await;
    wait_until_shown(&mut ui, &new, &[]).await;
    ui.press("down");
    assert_eq!(ui.position(), (1, 0.0), "the key `down`, a new file");
    assert!(ui.focused(Pane::Upper), "a new file");

    // One that a tab has.
    ui.focus_field();
    take(&[&paths[0]], cx);
    ui.assert_gets_tabs(&titles, 0, "an open file").await;
    ui.press("down");
    assert_eq!(ui.position(), (1, 0.0), "the key `down`, an open file");
    assert!(ui.focused(Pane::Upper), "an open file");
}

/// Whether the upper pane, the lower one, the filter field and the find field
/// have the keys.
fn keys(ui: &mut Ui) -> [bool; 4] {
    [
        ui.focused(Pane::Upper),
        ui.focused(Pane::Lower),
        ui.field_focused(),
        ui.find_focused(),
    ]
}

/// Asks for `path` by a request or by Cmd-O, closes the dialog if `fails`,
/// and tells what has the keys.
async fn keys_after(ui: &mut Ui, path: &Path, by_request: bool, fails: bool) -> [bool; 4] {
    if by_request {
        take(&[path], &ui.cx);
    } else {
        ui.choose_with(OPEN_KEY, &[path]);
    }
    if fails {
        ui.only_dialog("a file that is not there").await;
    }
    ui.idle(LATER).await;
    ui.settle();
    keys(ui)
}

#[gpui_kit::test]
async fn ac17_the_same_has_the_keys_as_after_open(cx: &mut TestAppContext) {
    let (dir, paths) = log_files(1);
    init_unwatched(cx);
    let gone = missing(&dir, "missing.log");
    let mut ui = window_on(Mode::Split, &paths[0], &[Chip::include("a 1")], cx).await;
    ui.open_find();
    let ways: [fn(&mut Ui); 4] = [
        |ui| press_in(ui, Pane::Upper),
        |ui| press_in(ui, Pane::Lower),
        |ui| ui.focus_field(),
        |ui| ui.open_find(),
    ];
    for (n, give) in ways.into_iter().enumerate() {
        // One that is not there, and the one that the tab in front has.
        for (path, fails) in [(&gone, true), (&paths[0], false)] {
            let mut found = [false, true].map(|_| [false; 4]);
            for (found, by_request) in found.iter_mut().zip([false, true]) {
                give(&mut ui);
                assert!(keys(&mut ui)[n], "the keys were not given to {n}");
                *found = keys_after(&mut ui, path, by_request, fails).await;
            }
            assert_eq!(found[1], found[0], "{n} had the keys, {path:?}");
        }
    }
    ui.assert_tabs(&["a.log"], 0, "at the end");
}

// AC-18

#[gpui_kit::test]
async fn ac18_the_tabs_are_in_the_session(cx: &mut TestAppContext) {
    let (_dir, paths) = log_files(3);
    let kept = Kept::new();
    let mut ui = first_app(&kept.path, &paths[..1], cx).await;
    take(&[&paths[2], &paths[1]], cx);
    let given: [PathBuf; 3] = [0, 2, 1].map(|n| paths[n].clone());
    ui.wait_until_back(&given, 2, &[], "two files").await;
    let expected = |front| (front, given.each_ref().map(|path| tab(path).path).to_vec());
    let told = |session: skylog_core::session::Session| {
        let paths: Vec<String> = session.tabs.into_iter().map(|tab| tab.path).collect();
        (session.front, paths)
    };
    ui.assert_saves(&kept, expected(2), told, "two files").await;
    // One that a tab has.
    take(&[&paths[2]], cx);
    ui.wait_until_back(&given, 1, &[], "one of them again")
        .await;
    ui.assert_saves(&kept, expected(1), told, "one of them again")
        .await;
    end(ui);

    let mut ui = start(&kept.path, cx).await;
    ui.wait_until_back(&given, 1, &[], "the next start").await;
}

/// The window keeps its session, and is not the first to get a request.
#[gpui_kit::test]
async fn ac18_after_the_tabs_of_a_session(cx: &mut TestAppContext) {
    let (_dir, paths) = log_files(3);
    let kept = Kept::with(&session(0, vec![tab(&paths[0]), tab(&paths[1])]));
    let mut ui = start(&kept.path, cx).await;
    ui.wait_until_back(&paths[..2], 0, &[], "the start").await;
    take(&[&paths[2]], &ui.cx);
    ui.wait_until_back(&paths, 2, &[], "one more").await;
    let count = |session: skylog_core::session::Session| (session.front, session.tabs.len());
    ui.assert_saves(&kept, (2, 3), count, "one more").await;
}
