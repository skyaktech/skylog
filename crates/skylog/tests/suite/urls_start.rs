//! URLs that come before the app has a window, as at a start for a file:
//! given to the app, and through a queue. Spec M8-1, AC-7 and AC-9.

use std::path::PathBuf;

use gpui_kit::TestAppContext;
use skylog::{
    app::{self, UrlQueue},
    args::Options,
};
use skylog_core::session::Session;

use crate::filter_ui::{Ui, file};
use crate::follow_ui::{init_unwatched, wait_until_shown};
use crate::outside_ui::Outside as _;
use crate::session_ui::{Kept, Sessions as _, end, init_kept, open, session, tab};
use crate::tabs_ui::{Tabs as _, log_files};
use crate::urls_ui::{take_urls, urls};

/// How URLs come before there is a window.
#[derive(Clone, Copy, Debug)]
enum Come {
    /// By `app::take_urls`.
    Taken,
    /// Put in a queue before `app::take_urls_from`. The window is opened in
    /// the same update, as when skylog starts.
    Queued,
}

/// Opens the first window of an app that is set up, once these URLs came.
async fn open_after(
    come: Come,
    urls: Vec<String>,
    options: Options,
    cx: &mut TestAppContext,
) -> Ui {
    match come {
        Come::Taken => {
            take_urls(urls, cx);
            open(options, cx).await
        }
        Come::Queued => {
            let queue = UrlQueue::default();
            queue.put(urls);
            let opened = cx.update(|cx| {
                app::take_urls_from(queue, cx);
                app::open(options, cx)
            });
            let (window, main) = opened.await.expect("the window did not open");
            let cx = cx.clone();
            let mut ui = Ui { cx, window, main };
            ui.act(|_, _| {});
            ui
        }
    }
}

async fn assert_after_the_file_of_the_start(come: Come, cx: &mut TestAppContext) {
    let (_dir, paths) = log_files(4);
    init_unwatched(cx);
    let mut ui = open_after(come, urls(&paths[1..3]), file(&paths[0]), cx).await;
    let titles = ["a.log", "b.log", "c.log"];
    ui.assert_gets_tabs(&titles, 2, "a start with a file").await;
    wait_until_shown(&mut ui, &paths[2], &[]).await;

    // They are for the first window only.
    let mut second = open(file(&paths[3]), cx).await;
    second
        .assert_gets_tabs(&["d.log"], 0, "a second window")
        .await;
    ui.assert_tabs(&titles, 2, "the first window");
}

/// A session of `a b` with `b` in front.
async fn assert_after_the_session(come: Come, cx: &mut TestAppContext) {
    let (_dir, paths) = log_files(4);
    // By their places in `a b c d`: the URLs, a file of the start, the tabs,
    // and the one in front.
    for (asked, started, given, front) in [
        (&[0, 2][..], None, &[0, 1, 2][..], 2),
        // The last of them is one that the session has.
        (&[2, 0], None, &[0, 1, 2], 0),
        (&[2], Some(3), &[0, 1, 3, 2], 3),
    ] {
        let when = format!("{come:?}: {asked:?}, started with {started:?}");
        let these = |places: &[usize]| -> Vec<PathBuf> {
            places.iter().map(|&n| paths[n].clone()).collect()
        };
        let kept = Kept::with(&session(1, vec![tab(&paths[0]), tab(&paths[1])]));
        let mut later = cx.new_app();
        init_kept(&kept.path, &mut later);
        let options = started.map_or_else(Options::default, |n| file(&paths[n]));
        let mut ui = open_after(come, urls(&these(asked)), options, &mut later).await;
        ui.wait_until_back(&these(given), front, &[], &when).await;
        ui.assert_no_dialog(&when).await;
        let count = |session: Session| (session.front, session.tabs.len());
        ui.assert_saves(&kept, (front, given.len()), count, &when)
            .await;
        end(ui);
    }
}

async fn assert_one_tab_after_one_url(come: Come, cx: &mut TestAppContext) {
    let (_dir, paths) = log_files(1);
    init_unwatched(cx);
    let mut ui = open_after(come, urls(&paths), Options::default(), cx).await;
    ui.assert_gets_tabs(&["a.log"], 0, "a start without files")
        .await;
    assert_eq!(ui.tab_count(), 1);
    wait_until_shown(&mut ui, &paths[0], &[]).await;
}

// AC-7

#[gpui_kit::test(iterations = 5)]
async fn ac7_after_the_file_of_the_start(cx: &mut TestAppContext) {
    assert_after_the_file_of_the_start(Come::Taken, cx).await;
}

#[gpui_kit::test(iterations = 3)]
async fn ac7_after_the_tabs_of_the_session(cx: &mut TestAppContext) {
    assert_after_the_session(Come::Taken, cx).await;
}

#[gpui_kit::test]
async fn ac7_a_start_without_files_has_one_tab(cx: &mut TestAppContext) {
    assert_one_tab_after_one_url(Come::Taken, cx).await;
}

// AC-9

#[gpui_kit::test(iterations = 5)]
async fn ac9_after_the_file_of_the_start(cx: &mut TestAppContext) {
    assert_after_the_file_of_the_start(Come::Queued, cx).await;
}

#[gpui_kit::test(iterations = 3)]
async fn ac9_after_the_tabs_of_the_session(cx: &mut TestAppContext) {
    assert_after_the_session(Come::Queued, cx).await;
}

#[gpui_kit::test]
async fn ac9_a_start_without_files_has_one_tab(cx: &mut TestAppContext) {
    assert_one_tab_after_one_url(Come::Queued, cx).await;
}
