//! An app that listens to requests of others, and one that does not. Spec
//! M7-4, AC-10, AC-19 and AC-20.

use std::{path::Path, thread};

use gpui_kit::TestAppContext;
use skylog::app;
use skylog_core::instance::{Claim, Request, claim};

use crate::files::{GUARD, temp_dir};
use crate::filter_ui::Ui;
use crate::follow_ui::{WATCH, look, rest, wait_until_shown};
use crate::instance_ui::{no_files, request};
use crate::outside_ui::{LATER, Outside as _};
use crate::session_ui::{Kept, Sessions as _, first_app};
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
