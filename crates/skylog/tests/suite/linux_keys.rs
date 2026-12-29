//! The keys of the app are on Cmd on macOS and on Ctrl on Linux. Spec M9-1,
//! AC-1 and AC-3. All other tests press them too, as `secondary-`.

use gpui_kit::TestAppContext;

use crate::find_ui::Find as _;
use crate::follow_ui::{Log, assert_follow, watched};
use crate::scan_ui::Mode;
use crate::split_ui::{Pane, Split as _};
use crate::tabs_ui::{Tabs as _, tabs};

/// The one that is not for the keys of the app here.
const OTHER: &str = if cfg!(target_os = "macos") {
    "ctrl"
} else {
    "cmd"
};

// AC-1

/// What a system makes of Shift with the keys `]` and `[`.
#[gpui_kit::test]
async fn m9_1_ac1_the_braces_go_to_the_next_and_the_previous_tab(cx: &mut TestAppContext) {
    let (_dir, _, mut ui) = tabs(3, cx).await;
    ui.go_to_tab(0);
    for (key, order) in [("secondary-}", [1, 2, 0]), ("secondary-{", [2, 1, 0])] {
        for n in order {
            ui.press(key);
            ui.assert_tabs(&["a.log", "b.log", "c.log"], n, key);
        }
    }
}

// AC-3

#[gpui_kit::test]
async fn m9_1_ac3_only_the_key_of_the_system_has_them(cx: &mut TestAppContext) {
    let log = Log::table();
    let mut ui = watched(Mode::Split, &log.path, &[], cx).await;
    assert!(ui.focused(Pane::Upper), "the log has no keys");

    for key in ["l", "f", "shift-f"] {
        let key = format!("{OTHER}-{key}");
        ui.press(&key);
        ui.settle();
        assert_eq!(ui.dialogs(), 0, "{key} shows Go to Line");
        assert!(!ui.bar_open(), "{key} shows the find bar");
        assert_follow(&mut ui, false, &key);
        assert!(ui.focused(Pane::Upper), "{key} takes the keys away");
    }

    ui.press("secondary-shift-f");
    assert_follow(&mut ui, true, "the key of Follow");
    ui.press("secondary-l");
    ui.settle();
    assert_eq!(ui.dialogs(), 1, "the key of Go to Line");
    ui.press("escape");
    ui.settle();
    assert_eq!(ui.dialogs(), 0, "Go to Line is closed");
    ui.press("secondary-f");
    ui.settle();
    assert!(ui.bar_open(), "the key of Find");
}
