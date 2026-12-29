//! The smallest window, the dialog where the desktop has none to choose files,
//! and F6. Spec M9-2, AC-2, AC-11, AC-12 and AC-17.

#[cfg(target_os = "macos")]
use gpui_kit::{ElementId, test::TestQueryExt as _};
use gpui_kit::{Role, TestAppContext, test::TestWindowExt as _};
use skylog::{app, args::Options};
use skylog_core::session::{Session, WindowPlace};

use crate::chip_ui::press_in;
use crate::filter_ui::Ui;
use crate::follow_ui::{init_unwatched, window};
use crate::scan_ui::Mode;
use crate::session_ui::{Kept, Sessions as _, session, start, tab};
use crate::split_ui::{Pane, Split as _, kept};
use crate::tabs_ui::{OPEN_KEY, Tabs as _, log_files, tabs};

// AC-2

#[cfg(target_os = "macos")]
#[gpui_kit::test]
async fn m9_2_ac2_no_row_on_macos(cx: &mut TestAppContext) {
    let id = ElementId::from("app-menu-bar");
    for count in [1, 3] {
        let (_dir, _, mut ui) = tabs(count, cx).await;
        let elements = ui.read(|window, _| window.elements());
        assert!(!elements.is_empty());
        for element in elements {
            assert!(!element.path().contains(&id), "{element:?}");
        }
        ui.close();
    }
}

// AC-11

const LEAST: (f32, f32) = if cfg!(target_os = "linux") {
    (480., 354.)
} else {
    (480., 320.)
};

#[test]
fn m9_2_ac11_the_smallest_size() {
    assert_eq!((app::MIN_WINDOW_WIDTH, app::MIN_WINDOW_HEIGHT), LEAST);
}

/// A window of a session that was smaller, as that of a skylog before the row.
#[gpui_kit::test]
async fn m9_2_ac11_a_smaller_window_comes_back_with_the_smallest_size(cx: &mut TestAppContext) {
    let (_dir, paths) = log_files(1);
    let kept = Kept::with(&Session {
        window: Some(WindowPlace {
            x: 100.,
            y: 100.,
            width: 480.,
            height: 320.,
        }),
        ..session(0, vec![tab(&paths[0])])
    });
    let mut ui = start(&kept.path, cx).await;
    let place = ui.place();
    assert_eq!((place.width, place.height), LEAST);
    assert_eq!((place.x, place.y), (100., 100.), "its place");
}

// AC-12

const NO_DIALOG: (&str, &str) = (
    "No file dialog",
    "This desktop gave Skylog no dialog to choose files. It comes from xdg-desktop-portal. \
     Without it, drop the files on the window, or name them when you start skylog.",
);

fn fail_file_dialog(ui: &mut Ui) {
    let main = ui.main.clone();
    ui.act(|window, cx| main.update(cx, |main, cx| main.file_dialog_failed(window, cx)));
}

#[track_caller]
fn assert_tells_and_asks_again(ui: &mut Ui, titles: &[String]) {
    let (title, text) = ui.alert().expect("a dialog");
    assert_eq!((title.as_str(), text.as_str()), NO_DIALOG);
    let ok = ui.read(|window, _| window.within("dialog").find("ok"));
    assert_eq!((ok.role(), ok.label()), (Some(Role::Button), Some("OK")));
    assert_eq!(ui.tab_titles(), titles, "the tabs");
    assert!(!ui.is_asking(), "it asks for files at once");

    ui.act(|window, cx| window.within("dialog").click("ok", cx));
}

#[gpui_kit::test]
async fn m9_2_ac12_without_a_file_dialog_the_window_tells_why(cx: &mut TestAppContext) {
    init_unwatched(cx);
    let empty = window(Mode::Split, Options::default(), cx).await;
    let (_dir, _, with_tabs) = crate::tabs_ui::window_with_tabs(2, cx).await;
    for mut ui in [empty, with_tabs] {
        let titles = ui.tab_titles();
        fail_file_dialog(&mut ui);
        ui.wait_for_alert().await;
        assert_tells_and_asks_again(&mut ui, &titles);
        ui.wait(|window, _| crate::tabs_ui::alerts(window) == 0)
            .await;
        ui.press(OPEN_KEY);
        assert!(ui.is_asking(), "after OK it does not ask for files");
        ui.answer(&[]);
        assert_eq!(ui.tab_titles(), titles, "the tabs at the end");
        ui.close();
    }
}

#[gpui_kit::test]
async fn m9_2_ac12_a_dialog_closed_without_a_choice_shows_nothing(cx: &mut TestAppContext) {
    let (_dir, _, mut ui) = tabs(1, cx).await;
    ui.choose_with(OPEN_KEY, &[]);
    ui.assert_no_dialog("closed without a choice").await;
    ui.assert_tabs(&["a.log"], 0, "closed without a choice");
}

// AC-17

#[cfg(target_os = "linux")]
#[gpui_kit::test]
async fn m9_2_ac17_f6_moves_the_keys_to_the_other_pane(cx: &mut TestAppContext) {
    let (_dir, mut ui) = kept(1_000, cx).await;
    ui.wait_until_scanned().await;
    press_in(&mut ui, Pane::Upper);
    for pane in [Pane::Lower, Pane::Upper, Pane::Lower, Pane::Upper] {
        let before = Pane::BOTH.map(|pane| ui.state(pane));
        ui.press("f6");
        ui.settle();
        assert!(ui.focused(pane), "{pane:?} has no keys");
        assert!(!ui.focused(pane.other()));
        assert_eq!(Pane::BOTH.map(|pane| ui.state(pane)), before);
        ui.press("down");
        assert_ne!(ui.state(pane), before[pane as usize], "{pane:?}: down");
    }
}

#[cfg(target_os = "linux")]
#[gpui_kit::test]
async fn m9_2_ac17_f6_does_nothing_with_one_pane(cx: &mut TestAppContext) {
    let (_dir, mut ui) = kept(1_000, cx).await;
    ui.wait_until_scanned().await;
    // In place, where the chip filters the only pane, and without a chip.
    for part in ["in place", "without a chip"] {
        match part {
            "in place" => ui.switch(),
            _ => {
                ui.switch();
                ui.remove_all();
            }
        }
        press_in(&mut ui, Pane::Upper);
        assert!(!ui.has_lower(), "{part}: a lower pane");
        let before = ui.whole();
        ui.press("f6");
        ui.settle();
        assert!(ui.focused(Pane::Upper), "{part}: the log lost the keys");
        assert_eq!(ui.whole(), before, "{part}");
    }
}

#[cfg(target_os = "macos")]
#[gpui_kit::test]
async fn m9_2_ac17_f6_does_nothing_on_macos(cx: &mut TestAppContext) {
    let (_dir, mut ui) = kept(1_000, cx).await;
    ui.wait_until_scanned().await;
    for pane in Pane::BOTH {
        press_in(&mut ui, pane);
        let before = ui.whole();
        ui.press("f6");
        ui.settle();
        assert!(ui.focused(pane), "{pane:?} lost the keys");
        assert_eq!(ui.whole(), before);
    }
}
