//! Files of the session that cannot be opened. Spec M7-2, AC-18.

use std::{fs, path::PathBuf};

use gpui_kit::TestAppContext;
use skylog_core::session::{Session, TabSession};

use crate::filter_ui::{Chip, Ui};
use crate::follow_ui::on;
use crate::marks_ui::Marks as _;
use crate::session_ui::{Kept, Sessions as _, chip, end, session, start, tab, titles};
use crate::split_ui::Pane;
use crate::tabs_ui::{OPEN_KEY, Tabs as _, alerts, log_files};

const MISSING: &str = "The file does not exist.";
const FOLDER: &str = "It is not a regular file.";

/// A session of `paths` with `front` in front.
fn kept(paths: &[PathBuf], front: usize) -> Kept {
    Kept::with(&session(
        front,
        paths.iter().map(|path| tab(path)).collect(),
    ))
}

fn remove(path: &PathBuf) {
    fs::remove_file(path).expect("remove the test file");
}

fn paths_of(session: Session) -> Vec<PathBuf> {
    session
        .tabs
        .into_iter()
        .map(|tab| PathBuf::from(tab.path))
        .collect()
}

/// Waits for the one dialog of the window, and closes it. No other one comes.
async fn one_dialog(ui: &mut Ui, when: &str) -> (String, String) {
    let alert = ui.wait_for_alert().await;
    ui.idle(100).await;
    assert_eq!(ui.read(|window, _| alerts(window)), 1, "{when}: dialogs");
    assert_eq!(ui.alert(), Some(alert.clone()), "{when}: the dialog, later");
    ui.close_alert().await;
    ui.assert_no_dialog(when).await;
    alert
}

/// Asserts that `text` has one line for each of the files, with its path and
/// why.
#[track_caller]
fn assert_lines(text: &str, files: &[(&PathBuf, &str)]) {
    let lines: Vec<&str> = text.lines().collect();
    assert_eq!(lines.len(), files.len(), "the lines of {text:?}");
    for (path, reason) in files {
        let path = path.to_str().expect("UTF-8");
        let with_path: Vec<_> = lines.iter().filter(|line| line.contains(path)).collect();
        assert_eq!(with_path.len(), 1, "the lines with {path} in {text:?}");
        assert!(with_path[0].contains(reason), "{reason} for {path}: {text}");
    }
}

#[gpui_kit::test]
async fn ac18_the_one_in_front_is_gone(cx: &mut TestAppContext) {
    for (front, then) in [(1, 1), (2, 1), (0, 0)] {
        let (_dir, mut paths) = log_files(3);
        let when = format!("tab {front} of three");
        let kept = kept(&paths, front);
        remove(&paths[front]);
        let mut ui = start(&kept.path, cx).await;
        let alert = one_dialog(&mut ui, &when).await;
        let title = format!("Cannot open {}", titles(&paths[front..=front])[0]);
        assert_eq!(alert, (title, MISSING.to_string()), "{when}");
        paths.remove(front);
        ui.wait_until_back(&paths, then, &[], &when).await;
        // They are out of the session, without any other change.
        ui.assert_saves(&kept, (then, paths.clone()), of_session, &when)
            .await;
        end(ui);
    }
}

fn of_session(session: Session) -> (usize, Vec<PathBuf>) {
    (session.front, paths_of(session))
}

#[gpui_kit::test]
async fn ac18_the_one_in_front_stays_there(cx: &mut TestAppContext) {
    let (_dir, mut paths) = log_files(3);
    let one = Chip::include("c 1");
    let kept = Kept::with(&session(
        2,
        vec![
            tab(&paths[0]),
            tab(&paths[1]),
            TabSession {
                chips: vec![chip(&one, 0)],
                marks: vec![(2, 2)],
                ..tab(&paths[2])
            },
        ],
    ));
    remove(&paths[0]);
    let mut ui = start(&kept.path, cx).await;
    let (title, text) = one_dialog(&mut ui, "the first is gone").await;
    assert_eq!((&*title, &*text), ("Cannot open a.log", MISSING));
    paths.remove(0);
    ui.wait_until_back(&paths, 1, &on(&[one]), "the first is gone")
        .await;
    ui.assert_marked(&[2], "what the last one had");
}

#[gpui_kit::test]
async fn ac18_several_are_gone(cx: &mut TestAppContext) {
    let (_dir, paths) = log_files(4);
    // The one in front, and the one after it.
    let kept = kept(&paths, 1);
    remove(&paths[1]);
    remove(&paths[2]);
    fs::create_dir(&paths[2]).expect("make a folder at the path");
    let mut ui = start(&kept.path, cx).await;
    let (title, text) = one_dialog(&mut ui, "two of four").await;
    assert_eq!(title, "Cannot open 2 files");
    assert_lines(&text, &[(&paths[1], MISSING), (&paths[2], FOLDER)]);
    let left = vec![paths[0].clone(), paths[3].clone()];
    ui.wait_until_back(&left, 1, &[], "two of four").await;
    ui.assert_saves(&kept, (1, left), of_session, "two of four")
        .await;
    // The window works.
    ui.press_margin(Pane::Upper, 3);
    ui.assert_marked(&[3], "after the dialog");
    end(ui);

    let mut ui = start(&kept.path, cx).await;
    ui.wait_for_tabs(&["a.log", "d.log"], 1).await;
    ui.assert_no_dialog("the next start").await;
}

#[gpui_kit::test]
async fn ac18_all_are_gone(cx: &mut TestAppContext) {
    let (dir, paths) = log_files(3);
    let kept = kept(&paths, 1);
    for path in &paths {
        remove(path);
    }
    let mut ui = start(&kept.path, cx).await;
    let (title, text) = one_dialog(&mut ui, "all three").await;
    assert_eq!(title, "Cannot open 3 files");
    let files: Vec<_> = paths.iter().map(|path| (path, MISSING)).collect();
    assert_lines(&text, &files);
    ui.assert_tabs(&["Skylog"], 0, "all three");
    ui.assert_saves(&kept, vec![], paths_of, "all three").await;

    let path = crate::files::write_file(&dir, "new.log", b"one\ntwo\n");
    ui.choose_with(OPEN_KEY, &[&path]);
    ui.wait_until_back(&[path], 0, &[], "a file after that")
        .await;
}
