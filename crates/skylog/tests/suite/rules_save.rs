//! Where the rules are kept: in the app only, or in a file too, and what is
//! said when that cannot be read or written. Spec M6-2, AC-16 to AC-21.

use std::{
    fs::{self, File, Permissions},
    os::unix::fs::{PermissionsExt as _, symlink},
    path::{Path, PathBuf},
};

use gpui_kit::TestAppContext;
use skylog::{
    app::{self, Os},
    args::Options,
};
use skylog_core::rules::{Rule, RuleColor, from_json, to_json};

use crate::files::{temp_dir, write_file};
use crate::filter_ui::Ui;
use crate::follow_ui::{WATCH, init_unwatched, window};
use crate::linux_paths::vars;
use crate::match_ui::split_table;
use crate::rules_ui::{Rules as _, alerts, case, close_alert, off, regex, rule, whole};
use crate::scan_ui::Mode;
use crate::session_ui::{end_at_once, ended_process};
use crate::split_ui::Pane;

use RuleColor::{Blue, Green, Red, Teal};

const FILE: &str = "highlighters.json";
const CANNOT_READ: &str = "Cannot read the highlighters";
const CANNOT_SAVE: &str = "Cannot save the highlighters";
const OTHER_VERSION: &str = r#"{"version": 2, "rules": [{"text": "a", "color": "red"}]}"#;

fn keep(path: &Path, cx: &mut TestAppContext) {
    let path = path.to_owned();
    cx.update(|cx| app::keep_highlighters(path, cx));
}

/// A window without a log, of an app that is set up.
async fn empty_window(cx: &mut TestAppContext) -> Ui {
    let mut ui = window(Mode::Split, Options::default(), cx).await;
    ui.settle();
    ui
}

/// Sets the app up, with the rules kept at `path`, and opens a window.
async fn start(path: &Path, cx: &mut TestAppContext) -> Ui {
    init_unwatched(cx);
    keep(path, cx);
    empty_window(cx).await
}

/// The rules in the file, once the window has come to rest.
#[track_caller]
fn saved(ui: &mut Ui, path: &Path) -> Vec<Rule> {
    ui.settle();
    let text = fs::read_to_string(path).unwrap_or_else(|error| panic!("{path:?}: {error}"));
    from_json(&text).unwrap_or_else(|error| panic!("{error}, for {text}"))
}

/// The names of what is in a folder.
fn names_in(folder: &Path) -> Vec<String> {
    let mut names: Vec<String> = fs::read_dir(folder)
        .expect("list the folder")
        .map(|entry| entry.unwrap().file_name().into_string().unwrap())
        .collect();
    names.sort();
    names
}

/// Puts a folder that is not empty at the path, so that nothing can be
/// written there.
fn block(path: &Path) {
    let _ = fs::remove_file(path);
    fs::create_dir(path).expect("make a folder at the path");
    fs::write(path.join("inside"), "x").expect("write into the folder");
}

fn unblock(path: &Path) {
    fs::remove_dir_all(path).expect("remove the folder at the path");
}

/// Asserts that `text` has the path and something more.
#[track_caller]
fn assert_tells_path_and_reason(text: &str, path: &Path) {
    let path = path.to_str().expect("a path in UTF-8");
    assert!(text.contains(path), "no path {path} in {text:?}");
    let rest = text.replace(path, "");
    assert!(
        rest.chars().filter(|c| c.is_alphabetic()).count() > 5,
        "no reason in {text:?}"
    );
}

/// Asserts that no window shows an alert for a while.
async fn assert_no_alert(windows: &mut [&mut Ui], when: &str) {
    for frame in 0..WATCH {
        let found = alerts(windows);
        assert!(found.is_empty(), "{when}, frame {frame}: {found:?}");
        for ui in windows.iter_mut() {
            ui.idle(1).await;
        }
    }
}

// AC-16

#[gpui_kit::test]
async fn ac16_without_a_file_the_rules_are_in_the_app_only(cx: &mut TestAppContext) {
    let (dir, mut first) = split_table(cx).await;
    assert_eq!(first.rules(), [], "at first");
    first.assert_tinted(Pane::Upper, &[], "at first");
    let rules = [whole("error", Red), off(rule("disk", Blue))];
    first.set_rules(&rules);
    assert_eq!(first.rules(), rules);
    first.settle();

    let mut second = empty_window(cx).await;
    assert_eq!(second.rules(), rules, "with a second window");
    second.settle();
    assert_eq!(names_in(dir.path()), ["table.log"], "files were written");
    assert_no_alert(&mut [&mut first, &mut second], "without a file").await;
}

#[gpui_kit::test]
async fn ac16_there_are_32_rules_at_most(cx: &mut TestAppContext) {
    init_unwatched(cx);
    let rules: Vec<Rule> = (0..40).map(|n| rule(&format!("{n}"), Red)).collect();
    cx.update(|cx| app::set_rules(rules.clone(), cx));
    assert_eq!(cx.read(app::rules), rules[..32]);
}

// AC-17

#[gpui_kit::test]
async fn ac17_the_rules_come_from_the_file(cx: &mut TestAppContext) {
    let dir = temp_dir();
    let text = r#"{"version": 1, "rules": [
        {"text": "ERROR", "match_case": true, "whole_line": true, "color": "red"},
        {"text": "user=\\d+", "regex": true, "color": "teal", "on": false}
    ]}"#;
    let path = write_file(&dir, FILE, text.as_bytes());
    let mut ui = start(&path, cx).await;
    let expected = [
        case(whole("ERROR", Red)),
        off(regex(rule(r"user=\d+", Teal))),
    ];
    assert_eq!(ui.rules(), expected);
    // Without a change, nothing is written.
    ui.settle();
    assert_eq!(fs::read_to_string(&path).unwrap(), text);
    assert_no_alert(&mut [&mut ui], "a file that can be read").await;
}

#[gpui_kit::test]
async fn a_rule_of_the_file_with_a_text_over_10_000_bytes(cx: &mut TestAppContext) {
    let dir = temp_dir();
    let rules = [rule(&"k".repeat(10_001), Red), rule("disk", Blue)];
    let path = write_file(&dir, FILE, to_json(&rules).as_bytes());
    let mut ui = start(&path, cx).await;
    assert_eq!(ui.rules(), rules);
    ui.open_highlighters();
    let messages: Vec<_> = ui
        .shown_rules()
        .into_iter()
        .map(|row| row.message)
        .collect();
    let message = "Text is longer than 10,000 bytes".to_string();
    assert_eq!(messages, [Some(message), None]);
}

#[gpui_kit::test]
async fn ac17_no_file(cx: &mut TestAppContext) {
    let dir = temp_dir();
    let mut ui = start(&dir.path().join("deep").join(FILE), cx).await;
    assert_eq!(ui.rules(), []);
    ui.settle();
    assert_eq!(names_in(dir.path()), [""; 0], "something was made");
    assert_no_alert(&mut [&mut ui], "no file").await;
}

// AC-18

#[gpui_kit::test]
async fn ac18_each_change_is_saved(cx: &mut TestAppContext) {
    let dir = temp_dir();
    let path = dir.path().join(FILE);
    let mut ui = start(&path, cx).await;
    let (error, disk) = (whole("error", Red), rule("disk", Blue));
    let changed = off(regex(rule("d.sk", Green)));
    for (what, rules) in [
        ("added", vec![error.clone()]),
        ("another added", vec![error.clone(), disk]),
        ("changed", vec![error.clone(), changed.clone()]),
        ("moved", vec![changed.clone(), error]),
        ("removed", vec![changed]),
        ("the last removed", vec![]),
    ] {
        ui.set_rules(&rules);
        assert_eq!(saved(&mut ui, &path), rules, "{what}");
        assert_eq!(names_in(dir.path()), [FILE], "{what}: what is there");
    }
}

/// Changes that come faster than they are written.
#[gpui_kit::test]
async fn ac18_the_last_of_many_changes_is_saved(cx: &mut TestAppContext) {
    let dir = temp_dir();
    let path = dir.path().join(FILE);
    let mut ui = start(&path, cx).await;
    for round in 0..5 {
        let rules = |n: u32| vec![rule(&format!("{round} {n}"), Red); 1 + (n as usize % 3)];
        for n in 0..20 {
            ui.set_rules(&rules(n));
        }
        assert_eq!(saved(&mut ui, &path), rules(19), "round {round}");
    }
}

#[gpui_kit::test]
async fn ac18_folders_are_made(cx: &mut TestAppContext) {
    let dir = temp_dir();
    let path = dir.path().join("one").join("two").join(FILE);
    let mut ui = start(&path, cx).await;
    let rules = [whole("error", Red)];
    ui.set_rules(&rules);
    assert_eq!(saved(&mut ui, &path), rules);
    assert_no_alert(&mut [&mut ui], "saved").await;
}

/// The file is renamed over the old one, which is never half written.
#[gpui_kit::test]
async fn ac18_the_old_file_is_not_written_to(cx: &mut TestAppContext) {
    let dir = temp_dir();
    let before = to_json(&[whole("error", Red)]);
    let path = write_file(&dir, FILE, before.as_bytes());
    let old = dir.path().join("old.json");
    fs::hard_link(&path, &old).expect("another name for the old file");
    let mut ui = start(&path, cx).await;
    ui.set_rules(&[rule("disk", Blue)]);
    assert_eq!(saved(&mut ui, &path), [rule("disk", Blue)]);
    assert_eq!(fs::read_to_string(&old).unwrap(), before, "the old file");
}

#[gpui_kit::test]
async fn ac18_a_second_start(cx: &mut TestAppContext, later: &mut TestAppContext) {
    let dir = temp_dir();
    let path = dir.path().join(FILE);
    let mut ui = start(&path, cx).await;
    let rules = [
        whole("error", Red),
        off(rule("a \"quoted\" \\ text", Blue)),
        regex(rule("(", Green)),
        case(rule("", Teal)),
    ];
    ui.set_rules(&rules);
    ui.settle();
    let mut again = start(&path, later).await;
    assert_eq!(again.rules(), rules);
}

#[gpui_kit::test]
async fn the_last_change_is_in_the_file_before_the_app_ends(cx: &mut TestAppContext) {
    let dir = temp_dir();
    let path = dir.path().join(FILE);
    let _ui = start(&path, cx).await;
    let rules = [rule("disk", Blue)];
    // Runs no task of the app.
    cx.update(|cx| app::set_rules(rules.to_vec(), cx));
    end_at_once(cx);
    let text = fs::read_to_string(&path).expect("read the rules");
    assert_eq!(from_json(&text).expect("the rules"), rules);
    assert_eq!(names_in(dir.path()), [FILE]);
}

#[gpui_kit::test]
async fn what_could_not_be_written_is_written_when_the_app_quits(cx: &mut TestAppContext) {
    let dir = temp_dir();
    let path = dir.path().join(FILE);
    let mut ui = start(&path, cx).await;
    let rules = [rule("disk", Blue)];
    block(&path);
    ui.set_rules(&rules);
    let (title, _) = ui.wait_for_alert().await;
    assert_eq!(title, CANNOT_SAVE);
    close_alert(&mut ui).await;
    unblock(&path);
    ui.settle();
    assert_eq!(names_in(dir.path()), [""; 0], "before the app quits");
    end_at_once(cx);
    let text = fs::read_to_string(&path).expect("read the rules");
    assert_eq!(from_json(&text).expect("the rules"), rules);
    assert_eq!(names_in(dir.path()), [FILE], "what is there");
}

#[gpui_kit::test]
async fn what_an_earlier_app_left_behind_is_removed(cx: &mut TestAppContext) {
    let dir = temp_dir();
    let path = write_file(&dir, FILE, to_json(&[]).as_bytes());
    write_file(&dir, &format!("{FILE}.{}.new", ended_process()), b"{");
    let _ui = start(&path, cx).await;
    assert_eq!(names_in(dir.path()), [FILE]);
}

/// As those who keep their settings in a folder of their own have it.
#[gpui_kit::test]
async fn a_link_at_the_path_stays_and_the_file_it_leads_to_is_written(cx: &mut TestAppContext) {
    let dir = temp_dir();
    let [kept, real] = ["kept", "real"].map(|name| dir.path().join(name));
    for folder in [&kept, &real] {
        fs::create_dir(folder).unwrap();
    }
    init_unwatched(cx);
    let full = real.join("full.json");
    for (n, (target, leads_to, there)) in [
        (full.clone(), full.clone(), true),
        ("../real/rel.json".into(), real.join("rel.json"), true),
        ("../real/none.json".into(), real.join("none.json"), false),
        // A link to a link, which is that of the first round.
        ("0.json".into(), full, true),
    ]
    .into_iter()
    .enumerate()
    {
        let when = format!("a link to {target:?}");
        if there {
            fs::write(&leads_to, to_json(&[whole("error", Red)])).unwrap();
        }
        let path = kept.join(format!("{n}.json"));
        symlink(&target, &path).unwrap();
        keep(&path, cx);
        let mut ui = empty_window(cx).await;
        let rules = [rule("disk", Blue)];
        ui.set_rules(&rules);
        assert_eq!(saved(&mut ui, &path), rules, "{when}");
        assert_eq!(fs::read_link(&path).ok(), Some(target), "{when}: the link");
        assert_eq!(saved(&mut ui, &leads_to), rules, "{when}: the file");
        assert_no_alert(&mut [&mut ui], &when).await;
    }
    let names = ["0.json", "1.json", "2.json", "3.json"];
    assert_eq!(names_in(&kept), names, "beside the links");
    let names = ["full.json", "none.json", "rel.json"];
    assert_eq!(names_in(&real), names, "beside the files");
}

/// Asserts who may read and write the file, or that which a link leads to.
#[track_caller]
fn assert_mode(path: &Path, mode: u32, when: &str) {
    let permissions = fs::metadata(path).expect("stat the rules").permissions();
    let found = permissions.mode() & 0o7777;
    assert_eq!(format!("{found:o}"), format!("{mode:o}"), "{when}");
}

#[gpui_kit::test]
async fn the_file_keeps_its_mode(cx: &mut TestAppContext) {
    let dir = temp_dir();
    init_unwatched(cx);
    for mode in [0o600, 0o640, 0o606, 0o666, 0o400] {
        let name = format!("{mode:o}.json");
        let path = write_file(&dir, &name, to_json(&[whole("error", Red)]).as_bytes());
        fs::set_permissions(&path, Permissions::from_mode(mode)).unwrap();
        keep(&path, cx);
        let mut ui = empty_window(cx).await;
        // The second save finds the file of the first one.
        for text in ["one", "two"] {
            let when = format!("{mode:o}, {text}");
            ui.set_rules(&[rule(text, Blue)]);
            assert_eq!(saved(&mut ui, &path), [rule(text, Blue)], "{when}");
            assert_mode(&path, mode, &when);
        }
        assert_no_alert(&mut [&mut ui], &name).await;
    }
}

#[gpui_kit::test]
async fn the_file_that_a_link_leads_to_keeps_its_mode(cx: &mut TestAppContext) {
    let dir = temp_dir();
    let real = write_file(&dir, "real.json", to_json(&[]).as_bytes());
    fs::set_permissions(&real, Permissions::from_mode(0o600)).unwrap();
    let path = dir.path().join(FILE);
    symlink("real.json", &path).unwrap();
    let mut ui = start(&path, cx).await;
    ui.set_rules(&[rule("disk", Blue)]);
    assert_eq!(saved(&mut ui, &real), [rule("disk", Blue)]);
    assert_mode(&real, 0o600, "the file");
    assert!(fs::read_link(&path).is_ok(), "the link");
}

/// With its old mode the next start could not read the rules either.
#[gpui_kit::test]
async fn a_file_that_nobody_may_read_can_be_read_by_its_user_after_a_change(
    cx: &mut TestAppContext,
) {
    let dir = temp_dir();
    let path = write_file(&dir, FILE, to_json(&[]).as_bytes());
    fs::set_permissions(&path, Permissions::from_mode(0o000)).unwrap();
    let mut ui = start(&path, cx).await;
    let (title, _) = ui.wait_for_alert().await;
    assert_eq!(title, CANNOT_READ);
    close_alert(&mut ui).await;
    ui.set_rules(&[rule("disk", Blue)]);
    assert_eq!(saved(&mut ui, &path), [rule("disk", Blue)]);
}

// AC-19

/// What is at the path, and what the reason has to tell, if a test can know.
fn unreadable(dir: &Path) -> [(PathBuf, Option<String>); 5] {
    let [brace, version, bytes, forbidden, folder] =
        ["brace", "version", "bytes", "forbidden", "folder"].map(|name| {
            fs::create_dir(dir.join(name)).expect("make a folder");
            dir.join(name).join(FILE)
        });
    fs::write(&brace, "{").unwrap();
    fs::write(&version, OTHER_VERSION).unwrap();
    fs::write(&bytes, b"\xFF\xFE{}").unwrap();
    fs::write(&forbidden, to_json(&[rule("a", Red)])).unwrap();
    fs::set_permissions(&forbidden, Permissions::from_mode(0o000)).unwrap();
    assert!(
        File::open(&forbidden).is_err(),
        "this user may read a file of the mode 000: run the tests as another one"
    );
    fs::create_dir(&folder).unwrap();
    [
        (brace, Some(from_json("{").expect_err("no JSON"))),
        (
            version,
            Some("made by another version of skylog".to_string()),
        ),
        (bytes, None),
        (forbidden, None),
        (folder, None),
    ]
}

#[gpui_kit::test]
async fn ac19_the_next_window_tells_of_it(cx: &mut TestAppContext) {
    let dir = temp_dir();
    init_unwatched(cx);
    for (path, reason) in unreadable(dir.path()) {
        keep(&path, cx);
        assert_eq!(cx.read(app::rules), [], "{path:?}");
        let mut first = empty_window(cx).await;
        let (title, text) = first.wait_for_alert().await;
        assert_eq!(title, CANNOT_READ, "{path:?}");
        assert_tells_path_and_reason(&text, &path);
        if let Some(reason) = reason {
            assert!(text.contains(&reason), "no {reason:?} in {text:?}");
        }
        assert_eq!(first.rules(), [], "{path:?}");
        close_alert(&mut first).await;
        let mut second = empty_window(cx).await;
        assert_no_alert(&mut [&mut first, &mut second], "told once").await;
    }
}

#[gpui_kit::test]
async fn ac19_the_file_stays_until_the_rules_change(cx: &mut TestAppContext) {
    let dir = temp_dir();
    init_unwatched(cx);
    for (name, text) in [("brace.json", "{"), ("version.json", OTHER_VERSION)] {
        let path = write_file(&dir, name, text.as_bytes());
        keep(&path, cx);
        let mut ui = empty_window(cx).await;
        ui.wait_for_alert().await;
        close_alert(&mut ui).await;
        ui.settle();
        assert_eq!(fs::read_to_string(&path).unwrap(), text, "{name}");
        let rules = [whole("error", Red)];
        ui.set_rules(&rules);
        assert_eq!(saved(&mut ui, &path), rules, "{name}");
        assert_no_alert(&mut [&mut ui], name).await;
    }
}

// AC-20

/// Waits until one of the windows shows an alert, and gives which one and
/// what it says.
async fn wait_for_one_alert(windows: &mut [&mut Ui], when: &str) -> (usize, String, String) {
    for _ in 0..1_000 {
        let found = windows
            .iter_mut()
            .enumerate()
            .find_map(|(n, ui)| ui.alert().map(|(title, text)| (n, title, text)));
        if let Some(found) = found {
            return found;
        }
        for ui in windows.iter_mut() {
            ui.idle(1).await;
        }
    }
    panic!("{when}: no window shows an alert");
}

#[gpui_kit::test]
async fn ac20_told_once_and_again_after_a_save(cx: &mut TestAppContext) {
    let dir = temp_dir();
    let path = dir.path().join(FILE);
    let mut ui = start(&path, cx).await;
    block(&path);
    let rules = |text: &str| [rule(text, Red)];

    ui.set_rules(&rules("one"));
    let (title, text) = ui.wait_for_alert().await;
    assert_eq!(title, CANNOT_SAVE);
    assert_tells_path_and_reason(&text, &path);
    assert_eq!(ui.rules(), rules("one"), "the rules count as changed");
    close_alert(&mut ui).await;

    ui.set_rules(&rules("two"));
    assert_no_alert(&mut [&mut ui], "the second change that fails").await;
    assert_eq!(ui.rules(), rules("two"));

    unblock(&path);
    ui.set_rules(&rules("three"));
    assert_eq!(saved(&mut ui, &path), rules("three"));
    assert_no_alert(&mut [&mut ui], "a save that works").await;

    block(&path);
    ui.set_rules(&rules("four"));
    let (title, _) = ui.wait_for_alert().await;
    assert_eq!(title, CANNOT_SAVE, "after a save has worked");
    assert_eq!(ui.rules(), rules("four"));
}

#[gpui_kit::test]
async fn ac20_one_window_tells_of_it(cx: &mut TestAppContext) {
    let dir = temp_dir();
    let path = dir.path().join(FILE);
    let mut first = start(&path, cx).await;
    let mut second = empty_window(cx).await;
    block(&path);
    first.set_rules(&[rule("one", Red)]);
    let mut windows = [&mut first, &mut second];
    let (told, title, _) = wait_for_one_alert(&mut windows, "a save that fails").await;
    assert_eq!(title, CANNOT_SAVE);
    for _ in 0..WATCH {
        assert_eq!(alerts(&mut windows).len(), 1, "the windows with an alert");
        for ui in &mut windows {
            ui.idle(1).await;
        }
    }
    close_alert(windows[told]).await;
    assert_no_alert(&mut windows, "after it was closed").await;
}

#[gpui_kit::test]
async fn ac20_a_folder_that_cannot_be_written(cx: &mut TestAppContext) {
    let dir = temp_dir();
    let folder = dir.path().join("locked");
    fs::create_dir(&folder).unwrap();
    let path = folder.join(FILE);
    let before = to_json(&[whole("error", Red)]);
    fs::write(&path, &before).unwrap();
    fs::set_permissions(&folder, Permissions::from_mode(0o555)).unwrap();
    assert!(
        File::create(folder.join("probe")).is_err(),
        "this user may write into a folder of the mode 555: run the tests as another one"
    );
    let mut ui = start(&path, cx).await;
    assert_eq!(ui.rules(), [whole("error", Red)]);
    ui.set_rules(&[rule("disk", Blue)]);
    let (title, text) = ui.wait_for_alert().await;
    // So that the folder can be removed.
    fs::set_permissions(&folder, Permissions::from_mode(0o755)).unwrap();
    assert_eq!(title, CANNOT_SAVE);
    assert_tells_path_and_reason(&text, &path);
    assert_eq!(ui.rules(), [rule("disk", Blue)]);
    assert_eq!(fs::read_to_string(&path).unwrap(), before, "the file");
}

// AC-21

#[test]
fn ac21_the_path_for_a_home_folder() {
    let home = vars(&[("HOME", "/Users/someone")]);
    let path = "/Users/someone/Library/Application Support/skylog/highlighters.json";
    assert_eq!(
        app::highlighters_path(Os::MacOs, &home),
        Some(PathBuf::from(path))
    );
}
