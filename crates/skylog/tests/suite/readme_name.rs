//! The name of the app, where a window shows it. Spec M8-4, AC-1 and AC-2.

use gpui_kit::TestAppContext;
use skylog::args::Options;

use crate::{
    files::{temp_dir, write_file},
    filter_ui::generated,
    follow_ui::{init_unwatched, window},
    scan_ui::Mode,
    tabs_ui::{OPEN_KEY, Tabs as _},
};

// AC-1

#[gpui_kit::test]
async fn m8_4_ac1_a_window_without_a_file_and_its_empty_tab(cx: &mut TestAppContext) {
    init_unwatched(cx);
    let mut ui = window(Mode::Split, Options::default(), cx).await;
    assert_eq!(ui.title(), "Skylog");
    assert_eq!(ui.tab_titles(), ["Skylog"]);
}

#[gpui_kit::test]
async fn m8_4_ac1_a_generated_log(cx: &mut TestAppContext) {
    init_unwatched(cx);
    let mut ui = window(Mode::Split, generated(7), cx).await;
    ui.wait_for_status("7 lines").await;
    assert_eq!(ui.title(), "Skylog: 7 generated lines");
}

// AC-2

#[gpui_kit::test]
async fn m8_4_ac2_the_dialog_for_utf16(cx: &mut TestAppContext) {
    let dir = temp_dir();
    let path = write_file(&dir, "utf16.log", b"\xFF\xFEa\x00\n\x00");
    init_unwatched(cx);
    let mut ui = window(Mode::Split, Options::default(), cx).await;
    ui.choose_with(OPEN_KEY, &[&path]);
    let (_, text) = ui.wait_for_alert().await;
    assert_eq!(text, "It is UTF-16, which Skylog cannot read yet.");
}
