//! Files dropped on the window: the tabs they get, where in the window they
//! may be dropped, and where the keys are then. Spec M7-3, AC-11, AC-12 and
//! AC-15.

use std::{os::unix::fs::symlink, path::Path};

use gpui_kit::{Pixels, Point, TestAppContext};
use skylog::{
    args::Options,
    filter_bar, find_bar,
    main_view::{LOG_PANE, MATCHES_PANE, OPEN_BUTTON, TAB_BAR},
};

use crate::chip_ui::press_in;
use crate::files::{numbered, write_file};
use crate::filter_ui::{Chip, Ui};
use crate::find_ui::Find as _;
use crate::follow_ui::{init_unwatched, on, rest, wait_until_shown, window, window_on};
use crate::marks_ui::Marks as _;
use crate::outside_ui::{FOLDER, LATER, MISSING, Outside as _, folder, missing};
use crate::scan_ui::Mode;
use crate::session_ui::Sessions as _;
use crate::split_ui::{Pane, Split as _};
use crate::tabs_ui::{OPEN_KEY, Tabs as _, log_files, tabs};

// AC-11

#[gpui_kit::test]
async fn ac11_one_file_on_an_empty_window(cx: &mut TestAppContext) {
    let (_dir, paths) = log_files(1);
    init_unwatched(cx);
    let mut ui = window(Mode::Split, Options::default(), cx).await;
    ui.drop_files(&[&paths[0]]);
    ui.assert_gets_tabs(&["a.log"], 0, "one file").await;
    wait_until_shown(&mut ui, &paths[0], &[]).await;
    ui.assert_clean("one file");
}

#[gpui_kit::test]
async fn ac11_several_files_on_an_empty_window(cx: &mut TestAppContext) {
    let (_dir, paths) = log_files(3);
    init_unwatched(cx);
    let mut ui = window(Mode::Split, Options::default(), cx).await;
    ui.drop_files(&[&paths[1], &paths[2], &paths[0]]);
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
    let dropped = [&paths[3], &paths[1], &paths[2]];
    ui.drop_files(&dropped.map(|path| path.as_path()));
    ui.assert_gets_tabs(&["a.log", "d.log", "b.log", "c.log"], 3, "three files")
        .await;
    for (n, path) in dropped.into_iter().enumerate().rev() {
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
        ui.drop_files(&[path]);
        ui.assert_gets_tabs(&titles, 0, &when).await;
        assert_eq!(ui.whole(), before, "{when}");
    }
    // The last one is in front, also if a tab has it.
    let new = write_file(&dir, "new.log", &numbered("new", 10));
    ui.drop_files(&[&new, &paths[1]]);
    let titles = ["a.log", "b.log", "c.log", "new.log"];
    ui.assert_gets_tabs(&titles, 1, "a new one and an open one")
        .await;
}

#[gpui_kit::test]
async fn ac11_files_that_cannot_be_opened(cx: &mut TestAppContext) {
    let (dir, paths, mut ui) = tabs(1, cx).await;
    let (gone, logs) = (missing(&dir, "missing.log"), folder(&dir, "logs"));
    let new = ["x.log", "y.log"].map(|name| write_file(&dir, name, &numbered(name, 10)));

    ui.drop_files(&[&new[0], &gone]);
    let (title, text) = ui.only_dialog("one of two").await;
    assert_eq!((&*title, &*text), ("Cannot open missing.log", MISSING));
    ui.assert_gets_tabs(&["a.log", "x.log"], 1, "one of two")
        .await;

    // It is told for the first of them.
    ui.drop_files(&[&logs, &new[1], &gone]);
    let (title, text) = ui.only_dialog("two of three").await;
    assert_eq!((&*title, &*text), ("Cannot open logs", FOLDER));
    let titles = ["a.log", "x.log", "y.log"];
    ui.assert_gets_tabs(&titles, 2, "two of three").await;
    ui.show(0, &paths[0], &[]).await;
}

// AC-12

/// Where files are dropped.
type Place = (&'static str, fn(&mut Ui) -> Point<Pixels>);

const PLACES: [Place; 8] = [
    ("the upper pane", |ui| ui.middle_of(LOG_PANE)),
    ("the lower pane", |ui| ui.middle_of(MATCHES_PANE)),
    ("the bar of tabs", |ui| ui.middle_of(TAB_BAR)),
    ("the filter bar", |ui| ui.middle_of(filter_bar::BAR)),
    ("the filter field", |ui| ui.middle_of(filter_bar::FIELD)),
    ("the find bar", |ui| ui.middle_of(find_bar::BAR)),
    ("the find field", |ui| ui.middle_of(find_bar::FIELD)),
    ("the status bar", |ui| ui.on_status_bar()),
];

#[gpui_kit::test]
async fn ac12_anywhere_in_a_window_with_a_file(cx: &mut TestAppContext) {
    let (dir, _, mut ui) = tabs(2, cx).await;
    ui.go_to_tab(0);
    ui.add(&Chip::include("a 1"));
    ui.focus_field();
    ui.type_text("not yet a chip");
    ui.paste_find("a 10");
    ui.wait_until("a hit", true, |ui| ui.hit_in(Pane::Upper).is_some())
        .await;
    rest(&mut ui).await;
    let before = ui.whole();
    assert_eq!(before.panes.len(), 2, "the test needs both panes");

    let mut titles = vec!["a.log".to_string(), "b.log".to_string()];
    for (n, (place, at)) in PLACES.into_iter().enumerate() {
        let name = format!("new {n}.log");
        let path = write_file(&dir, &name, &numbered("new", 10 + n as u64));
        titles.push(name);
        let at = at(&mut ui);
        ui.drop_at(&[&path], at);
        let expected: Vec<&str> = titles.iter().map(String::as_str).collect();
        ui.assert_gets_tabs(&expected, n + 2, place).await;
        wait_until_shown(&mut ui, &path, &[]).await;
        ui.assert_clean(place);

        ui.go_to_tab(0);
        rest(&mut ui).await;
        // With the texts of both fields.
        assert_eq!(ui.whole(), before, "{place}: the tab they were dropped on");
    }
}

/// The field that has the keys gets no text either.
#[gpui_kit::test]
async fn ac12_on_a_field_that_has_the_keys(cx: &mut TestAppContext) {
    let (_dir, paths) = log_files(3);
    init_unwatched(cx);
    let mut ui = window_on(Mode::Split, &paths[0], &[], cx).await;
    ui.focus_field();
    let at = ui.middle_of(filter_bar::FIELD);
    ui.drop_at(&[&paths[1]], at);
    ui.assert_gets_tabs(&["a.log", "b.log"], 1, "the filter field")
        .await;
    assert_eq!(ui.field(), "", "the filter field of the new tab");
    ui.go_to_tab(0);
    assert_eq!(ui.field(), "", "the filter field");

    ui.open_find();
    let at = ui.middle_of(find_bar::FIELD);
    ui.drop_at(&[&paths[2]], at);
    ui.assert_gets_tabs(&["a.log", "b.log", "c.log"], 2, "the find field")
        .await;
    ui.go_to_tab(0);
    assert_eq!(ui.find_text(), "", "the find field");
}

#[gpui_kit::test]
async fn ac12_anywhere_in_a_window_without_a_file(cx: &mut TestAppContext) {
    let (_dir, paths) = log_files(1);
    init_unwatched(cx);
    let places: [Place; 4] = [
        ("the middle", |ui| ui.middle()),
        ("the button", |ui| ui.middle_of(OPEN_BUTTON)),
        ("the status bar", |ui| ui.on_status_bar()),
        ("the corner", |_| Point::default()),
    ];
    for (place, at) in places {
        let mut ui = window(Mode::Split, Options::default(), cx).await;
        let at = at(&mut ui);
        ui.drop_at(&[&paths[0]], at);
        ui.assert_gets_tabs(&["a.log"], 0, place).await;
        assert!(!ui.is_asking(), "{place}: a file dialog");
        ui.close();
    }
}

// AC-15

#[gpui_kit::test]
async fn ac15_the_keys_are_in_the_upper_pane(cx: &mut TestAppContext) {
    let (dir, paths, mut ui) = tabs(2, cx).await;
    let new = write_file(&dir, "new.log", &numbered("new", 1_000));
    ui.focus_field();
    ui.drop_files(&[&new]);
    ui.assert_gets_tabs(&["a.log", "b.log", "new.log"], 2, "a new file")
        .await;
    wait_until_shown(&mut ui, &new, &[]).await;
    ui.press("down");
    assert_eq!(ui.position(), (1, 0.0), "the key `down`, a new file");
    assert!(ui.focused(Pane::Upper), "a new file");

    // One that a tab has.
    ui.focus_field();
    ui.drop_files(&[&paths[0]]);
    ui.assert_gets_tabs(&["a.log", "b.log", "new.log"], 0, "an open file")
        .await;
    ui.press("down");
    assert_eq!(ui.position(), (1, 0.0), "the key `down`, an open file");
    assert!(ui.focused(Pane::Upper), "an open file");
}

#[gpui_kit::test]
async fn ac15_the_keys_on_an_empty_window(cx: &mut TestAppContext) {
    let (_dir, paths) = log_files(1);
    init_unwatched(cx);
    let mut ui = window(Mode::Split, Options::default(), cx).await;
    ui.drop_files(&[&paths[0]]);
    wait_until_shown(&mut ui, &paths[0], &[]).await;
    ui.idle(LATER).await;
    ui.press("down");
    assert_eq!(ui.position(), (1, 0.0), "the key `down`");
}

/// What has the keys.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Keys {
    Upper,
    Lower,
    FilterField,
    FindField,
    Elsewhere,
}

impl Keys {
    fn of(ui: &mut Ui) -> Self {
        if ui.focused(Pane::Upper) {
            Self::Upper
        } else if ui.focused(Pane::Lower) {
            Self::Lower
        } else if ui.field_focused() {
            Self::FilterField
        } else if ui.find_focused() {
            Self::FindField
        } else {
            Self::Elsewhere
        }
    }

    fn give(self, ui: &mut Ui) {
        match self {
            Self::Upper => press_in(ui, Pane::Upper),
            Self::Lower => press_in(ui, Pane::Lower),
            Self::FilterField => ui.focus_field(),
            Self::FindField => ui.open_find(),
            Self::Elsewhere => unreachable!("nothing to give the keys to"),
        }
        assert_eq!(Self::of(ui), self, "the keys were not given");
    }
}

/// Gives the keys to `before`, asks for `path` by a drop or by Cmd-O, closes
/// the dialog if `fails`, and tells what has the keys.
async fn keys_after(ui: &mut Ui, before: Keys, path: &Path, by_drop: bool, fails: bool) -> Keys {
    before.give(ui);
    if by_drop {
        ui.drop_files(&[path]);
    } else {
        ui.choose_with(OPEN_KEY, &[path]);
    }
    if fails {
        ui.only_dialog("a file that is not there").await;
    }
    ui.idle(LATER).await;
    ui.settle();
    Keys::of(ui)
}

#[gpui_kit::test]
async fn ac15_the_same_has_the_keys_as_after_open(cx: &mut TestAppContext) {
    let (dir, paths) = log_files(1);
    init_unwatched(cx);
    let gone = missing(&dir, "missing.log");
    let mut ui = window_on(Mode::Split, &paths[0], &[Chip::include("a 1")], cx).await;
    ui.open_find();
    for before in [Keys::FilterField, Keys::FindField, Keys::Upper, Keys::Lower] {
        // One that is not there, and the one that the tab in front has.
        for (path, fails) in [(&gone, true), (&paths[0], false)] {
            let expected = keys_after(&mut ui, before, path, false, fails).await;
            let found = keys_after(&mut ui, before, path, true, fails).await;
            assert_eq!(found, expected, "{before:?} had them, {path:?}");
        }
    }
    ui.assert_no_dialog("at the end").await;
    ui.assert_tabs(&["a.log"], 0, "at the end");
}
