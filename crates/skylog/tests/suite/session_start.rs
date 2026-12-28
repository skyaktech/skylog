//! A start with a file, with a generated log and without a session, where the
//! keys are, and where the app keeps the session. Spec M7-2, AC-20 to AC-23
//! and AC-27.

use std::{
    fs::{self, File, Permissions},
    os::unix::fs::{PermissionsExt as _, symlink},
    path::{Path, PathBuf},
};

use gpui_kit::TestAppContext;
use skylog::{
    app::{self, Os},
    args::{Command, Options, parse},
};
use skylog_core::session::{Session, TabSession, to_json};

use crate::files::{numbered, write_file};
use crate::filter_ui::{Chip, file, generated};
use crate::find_ui::Find as _;
use crate::follow_ui::{assert_follow, follows, on, wait_until_shown};
use crate::linux_paths::vars;
use crate::marks_ui::Marks as _;
use crate::session_ui::{
    Kept, Sessions as _, assert_stays_empty, chip, end, session, start, start_with, tab,
};
use crate::split_ui::{Pane, Split as _};
use crate::tabs_ui::{OPEN_KEY, Tabs as _, log_files};

/// A session of three files with the last one in front. The second one has a
/// chip, a mark and places.
fn three(paths: &[PathBuf]) -> (Kept, Chip) {
    let one = Chip::include("b 1");
    let second = TabSession {
        chips: vec![chip(&one, 0)],
        marks: vec![(2, 2)],
        top: 301,
        ..tab(&paths[1])
    };
    let tabs = vec![tab(&paths[0]), second, tab(&paths[2])];
    (Kept::with(&session(2, tabs)), one)
}

// AC-20

#[gpui_kit::test]
async fn ac20_a_file_that_the_session_has(cx: &mut TestAppContext) {
    let (dir, paths) = log_files(3);
    let link = dir.path().join("link.log");
    symlink(&paths[1], &link).expect("make a link");
    for asked in [&paths[1], &link] {
        let (kept, one) = three(&paths);
        let mut ui = start_with(&kept.path, file(asked), cx).await;
        let when = format!("a start with {asked:?}");
        ui.wait_until_back(&paths, 1, &on(&[one]), &when).await;
        ui.assert_marked(&[2], &when);
        ui.assert_top(Pane::Upper, 301, &when);
        ui.assert_no_dialog(&when).await;
        ui.assert_tabs(&["a.log", "b.log", "c.log"], 1, &when);
        ui.assert_saves(&kept, 1, |session| session.front, &when)
            .await;
        end(ui);
    }
}

#[gpui_kit::test]
async fn ac20_a_file_that_the_session_does_not_have(cx: &mut TestAppContext) {
    let (dir, mut paths) = log_files(3);
    let (kept, one) = three(&paths);
    let path = write_file(&dir, "new.log", &numbered("new", 500));
    paths.push(path.clone());
    let mut ui = start_with(&kept.path, file(&path), cx).await;
    ui.wait_until_back(&paths, 3, &[], "another file").await;
    assert_eq!(ui.chip_count(), 0, "a clean tab");
    ui.assert_marked(&[], "a clean tab");
    assert!(!ui.is_in_place() && !follows(&mut ui), "a clean tab");
    assert_eq!(ui.position(), (0, 0.0), "a clean tab");
    let titles = ["a.log", "b.log", "c.log", "new.log"];
    ui.long_rest().await;
    ui.assert_tabs(&titles, 3, "at rest");
    let observe = |session: Session| (session.front, session.tabs.len());
    ui.assert_saves(&kept, (3, 4), observe, "the session").await;
    ui.show(1, &paths[1], &on(&[one])).await;
    ui.assert_marked(&[2], "the tab of the session");
}

#[gpui_kit::test]
async fn ac20_a_file_that_cannot_be_opened(cx: &mut TestAppContext) {
    let (dir, mut paths) = log_files(3);
    let missing = dir.path().join("missing.log");
    let (kept, _) = three(&paths);
    let mut ui = start_with(&kept.path, file(&missing), cx).await;
    let alert = ui.wait_for_alert().await;
    let expected = ("Cannot open missing.log", "The file does not exist.");
    assert_eq!((&*alert.0, &*alert.1), expected);
    ui.close_alert().await;
    ui.assert_no_dialog("one file").await;
    ui.wait_until_back(&paths, 2, &[], "one file").await;
    end(ui);

    // One more file of those of the session.
    let (kept, _) = three(&paths);
    fs::remove_file(&paths[0]).expect("remove the test file");
    let mut ui = start_with(&kept.path, file(&missing), cx).await;
    let (title, text) = ui.wait_for_alert().await;
    assert_eq!(title, "Cannot open 2 files");
    for path in [&paths[0], &missing] {
        let path = path.to_str().expect("UTF-8");
        assert!(text.contains(path), "no {path} in {text:?}");
    }
    assert_eq!(text.lines().count(), 2, "{text:?}");
    ui.close_alert().await;
    ui.assert_no_dialog("two files").await;
    paths.remove(0);
    ui.wait_until_back(&paths, 1, &[], "two files").await;
}

#[gpui_kit::test]
async fn ac20_a_file_without_a_session(cx: &mut TestAppContext) {
    let (_dir, paths) = log_files(1);
    let kept = Kept::new();
    let mut ui = start_with(&kept.path, file(&paths[0]), cx).await;
    ui.wait_until_back(&paths, 0, &[], "no session yet").await;
    ui.assert_saves(&kept, 1, |session| session.tabs.len(), "no session yet")
        .await;
}

// AC-21

#[gpui_kit::test]
async fn ac21_a_generated_log(cx: &mut TestAppContext) {
    let (_dir, paths) = log_files(2);
    let kept = Kept::with(&session(0, vec![tab(&paths[0]), tab(&paths[1])]));
    let before = kept.written();
    let mut ui = start_with(&kept.path, generated(1_000), cx).await;
    ui.wait_for_lines(1_000).await;
    ui.long_rest().await;
    ui.assert_tabs(&["Skylog: 1000 generated lines"], 0, "a generated log");
    assert_eq!(ui.line_count(), 1_000);

    ui.add(&Chip::include("INFO"));
    ui.press("escape");
    ui.press_margin(Pane::Upper, 3);
    ui.scroll_in(Pane::Upper, 300, 0.0);
    ui.resize(900.0, 600.0);
    ui.assert_untouched(&kept, &before, "things were done")
        .await;
    end(ui);
    assert_eq!(kept.written(), before, "the window closed");
}

/// Nor is a file made where there is none.
#[gpui_kit::test]
async fn ac21_a_generated_log_without_a_session(cx: &mut TestAppContext) {
    let kept = Kept::new();
    let mut ui = start_with(&kept.path, generated(1_000), cx).await;
    ui.wait_for_lines(1_000).await;
    ui.resize(900.0, 600.0);
    ui.long_rest().await;
    end(ui);
    assert_eq!(kept.names(), [""; 0]);
}

// AC-22

/// What is at the path of a session that cannot be read.
#[derive(Clone, Copy, Debug)]
enum Unreadable {
    Brace,
    Version,
    NoText,
    Forbidden,
    Folder,
}

impl Unreadable {
    const ALL: [Self; 5] = [
        Self::Brace,
        Self::Version,
        Self::NoText,
        Self::Forbidden,
        Self::Folder,
    ];

    fn put(self, path: &Path, session: &Session) {
        let text = to_json(session);
        match self {
            Self::Brace => fs::write(path, "{").unwrap(),
            Self::Version => {
                let other = text.replacen("\"version\": 1", "\"version\": 2", 1);
                let other = other.replacen("\"version\":1", "\"version\":2", 1);
                assert_ne!(other, text, "no version in {text}");
                fs::write(path, other).unwrap();
            }
            Self::NoText => fs::write(path, b"\xFF\xFE{}").unwrap(),
            Self::Forbidden => {
                fs::write(path, text).unwrap();
                fs::set_permissions(path, Permissions::from_mode(0o000)).unwrap();
                assert!(
                    File::open(path).is_err(),
                    "this user may read a file of the mode 000: run the tests as another one"
                );
            }
            Self::Folder => fs::create_dir(path).unwrap(),
        }
    }
}

#[gpui_kit::test]
async fn ac22_a_session_that_cannot_be_read(cx: &mut TestAppContext) {
    let (_dir, paths) = log_files(2);
    for what in Unreadable::ALL {
        let kept = Kept::new();
        what.put(&kept.path, &session(0, vec![tab(&paths[1])]));
        let mut ui = start(&kept.path, cx).await;
        let when = format!("{what:?}");
        ui.assert_no_dialog(&when).await;
        assert_stays_empty(&mut ui, &when).await;

        ui.choose_with(OPEN_KEY, &[&paths[0]]);
        ui.wait_until_back(&paths[..1], 0, &[], &when).await;
        if matches!(what, Unreadable::Folder) {
            ui.assert_no_dialog(&when).await;
        } else {
            let place = ui.place();
            let expected = Session {
                window: Some(place),
                ..session(0, vec![tab(&paths[0])])
            };
            ui.assert_saved(&kept, &expected, &when).await;
        }
        end(ui);
    }
}

/// It is a session, but not all of it can be used.
#[gpui_kit::test]
async fn ac22_nothing_keeps_the_app_from_starting(cx: &mut TestAppContext) {
    let (_dir, paths) = log_files(2);
    let odd = TabSession {
        chips: vec![
            chip(&Chip::include("(").regex(), 0),
            chip(&Chip::include(""), 1),
        ],
        top: u64::MAX,
        lower_top: Some(1),
        ..tab(&paths[0])
    };
    let kept = Kept::with(&session(1, vec![odd, tab(&paths[1])]));
    let mut ui = start(&kept.path, cx).await;
    ui.wait_until_back(&paths, 1, &[], "a start").await;
    ui.go_to_tab(0);
    ui.long_rest().await;
    ui.assert_tabs(&["a.log", "b.log"], 0, "the odd one");
    assert!(ui.log().is_some(), "the odd one shows no log");
}

// AC-23

#[gpui_kit::test]
async fn ac23_the_keys_are_in_the_upper_pane(cx: &mut TestAppContext) {
    let (_dir, paths) = log_files(2);
    let one = Chip::include("a 1");
    let first = TabSession {
        chips: vec![chip(&one, 0)],
        lower_top: Some(2),
        ..tab(&paths[0])
    };
    let kept = Kept::with(&session(0, vec![first, tab(&paths[1])]));
    let mut ui = start(&kept.path, cx).await;
    ui.wait_for_tabs(&["a.log", "b.log"], 0).await;
    wait_until_shown(&mut ui, &paths[0], &on(&[one])).await;
    // No click.
    ui.press("down");
    assert_eq!(ui.position(), (1, 0.0), "the key `down`");
    assert!(ui.focused(Pane::Upper), "the keys are elsewhere");
    ui.long_rest().await;
    assert!(ui.focused(Pane::Upper), "the keys are elsewhere, later");
    assert_eq!(ui.position(), (1, 0.0), "later");
    ui.press("secondary-shift-f");
    assert_follow(&mut ui, true, "the key of Follow");
}

#[gpui_kit::test]
async fn ac23_a_session_without_tabs(cx: &mut TestAppContext) {
    let (_dir, paths) = log_files(1);
    let kept = Kept::with(&session(0, vec![]));
    let mut ui = start(&kept.path, cx).await;
    assert_stays_empty(&mut ui, "a session without tabs").await;
    ui.press(OPEN_KEY);
    assert!(ui.is_asking(), "Cmd-O does not ask for files");
    ui.answer(&[&paths[0]]);
    ui.wait_until_back(&paths, 0, &[], "a file").await;
    ui.wait_until("the keys", true, |ui| ui.focused(Pane::Upper))
        .await;
}

// AC-27

#[track_caller]
fn options(line: &str) -> Options {
    match parse(line.split_whitespace().map(String::from)) {
        Ok(Command::Run(options)) => options,
        other => panic!("'{line}' gives {other:?}"),
    }
}

#[test]
fn ac27_the_path_of_the_session() {
    let home = vars(&[("HOME", "/Users/someone")]);
    let path = PathBuf::from("/Users/someone/Library/Application Support/skylog/session.json");
    for line in ["", "server.log"] {
        let options = options(line);
        assert_eq!(
            app::session_path(&options, Os::MacOs, &home),
            Some(path.clone()),
            "for '{line}'"
        );
        assert_eq!(
            app::session_path(&options, Os::MacOs, &vars(&[])),
            None,
            "for '{line}'"
        );
    }
    for line in [
        "--no-session",
        "--no-session server.log",
        "--lines 42",
        "--bench 3",
        "--lines 42 --bench 3",
    ] {
        let options = options(line);
        assert_eq!(
            app::session_path(&options, Os::MacOs, &home),
            None,
            "for '{line}'"
        );
    }
}
