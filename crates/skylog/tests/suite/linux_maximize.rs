//! The last normal size on Linux. Spec 84, AC-1 to AC-6.

use std::path::PathBuf;

use gpui_kit::{TestAppContext, px, size};
use skylog::{app, args::Options};
use skylog_core::session::{Session, WindowPlace};

use crate::filter_ui::Ui;
use crate::session_ui::{Kept, Sessions as _, end, init_kept, open, session, start, tab};
use crate::tabs_ui::{Tabs as _, log_files};

type Size = (f32, f32);
const NORMAL: Size = (900., 600.);

fn set_maximized(maximized: bool, cx: &TestAppContext) {
    cx.update(|cx| app::set_maximized_for_test(maximized, cx));
}

fn saved_size(session: Session) -> Option<Size> {
    session.window.map(|place| (place.width, place.height))
}

async fn two_tabs(
    paths: &[PathBuf],
    previous: Option<Size>,
    maximized: bool,
    cx: &mut TestAppContext,
) -> (Kept, Ui) {
    let mut previous_session = session(1, paths.iter().map(|path| tab(path)).collect());
    previous_session.window = previous.map(|(width, height)| WindowPlace {
        x: 0.,
        y: 0.,
        width,
        height,
    });
    let kept = Kept::with(&previous_session);
    init_kept(&kept.path, cx);
    set_maximized(maximized, cx);
    let mut ui = open(Options::default(), cx).await;
    if maximized {
        ui.resize(1400., 900.);
    }
    ui.wait_until_back(paths, 1, &[], "before changing tabs")
        .await;
    ui.long_rest().await;
    (kept, ui)
}

async fn restart(kept: &Kept, (width, height): Size, cx: &TestAppContext) -> Ui {
    let mut ui = start(&kept.path, cx).await;
    ui.read(|window, _| {
        assert!(!window.is_fullscreen());
        assert!(!window.is_maximized());
        assert_eq!(window.viewport_size(), size(px(width), px(height)));
    });
    ui
}

async fn save_while_maximized(wait: bool, cx: &mut TestAppContext) {
    let (_dir, paths) = log_files(2);
    let (kept, mut ui) = two_tabs(&paths, Some((800., 500.)), false, cx).await;
    ui.resize(900., 600.);
    if wait {
        ui.assert_saves(&kept, Some(NORMAL), saved_size, "normal")
            .await;
    }
    set_maximized(true, cx);
    ui.resize(1400., 881.);
    ui.assert_saves(&kept, Some(NORMAL), saved_size, "maximized")
        .await;
    ui.resize(1400., 900.);
    ui.go_to_tab(0);
    ui.assert_saves(
        &kept,
        (0, Some(NORMAL)),
        |session| (session.front, saved_size(session)),
        "after the desktop resized the maximized window",
    )
    .await;
}

#[gpui_kit::test]
async fn ac1_maximize_after_the_normal_resize_was_saved(cx: &mut TestAppContext) {
    save_while_maximized(true, cx).await;
}

#[gpui_kit::test]
async fn ac1_maximize_before_the_normal_resize_was_saved(cx: &mut TestAppContext) {
    save_while_maximized(false, cx).await;
}

#[gpui_kit::test]
async fn ac2_switch_tabs_while_maximized(cx: &mut TestAppContext) {
    let (_dir, paths) = log_files(2);
    let (kept, mut ui) = two_tabs(&paths, Some(NORMAL), false, cx).await;
    set_maximized(true, cx);
    ui.resize(1400., 881.);
    ui.go_to_tab(0);
    ui.assert_saves(
        &kept,
        (0, paths.clone()),
        |session| {
            (
                session.front,
                session
                    .tabs
                    .into_iter()
                    .map(|t| PathBuf::from(t.path))
                    .collect(),
            )
        },
        "the first file in front",
    )
    .await;
    end(ui);

    let mut ui = restart(&kept, NORMAL, cx).await;
    ui.wait_until_back(&paths, 0, &[], "after restart").await;
    ui.show(1, &paths[1], &[]).await;
}

async fn restart_twice(quit: bool, cx: &mut TestAppContext) {
    let (_dir, paths) = log_files(2);
    let (kept, mut ui) = two_tabs(&paths, Some((800., 500.)), false, cx).await;
    ui.resize(900., 600.);
    set_maximized(true, cx);
    ui.resize(1400., 881.);
    ui.resize(1400., 900.);
    ui.go_to_tab(0);
    if quit {
        cx.quit();
    } else {
        end(ui);
    }
    assert_eq!(kept.read().front, 0, "the final save");
    let mut ui = restart(&kept, NORMAL, cx).await;
    ui.wait_until_back(&paths, 0, &[], "first restart").await;
    end(ui);
    restart(&kept, NORMAL, cx).await;
}

#[gpui_kit::test]
async fn ac3_close_maximized_then_restart_twice(cx: &mut TestAppContext) {
    restart_twice(false, cx).await;
}

#[gpui_kit::test]
async fn ac3_quit_maximized_then_restart_twice(cx: &mut TestAppContext) {
    restart_twice(true, cx).await;
}

#[gpui_kit::test]
async fn ac4_resize_between_maximizations(cx: &mut TestAppContext) {
    let (_dir, paths) = log_files(2);
    let (kept, mut ui) = two_tabs(&paths, Some(NORMAL), false, cx).await;
    set_maximized(true, cx);
    ui.resize(1400., 881.);
    set_maximized(false, cx);
    ui.resize(900., 600.);
    ui.resize(1000., 650.);
    set_maximized(true, cx);
    ui.resize(1400., 900.);
    cx.quit();
    let expected = (1000., 650.);
    assert_eq!(saved_size(kept.read()), Some(expected));
    restart(&kept, expected, cx).await;
}

async fn always_maximized(previous: Option<Size>, cx: &mut TestAppContext) {
    let (_dir, paths) = log_files(2);
    let (kept, mut ui) = two_tabs(&paths, previous, true, cx).await;
    ui.go_to_tab(0);
    ui.assert_saves(&kept, 0, |session| session.front, "maximized since open")
        .await;
    let expected = previous.unwrap_or((1100., 760.));
    assert_eq!(saved_size(kept.read()).unwrap_or((1100., 760.)), expected);
    cx.quit();
    restart(&kept, expected, cx).await;
}

#[gpui_kit::test]
async fn ac5_maximized_from_open_with_a_previous_size(cx: &mut TestAppContext) {
    always_maximized(Some(NORMAL), cx).await;
}

#[gpui_kit::test]
async fn ac5_maximized_from_open_without_a_previous_size(cx: &mut TestAppContext) {
    always_maximized(None, cx).await;
}

#[gpui_kit::test]
async fn ac6_normal_resize_to_the_former_maximized_size(cx: &mut TestAppContext) {
    let (_dir, paths) = log_files(2);
    let (kept, mut ui) = two_tabs(&paths, Some(NORMAL), false, cx).await;
    set_maximized(true, cx);
    ui.resize(1400., 881.);
    ui.assert_saves(&kept, Some(NORMAL), saved_size, "maximized")
        .await;
    set_maximized(false, cx);
    ui.resize(900., 600.);
    ui.resize(1400., 881.);
    let expected = (1400., 881.);
    ui.assert_saves(&kept, Some(expected), saved_size, "normal again")
        .await;
    end(ui);
    restart(&kept, expected, cx).await;
}
