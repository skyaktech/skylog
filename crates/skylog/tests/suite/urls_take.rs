//! What URLs do in a window: the tabs of their files, files that cannot be
//! opened, a dialog that is open, and URLs that name no file. Spec M8-1, AC-5
//! and AC-6.

use gpui_kit::{AppContext as _, TestAppContext};
use skylog::{app, args::Options, go_to_line};
use skylog_core::session::Session;

use crate::filter_ui::{Chip, Ui, text_field};
use crate::follow_ui::{init_unwatched, on, rest, wait_until_shown, window, window_on};
use crate::marks_ui::Marks as _;
use crate::outside_ui::{FOLDER, LATER, MISSING, Outside as _, dialogs, folder, missing};
use crate::scan_ui::Mode;
use crate::session_ui::{Kept, Sessions as _, assert_stays_empty, end, first_app, start};
use crate::split_ui::{Pane, Split as _};
use crate::tabs_ui::{Tabs as _, log_files, tabs};
use crate::urls_ui::{NAMES, NO_FILE, escaped_url, named_files, take_urls, url, urls};

// AC-5

#[gpui_kit::test]
async fn ac5_one_url_on_an_empty_window(cx: &mut TestAppContext) {
    let (_dir, paths) = log_files(1);
    init_unwatched(cx);
    let mut ui = window(Mode::Split, Options::default(), cx).await;
    take_urls(urls(&paths), cx);
    ui.assert_gets_tabs(&["a.log"], 0, "one URL").await;
    wait_until_shown(&mut ui, &paths[0], &[]).await;
    ui.assert_clean("one URL");
    assert!(ui.focused(Pane::Upper), "the keys");
}

#[gpui_kit::test]
async fn ac5_each_file_gets_a_clean_tab_at_the_end(cx: &mut TestAppContext) {
    let (dir, paths) = log_files(1);
    let named = named_files(&dir);
    init_unwatched(cx);
    let chips = [Chip::include("a"), Chip::exclude("7")];
    let mut ui = window_on(Mode::Split, &paths[0], &chips, cx).await;
    ui.mark_at(Pane::Upper, 5);
    rest(&mut ui).await;
    let before = ui.whole();
    take_urls(urls(&named), cx);
    let titles = ["a.log", NAMES[0], NAMES[1], NAMES[2]];
    ui.assert_gets_tabs(&titles, 3, "three URLs").await;
    for (n, path) in named.iter().enumerate().rev() {
        ui.show(n + 1, path, &[]).await;
        ui.assert_clean(&format!("tab {}", n + 1));
    }

    ui.show(0, &paths[0], &on(&chips)).await;
    let after = ui.whole();
    assert_eq!(after.chips, before.chips, "the chips of the first tab");
    assert_eq!(after.marks, before.marks, "its marks");
    assert_eq!(after.status, before.status, "its status");
}

#[gpui_kit::test]
async fn ac5_a_file_that_a_tab_has_brings_it_to_the_front(cx: &mut TestAppContext) {
    let (_dir, paths, mut ui) = tabs(3, cx).await;
    ui.go_to_tab(0);
    ui.scroll_to(300, 7.0);
    let before = ui.whole();
    for url in [url(&paths[0]), escaped_url(&paths[0])] {
        ui.go_to_tab(2);
        take_urls(vec![url.clone()], cx);
        ui.assert_gets_tabs(&["a.log", "b.log", "c.log"], 0, &url)
            .await;
        assert_eq!(ui.whole(), before, "{url}");
    }
}

#[gpui_kit::test]
async fn ac5_the_oldest_window_that_is_open_gets_them(cx: &mut TestAppContext) {
    let (_dir, paths) = log_files(4);
    init_unwatched(cx);
    let mut older = window_on(Mode::Split, &paths[0], &[], cx).await;
    let mut newer = window_on(Mode::Split, &paths[1], &[], cx).await;
    take_urls(urls(&paths[2..3]), cx);
    older
        .assert_gets_tabs(&["a.log", "c.log"], 1, "the oldest")
        .await;
    newer.assert_gets_tabs(&["b.log"], 0, "the other").await;

    older.close();
    take_urls(urls(&paths[3..]), cx);
    newer
        .assert_gets_tabs(&["b.log", "d.log"], 1, "the one left")
        .await;
}

#[gpui_kit::test]
async fn ac5_the_second_of_three_is_not_there(cx: &mut TestAppContext) {
    let (dir, paths) = log_files(3);
    let gone = missing(&dir, "not there.log");
    init_unwatched(cx);
    let mut ui = window_on(Mode::Split, &paths[0], &[], cx).await;
    take_urls(urls(&[&paths[1], &gone, &paths[2]]), cx);
    let when = "the second of three";
    let (title, text) = ui.only_dialog(when).await;
    assert_eq!((&*title, &*text), ("Cannot open not there.log", MISSING));
    ui.assert_gets_tabs(&["a.log", "b.log", "c.log"], 2, when)
        .await;
    wait_until_shown(&mut ui, &paths[2], &[]).await;
}

#[gpui_kit::test]
async fn ac5_a_folder_cannot_be_opened(cx: &mut TestAppContext) {
    let (dir, _, mut ui) = tabs(2, cx).await;
    let logs = folder(&dir, "logs");
    // macOS ends the URL of a folder with a `/`.
    for url in [url(&logs), format!("{}/", url(&logs))] {
        take_urls(vec![url.clone()], cx);
        let (title, text) = ui.only_dialog(&url).await;
        assert_eq!((&*title, &*text), ("Cannot open logs", FOLDER), "{url}");
        ui.assert_gets_tabs(&["a.log", "b.log"], 1, &url).await;
    }
}

#[gpui_kit::test]
async fn ac5_urls_wait_until_a_dialog_is_closed(cx: &mut TestAppContext) {
    let (_dir, paths) = log_files(4);
    init_unwatched(cx);
    let mut ui = window_on(Mode::Split, &paths[0], &[], cx).await;
    ui.press("secondary-l");
    ui.settle();
    ui.type_text("12");
    let look = |ui: &mut Ui| {
        let field = ui.read(|window, _| text_field(window, go_to_line::FIELD));
        let dialogs = ui.read(|window, _| dialogs(window));
        (dialogs, field, ui.tab_count(), ui.front_tab())
    };
    let before = look(&mut ui);
    let field = Some(("12".to_string(), true));
    assert_eq!(before, (1, field, 1, 0), "the dialog is not open");
    take_urls(urls(&[&paths[3], &paths[1]]), cx);
    take_urls(urls(&paths[2..3]), cx);
    for frame in 0..LATER {
        ui.idle(1).await;
        assert_eq!(look(&mut ui), before, "frame {frame}");
    }
    ui.press("escape");
    ui.assert_gets_tabs(&["a.log", "d.log", "b.log", "c.log"], 3, "closed")
        .await;
    assert_eq!(ui.read(|window, _| dialogs(window)), 0, "a dialog");
}

#[gpui_kit::test]
async fn ac5_the_tabs_are_in_the_session(cx: &mut TestAppContext) {
    let (_dir, paths) = log_files(3);
    let kept = Kept::new();
    let mut ui = first_app(&kept.path, &paths[..1], cx).await;
    take_urls(urls(&paths[1..]), cx);
    ui.wait_until_back(&paths, 2, &[], "two URLs").await;
    let told = |session: Session| {
        let paths: Vec<String> = session.tabs.into_iter().map(|tab| tab.path).collect();
        (session.front, paths)
    };
    let all = paths.iter().map(|path| path.to_str().unwrap().to_string());
    ui.assert_saves(&kept, (2, all.collect()), told, "two URLs")
        .await;
    end(ui);

    let mut ui = start(&kept.path, cx).await;
    ui.wait_until_back(&paths, 2, &[], "the next start").await;
}

#[gpui_kit::test(iterations = 5)]
async fn ac5_urls_while_the_window_closes(cx: &mut TestAppContext) {
    let (_dir, paths) = log_files(2);
    init_unwatched(cx);
    let asked = urls(&paths[1..]);
    for urls_first in [false, true] {
        let mut ui = window_on(Mode::Split, &paths[0], &[], cx).await;
        let asked = asked.clone();
        ui.cx
            .update_window(ui.window, |_, window, cx| {
                if urls_first {
                    app::take_urls(asked, cx);
                    window.remove_window();
                } else {
                    window.remove_window();
                    app::take_urls(asked, cx);
                }
            })
            .expect("the window is open");
        ui.cx.run_until_parked();
        assert!(!ui.is_window_open(), "the window is still open");
    }
    take_urls(asked, cx);
    cx.run_until_parked();
}

// AC-6

#[gpui_kit::test]
async fn ac6_the_others_get_their_tabs(cx: &mut TestAppContext) {
    let (_dir, paths) = log_files(2);
    init_unwatched(cx);
    let mut ui = window(Mode::Split, Options::default(), cx).await;
    take_urls(vec![url(&paths[1]), NO_FILE.into(), url(&paths[0])], cx);
    ui.assert_gets_tabs(&["b.log", "a.log"], 1, "one names no file")
        .await;
    ui.assert_no_dialog("one names no file").await;
}

#[gpui_kit::test]
async fn ac6_without_a_file_nothing_changes(cx: &mut TestAppContext) {
    let (_dir, _, mut ui) = tabs(3, cx).await;
    ui.go_to_tab(1);
    ui.scroll_to(100, 7.0);
    ui.add(&Chip::include("b 1"));
    ui.focus_field();
    ui.type_text("not yet a chip");
    rest(&mut ui).await;
    let before = ui.whole();
    assert_eq!(before.field.0, "not yet a chip", "the test needs a text");

    for urls in [vec![NO_FILE.to_string()], vec![]] {
        let when = format!("{urls:?}");
        take_urls(urls, cx);
        for frame in 0..LATER {
            ui.idle(1).await;
            assert!(ui.field_focused(), "{when}, frame {frame}: the keys");
            let tabs = (ui.tab_count(), ui.front_tab());
            assert_eq!(tabs, (3, 1), "{when}, frame {frame}");
        }
        ui.assert_tabs(&["a.log", "b.log", "c.log"], 1, &when);
        assert_eq!(ui.whole(), before, "{when}: the tab in front");
        ui.assert_no_dialog(&when).await;
    }
    ui.type_text("!");
    assert_eq!(ui.field(), "not yet a chip!", "the keys");
}

#[gpui_kit::test]
async fn ac6_an_empty_window_stays_empty(cx: &mut TestAppContext) {
    init_unwatched(cx);
    let mut ui = window(Mode::Split, Options::default(), cx).await;
    for urls in [vec![NO_FILE.to_string()], vec![]] {
        let when = format!("{urls:?}");
        take_urls(urls, cx);
        ui.assert_no_dialog(&when).await;
        assert_stays_empty(&mut ui, &when).await;
    }
}
