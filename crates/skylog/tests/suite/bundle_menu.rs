//! The menu of the app is named as the bundle. Spec M8-2, AC-13. Linux has no
//! such menu, and its item in `File`: spec M9-2, AC-1.

use std::time::Duration;

use gpui_kit::{Action, TestAppContext};
use skylog::app;
use skylog_core::instance::{Claim, claim};

use crate::chip_ui::table;
use crate::files::{GUARD, temp_dir};
use crate::filter_ui::{Ui, menu_item, menu_names};
use crate::instance_ui::no_files;
use crate::scan_ui::Mode;
use crate::split_ui::{Split as _, menu_items};

/// The menu with the item that quits, and that item.
#[cfg(not(target_os = "linux"))]
const MENU: &str = "Skylog";
#[cfg(not(target_os = "linux"))]
const QUIT: &str = "Quit Skylog";
#[cfg(target_os = "linux")]
const MENU: &str = "File";
#[cfg(target_os = "linux")]
const QUIT: &str = "Quit";

#[track_caller]
fn assert_menus(ui: &mut Ui, when: &str) {
    let expected = [
        #[cfg(not(target_os = "linux"))]
        (MENU, &[QUIT][..]),
        #[cfg(not(target_os = "linux"))]
        ("File", &["Open…", "Open in This Tab…", "Close Tab"]),
        #[cfg(target_os = "linux")]
        (MENU, &["Open…", "Open in This Tab…", "Close Tab", QUIT][..]),
        (
            "Edit",
            &["Copy", "Select All", "Find…", "Find Next", "Find Previous"],
        ),
        (
            "Filter",
            &["Add Filter", "Filter in Place", "Stop Filtering"],
        ),
        ("Go", &["Go to Line…", "Follow"]),
        (
            "Marks",
            &[
                "Toggle Mark",
                "Next Mark",
                "Previous Mark",
                "Clear All Marks",
            ],
        ),
        ("View", &["Highlighters…"]),
        ("Window", &["Show Next Tab", "Show Previous Tab"]),
    ];
    let names = ui.read(|_, cx| menu_names(cx));
    assert_eq!(names, expected.map(|(menu, _)| menu), "{when}");
    for (menu, items) in expected {
        let found = ui.read(|_, cx| menu_items(menu, cx));
        assert_eq!(found, items, "{when}: the menu {menu}");
    }
}

#[gpui_kit::test]
async fn m8_2_ac13_the_menus_and_their_items(cx: &mut TestAppContext) {
    let (_dir, mut ui) = table(Mode::Split, cx).await;
    assert_menus(&mut ui, "a new window");
    // The menus are set anew when what they show changes.
    ui.switch();
    assert_menus(&mut ui, "in place");

    let actions: [(&str, &str, &dyn Action); 8] = [
        (MENU, QUIT, &app::Quit),
        ("File", "Open…", &app::Open),
        ("Edit", "Find…", &app::Find),
        ("Filter", "Add Filter", &app::AddFilter),
        ("Go", "Go to Line…", &app::GoToLine),
        ("Marks", "Toggle Mark", &app::ToggleMark),
        ("View", "Highlighters…", &app::Highlighters),
        ("Window", "Show Next Tab", &app::NextTab),
    ];
    for (menu, item, expected) in actions {
        let action = ui.read(|_, cx| menu_item(menu, item, cx));
        assert!(
            action.partial_eq(expected),
            "{item} gives {}",
            action.name()
        );
    }
}

/// An app that quits takes no more requests of others.
#[gpui_kit::test]
async fn m8_2_ac13_the_item_quits(cx: &mut TestAppContext) {
    let (_dir, mut ui) = table(Mode::Split, cx).await;
    let folder = temp_dir();
    let Claim::First(listener) = claim(folder.path(), &no_files(), GUARD) else {
        panic!("another has the folder");
    };
    cx.update(|cx| app::take_requests(listener, cx));
    let claimed = claim(folder.path(), &no_files(), GUARD);
    assert!(matches!(claimed, Claim::Sent), "the app does not listen");

    ui.menu(MENU, QUIT);
    let claimed = claim(folder.path(), &no_files(), Duration::from_millis(200));
    assert!(matches!(claimed, Claim::Busy), "the app goes on");
}
