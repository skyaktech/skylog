//! A start with several files, in an app that keeps no session. Spec M7-3,
//! AC-5 to AC-7 and AC-10.

use std::{os::unix::fs::symlink, path::Path};

use gpui_kit::TestAppContext;
use skylog::main_view::TAB_BAR;

use crate::files::huge_file;
use crate::find_ui::Find as _;
use crate::follow_ui::wait_until_shown;
use crate::outside_ui::{
    FOLDER, MISSING, Outside as _, assert_lines, files, folder, missing, one_line, start_files,
};
use crate::session_ui::Sessions as _;
use crate::split_ui::{Pane, Split as _};
use crate::tabs_ui::{OPEN_KEY, Tabs as _, log_files};

// AC-5

#[gpui_kit::test(iterations = 5)]
async fn ac5_a_tab_for_each_file_in_the_order_given(cx: &mut TestAppContext) {
    let (_dir, paths) = log_files(3);
    // Not by name.
    let given = [&paths[2], &paths[0], &paths[1]];
    let mut ui = start_files(&given, cx).await;
    ui.assert_gets_tabs(&["c.log", "a.log", "b.log"], 2, "three files")
        .await;
    for (n, path) in given.into_iter().enumerate().rev() {
        ui.show(n, path, &[]).await;
        ui.assert_clean(&format!("tab {n}"));
    }
}

#[gpui_kit::test(iterations = 5)]
async fn ac5_the_huge_file_first(cx: &mut TestAppContext) {
    let huge = huge_file();
    let (dir, _) = log_files(1);
    let one = one_line(&dir);
    let mut ui = start_files(&[&huge.path, &one], cx).await;
    ui.assert_gets_tabs(&["huge.log", "one.log"], 1, "the example")
        .await;
    wait_until_shown(&mut ui, &one, &[]).await;
    ui.close();
}

/// `args::parse` never gives these, but `app::open` takes them.
#[gpui_kit::test]
async fn ac5_a_list_of_one_file_and_of_none(cx: &mut TestAppContext) {
    let (_dir, paths) = log_files(1);
    let mut ui = start_files(&paths, cx).await;
    ui.assert_gets_tabs(&["a.log"], 0, "one file").await;
    wait_until_shown(&mut ui, &paths[0], &[]).await;

    let mut ui = crate::session_ui::open(files::<&Path>(&[]), cx).await;
    ui.assert_no_dialog("no file").await;
    ui.assert_tabs(&["skylog"], 0, "no file");
    assert!(ui.log().is_none(), "a log without a file");
    ui.choose_with(OPEN_KEY, &[&paths[0]]);
    ui.assert_gets_tabs(&["a.log"], 0, "a file after that")
        .await;
}

// AC-6

#[gpui_kit::test]
async fn ac6_a_file_that_is_given_twice_gets_one_tab(cx: &mut TestAppContext) {
    let (_dir, paths) = log_files(2);
    let (a, b) = (&paths[0], &paths[1]);
    let mut ui = start_files(&[a, b, a], cx).await;
    ui.assert_gets_tabs(&["a.log", "b.log"], 0, "a b a").await;
    wait_until_shown(&mut ui, a, &[]).await;
    ui.show(1, b, &[]).await;
    ui.close();

    let mut ui = crate::session_ui::open(files(&[a, a]), cx).await;
    ui.assert_gets_tabs(&["a.log"], 0, "a a").await;
    wait_until_shown(&mut ui, a, &[]).await;
}

#[gpui_kit::test]
async fn ac6_another_path_to_the_same_file(cx: &mut TestAppContext) {
    let (dir, paths) = log_files(2);
    let (a, b) = (&paths[0], &paths[1]);
    let link = dir.path().join("link.log");
    symlink(a, &link).expect("make a link");
    let mut ui = start_files(&[a, &link, b], cx).await;
    ui.assert_gets_tabs(&["a.log", "b.log"], 1, "a link b")
        .await;
    wait_until_shown(&mut ui, b, &[]).await;
    ui.close();

    // The link is the last one given.
    let mut ui = crate::session_ui::open(files(&[a, b, &link]), cx).await;
    ui.assert_gets_tabs(&["a.log", "b.log"], 0, "a b link")
        .await;
    wait_until_shown(&mut ui, a, &[]).await;
}

// AC-7

#[gpui_kit::test]
async fn ac7_one_file_cannot_be_opened(cx: &mut TestAppContext) {
    let (dir, paths) = log_files(2);
    let (gone, logs) = (missing(&dir, "missing.log"), folder(&dir, "logs"));
    let (a, b) = (&paths[0], &paths[1]);

    let mut ui = start_files(&[a, &gone, b], cx).await;
    let when = "the second of three is not there";
    let (title, text) = ui.only_dialog(when).await;
    assert_eq!((&*title, &*text), ("Cannot open missing.log", MISSING));
    ui.assert_gets_tabs(&["a.log", "b.log"], 1, when).await;
    wait_until_shown(&mut ui, b, &[]).await;
    ui.close();

    let mut ui = crate::session_ui::open(files(&[a, b, &logs]), cx).await;
    let when = "the last of three is a folder";
    let (title, text) = ui.only_dialog(when).await;
    assert_eq!((&*title, &*text), ("Cannot open logs", FOLDER));
    ui.assert_gets_tabs(&["a.log", "b.log"], 1, when).await;
    wait_until_shown(&mut ui, b, &[]).await;
}

#[gpui_kit::test]
async fn ac7_several_files_cannot_be_opened(cx: &mut TestAppContext) {
    let (dir, paths) = log_files(1);
    let (gone, logs) = (missing(&dir, "missing.log"), folder(&dir, "logs"));
    let mut ui = start_files(&[&gone, &paths[0], &logs], cx).await;
    let (title, text) = ui.only_dialog("two of three").await;
    assert_eq!(title, "Cannot open 2 files");
    assert_lines(&text, &[(&gone, MISSING), (&logs, FOLDER)]);
    ui.assert_gets_tabs(&["a.log"], 0, "two of three").await;
    wait_until_shown(&mut ui, &paths[0], &[]).await;
}

#[gpui_kit::test]
async fn ac7_ac10_no_file_can_be_opened(cx: &mut TestAppContext) {
    let (dir, paths) = log_files(1);
    let gone = ["x.log", "y.log", "z.log"].map(|name| missing(&dir, name));
    let mut ui = start_files(&gone, cx).await;
    let (title, text) = ui.only_dialog("all three").await;
    assert_eq!(title, "Cannot open 3 files");
    assert_lines(
        &text,
        &gone.each_ref().map(|path| (path.as_path(), MISSING)),
    );
    ui.assert_tabs(&["skylog"], 0, "all three");
    assert!(ui.log().is_none(), "a log is shown");
    assert!(!ui.has(TAB_BAR), "a bar of tabs");

    // The window has the keys.
    ui.press(OPEN_KEY);
    assert!(ui.is_asking(), "Cmd-O does not ask for files");
    ui.answer(&[&paths[0]]);
    ui.assert_gets_tabs(&["a.log"], 0, "a file after that")
        .await;
}

// AC-10

#[gpui_kit::test]
async fn ac10_the_keys_are_in_the_upper_pane(cx: &mut TestAppContext) {
    let (_dir, paths) = log_files(3);
    let mut ui = start_files(&paths, cx).await;
    ui.wait_for_tabs(&["a.log", "b.log", "c.log"], 2).await;
    wait_until_shown(&mut ui, &paths[2], &[]).await;
    // No click.
    ui.press("down");
    assert_eq!(ui.position(), (1, 0.0), "the key `down`");
    assert!(ui.focused(Pane::Upper), "the keys are elsewhere");
    ui.long_rest().await;
    assert!(ui.focused(Pane::Upper), "the keys are elsewhere, later");
}

#[gpui_kit::test]
async fn ac10_the_keys_after_the_dialog(cx: &mut TestAppContext) {
    let (dir, paths) = log_files(2);
    let gone = missing(&dir, "missing.log");
    let mut ui = start_files(&[&paths[0], &gone, &paths[1]], cx).await;
    ui.only_dialog("one is missing").await;
    wait_until_shown(&mut ui, &paths[1], &[]).await;
    ui.wait_until("the keys", true, |ui| ui.focused(Pane::Upper))
        .await;
    ui.press("down");
    assert_eq!(ui.position(), (1, 0.0), "the key `down`");
}
