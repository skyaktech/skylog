//! Opening files in new tabs and in the tab in front, files that are open
//! already or cannot be opened, and the menu `File`. Spec M7-1, AC-6 to
//! AC-11.

use std::{
    fs,
    os::unix::fs::symlink,
    path::{Path, PathBuf},
};

use gpui_kit::{EntityId, TestAppContext};
use skylog::args::Options;

use crate::chip_ui::press_in;
use crate::files::{
    build_and_logs, file_id, make_current_folder_anew, numbered, run_in, surely_open, write_file,
};
use crate::filter_ui::{Chip, Ui, keep_drop};
use crate::find_ui::Find as _;
use crate::follow_ui::{
    assert_follow, follow, follows, init_unwatched, on, rest, wait_for_handles, wait_until_shown,
    window, window_on,
};
use crate::instance_ui::take;
use crate::marks_ui::Marks as _;
use crate::rules_ui::{Close as CloseRules, Rules as _};
use crate::scan_ui::Mode;
use crate::split_ui::{Pane, Split as _, menu_items};
use crate::tabs_ui::{
    CLOSE, CLOSE_KEY, Choice, FILE, NEXT, NEXT_KEYS, OPEN, OPEN_HERE, OPEN_HERE_KEY, OPEN_KEY,
    PREVIOUS, PREVIOUS_KEYS, Tabs as _, WINDOW, alerts, log_files, tabs,
};

const SEVERAL: Choice = Choice {
    files: true,
    folders: false,
    several: true,
};
const ONE: Choice = Choice {
    files: true,
    folders: false,
    several: false,
};

fn log_id(ui: &mut Ui) -> EntityId {
    ui.view().entity_id()
}

/// Asks for files with the key or the item.
fn ask(ui: &mut Ui, by_key: bool, key: &str, item: &str) {
    if by_key {
        ui.press(key);
    } else {
        ui.menu(FILE, item);
    }
}

// AC-6

#[gpui_kit::test]
async fn ac6_each_file_gets_a_new_tab_at_the_end(cx: &mut TestAppContext) {
    let (_dir, paths) = log_files(5);
    init_unwatched(cx);
    let mut ui = window_on(Mode::Split, &paths[0], &[], cx).await;
    ask(&mut ui, true, OPEN_KEY, OPEN);
    assert_eq!(ui.answer(&[&paths[1]]), SEVERAL, "Cmd-O");
    ui.wait_for_tabs(&["a.log", "b.log"], 1).await;
    wait_until_shown(&mut ui, &paths[1], &[]).await;
    ui.wait_for_log_focus().await;

    // Not after the tab in front, and not by name.
    ui.go_to_tab(0);
    ask(&mut ui, false, OPEN_KEY, OPEN);
    let chosen = [paths[4].as_path(), &paths[2], &paths[3]];
    assert_eq!(ui.answer(&chosen), SEVERAL, "the item");
    let titles = ["a.log", "b.log", "e.log", "c.log", "d.log"];
    ui.wait_for_tabs(&titles, 4).await;
    ui.assert_tabs(&titles, 4, "three files");
    for (n, path) in [(4, 3), (3, 2), (2, 4), (1, 1), (0, 0)] {
        if ui.front_tab() != n {
            ui.go_to_tab(n);
        }
        wait_until_shown(&mut ui, &paths[path], &[]).await;
    }
}

#[gpui_kit::test]
async fn ac6_an_empty_tab_gets_the_first_file(cx: &mut TestAppContext) {
    let (_dir, paths) = log_files(3);
    init_unwatched(cx);
    let mut ui = window(Mode::Split, Options::default(), cx).await;
    let choice = ui.choose_with(OPEN_KEY, &[&paths[0], &paths[1], &paths[2]]);
    assert_eq!(choice, SEVERAL);
    let titles = ["a.log", "b.log", "c.log"];
    ui.wait_for_tabs(&titles, 2).await;
    ui.assert_tabs(&titles, 2, "three files");
    wait_until_shown(&mut ui, &paths[2], &[]).await;
}

#[gpui_kit::test]
async fn ac6_an_empty_tab_gets_the_only_file(cx: &mut TestAppContext) {
    let (_dir, paths) = log_files(1);
    init_unwatched(cx);
    let mut ui = window(Mode::Split, Options::default(), cx).await;
    ui.choose_with(OPEN_KEY, &[&paths[0]]);
    ui.wait_for_tabs(&["a.log"], 0).await;
    ui.assert_tabs(&["a.log"], 0, "one file");
    wait_until_shown(&mut ui, &paths[0], &[]).await;
    ui.wait_for_log_focus().await;
}

#[gpui_kit::test]
async fn ac6_a_cancelled_dialog_opens_no_tab(cx: &mut TestAppContext) {
    let (_dir, _, mut ui) = tabs(2, cx).await;
    ui.choose_with(OPEN_KEY, &[]);
    ui.idle(20).await;
    ui.assert_tabs(&["a.log", "b.log"], 1, "cancelled");
}

fn open_in_tab(ui: &mut Ui, path: &Path) {
    let (main, path) = (ui.main.clone(), path.to_path_buf());
    ui.act(|window, cx| main.update(cx, |main, cx| main.open_in_tab(path, window, cx)));
}

#[gpui_kit::test]
async fn ac6_ac8_open_in_tab_opens_one_file_or_shows_its_tab(cx: &mut TestAppContext) {
    let (_dir, paths) = log_files(2);
    init_unwatched(cx);
    let mut ui = window(Mode::Split, Options::default(), cx).await;
    open_in_tab(&mut ui, &paths[0]);
    ui.wait_for_tabs(&["a.log"], 0).await;
    open_in_tab(&mut ui, &paths[1]);
    ui.wait_for_tabs(&["a.log", "b.log"], 1).await;
    open_in_tab(&mut ui, &paths[0]);
    ui.wait_for_tabs(&["a.log", "b.log"], 0).await;
}

// AC-7

#[gpui_kit::test]
async fn ac7_a_new_tab_is_clean_and_the_others_stay(cx: &mut TestAppContext) {
    let (_dir, paths) = log_files(2);
    init_unwatched(cx);
    let mut ui = window_on(Mode::Split, &paths[0], &[], cx).await;
    ui.add(&Chip::include("a").regex().case());
    ui.add(&Chip::exclude("7"));
    for number in [2, 5, 10] {
        ui.mark_at(Pane::Upper, number);
    }
    ui.switch();
    ui.focus_field();
    ui.set_toggles(true, true);
    ui.focus_field();
    ui.type_text("not yet a chip");
    ui.paste_find("a 1");
    ui.set_find_toggles(true, true);
    ui.wait_until("a hit", true, |ui| ui.hit_in(Pane::Upper).is_some())
        .await;
    follow(&mut ui);
    rest(&mut ui).await;
    let before = ui.whole();
    assert!(before.in_place && before.follows && before.find.is_some());
    assert_eq!((before.chips.len(), before.marks.len()), (2, 3));

    ui.open_tabs(&paths[1..]).await;
    rest(&mut ui).await;
    let new = ui.whole();
    assert_eq!(new.status.0, "1,001 lines");
    assert_eq!(new.chips, [], "the chips");
    assert_eq!(new.field, (String::new(), (false, false)), "the field");
    assert_eq!(new.find, None, "the find bar");
    assert!(!new.in_place, "the mode");
    assert_follow(&mut ui, false, "the new tab");
    assert_eq!(new.marks, Vec::<u64>::new(), "the marks");
    assert_eq!(ui.position(), (0, 0.0), "the place");
    assert_eq!(ui.selection(), None, "the selection");
    // Nothing of the find bar of the other tab waits here.
    ui.open_find();
    assert_eq!(ui.find_text(), "", "the text of the find bar");
    assert_eq!(ui.find_toggles(), (false, false), "its toggles");

    ui.go_to_tab(0);
    rest(&mut ui).await;
    let after = ui.whole();
    assert_eq!(after.chips, before.chips, "the chips of the first");
    assert_eq!(after.field, before.field, "its field");
    assert_eq!(after.find, before.find, "its find bar");
    assert_eq!(after.marks, before.marks, "its marks");
    assert_eq!(after.status, before.status, "its status");
    assert!(after.in_place && after.follows, "its mode and `Follow`");
}

// AC-8

/// Opens `path`, which tab `n` has. The window has the tabs `titles` before
/// and after.
async fn assert_shows_tab(ui: &mut Ui, path: &Path, titles: &[&str], n: usize, when: &str) {
    let there = ui.front_tab() == n;
    ui.choose_with(OPEN_KEY, &[path]);
    ui.wait_for_tabs(titles, n).await;
    // One more tab, or a dialog, would come by then.
    ui.idle(50).await;
    ui.assert_tabs(titles, n, when);
    assert_eq!(ui.read(|window, _| alerts(window)), 0, "{when}: a dialog");
    assert!(!there || ui.log().is_some(), "{when}: no log");
}

#[gpui_kit::test]
async fn ac8_a_file_that_is_open_brings_its_tab_to_the_front(cx: &mut TestAppContext) {
    let (dir, paths, mut ui) = tabs(3, cx).await;
    let titles = ["a.log", "b.log", "c.log"];
    ui.go_to_tab(0);
    ui.scroll_to(300, 7.0);
    ui.click_number(305);
    let (log, before) = (log_id(&mut ui), ui.whole());

    let link = dir.path().join("link to a.log");
    symlink(&paths[0], &link).expect("make a link");
    fs::create_dir(dir.path().join("sub")).expect("make a folder");
    let round = dir.path().join("sub").join("..").join("a.log");
    for path in [&paths[0], &link, &round] {
        let when = format!("{}", path.display());
        ui.go_to_tab(2);
        assert_shows_tab(&mut ui, path, &titles, 0, &when).await;
        assert_eq!(log_id(&mut ui), log, "{when}: the log is another");
        assert_eq!(ui.whole(), before, "{when}");
        // It is in front already.
        assert_shows_tab(&mut ui, path, &titles, 0, &when).await;
        assert_eq!(ui.whole(), before, "{when}: again");
    }
}

/// The tab was opened through a link, and the file is chosen by its path.
#[gpui_kit::test]
async fn ac8_a_tab_that_was_opened_through_a_link(cx: &mut TestAppContext) {
    let (dir, paths, mut ui) = tabs(1, cx).await;
    let real = write_file(&dir, "real.log", &numbered("real", 100));
    let link = dir.path().join("link.log");
    symlink(&real, &link).expect("make a link");
    ui.open_tabs(&[link]).await;
    ui.go_to_tab(0);
    assert_shows_tab(&mut ui, &real, &["a.log", "link.log"], 1, "the file").await;
    assert_shows_tab(&mut ui, &paths[0], &["a.log", "link.log"], 0, "the other").await;
}

#[gpui_kit::test]
async fn ac8_two_files_of_which_one_is_open(cx: &mut TestAppContext) {
    let (_dir, paths) = log_files(4);
    init_unwatched(cx);
    let mut ui = window_on(Mode::Split, &paths[0], &[], cx).await;
    ui.open_tabs(&paths[1..2]).await;
    // The last one is in front: the new one, and then the one that is open.
    ui.choose_with(OPEN_KEY, &[&paths[0], &paths[2]]);
    ui.wait_for_tabs(&["a.log", "b.log", "c.log"], 2).await;
    ui.choose_with(OPEN_KEY, &[&paths[3], &paths[1]]);
    let titles = ["a.log", "b.log", "c.log", "d.log"];
    ui.wait_for_tabs(&titles, 1).await;
    ui.idle(50).await;
    ui.assert_tabs(&titles, 1, "a new file, then an open one");
}

#[gpui_kit::test]
async fn ac8_the_first_of_several_tabs_with_the_file(cx: &mut TestAppContext) {
    let (_dir, paths, mut ui) = tabs(4, cx).await;
    ui.choose_with(OPEN_HERE_KEY, &[&paths[1]]);
    let titles = ["a.log", "b.log", "c.log", "b.log"];
    ui.wait_for_tabs(&titles, 3).await;
    ui.go_to_tab(2);
    assert_shows_tab(&mut ui, &paths[1], &titles, 1, "two tabs have it").await;
}

/// The tab has the file that was opened in it last, not the one before.
#[gpui_kit::test]
async fn ac8_a_file_that_is_open_no_longer_gets_a_new_tab(cx: &mut TestAppContext) {
    let (_dir, paths) = log_files(3);
    init_unwatched(cx);
    let mut ui = window_on(Mode::Split, &paths[0], &[], cx).await;
    ui.open_tabs(&paths[1..2]).await;
    ui.choose_with(OPEN_HERE_KEY, &[&paths[2]]);
    ui.wait_for_tabs(&["a.log", "c.log"], 1).await;
    ui.go_to_tab(0);
    assert_shows_tab(&mut ui, &paths[2], &["a.log", "c.log"], 1, "the new one").await;
    ui.open_tabs(&paths[1..2]).await;
    ui.assert_tabs(&["a.log", "c.log", "b.log"], 2, "the one before");
}

/// Its path cannot be followed any longer, and counts as it was given.
#[gpui_kit::test]
async fn ac8_a_file_that_is_gone(cx: &mut TestAppContext) {
    let (_dir, paths, mut ui) = tabs(2, cx).await;
    fs::remove_file(&paths[0]).expect("remove the test file");
    assert_shows_tab(&mut ui, &paths[0], &["a.log", "b.log"], 0, "gone").await;
    assert_eq!(ui.left_status(), "1,000 lines");
}

/// Chosen, and asked for by another skylog.
#[gpui_kit::test]
#[ignore = "run by a_tab_is_found_when_the_folder_of_the_start_is_made_anew"]
async fn from_a_folder_that_is_made_anew(cx: &mut TestAppContext) {
    init_unwatched(cx);
    let first = PathBuf::from("../logs/a.log");
    let mut ui = window_on(Mode::Split, &first, &[], cx).await;
    let logs = make_current_folder_anew().join("logs");
    ui.open_tabs(&[logs.join("b.log")]).await;
    let titles = ["a.log", "b.log"];
    assert_shows_tab(&mut ui, &logs.join("a.log"), &titles, 0, "chosen").await;
    ui.go_to_tab(1);
    take(&[logs.join("a.log")], cx);
    ui.wait_for_tabs(&titles, 0).await;
    ui.assert_tabs(&titles, 0, "a request");
}

/// `cd build; skylog ../logs/a.log`, and then `rm -rf build; mkdir build`.
#[test]
fn a_tab_is_found_when_the_folder_of_the_start_is_made_anew() {
    let dir = build_and_logs();
    let test = "tabs_open::from_a_folder_that_is_made_anew";
    run_in(&dir.path().join("build"), test);
}

/// Tabs of another window do not count.
#[gpui_kit::test]
async fn ac8_a_file_that_another_window_has(cx: &mut TestAppContext) {
    let (_dir, paths, mut other) = tabs(2, cx).await;
    let mut ui = window(Mode::Split, Options::default(), cx).await;
    ui.choose_with(OPEN_KEY, &[&paths[0]]);
    ui.wait_for_tabs(&["a.log"], 0).await;
    ui.assert_tabs(&["a.log"], 0, "the window");
    other.assert_tabs(&["a.log", "b.log"], 1, "the other window");
}

// AC-9

/// Waits for the one dialog, and closes it. No other one comes.
async fn assert_one_dialog(ui: &mut Ui, title: &str, reason: &str) {
    let alert = ui.wait_for_alert().await;
    assert_eq!(alert, (title.to_string(), reason.to_string()));
    ui.idle(50).await;
    assert_eq!(ui.read(|window, _| alerts(window)), 1, "dialogs");
    assert_eq!(ui.alert(), Some(alert), "the dialog, later");
    ui.close_alert().await;
    ui.idle(100).await;
    assert_eq!(ui.alert(), None, "one more dialog");
}

#[gpui_kit::test]
async fn ac9_a_file_that_cannot_be_opened_gets_no_tab(cx: &mut TestAppContext) {
    let (dir, _, mut ui) = tabs(2, cx).await;
    ui.scroll_to(300, 0.0);
    let before = ui.whole();
    let missing = dir.path().join("missing.log");
    let folder = dir.path().join("logs");
    fs::create_dir(&folder).expect("make a folder");
    for (path, title, reason) in [
        (
            &missing,
            "Cannot open missing.log",
            "The file does not exist.",
        ),
        (&folder, "Cannot open logs", "It is not a regular file."),
    ] {
        ui.choose_with(OPEN_KEY, &[path]);
        assert_one_dialog(&mut ui, title, reason).await;
        ui.assert_tabs(&["a.log", "b.log"], 1, title);
        assert_eq!(ui.whole(), before, "{title}: the tab in front");
        ui.wait_for_log_focus().await;
    }
}

#[gpui_kit::test]
async fn ac9_the_window_without_a_file_stays_without_one(cx: &mut TestAppContext) {
    let (dir, _) = log_files(1);
    init_unwatched(cx);
    let mut ui = window(Mode::Split, Options::default(), cx).await;
    ui.choose_with(OPEN_KEY, &[&dir.path().join("missing.log")]);
    assert_one_dialog(
        &mut ui,
        "Cannot open missing.log",
        "The file does not exist.",
    )
    .await;
    ui.assert_tabs(&["Skylog"], 0, "after the dialog");
    assert!(ui.log().is_none());
}

#[gpui_kit::test]
async fn ac9_the_other_files_of_the_choice_are_opened(cx: &mut TestAppContext) {
    let (dir, paths) = log_files(3);
    init_unwatched(cx);
    let mut ui = window_on(Mode::Split, &paths[0], &[], cx).await;
    let missing = dir.path().join("missing.log");
    ui.choose_with(OPEN_KEY, &[&paths[1], &missing, &paths[2]]);
    let titles = ["a.log", "b.log", "c.log"];
    ui.wait_for_tabs(&titles, 2).await;
    assert_one_dialog(
        &mut ui,
        "Cannot open missing.log",
        "The file does not exist.",
    )
    .await;
    ui.assert_tabs(&titles, 2, "the second of three is missing");
    ui.wait_for_log_focus().await;
    wait_until_shown(&mut ui, &paths[2], &[]).await;
}

#[gpui_kit::test]
async fn ac9_the_dialog_is_for_the_first_of_several(cx: &mut TestAppContext) {
    let (dir, paths) = log_files(2);
    init_unwatched(cx);
    let mut ui = window_on(Mode::Split, &paths[0], &[], cx).await;
    let folder = dir.path().join("logs");
    fs::create_dir(&folder).expect("make a folder");
    let missing = dir.path().join("missing.log");
    ui.choose_with(OPEN_KEY, &[&folder, &paths[1], &missing]);
    ui.wait_for_tabs(&["a.log", "b.log"], 1).await;
    assert_one_dialog(&mut ui, "Cannot open logs", "It is not a regular file.").await;
    ui.assert_tabs(&["a.log", "b.log"], 1, "two of three fail");
}

// AC-10

#[gpui_kit::test]
async fn ac10_another_file_in_the_tab_in_front(cx: &mut TestAppContext) {
    let (dir, paths, mut ui) = tabs(3, cx).await;
    let titles = |name| ["a.log", name, "c.log"];
    ui.go_to_tab(0);
    let first = log_id(&mut ui);
    ui.go_to_tab(1);
    let chips = [Chip::include("e"), Chip::exclude("9")];
    for chip in &chips {
        ui.add(chip);
    }
    ui.switch();
    ui.paste_find("keep 30");
    ui.press("escape");
    ui.open_find();
    follow(&mut ui);
    let labels = ui.labels();
    let mut earlier = paths[1].clone();
    for (by_key, name) in [(true, "d.log"), (false, "e.log")] {
        let path = write_file(&dir, name, &keep_drop(1_000));
        assert!(surely_open(file_id(&earlier)), "{name}: the file before");
        ask(&mut ui, by_key, OPEN_HERE_KEY, OPEN_HERE);
        assert_eq!(ui.answer(&[&path]), ONE, "{name}: the dialog");
        ui.wait_for_tabs(&titles(name), 1).await;
        wait_until_shown(&mut ui, &path, &on(&chips)).await;
        ui.assert_tabs(&titles(name), 1, name);
        assert_eq!(ui.labels(), labels, "{name}: the chips");
        assert!(ui.is_in_place(), "{name}: the mode");
        assert_follow(&mut ui, true, name);
        assert!(ui.bar_open(), "{name}: the find bar");
        assert_eq!(ui.find_text(), "keep 30", "{name}");
        wait_for_handles(&mut ui.cx, file_id(&earlier), 0);
        earlier = path;
    }
    ui.go_to_tab(0);
    assert_eq!(log_id(&mut ui), first, "the log of another tab");
    assert_eq!(ui.left_status(), "1,000 lines");
}

#[gpui_kit::test]
async fn ac10_a_file_that_another_tab_has(cx: &mut TestAppContext) {
    let (_dir, paths, mut ui) = tabs(2, cx).await;
    ui.choose_with(OPEN_HERE_KEY, &[&paths[0]]);
    ui.wait_for_tabs(&["a.log", "a.log"], 1).await;
    ui.idle(50).await;
    ui.assert_tabs(&["a.log", "a.log"], 1, "the same file twice");
    wait_until_shown(&mut ui, &paths[0], &[]).await;
    let second = log_id(&mut ui);
    ui.go_to_tab(0);
    assert_ne!(log_id(&mut ui), second, "both tabs have one log");
}

#[gpui_kit::test]
async fn ac10_in_an_empty_tab(cx: &mut TestAppContext) {
    let (_dir, paths) = log_files(1);
    init_unwatched(cx);
    let mut ui = window(Mode::Split, Options::default(), cx).await;
    assert_eq!(ui.choose_with(OPEN_HERE_KEY, &[&paths[0]]), ONE);
    ui.wait_for_tabs(&["a.log"], 0).await;
    wait_until_shown(&mut ui, &paths[0], &[]).await;
    ui.wait_for_log_focus().await;
}

// AC-11

#[gpui_kit::test]
async fn ac11_the_menu_file(cx: &mut TestAppContext) {
    init_unwatched(cx);
    let mut ui = window(Mode::Split, Options::default(), cx).await;
    let mut items = vec![OPEN, OPEN_HERE, CLOSE];
    // Spec M9-2, AC-1.
    if cfg!(target_os = "linux") {
        items.push("Quit");
    }
    assert_eq!(ui.read(|_, cx| menu_items(FILE, cx)), items);
    // The menus are set anew when what they show changes.
    ui.switch();
    assert_eq!(ui.read(|_, cx| menu_items(FILE, cx)), items, "in place");
}

#[derive(Clone, Copy, Debug)]
enum Keys {
    Upper,
    Lower,
    FilterField,
    FindField,
}

impl Keys {
    fn give(self, ui: &mut Ui) {
        match self {
            Self::Upper => press_in(ui, Pane::Upper),
            Self::Lower => press_in(ui, Pane::Lower),
            Self::FilterField => ui.focus_field(),
            Self::FindField => ui.open_find(),
        }
        let has_keys = match self {
            Self::Upper => ui.focused(Pane::Upper),
            Self::Lower => ui.focused(Pane::Lower),
            Self::FilterField => ui.field_focused(),
            Self::FindField => ui.find_focused(),
        };
        assert!(has_keys, "{self:?} has no keys");
    }
}

/// Three tabs. The one in the middle is in front, and has a chip and the find
/// bar.
async fn middle_of_three(cx: &mut TestAppContext) -> (tempfile::TempDir, Vec<PathBuf>, Ui) {
    let (dir, paths, mut ui) = tabs(3, cx).await;
    ui.go_to_tab(1);
    ui.add(&Chip::include("b"));
    ui.open_find();
    rest(&mut ui).await;
    (dir, paths, ui)
}

async fn assert_all_work(keys: Keys, cx: &mut TestAppContext) {
    let titles = ["a.log", "b.log", "c.log"];
    let (dir, paths, mut ui) = middle_of_three(cx).await;
    let ways = [
        (NEXT_KEYS[0], 2),
        (NEXT_KEYS[1], 2),
        (PREVIOUS_KEYS[0], 0),
        (PREVIOUS_KEYS[1], 0),
        ("secondary-1", 0),
        ("secondary-3", 2),
        ("secondary-9", 2),
    ];
    for (key, front) in ways {
        keys.give(&mut ui);
        ui.press(key);
        ui.assert_tabs(&titles, front, &format!("{key}, {keys:?}"));
        ui.go_to_tab(1);
    }
    for (item, front) in [(NEXT, 2), (PREVIOUS, 0)] {
        keys.give(&mut ui);
        ui.menu(WINDOW, item);
        ui.assert_tabs(&titles, front, &format!("{item}, {keys:?}"));
        ui.go_to_tab(1);
    }
    for by_key in [true, false] {
        for (key, item, choice) in [(OPEN_KEY, OPEN, SEVERAL), (OPEN_HERE_KEY, OPEN_HERE, ONE)] {
            keys.give(&mut ui);
            ask(&mut ui, by_key, key, item);
            assert_eq!(ui.answer(&[]), choice, "{item}, {keys:?}, key {by_key}");
        }
    }
    assert_eq!(ui.field(), "", "{keys:?}: something was typed");
    assert_eq!(ui.find_text(), "", "{keys:?}: something was typed");
    keys.give(&mut ui);
    ui.press(CLOSE_KEY);
    ui.assert_tabs(&["a.log", "c.log"], 1, &format!("{CLOSE_KEY}, {keys:?}"));

    // Once more for the item.
    ui.choose_with(OPEN_KEY, &[&paths[1]]);
    ui.wait_for_tabs(&["a.log", "c.log", "b.log"], 2).await;
    wait_until_shown(&mut ui, &paths[1], &[]).await;
    ui.wait_for_log_focus().await;
    ui.add(&Chip::include("b"));
    rest(&mut ui).await;
    keys.give(&mut ui);
    ui.menu(FILE, CLOSE);
    ui.assert_tabs(&["a.log", "c.log"], 1, &format!("{CLOSE}, {keys:?}"));
    drop(dir);
}

#[gpui_kit::test]
async fn ac11_all_keys_and_items_from_the_upper_pane(cx: &mut TestAppContext) {
    assert_all_work(Keys::Upper, cx).await;
}

#[gpui_kit::test]
async fn ac11_all_keys_and_items_from_the_lower_pane(cx: &mut TestAppContext) {
    assert_all_work(Keys::Lower, cx).await;
}

#[gpui_kit::test]
async fn ac11_all_keys_and_items_from_the_filter_field(cx: &mut TestAppContext) {
    assert_all_work(Keys::FilterField, cx).await;
}

#[gpui_kit::test]
async fn ac11_all_keys_and_items_from_the_find_field(cx: &mut TestAppContext) {
    assert_all_work(Keys::FindField, cx).await;
}

/// `dialogs` tells how many are open: one.
fn assert_all_do_nothing(ui: &mut Ui, what: &str, mut dialogs: impl FnMut(&mut Ui) -> usize) {
    assert_eq!(dialogs(ui), 1, "{what} is not open");
    let mut check = |ui: &mut Ui, way: &str| {
        ui.settle();
        let when = format!("{way} with {what}");
        assert!(ui.is_window_open(), "{when}: the window closed");
        assert!(!ui.is_asking(), "{when}: a file dialog");
        assert_eq!(ui.tab_titles(), ["a.log", "b.log", "c.log"], "{when}");
        assert_eq!(ui.front_tab(), 1, "{when}: the tab in front");
        assert_eq!(dialogs(ui), 1, "{when}: the dialog went");
    };
    let numbers: Vec<String> = (1..=9).map(|n| format!("secondary-{n}")).collect();
    let keys = [OPEN_KEY, OPEN_HERE_KEY, CLOSE_KEY]
        .into_iter()
        .chain(NEXT_KEYS)
        .chain(PREVIOUS_KEYS)
        .chain(numbers.iter().map(String::as_str));
    for key in keys {
        ui.press(key);
        check(ui, key);
    }
    for (menu, item) in [
        (FILE, OPEN),
        (FILE, OPEN_HERE),
        (FILE, CLOSE),
        (WINDOW, NEXT),
        (WINDOW, PREVIOUS),
    ] {
        ui.menu(menu, item);
        check(ui, item);
    }
}

#[gpui_kit::test]
async fn ac11_nothing_while_go_to_line_is_open(cx: &mut TestAppContext) {
    let (_dir, _, mut ui) = middle_of_three(cx).await;
    press_in(&mut ui, Pane::Upper);
    ui.press("secondary-l");
    ui.settle();
    assert_all_do_nothing(&mut ui, "Go to Line", |ui| ui.dialogs());
}

#[gpui_kit::test]
async fn ac11_nothing_while_highlighters_is_open(cx: &mut TestAppContext) {
    let (_dir, _, mut ui) = middle_of_three(cx).await;
    press_in(&mut ui, Pane::Upper);
    ui.open_highlighters();
    assert_all_do_nothing(&mut ui, "Highlighters", |ui| ui.highlighters());
    // They work again once it is closed.
    ui.close_highlighters(CloseRules::Escape).await;
    ui.go_to_tab(2);
    assert!(!follows(&mut ui));
}

#[gpui_kit::test]
async fn ac11_nothing_while_an_error_is_told(cx: &mut TestAppContext) {
    let (dir, _, mut ui) = middle_of_three(cx).await;
    ui.choose_with(OPEN_KEY, &[&dir.path().join("missing.log")]);
    ui.wait_for_alert().await;
    assert_all_do_nothing(&mut ui, "Cannot open", |ui| {
        ui.read(|window, _| alerts(window))
    });
}
