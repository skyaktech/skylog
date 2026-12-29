//! Which pane has the keys after a click on the status bar and after a
//! dialog, and that a dialog keeps them. Spec 23-2, AC-1 to AC-5, and spec
//! 23-3, AC-8.

use std::path::{Path, PathBuf};

use gpui_kit::{
    AppContext as _, Focusable as _, InputEvent as _, Modifiers, MouseButton, MouseDownEvent,
    MouseUpEvent, Role, TestAppContext, Window,
    test::{TestEventExt as _, TestQueryExt as _, TestWindowExt as _},
};
use skylog::{
    main_view::{STATUS_LEFT, STATUS_RIGHT},
    status,
};
use tempfile::TempDir;

use crate::chip_ui::press_in;
use crate::files::{numbered, temp_dir, write_file};
use crate::filter_ui::{Chip, Ui, cut, file};
use crate::scan_ui::empty;
use crate::split_ui::{Pane, Split as _, go_to_line_dialogs, kept, split, split_file};

/// Frames that are more than enough for a dialog to fade.
const FADE: usize = 500;

/// The ways to close a dialog that tells of an error.
#[derive(Clone, Copy, Debug)]
enum Close {
    Enter,
    Escape,
    Ok,
}

impl Close {
    const ALL: [Self; 3] = [Self::Enter, Self::Escape, Self::Ok];
}

fn has_alert(window: &Window) -> bool {
    window
        .find_all_by_role(Role::AlertDialog)
        .into_iter()
        .any(|dialog| dialog.label().is_some())
}

/// Closes the dialog in `way`, and waits until it is gone.
async fn close(ui: &mut Ui, way: Close) {
    match way {
        Close::Enter => ui.press("enter"),
        Close::Escape => ui.press("escape"),
        Close::Ok => ui.act(|window, cx| window.within("dialog").click("ok", cx)),
    }
    for _ in 0..FADE {
        if !ui.read(|window, _| has_alert(window)) {
            ui.settle();
            return;
        }
        ui.idle(1).await;
    }
    panic!("{way:?} did not close the dialog");
}

/// Waits until `pane` has the keys. They come back when the closed dialog has
/// faded.
async fn wait_for_keys(ui: &mut Ui, pane: Pane, when: &str) {
    for _ in 0..FADE {
        if ui.focused(pane) {
            return;
        }
        ui.idle(1).await;
    }
    panic!("{when}: the {pane:?} pane has no keys");
}

/// Asserts that Down and Page Down scroll `pane`, and only it.
#[track_caller]
fn assert_has_keys(ui: &mut Ui, pane: Pane, when: &str) {
    for key in ["down", "pagedown"] {
        let before = ui.position_in(pane);
        let other = ui.has_lower().then(|| ui.position_in(pane.other()));
        ui.press(key);
        assert!(
            ui.position_in(pane) > before,
            "{when}: {key} did not scroll the {pane:?} pane"
        );
        let now = ui.has_lower().then(|| ui.position_in(pane.other()));
        assert_eq!(now, other, "{when}: {key} scrolled the other pane");
    }
}

// The status bar

#[gpui_kit::test]
async fn ac1_a_click_on_the_status_bar_with_one_pane(cx: &mut TestAppContext) {
    let (_dir, mut ui) = split_file("one.log", &numbered("line", 1_000), 1_000, cx).await;
    ui.wait_for_log_focus().await;
    for text in [STATUS_LEFT, STATUS_RIGHT] {
        ui.click(text);
        ui.settle();
        assert_has_keys(&mut ui, Pane::Upper, text);
    }
}

#[gpui_kit::test]
async fn ac1_a_click_on_the_status_bar_from_each_pane(cx: &mut TestAppContext) {
    let (_dir, mut ui) = kept(1_000, cx).await;
    for pane in [Pane::Lower, Pane::Upper] {
        for text in [STATUS_LEFT, STATUS_RIGHT] {
            press_in(&mut ui, pane);
            ui.click(text);
            ui.settle();
            assert!(ui.focused(pane), "{text}: the {pane:?} pane lost the keys");
            assert_has_keys(&mut ui, pane, text);
        }
    }
}

/// Clicks `text` of the status bar and asserts that `pane`, which had the
/// keys, still has them before a frame is drawn: the next one could give
/// them back. `TestWindowExt::click` may draw one, so the events are sent
/// one by one.
#[track_caller]
fn assert_click_leaves_the_keys(ui: &mut Ui, pane: Pane, text: &'static str) {
    assert!(ui.focused(pane), "{text}: no keys before the click");
    let view = ui.pane(pane);
    let at = ui.read(|window, _| window.find(text).bounds().center());
    ui.act(|window, cx| window.pointer_move(at, None, cx));
    let (pressed, released) = ui
        .cx
        .update_window(ui.window, |_, window, cx| {
            let focus = view.read(cx).focus_handle(cx);
            let down = MouseDownEvent {
                button: MouseButton::Left,
                position: at,
                modifiers: Modifiers::default(),
                click_count: 1,
                first_mouse: false,
            };
            window.dispatch_event(down.to_platform_input(), cx);
            let pressed = focus.is_focused(window);
            let up = MouseUpEvent {
                button: MouseButton::Left,
                position: at,
                modifiers: Modifiers::default(),
                click_count: 1,
            };
            window.dispatch_event(up.to_platform_input(), cx);
            (pressed, focus.is_focused(window))
        })
        .expect("the window is open");
    assert!(
        pressed,
        "{text}: the press took them from the {pane:?} pane"
    );
    assert!(
        released,
        "{text}: the release took them from the {pane:?} pane"
    );
}

#[gpui_kit::test]
async fn spec_23_3_ac8_one_pane_keeps_the_keys_before_the_next_frame(cx: &mut TestAppContext) {
    let (_dir, mut ui) = split_file("one.log", &numbered("line", 1_000), 1_000, cx).await;
    ui.wait_for_log_focus().await;
    for text in [STATUS_LEFT, STATUS_RIGHT] {
        assert_click_leaves_the_keys(&mut ui, Pane::Upper, text);
    }
}

#[gpui_kit::test]
async fn spec_23_3_ac8_each_pane_keeps_the_keys_before_the_next_frame(cx: &mut TestAppContext) {
    let (_dir, mut ui) = kept(1_000, cx).await;
    for pane in [Pane::Lower, Pane::Upper] {
        for text in [STATUS_LEFT, STATUS_RIGHT] {
            press_in(&mut ui, pane);
            assert_click_leaves_the_keys(&mut ui, pane, text);
        }
    }
}

// A file shown behind the dialog

fn open_file(ui: &mut Ui, path: &Path) {
    let main = ui.main.clone();
    let path = path.to_owned();
    ui.act(|window, cx| main.update(cx, |main, cx| main.open_file(path, window, cx)));
}

/// A window without a log or with one, and a file to show.
async fn window(with_log: bool, cx: &mut TestAppContext) -> (TempDir, PathBuf, Ui) {
    let dir = temp_dir();
    let next = write_file(&dir, "next.log", &numbered("next", 500));
    let mut ui = if with_log {
        let first = write_file(&dir, "first.log", &numbered("first", 300));
        let mut ui = split(file(&first), cx).await;
        ui.wait_until_indexed("300 lines", &first).await;
        ui
    } else {
        empty(cx).await
    };
    ui.settle();
    (dir, next, ui)
}

/// Fails to open a file, and then shows `next` behind the dialog.
async fn show_behind_dialog(ui: &mut Ui, next: &Path) {
    open_file(ui, &next.with_file_name("missing.log"));
    let (title, _) = ui.wait_for_alert().await;
    assert_eq!(title, "Cannot open missing.log");
    let old = ui.log().map(|log| log.entity_id());
    open_file(ui, next);
    let main = ui.main.clone();
    ui.wait(move |_, cx| {
        main.read(cx)
            .log_view()
            .is_some_and(|log| Some(log.entity_id()) != old)
    })
    .await;
    ui.wait_until_indexed(&status::lines(500), next).await;
    ui.settle();
    assert!(
        ui.read(|window, _| has_alert(window)),
        "the dialog went when the file was shown"
    );
}

async fn assert_dialog_keeps_keys(with_log: bool, cx: &mut TestAppContext) {
    let (_dir, next, mut ui) = window(with_log, cx).await;
    show_behind_dialog(&mut ui, &next).await;
    for key in ["down", "pagedown"] {
        ui.press(key);
        ui.settle();
        assert_eq!(ui.position(), (0, 0.0), "{key} scrolled the log");
    }
    assert!(
        ui.read(|window, _| has_alert(window)),
        "the dialog went with Down or Page Down"
    );
}

#[gpui_kit::test]
async fn ac2_the_dialog_keeps_the_keys_with_a_log_before(cx: &mut TestAppContext) {
    assert_dialog_keeps_keys(true, cx).await;
}

#[gpui_kit::test]
async fn ac2_the_dialog_keeps_the_keys_without_a_log_before(cx: &mut TestAppContext) {
    assert_dialog_keeps_keys(false, cx).await;
}

#[gpui_kit::test]
async fn ac2_each_way_closes_the_dialog_with_a_log_before(cx: &mut TestAppContext) {
    let (_dir, next, mut ui) = window(true, cx).await;
    for way in Close::ALL {
        show_behind_dialog(&mut ui, &next).await;
        close(&mut ui, way).await;
    }
}

async fn assert_closes_without_a_log_before(way: Close, cx: &mut TestAppContext) {
    let (_dir, next, mut ui) = window(false, cx).await;
    show_behind_dialog(&mut ui, &next).await;
    close(&mut ui, way).await;
}

#[gpui_kit::test]
async fn ac2_enter_closes_the_dialog_without_a_log_before(cx: &mut TestAppContext) {
    assert_closes_without_a_log_before(Close::Enter, cx).await;
}

#[gpui_kit::test]
async fn ac2_escape_closes_the_dialog_without_a_log_before(cx: &mut TestAppContext) {
    assert_closes_without_a_log_before(Close::Escape, cx).await;
}

#[gpui_kit::test]
async fn ac2_ok_closes_the_dialog_without_a_log_before(cx: &mut TestAppContext) {
    assert_closes_without_a_log_before(Close::Ok, cx).await;
}

async fn assert_new_log_has_keys(with_log: bool, way: Close, cx: &mut TestAppContext) {
    let (_dir, next, mut ui) = window(with_log, cx).await;
    show_behind_dialog(&mut ui, &next).await;
    close(&mut ui, way).await;
    wait_for_keys(&mut ui, Pane::Upper, &format!("after {way:?}")).await;
    assert_eq!(ui.position(), (0, 0.0), "the new log is not at its start");
    assert_has_keys(&mut ui, Pane::Upper, &format!("after {way:?}"));
}

#[gpui_kit::test]
async fn ac3_after_enter_the_new_log_has_the_keys(cx: &mut TestAppContext) {
    assert_new_log_has_keys(true, Close::Enter, cx).await;
}

#[gpui_kit::test]
async fn ac3_after_escape_the_new_log_has_the_keys(cx: &mut TestAppContext) {
    assert_new_log_has_keys(true, Close::Escape, cx).await;
}

#[gpui_kit::test]
async fn ac3_after_ok_the_new_log_has_the_keys(cx: &mut TestAppContext) {
    assert_new_log_has_keys(true, Close::Ok, cx).await;
}

#[gpui_kit::test]
async fn ac3_after_enter_without_a_log_before(cx: &mut TestAppContext) {
    assert_new_log_has_keys(false, Close::Enter, cx).await;
}

#[gpui_kit::test]
async fn ac3_after_escape_without_a_log_before(cx: &mut TestAppContext) {
    assert_new_log_has_keys(false, Close::Escape, cx).await;
}

#[gpui_kit::test]
async fn ac3_after_ok_without_a_log_before(cx: &mut TestAppContext) {
    assert_new_log_has_keys(false, Close::Ok, cx).await;
}

// Back to the lower pane

#[gpui_kit::test]
async fn ac4_enter_in_go_to_line_gives_the_keys_back_to_the_lower_pane(cx: &mut TestAppContext) {
    let (_dir, mut ui) = kept(1_000, cx).await;
    // A line of both panes, and one of the upper pane only.
    for line in ["301", "500"] {
        press_in(&mut ui, Pane::Lower);
        ui.go_to(line);
        ui.wait(|window, _| go_to_line_dialogs(window) == 0).await;
        ui.settle();
        assert!(ui.focused(Pane::Lower), "line {line}: the keys");
        assert_has_keys(&mut ui, Pane::Lower, line);
    }
}

#[gpui_kit::test]
async fn ac5_after_cannot_copy_the_lower_pane_has_the_keys(cx: &mut TestAppContext) {
    // More than the 4 MiB read at a time, so that the lines after the first
    // screen are read only when copying.
    let bytes: Vec<u8> = (0..600_000)
        .flat_map(|index| format!("line {index:06}\n").into_bytes())
        .collect();
    let (dir, mut ui) = split_file("cut.log", &bytes, 600_000, cx).await;
    ui.add(&Chip::include("line"));
    ui.press("escape");
    ui.wait_for_lower_count(600_000).await;
    cut(&dir.path().join("cut.log"), 0);
    ui.press("secondary-alt-down");
    for way in Close::ALL {
        assert!(ui.focused(Pane::Lower), "before {way:?}");
        ui.press("secondary-a");
        ui.press("secondary-c");
        let (title, _) = ui.wait_for_alert().await;
        assert_eq!(title, "Cannot copy");
        close(&mut ui, way).await;
        wait_for_keys(&mut ui, Pane::Lower, &format!("after {way:?}")).await;
        assert_has_keys(&mut ui, Pane::Lower, &format!("after {way:?}"));
    }
}
