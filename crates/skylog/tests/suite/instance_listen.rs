//! An app that listens to requests of others, one that does not, and one that
//! quits. Spec M7-4, AC-10, AC-19 and AC-20.

use std::{
    path::{Path, PathBuf},
    thread,
    time::Duration,
};

use gpui_kit::{AppContext as _, TestAppContext};
use skylog::app;
use skylog_core::instance::{Claim, Request, claim};
use tempfile::TempDir;

use crate::files::{GUARD, temp_dir};
use crate::filter_ui::{Ui, file};
use crate::follow_ui::{WATCH, look, rest, wait_until_shown};
use crate::instance_ui::{no_files, request};
use crate::outside_ui::{LATER, Outside as _, missing};
use crate::session_ui::{Kept, Sessions as _, first_app, open, start};
use crate::split_ui::{Pane, Split as _};
use crate::tabs_ui::{Tabs as _, log_files, tabs};

/// The app has the folder, and takes the requests from now on.
#[track_caller]
fn listen(folder: &Path, cx: &TestAppContext) {
    let Claim::First(listener) = claim(folder, &no_files(), GUARD) else {
        panic!("another has the folder");
    };
    cx.update(|cx| app::take_requests(listener, cx));
}

/// Another skylog claims the folder on a thread of its own, while the window
/// draws frames. Asserts that its request was sent.
async fn send(ui: &mut Ui, folder: &Path, request: Request, when: &str) {
    let folder = folder.to_owned();
    let other = thread::spawn(move || matches!(claim(&folder, &request, GUARD), Claim::Sent));
    while !other.is_finished() {
        ui.idle(1).await;
    }
    let sent = other.join().expect("the claim panicked");
    assert!(sent, "{when}: not sent");
}

// AC-10

#[gpui_kit::test]
async fn ac10_an_app_listens_to_nothing_by_itself(cx: &mut TestAppContext) {
    let (_dir, paths) = log_files(3);
    let kept = Kept::new();
    let mut ui = first_app(&kept.path, &paths[..2], cx).await;
    // Only what it keeps there itself.
    let only_the_session = |when: &str| {
        let others = kept
            .names()
            .into_iter()
            .filter(|name| name != "session.json");
        assert_eq!(others.count(), 0, "{when}: {:?}", kept.names());
    };
    only_the_session("a window");
    ui.go_to_tab(0);
    ui.open_tabs(&paths[2..]).await;
    ui.long_rest().await;
    only_the_session("three tabs");
    ui.assert_tabs(&["a.log", "b.log", "c.log"], 2, "three tabs");
    let claimed = claim(kept.dir.path(), &no_files(), GUARD);
    assert!(matches!(claimed, Claim::First(_)), "the app has the folder");
}

// AC-19

#[gpui_kit::test]
async fn ac19_the_window_gets_the_files_of_another(cx: &mut TestAppContext) {
    let (_dir, paths, mut ui) = tabs(2, cx).await;
    let (_other, more) = log_files(4);
    let folder = temp_dir();
    listen(folder.path(), cx);
    ui.focus_field();
    let files = request(&[&more[3], &more[2]]);
    send(&mut ui, folder.path(), files, "two files").await;
    let titles = ["a.log", "b.log", "d.log", "c.log"];
    ui.assert_gets_tabs(&titles, 3, "two files").await;
    wait_until_shown(&mut ui, &more[2], &[]).await;
    assert!(ui.focused(Pane::Upper), "the keys");

    // Once more, for one that a tab has.
    send(&mut ui, folder.path(), request(&paths[..1]), "an open file").await;
    ui.assert_gets_tabs(&titles, 0, "an open file").await;
}

#[gpui_kit::test]
async fn ac19_a_request_of_another_without_files(cx: &mut TestAppContext) {
    let (_dir, _, mut ui) = tabs(2, cx).await;
    let folder = temp_dir();
    listen(folder.path(), cx);
    ui.go_to_tab(0);
    ui.focus_field();
    ui.type_text("not yet a chip");
    rest(&mut ui).await;
    let before = ui.whole();
    send(&mut ui, folder.path(), no_files(), "no files").await;
    ui.idle(LATER).await;
    ui.assert_tabs(&["a.log", "b.log"], 0, "no files");
    assert_eq!(ui.whole(), before, "the tab in front");
    assert!(ui.field_focused(), "the keys");
    ui.assert_no_dialog("no files").await;
}

// AC-20

#[gpui_kit::test]
async fn ac20_the_window_comes_to_rest(cx: &mut TestAppContext) {
    let (_dir, _, mut ui) = tabs(2, cx).await;
    let folder = temp_dir();
    listen(folder.path(), cx);
    ui.settle();
    let looks = look(&mut ui);
    for frame in 0..WATCH {
        ui.idle(1).await;
        assert_eq!(look(&mut ui), looks, "frame {frame}");
    }
    ui.assert_rests("it listens").await;
}

// An app that quits

/// Asserts that a claim is not sent: the files would open nowhere. The app
/// still has the folder, until it has ended.
#[track_caller]
fn assert_takes_no_more(folder: &Path, files: &Request, cx: &TestAppContext) {
    let short = Duration::from_millis(200);
    let claimed = claim(folder, files, short);
    assert!(!matches!(claimed, Claim::Sent), "the app took a request");
    assert!(
        matches!(claimed, Claim::Busy),
        "the folder is free too soon"
    );
    cx.quit();
    let claimed = claim(folder, files, GUARD);
    assert!(matches!(claimed, Claim::First(_)), "the folder is not free");
}

#[gpui_kit::test]
async fn an_app_that_quits_takes_no_more_requests(cx: &mut TestAppContext) {
    let (_dir, paths, mut ui) = tabs(2, cx).await;
    let folder = temp_dir();
    listen(folder.path(), cx);
    let files = request(&paths[..1]);
    send(&mut ui, folder.path(), files.clone(), "before").await;
    ui.press("secondary-q");
    assert_takes_no_more(folder.path(), &files, cx);
}

#[gpui_kit::test]
async fn an_app_without_a_window_takes_no_more_requests(cx: &mut TestAppContext) {
    let (_dir, paths, ui) = tabs(2, cx).await;
    let folder = temp_dir();
    listen(folder.path(), cx);
    ui.close();
    assert_takes_no_more(folder.path(), &request(&paths[..1]), cx);
}

#[gpui_kit::test]
async fn an_app_with_another_window_goes_on_taking_requests(cx: &mut TestAppContext) {
    let (_dir, paths, first) = tabs(2, cx).await;
    let mut second = open(file(&paths[0]), cx).await;
    let folder = temp_dir();
    listen(folder.path(), cx);
    first.close();
    send(&mut second, folder.path(), request(&paths[1..]), "a window").await;
    second
        .assert_gets_tabs(&["a.log", "b.log"], 1, "a window")
        .await;
}

/// A session with a tab for the first of four logs, and an app that keeps it
/// and listens.
async fn one_of_four(cx: &mut TestAppContext) -> (TempDir, Vec<PathBuf>, Kept, Ui) {
    let (dir, paths) = log_files(4);
    let kept = Kept::new();
    let mut ui = first_app(&kept.path, &paths[..1], cx).await;
    listen(kept.dir.path(), cx);
    ui.long_rest().await;
    (dir, paths, kept, ui)
}

/// The app quits. Asserts that the session has tabs for `files` then, with
/// `front` in front, and that the next start brings them back.
async fn assert_come_with_the_next_start(
    files: &[PathBuf],
    front: usize,
    kept: &Kept,
    cx: &TestAppContext,
) {
    cx.quit();
    cx.run_until_parked();
    let session = kept.read();
    let found = session.tabs.iter().map(|tab| Path::new(&tab.path));
    assert_eq!(found.collect::<Vec<_>>(), files, "in the session");
    let mut later = start(&kept.path, cx).await;
    later
        .wait_until_back(files, front, &[], "the next start")
        .await;
}

#[gpui_kit::test]
async fn files_taken_right_before_the_app_quits_come_with_the_next_start(cx: &mut TestAppContext) {
    let (_dir, paths, kept, ui) = one_of_four(cx).await;
    // No task of the app runs after they were sent.
    for files in [&paths[1..3], &paths[3..], &paths[1..2], &[]] {
        let claimed = claim(kept.dir.path(), &request(files), GUARD);
        assert!(matches!(claimed, Claim::Sent), "not sent");
    }
    ui.cx.update(|cx| cx.quit());
    assert_come_with_the_next_start(&paths, 1, &kept, cx).await;
}

#[gpui_kit::test]
async fn files_that_wait_for_a_dialog_come_with_the_next_start(cx: &mut TestAppContext) {
    let (_dir, paths, kept, mut ui) = one_of_four(cx).await;
    ui.press("secondary-l");
    ui.settle();
    send(&mut ui, kept.dir.path(), request(&paths[1..3]), "a dialog").await;
    ui.idle(LATER).await;
    ui.assert_tabs(&["a.log"], 0, "a dialog is open");
    ui.press("secondary-q");
    assert_come_with_the_next_start(&paths[..3], 2, &kept, cx).await;
}

#[gpui_kit::test]
async fn files_taken_as_the_window_closes_come_with_the_next_start(cx: &mut TestAppContext) {
    let (_dir, paths, kept, mut ui) = one_of_four(cx).await;
    let (before, after) = (request(&paths[1..2]), request(&paths[2..3]));
    ui.cx
        .update_window(ui.window, |_, window, cx| {
            app::take(before, cx);
            window.remove_window();
            app::take(after, cx);
        })
        .expect("the window is open");
    drop(ui);
    assert_come_with_the_next_start(&paths[..3], 2, &kept, cx).await;
}

/// Neither twice, nor once its tab was closed, nor if the user was told of it.
#[gpui_kit::test]
async fn files_that_were_opened_or_told_of_are_not_added(cx: &mut TestAppContext) {
    let (dir, paths, kept, mut ui) = one_of_four(cx).await;
    let missing = missing(&dir, "missing.log");
    let files = request(&[&paths[1], &missing, &paths[2], &paths[1], &paths[0]]);
    send(&mut ui, kept.dir.path(), files, "five files").await;
    ui.wait_for_alert().await;
    ui.close_alert().await;
    let titles = ["a.log", "b.log", "c.log"];
    ui.assert_gets_tabs(&titles, 0, "five files").await;
    ui.click_close(2);
    ui.settle();
    ui.go_to_tab(1);
    ui.long_rest().await;
    assert_come_with_the_next_start(&paths[..2], 1, &kept, cx).await;
}
