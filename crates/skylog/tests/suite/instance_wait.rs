//! Requests that come while a dialog is open, before there is a window, while
//! other files are being opened, and as the last window closes. Spec M7-4,
//! AC-14 to AC-16 and AC-21.
//!
//! `instance_ui::take` runs no task of the app. So files asked for in two
//! calls, with nothing awaited between, are asked for while the first ones
//! are still being opened.

use std::{
    fmt::Debug,
    os::unix::fs::symlink,
    path::{Path, PathBuf},
};

use gpui_kit::{AppContext as _, TestAppContext};
use skylog::{app, args::Options, go_to_line};
use skylog_core::{rules::RuleColor, session::TabSession};
use tempfile::TempDir;

use crate::files::{huge_file, numbered, write_file};
use crate::filter_ui::{Chip, Ui, file, text_field};
use crate::follow_ui::{init_unwatched, on, wait_until_shown, window, window_on};
use crate::instance_ui::{request, take, take_none};
use crate::marks_ui::Marks as _;
use crate::outside_ui::{LATER, Outside as _, dialogs, files, missing, one_line, open_in_tab};
use crate::rules_ui::{Close as CloseRules, Rules as _, rule};
use crate::scan_ui::Mode;
use crate::session_ui::{Kept, Sessions as _, chip, end, init_kept, open, session, tab, titles};
use crate::split_ui::{Pane, Split as _};
use crate::tabs_ui::{OPEN_KEY, Tabs as _, log_files};

// AC-14

/// Files `a.log` to `e.log`, and a window with tabs for the first two.
async fn two_of_five(cx: &mut TestAppContext) -> (TempDir, Vec<PathBuf>, Ui) {
    let (dir, paths) = log_files(5);
    init_unwatched(cx);
    let mut ui = window_on(Mode::Split, &paths[0], &[], cx).await;
    ui.open_tabs(&paths[1..2]).await;
    ui.scroll_to(100, 7.0);
    (dir, paths, ui)
}

/// The app takes three requests, for `d c`, for no file and for `e`, while a
/// dialog is open. `look` tells what is in it. Nothing changes.
async fn assert_wait<T: PartialEq + Debug>(
    ui: &mut Ui,
    paths: &[PathBuf],
    what: &str,
    mut look: impl FnMut(&mut Ui) -> T,
) {
    let mut all = |ui: &mut Ui| {
        let dialogs = ui.read(|window, _| dialogs(window));
        let behind = (ui.tab_titles(), ui.front_tab(), ui.status(), ui.position());
        (dialogs, behind, look(ui))
    };
    let before = all(ui);
    assert_eq!(before.0, 1, "{what}: not open");
    assert_eq!(ui.tab_count(), 2, "{what}: tabs");
    take(&[&paths[3], &paths[2]], &ui.cx);
    take_none(&ui.cx);
    take(&[&paths[4]], &ui.cx);
    for frame in 0..LATER {
        ui.idle(1).await;
        assert_eq!(all(ui), before, "{what}: frame {frame}");
    }
    ui.settle();
    assert_eq!(all(ui), before, "{what}: later");
}

/// The dialog was closed: the files get their tabs, without any other input.
async fn assert_come_now(ui: &mut Ui, paths: &[PathBuf], what: &str) {
    let titles = ["a.log", "b.log", "d.log", "c.log", "e.log"];
    ui.assert_gets_tabs(&titles, 4, what).await;
    assert_eq!(ui.read(|window, _| dialogs(window)), 0, "{what}: a dialog");
    wait_until_shown(ui, &paths[4], &[]).await;
    // Not where they were before the dialog. AC-17.
    ui.press("down");
    assert_eq!(ui.position(), (1, 0.0), "{what}: the key `down`");
    assert!(ui.focused(Pane::Upper), "{what}: the keys");
}

#[gpui_kit::test]
async fn ac14_while_go_to_line_is_open(cx: &mut TestAppContext) {
    let (_dir, paths, mut ui) = two_of_five(cx).await;
    ui.press("secondary-l");
    ui.settle();
    ui.type_text("12");
    let field = |ui: &mut Ui| ui.read(|window, _| text_field(window, go_to_line::FIELD));
    assert_eq!(field(&mut ui), Some(("12".to_string(), true)), "typed");
    assert_wait(&mut ui, &paths, "Go to Line", field).await;
    ui.press("escape");
    assert_come_now(&mut ui, &paths, "Go to Line").await;
}

#[gpui_kit::test]
async fn ac14_while_highlighters_is_open(cx: &mut TestAppContext) {
    let (_dir, paths, mut ui) = two_of_five(cx).await;
    ui.set_rules(&[rule("b 1", RuleColor::ALL[0])]);
    ui.open_highlighters();
    let look = |ui: &mut Ui| (ui.highlighters(), ui.rules());
    assert_wait(&mut ui, &paths, "Highlighters", look).await;
    ui.close_highlighters(CloseRules::Done).await;
    assert_come_now(&mut ui, &paths, "Highlighters").await;
}

#[gpui_kit::test]
async fn ac14_while_an_error_is_told(cx: &mut TestAppContext) {
    let (dir, paths, mut ui) = two_of_five(cx).await;
    ui.choose_with(OPEN_KEY, &[&missing(&dir, "missing.log")]);
    ui.wait_for_alert().await;
    ui.idle(LATER).await;
    assert_wait(&mut ui, &paths, "Cannot open", Ui::alert).await;
    ui.close_alert().await;
    assert_come_now(&mut ui, &paths, "Cannot open").await;
}

/// The dialog is that of a request before.
#[gpui_kit::test]
async fn ac14_while_an_error_of_a_request_is_told(cx: &mut TestAppContext) {
    let (dir, paths, mut ui) = two_of_five(cx).await;
    take(&[&missing(&dir, "missing.log")], cx);
    ui.wait_for_alert().await;
    ui.idle(LATER).await;
    assert_wait(&mut ui, &paths, "a request", Ui::alert).await;
    ui.close_alert().await;
    assert_come_now(&mut ui, &paths, "a request").await;
}

// AC-15

#[gpui_kit::test(iterations = 5)]
async fn ac15_after_the_files_of_the_start(cx: &mut TestAppContext) {
    let (_dir, paths) = log_files(5);
    init_unwatched(cx);
    take(&[&paths[4], &paths[1]], cx);
    take_none(cx);
    take(&[&paths[2]], cx);
    let mut ui = open(file(&paths[0]), cx).await;
    let titles = ["a.log", "e.log", "b.log", "c.log"];
    ui.assert_gets_tabs(&titles, 3, "a start with one").await;
    wait_until_shown(&mut ui, &paths[2], &[]).await;

    // They are for the first window only.
    let mut second = open(file(&paths[3]), cx).await;
    second
        .assert_gets_tabs(&["d.log"], 0, "a second window")
        .await;
    ui.assert_tabs(&titles, 3, "the first window");
}

#[gpui_kit::test(iterations = 5)]
async fn ac15_after_the_files_of_a_start_with_several(cx: &mut TestAppContext) {
    let (dir, paths) = log_files(2);
    let large = write_file(&dir, "large.log", &numbered("large", 300_000));
    init_unwatched(cx);
    take(&[&paths[1]], cx);
    let mut ui = open(files(&[&large, &paths[0]]), cx).await;
    ui.assert_gets_tabs(&["large.log", "a.log", "b.log"], 2, "two files")
        .await;
}

#[gpui_kit::test]
async fn ac15_a_start_without_files(cx: &mut TestAppContext) {
    let (_dir, paths) = log_files(2);
    init_unwatched(cx);
    take(&paths, cx);
    let mut ui = open(Options::default(), cx).await;
    ui.assert_gets_tabs(&["a.log", "b.log"], 1, "no files")
        .await;
}

#[gpui_kit::test(iterations = 5)]
async fn ac15_after_the_tabs_of_the_session(cx: &mut TestAppContext) {
    let (_dir, paths) = log_files(4);
    for (options, given, when) in [
        (Options::default(), &[0, 1, 3][..], "a session"),
        (file(&paths[2]), &[0, 1, 2, 3], "a session and a file"),
    ] {
        let kept = Kept::with(&session(0, vec![tab(&paths[0]), tab(&paths[1])]));
        let mut later = cx.new_app();
        init_kept(&kept.path, &mut later);
        take(&[&paths[3]], &later);
        let mut ui = open(options, &mut later).await;
        let expected: Vec<PathBuf> = given.iter().map(|&n| paths[n].clone()).collect();
        let last = expected.len() - 1;
        ui.wait_until_back(&expected, last, &[], when).await;
        ui.assert_no_dialog(when).await;
        let count = |session: skylog_core::session::Session| (session.front, session.tabs.len());
        ui.assert_saves(&kept, (last, last + 1), count, when).await;
        end(ui);
    }
}

// AC-16

/// One update of the app: `open_in_tab` for `opened` and a request for
/// `asked`. The request comes first if `request_first`.
fn in_one_update(ui: &Ui, opened: &Path, asked: &Path, request_first: bool) {
    let (window, open) = (ui.window, open_in_tab(ui, opened));
    let mut request = Some(request(&[asked]));
    ui.cx.update(|cx| {
        if request_first && let Some(request) = request.take() {
            app::take(request, cx);
        }
        window
            .update(cx, |_, window, cx| open(window, cx))
            .expect("the window is open");
        if let Some(request) = request.take() {
            app::take(request, cx);
        }
    });
}

#[gpui_kit::test(iterations = 10)]
async fn ac16_after_a_file_that_is_still_being_opened(cx: &mut TestAppContext) {
    let huge = huge_file();
    let (dir, paths) = log_files(1);
    let one = one_line(&dir);
    init_unwatched(cx);
    let mut ui = window_on(Mode::Split, &paths[0], &[], cx).await;
    in_one_update(&ui, &huge.path, &one, false);
    ui.assert_gets_tabs(&["a.log", "huge.log", "one.log"], 2, "the example")
        .await;
    wait_until_shown(&mut ui, &one, &[]).await;
    ui.close();

    let mut ui = window(Mode::Split, Options::default(), cx).await;
    in_one_update(&ui, &one, &huge.path, true);
    ui.assert_gets_tabs(&["huge.log", "one.log"], 1, "the request first")
        .await;
    wait_until_shown(&mut ui, &one, &[]).await;
    ui.close();
}

#[gpui_kit::test(iterations = 10)]
async fn ac16_several_requests_keep_their_order(cx: &mut TestAppContext) {
    let (dir, paths) = log_files(4);
    let large = write_file(&dir, "large.log", &numbered("large", 300_000));
    init_unwatched(cx);
    let mut ui = window_on(Mode::Split, &paths[0], &[], cx).await;
    take(&[&large, &paths[3]], cx);
    take(&[&paths[2]], cx);
    take(&[&paths[1]], cx);
    let titles = ["a.log", "large.log", "d.log", "c.log", "b.log"];
    ui.assert_gets_tabs(&titles, 4, "three requests").await;
    ui.close();
}

#[gpui_kit::test(iterations = 10)]
async fn ac16_two_requests_with_one_file(cx: &mut TestAppContext) {
    let (dir, paths) = log_files(2);
    let link = dir.path().join("link.log");
    symlink(&paths[1], &link).expect("make a link");
    init_unwatched(cx);
    for second in [&paths[1], &link] {
        let when = format!("b.log and {second:?}");
        let mut ui = window_on(Mode::Split, &paths[0], &[], cx).await;
        take(&[&paths[1]], cx);
        take(&[second], cx);
        ui.assert_gets_tabs(&["a.log", "b.log"], 1, &when).await;
        ui.close();

        let mut ui = window(Mode::Split, Options::default(), cx).await;
        in_one_update(&ui, &paths[1], second, false);
        ui.assert_gets_tabs(&["b.log"], 0, &format!("{when}, open_in_tab"))
            .await;
        ui.close();
    }
}

#[gpui_kit::test(iterations = 10)]
async fn ac16_after_the_files_of_a_start(cx: &mut TestAppContext) {
    let huge = huge_file();
    let (dir, paths) = log_files(1);
    let one = one_line(&dir);
    init_unwatched(cx);
    let opened = cx.update(|cx| app::open(files(&[&huge.path, &paths[0]]), cx));
    take(&[&one, &huge.path, &one], cx);
    let (window, main) = opened.await.expect("the window did not open");
    let mut ui = Ui {
        cx: cx.clone(),
        window,
        main,
    };
    ui.assert_gets_tabs(&["huge.log", "a.log", "one.log"], 2, "a start with two")
        .await;
    ui.close();
}

/// A session of `a b c` with `c` in front, `a` with 20,000 lines and `b` with
/// a chip and marks. The request for `asked`, by their places in `a b c d`,
/// comes in the update that follows `app::open`, or in the one after the
/// window is there. The tab `front` is in front then.
async fn assert_asked_while_returning(
    asked: &[usize],
    front: usize,
    has_window: bool,
    cx: &mut TestAppContext,
) {
    let when = format!("{asked:?}, has a window: {has_window}");
    let (dir, mut paths) = log_files(4);
    paths[0] = write_file(&dir, "a.log", &numbered("a", 20_000));
    let hit = Chip::include("b 1");
    let second = TabSession {
        chips: vec![chip(&hit, 0)],
        marks: vec![(3, 5)],
        top: 301,
        ..tab(&paths[1])
    };
    let tabs = vec![tab(&paths[0]), second, tab(&paths[2])];
    let kept = Kept::with(&session(2, tabs));
    let count = if asked.contains(&3) { 4 } else { 3 };
    let asked: Vec<&PathBuf> = asked.iter().map(|&n| &paths[n]).collect();

    let mut later = cx.new_app();
    init_kept(&kept.path, &mut later);
    let opened = later.update(|cx| app::open(Options::default(), cx));
    if !has_window {
        take(&asked, &later);
    }
    let (window, main) = opened.await.expect("the window did not open");
    if has_window {
        take(&asked, &later);
    }
    let mut ui = Ui {
        cx: later,
        window,
        main,
    };

    let hits = on(&[hit]);
    let chips = if front == 1 { &hits[..] } else { &[] };
    ui.wait_until_back(&paths[..count], front, chips, &when)
        .await;
    ui.assert_no_dialog(&when).await;
    let names = titles(&paths[..count]);
    let names: Vec<&str> = names.iter().map(String::as_str).collect();
    ui.assert_tabs(&names, front, &when);
    ui.show(1, &paths[1], &hits).await;
    ui.assert_marked(&[3, 4, 5], &when);
    ui.assert_top(Pane::Upper, 301, &when);
    end(ui);
}

#[gpui_kit::test(iterations = 2)]
async fn ac16_while_the_session_comes_back(cx: &mut TestAppContext) {
    for has_window in [false, true] {
        assert_asked_while_returning(&[3, 1], 1, has_window, cx).await;
        assert_asked_while_returning(&[1, 3], 3, has_window, cx).await;
        assert_asked_while_returning(&[1], 1, has_window, cx).await;
    }
}

// AC-21

/// Lets come what may once the last window is gone.
fn let_it_end(ui: &Ui) {
    for _ in 0..LATER {
        std::thread::sleep(std::time::Duration::from_millis(1));
        ui.cx.run_until_parked();
    }
    assert!(
        !ui.cx.windows().contains(&ui.window),
        "the window is still open"
    );
}

#[gpui_kit::test(iterations = 5)]
async fn ac21_in_the_update_that_closes_the_window(cx: &mut TestAppContext) {
    let huge = huge_file();
    let (_dir, paths) = log_files(2);
    init_unwatched(cx);
    let asked = [&huge.path, &paths[1]];
    for request_first in [false, true] {
        let mut ui = window_on(Mode::Split, &paths[0], &[], cx).await;
        let request = request(&asked);
        ui.cx
            .update_window(ui.window, |_, window, cx| {
                if request_first {
                    app::take(request, cx);
                    window.remove_window();
                } else {
                    window.remove_window();
                    app::take(request, cx);
                }
            })
            .expect("the window is open");
        let_it_end(&ui);
    }
}

#[gpui_kit::test(iterations = 5)]
async fn ac21_right_before_and_after_the_window_closes(cx: &mut TestAppContext) {
    let huge = huge_file();
    let (_dir, paths) = log_files(2);
    init_unwatched(cx);
    let asked = [&huge.path, &paths[1]];
    let mut ui = window_on(Mode::Split, &paths[0], &[], cx).await;
    // It is still being opened when the window closes.
    take(&asked, cx);
    ui.cx
        .update_window(ui.window, |_, window, _| window.remove_window())
        .expect("the window is open");
    take(&asked, cx);
    take_none(cx);
    let_it_end(&ui);
    take(&asked, cx);
    let_it_end(&ui);
}

#[gpui_kit::test(iterations = 5)]
async fn ac21_while_a_request_waits_for_a_dialog(cx: &mut TestAppContext) {
    let (_dir, paths) = log_files(2);
    init_unwatched(cx);
    let mut ui = window_on(Mode::Split, &paths[0], &[], cx).await;
    ui.press("secondary-l");
    ui.settle();
    take(&[&paths[1]], cx);
    ui.idle(LATER).await;
    ui.cx
        .update_window(ui.window, |_, window, _| window.remove_window())
        .expect("the window is open");
    let_it_end(&ui);
}
