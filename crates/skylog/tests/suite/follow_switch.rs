//! Switching `Follow` on and off. Spec M5-3, AC-14 to AC-17.

use gpui_kit::{Bounds, Pixels, TestAppContext, test::TestWindowExt as _};
use skylog::{
    go_to_line,
    main_view::{STATUS_FOLLOW, STATUS_LEFT, STATUS_RIGHT},
};

use crate::filter_ui::{Chip, Ui, file, keep_drop, menu_item, text_field};
use crate::find_ui::Find as _;
use crate::follow_ui::{
    FOLLOW_KEY, Log, MODES, assert_at_ends, assert_follow, init, watched, window, window_on,
};
use crate::scan_ui::{Mode, empty, size_of};
use crate::split_ui::{Pane, Split as _, menu_checked, menu_items, wide};

/// Asserts that `Follow` is on, or off, also in the menu.
#[track_caller]
fn assert_switched(ui: &mut Ui, on: bool, when: &str) {
    assert_follow(ui, on, when);
    let checked = ui.read(|_, cx| menu_checked("Go", "Follow", cx));
    assert_eq!(checked, on, "{when}: the checkmark");
}

// AC-14

#[gpui_kit::test]
async fn ac14_the_menu_go(cx: &mut TestAppContext) {
    let log = Log::table();
    let mut ui = watched(Mode::Split, &log.path, &[], cx).await;
    let items = ui.read(|_, cx| menu_items("Go", cx));
    assert_eq!(items, ["Go to Line…", "Follow"]);
    assert_switched(&mut ui, false, "a new window");
}

#[gpui_kit::test]
async fn ac14_the_item_and_the_key_switch_it(cx: &mut TestAppContext) {
    let log = Log::new("keep.log", &keep_drop(1_000));
    let mut ui = watched(Mode::Split, &log.path, &[], cx).await;
    ui.menu("Go", "Follow");
    assert_switched(&mut ui, true, "the item");
    ui.menu("Go", "Follow");
    assert_switched(&mut ui, false, "the item again");
    ui.press(FOLLOW_KEY);
    assert_switched(&mut ui, true, "the key");
    ui.press(FOLLOW_KEY);
    assert_switched(&mut ui, false, "the key again");
    ui.press(FOLLOW_KEY);
    ui.menu("Go", "Follow");
    assert_switched(&mut ui, false, "the key, then the item");
}

#[gpui_kit::test]
async fn ac14_the_checkmark_stays_when_other_items_change(cx: &mut TestAppContext) {
    let log = Log::new("keep.log", &keep_drop(1_000));
    let mut ui = watched(Mode::Split, &log.path, &[], cx).await;
    ui.press(FOLLOW_KEY);
    ui.switch();
    assert_switched(&mut ui, true, "in place");
    assert!(ui.read(|_, cx| menu_checked("Filter", "Filter in Place", cx)));
    ui.press(FOLLOW_KEY);
    assert_switched(&mut ui, false, "off, in place");
    assert!(ui.read(|_, cx| menu_checked("Filter", "Filter in Place", cx)));
}

#[gpui_kit::test]
async fn ac14_it_is_off_in_a_new_window(cx: &mut TestAppContext) {
    let log = Log::table();
    let mut first = watched(Mode::Split, &log.path, &[], cx).await;
    first.press(FOLLOW_KEY);
    let mut second = window_on(Mode::Split, &log.path, &[], cx).await;
    assert_follow(&mut second, false, "the new window");
    assert_follow(&mut first, true, "the first window");
}

// AC-15

#[gpui_kit::test]
async fn ac15_the_keys_stay_where_they_are(cx: &mut TestAppContext) {
    let log = Log::new("keep.log", &keep_drop(1_000));
    let chips = [Chip::include("keep")];
    let mut ui = watched(Mode::Split, &log.path, &chips, cx).await;
    for (pane, key) in [
        (Pane::Upper, "secondary-alt-up"),
        (Pane::Lower, "secondary-alt-down"),
    ] {
        ui.press(key);
        for on in [true, false] {
            assert!(ui.focused(pane), "the {pane:?} pane, before");
            ui.press(FOLLOW_KEY);
            assert_switched(&mut ui, on, &format!("in the {pane:?} pane"));
            assert!(ui.focused(pane), "the {pane:?} pane lost the keys");
        }
    }

    ui.focus_field();
    ui.type_text("half typed");
    for on in [true, false] {
        ui.press(FOLLOW_KEY);
        assert_switched(&mut ui, on, "in the filter field");
        assert!(ui.field_focused(), "the filter field lost the keys");
        assert_eq!(ui.field(), "half typed");
    }

    ui.open_find();
    ui.paste_find("zebra");
    for on in [true, false] {
        ui.press(FOLLOW_KEY);
        assert_switched(&mut ui, on, "in the find field");
        assert!(ui.find_focused(), "the find field lost the keys");
        assert_eq!(ui.find_text(), "zebra");
    }
}

/// Runs the item, whatever it shows.
fn run_item(ui: &mut Ui) {
    let action = ui.cx.update(|cx| menu_item("Go", "Follow", cx));
    ui.act(|window, cx| window.dispatch_action(action, cx));
    ui.settle();
}

#[gpui_kit::test]
async fn ac15_nothing_without_a_log(cx: &mut TestAppContext) {
    let mut ui = empty(cx).await;
    ui.press(FOLLOW_KEY);
    assert_switched(&mut ui, false, "the key");
    run_item(&mut ui);
    assert_switched(&mut ui, false, "the item");
}

#[gpui_kit::test]
async fn ac15_nothing_while_go_to_line_is_open(cx: &mut TestAppContext) {
    let log = Log::new("keep.log", &keep_drop(1_000));
    let mut ui = watched(Mode::Split, &log.path, &[], cx).await;
    for before in [false, true] {
        if before {
            ui.press(FOLLOW_KEY);
        }
        ui.press("secondary-l");
        ui.settle();
        ui.type_text("12");
        for way in ["key", "item"] {
            if way == "key" {
                ui.press(FOLLOW_KEY);
            } else {
                run_item(&mut ui);
            }
            assert_switched(&mut ui, before, way);
            assert_eq!(ui.dialogs(), 1, "{way}: the dialog");
            let field = ui.read(|window, _| text_field(window, go_to_line::FIELD));
            assert_eq!(field, Some(("12".to_string(), true)), "{way}: the field");
        }
        ui.press("escape");
        ui.settle();
    }
}

#[gpui_kit::test]
async fn ac15_nothing_while_an_alert_is_open(cx: &mut TestAppContext) {
    let log = Log::table();
    let mut ui = watched(Mode::Split, &log.path, &[], cx).await;
    ui.choose(&log.beside("no such file.log"));
    ui.wait_for_alert().await;
    ui.press(FOLLOW_KEY);
    run_item(&mut ui);
    assert_switched(&mut ui, false, "while the alert is open");
    assert!(ui.alert().is_some(), "the alert went");
}

// AC-16

#[gpui_kit::test]
async fn ac16_following_is_between_the_two_texts(cx: &mut TestAppContext) {
    init(cx);
    for mode in MODES {
        let log = Log::table();
        let mut ui = window(mode, file(&log.path), cx).await;
        ui.wait_until_indexed("6 lines", &log.path).await;
        assert_follow(&mut ui, false, "before");
        ui.press(FOLLOW_KEY);
        assert_follow(&mut ui, true, "on");
        assert!(ui.shows("Following"), "{mode:?}: not visible");
        let [left, middle, right]: [Bounds<Pixels>; 3] = ui.read(|window, _| {
            [STATUS_LEFT, STATUS_FOLLOW, STATUS_RIGHT].map(|id| window.find(id).bounds())
        });
        assert!(
            left.right() <= middle.left() && middle.right() <= right.left(),
            "{mode:?}: {middle:?} is not between {left:?} and {right:?}"
        );
        assert_eq!(
            ui.status(),
            ("6 lines".to_string(), size_of(&log.path)),
            "{mode:?}: the other texts"
        );
        ui.press(FOLLOW_KEY);
        assert_follow(&mut ui, false, "off");
    }
}

// AC-17

#[gpui_kit::test]
async fn ac17_every_pane_goes_to_its_end(cx: &mut TestAppContext) {
    init(cx);
    let chips = [Chip::include("keep")];
    for mode in MODES {
        let log = Log::new("wide.log", &wide(1_000));
        let mut ui = window_on(mode, &log.path, &chips, cx).await;
        if mode == Mode::Split {
            ui.scroll_in(Pane::Lower, 60, 3.0);
            ui.scroll_column_in(Pane::Lower, 10);
            let number = ui.numbers_in(Pane::Lower)[4];
            ui.double_click_in(Pane::Lower, number, 20);
            ui.scroll_in(Pane::Lower, 30, 3.0);
        } else {
            let number = ui.numbers_in(Pane::Upper)[4];
            ui.double_click_in(Pane::Upper, number, 20);
        }
        ui.scroll_in(Pane::Upper, 100, 5.0);
        ui.scroll_column_in(Pane::Upper, 20);
        let before = ui.states();
        assert!(
            before
                .iter()
                .all(|state| state.selection.is_some() && state.column.column > 0),
            "{mode:?}: nothing to keep: {before:?}"
        );
        ui.press(FOLLOW_KEY);
        assert_follow(&mut ui, true, "on");
        assert_at_ends(&mut ui, &format!("{mode:?}"));
        for (now, before) in ui.states().iter().zip(&before) {
            assert_ne!(now.position, before.position, "{mode:?}");
            assert_eq!(now.column, before.column, "{mode:?}: sideways");
            assert_eq!(now.selection, before.selection, "{mode:?}: the selection");
        }
        // Switching it off moves nothing.
        let states = ui.states();
        ui.press(FOLLOW_KEY);
        ui.assert_states_stay(&states, "switched off").await;
    }
}
