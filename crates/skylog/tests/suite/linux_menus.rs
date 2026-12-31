//! The menus on Linux, as the app has them and as a window draws them. Spec
//! M9-2, AC-1 and AC-3 to AC-5.

use gpui_kit::{Action, OwnedMenuItem, TestAppContext};
use skylog::{app, args::Options, log_view, main_view::STATUS_RIGHT};

use crate::chip_ui::{press_in, table};
use crate::filter_ui::{Ui, menu_item, menu_names};
use crate::find_ui::Find as _;
use crate::follow_ui::{FOLLOW_KEY, follows, init_unwatched, window};
use crate::linux_bar::{Bar as _, Item, TITLES};
use crate::outside_ui::Outside as _;
use crate::rules_ui::Rules as _;
use crate::scan_ui::{CONTINUE, Mode, STOP, Scans as _, endless};
use crate::split_ui::{Pane, Split as _, kept};
use crate::tabs_ui::{NEXT, OPEN, Tabs as _, WINDOW, tabs};

const SEPARATOR: &str = "---";
const IN_PLACE: &str = "Filter in Place";

/// The items of each menu, with the separator.
const ITEMS: [&[&str]; 7] = [
    &["Open…", "Open in This Tab…", "Close Tab", SEPARATOR, "Quit"],
    &["Copy", "Select All", "Find…", "Find Next", "Find Previous"],
    &["Add Filter", IN_PLACE, STOP],
    &["Go to Line…", "Follow"],
    &[
        "Toggle Mark",
        "Next Mark",
        "Previous Mark",
        "Clear All Marks",
    ],
    &["Highlighters…"],
    &["Show Next Tab", "Show Previous Tab"],
];

/// An item that is neither checked nor grey.
fn plain(name: &str) -> Item {
    Item {
        name: name.to_owned(),
        checked: false,
        grey: false,
    }
}

fn checked(name: &str, checked: bool) -> Item {
    Item {
        checked,
        ..plain(name)
    }
}

fn grey(name: &str) -> Item {
    Item {
        grey: true,
        ..plain(name)
    }
}

// AC-1

#[track_caller]
fn assert_menus(ui: &mut Ui, when: &str) {
    assert_eq!(ui.read(|_, cx| menu_names(cx)), TITLES, "{when}");
    let menus = ui.read(|_, cx| cx.get_menus()).expect("the app has menus");
    for (menu, expected) in menus.iter().zip(ITEMS) {
        let items = menu.items.iter().map(|item| match item {
            OwnedMenuItem::Action { name, .. } => name.as_str(),
            OwnedMenuItem::Separator => SEPARATOR,
            _ => "neither an action nor a separator",
        });
        let items: Vec<&str> = items.collect();
        assert_eq!(items, expected, "{when}: the menu {}", menu.name);
    }
}

#[gpui_kit::test]
async fn m9_2_ac1_seven_menus_and_their_items(cx: &mut TestAppContext) {
    let (_dir, mut ui) = table(Mode::Split, cx).await;
    assert_menus(&mut ui, "a new window");
    // The menus are set anew when what they show changes.
    ui.switch();
    assert_menus(&mut ui, "in place");
}

#[gpui_kit::test]
async fn m9_2_ac1_the_actions_of_the_items(cx: &mut TestAppContext) {
    let (_dir, mut ui) = table(Mode::Split, cx).await;
    let actions: [&[&dyn Action]; 7] = [
        &[&app::Open, &app::OpenInThisTab, &app::CloseTab, &app::Quit],
        &[
            &log_view::Copy,
            &log_view::SelectAll,
            &app::Find,
            &app::FindNext,
            &app::FindPrevious,
        ],
        &[&app::AddFilter, &app::FilterInPlace, &app::StopFiltering],
        &[&app::GoToLine, &app::Follow],
        &[
            &app::ToggleMark,
            &app::NextMark,
            &app::PreviousMark,
            &app::ClearMarks,
        ],
        &[&app::Highlighters],
        &[&app::NextTab, &app::PreviousTab],
    ];
    for ((menu, items), actions) in TITLES.into_iter().zip(ITEMS).zip(actions) {
        let items: Vec<_> = items.iter().filter(|item| **item != SEPARATOR).collect();
        assert_eq!(items.len(), actions.len(), "the test knows all of {menu}");
        for (item, expected) in items.into_iter().zip(actions) {
            let action = ui.read(|_, cx| menu_item(menu, item, cx));
            assert!(
                action.partial_eq(*expected),
                "{item} gives {}",
                action.name()
            );
        }
    }
}

#[gpui_kit::test]
async fn m9_2_ac1_quit_has_the_action_of_its_key(cx: &mut TestAppContext) {
    let (_dir, mut ui) = table(Mode::Split, cx).await;
    let keys: Vec<String> = ui.read(|window, cx| {
        let quit = menu_item("File", "Quit", cx);
        let bindings = window.bindings_for_action(quit.as_ref());
        let keystrokes = bindings.iter().flat_map(|binding| binding.keystrokes());
        let os = cx.platform_info().os;
        keystrokes.map(|key| key.inner().unparse(os)).collect()
    });
    assert_eq!(keys, ["ctrl-q"]);
}

// AC-3

/// Every menu as it is drawn, with a log that has no chip.
#[gpui_kit::test]
async fn m9_2_ac3_a_click_on_each_title_opens_its_menu(cx: &mut TestAppContext) {
    let (_dir, mut ui) = table(Mode::Split, cx).await;
    for (menu, expected) in TITLES.into_iter().zip(ITEMS) {
        let items = ui.open_menu(menu);
        let expected: Vec<Item> = expected
            .iter()
            .filter(|name| **name != SEPARATOR)
            .map(|name| {
                if *name == STOP {
                    grey(name)
                } else {
                    plain(name)
                }
            })
            .collect();
        assert_eq!(items, expected, "the menu {menu}");
        ui.press("escape");
    }
}

#[gpui_kit::test]
async fn m9_2_ac3_open_asks_for_files(cx: &mut TestAppContext) {
    init_unwatched(cx);
    let mut ui = window(Mode::Split, Options::default(), cx).await;
    assert!(!ui.is_asking());
    ui.choose_item("File", OPEN);
    assert!(ui.is_asking(), "no file dialog");
    let choice = ui.answer(&[]);
    assert!(choice.several, "it asks for one file: {choice:?}");
}

#[gpui_kit::test]
async fn m9_2_ac3_go_to_line_shows_its_dialog(cx: &mut TestAppContext) {
    let (_dir, mut ui) = table(Mode::Split, cx).await;
    ui.choose_item("Go", "Go to Line…");
    assert_eq!(ui.dialogs(), 1, "the dialogs");
    // Its field has the keys.
    ui.go_to("3");
    assert_eq!(ui.dialogs(), 0, "the dialogs after Enter");
    let selection = ui.selection().expect("the line is selected");
    assert_eq!(selection.start.line, 2);
}

#[gpui_kit::test]
async fn m9_2_ac3_follow_goes_on_and_off(cx: &mut TestAppContext) {
    let (_dir, mut ui) = table(Mode::Split, cx).await;
    for on in [true, false] {
        ui.choose_item("Go", "Follow");
        assert_eq!(follows(&mut ui), on);
    }
}

#[gpui_kit::test]
async fn m9_2_ac3_add_filter_puts_the_keys_into_the_field(cx: &mut TestAppContext) {
    let (_dir, mut ui) = table(Mode::Split, cx).await;
    assert!(ui.focused(Pane::Upper), "the log has no keys");
    ui.choose_item("Filter", "Add Filter");
    assert!(ui.field_focused(), "the field has no keys");
    ui.type_text("disk");
    assert_eq!(ui.field(), "disk");
}

#[gpui_kit::test]
async fn m9_2_ac3_copy_and_select_all_act_on_the_field_that_has_the_keys(cx: &mut TestAppContext) {
    let (_dir, mut ui) = table(Mode::Split, cx).await;
    ui.focus_field();
    ui.type_text("disk");
    ui.choose_item("Edit", "Select All");
    ui.set_clipboard("before");
    ui.choose_item("Edit", "Copy");
    let copied = ui.cx.read_from_clipboard().and_then(|item| item.text());
    assert_eq!(copied.as_deref(), Some("disk"), "after Copy");
    // The keys are in the field, and all of its text is still selected.
    ui.type_text("x");
    assert_eq!(ui.field(), "x");
}

#[gpui_kit::test]
async fn m9_2_ac3_show_next_tab_shows_it(cx: &mut TestAppContext) {
    let (_dir, _, mut ui) = tabs(3, cx).await;
    for n in [0, 1, 2] {
        ui.choose_item(WINDOW, NEXT);
        ui.assert_tabs(&["a.log", "b.log", "c.log"], n, "after the item");
    }
}

// AC-4

#[gpui_kit::test]
async fn m9_2_ac4_the_check_marks_after_a_key(cx: &mut TestAppContext) {
    let (_dir, mut ui) = table(Mode::Split, cx).await;
    for (menu, item, key) in [
        ("Go", "Follow", FOLLOW_KEY),
        ("Filter", IN_PLACE, "secondary-alt-s"),
    ] {
        for on in [false, true] {
            assert_eq!(ui.look_at(menu, item), checked(item, on));
            ui.press(key);
            ui.settle();
        }
        assert_eq!(ui.look_at(menu, item), checked(item, false), "off again");
    }
}

#[gpui_kit::test]
async fn m9_2_ac4_the_menu_shows_the_tab_in_front(cx: &mut TestAppContext) {
    let (_dir, _, mut ui) = tabs(2, cx).await;
    ui.go_to_tab(0);
    ui.press(FOLLOW_KEY);
    ui.settle();
    assert_eq!(ui.look_at("Go", "Follow"), checked("Follow", true), "first");
    for (key, on) in [("secondary-shift-]", false), ("secondary-shift-[", true)] {
        ui.press(key);
        ui.settle();
        assert_eq!(ui.look_at("Go", "Follow"), checked("Follow", on), "{key}");
    }
}

#[gpui_kit::test]
async fn m9_2_ac4_stop_filtering_is_grey_and_does_nothing_without_a_scan(cx: &mut TestAppContext) {
    let (_dir, mut ui) = kept(1_000, cx).await;
    ui.wait_until_scanned().await;
    ui.settle();
    let before = ui.whole();
    assert!(ui.open_menu("Filter").contains(&grey(STOP)));
    ui.click_item(STOP);
    ui.settle();
    ui.press("escape");
    assert_eq!(ui.whole(), before, "after a click on the grey item");
}

/// The scan never ends, so that nothing here runs all that is due.
#[gpui_kit::test]
async fn m9_2_ac4_the_item_for_scans_stops_and_continues(cx: &mut TestAppContext) {
    let mut ui = endless(Mode::Split, cx).await;
    ui.wait_for_count_above(0, 0).await;
    assert_eq!(ui.look_at("Filter", STOP), plain(STOP), "a chip scans");
    ui.stop_key();
    ui.act(|_, _| {});
    let items = ui.open_menu("Filter");
    let expected = [plain("Add Filter"), plain(IN_PLACE), plain(CONTINUE)];
    assert_eq!(items, expected, "the chip is stopped");
    ui.press("escape");
    ui.remove_all();
    assert_eq!(ui.look_at("Filter", STOP), grey(STOP), "no chip");
    ui.close();
}

// AC-5

/// A way to close the menu `Go`.
type Close = fn(&mut Ui);

/// Asserts that `down` goes to `pane`, and moves it by a line.
#[track_caller]
fn assert_moves_a_line(ui: &mut Ui, pane: Pane, when: &str) {
    assert!(ui.focused(pane), "{when}: {pane:?} has no keys");
    let (line, offset) = ui.position_in(pane);
    ui.press("down");
    assert_eq!(ui.position_in(pane), (line + 1, offset), "{when}: down");
}

#[gpui_kit::test]
async fn m9_2_ac5_a_menu_that_is_closed_did_nothing_and_gives_the_keys_back(
    cx: &mut TestAppContext,
) {
    let (_dir, mut ui) = kept(1_000, cx).await;
    ui.wait_until_scanned().await;
    let ways: [(&str, Close); 3] = [
        ("Escape", |ui| ui.press("escape")),
        ("a click on the title", |ui| ui.click_title("Go")),
        ("a click elsewhere", |ui| {
            let at = ui.middle_of(STATUS_RIGHT);
            ui.click_at(at, 1, gpui_kit::Modifiers::default());
        }),
    ];
    for pane in Pane::BOTH {
        press_in(&mut ui, pane);
        for (way, close) in ways {
            ui.settle();
            let before = ui.whole();
            ui.open_menu("Go");
            close(&mut ui);
            ui.settle();
            let open = ui.open_menus();
            assert!(open.is_empty(), "{way}: {open:?} is open");
            assert_eq!(ui.whole(), before, "{way}: the window");
            assert_moves_a_line(&mut ui, pane, way);
        }
    }
}

#[gpui_kit::test]
async fn m9_2_ac5_after_an_item_the_keys_go_where_they_went(cx: &mut TestAppContext) {
    let (_dir, mut ui) = kept(1_000, cx).await;
    ui.wait_until_scanned().await;
    for pane in Pane::BOTH {
        press_in(&mut ui, pane);
        // On, and off again.
        ui.choose_item("Go", "Follow");
        ui.choose_item("Go", "Follow");
        assert!(!follows(&mut ui));
        ui.scroll_in(pane, 0, 0.);
        assert_moves_a_line(&mut ui, pane, "after Follow");
    }
}

#[gpui_kit::test]
async fn m9_2_ac5_the_keys_go_back_to_the_filter_field(cx: &mut TestAppContext) {
    let (_dir, mut ui) = table(Mode::Split, cx).await;
    ui.focus_field();
    ui.type_text("di");
    ui.open_menu("Edit");
    ui.press("escape");
    assert!(ui.field_focused(), "the field has no keys");
    ui.type_text("sk");
    assert_eq!(ui.field(), "disk");
}

/// The keys of the items work while a menu is open, which is closed then.
#[gpui_kit::test]
async fn m9_2_ac5_a_key_that_shows_a_dialog_closes_the_menu(cx: &mut TestAppContext) {
    let (_dir, mut ui) = kept(1_000, cx).await;
    ui.focus_field();
    for key in ["secondary-l", "secondary-shift-h"] {
        ui.open_menu("Go");
        ui.press(key);
        ui.settle();
        assert!(ui.open_menus().is_empty(), "{key}: a menu is open");
        assert_eq!(ui.dialogs() + ui.highlighters(), 1, "{key}: the dialogs");
        ui.press("escape");
        ui.settle();
        let left = ui.dialogs() + ui.highlighters();
        assert_eq!(left, 0, "{key}: the dialogs after Escape");
        assert!(ui.field_focused(), "{key}: the field has no keys");
    }
    ui.open_menu("Go");
    ui.press("secondary-l");
    ui.settle();
    // The dialog has the keys.
    ui.go_to("77");
    let selection = ui.selection().expect("the line is selected");
    assert_eq!(selection.start.line, 76);
}

#[gpui_kit::test]
async fn m9_2_ac5_a_key_for_a_field_closes_the_menu(cx: &mut TestAppContext) {
    let (_dir, mut ui) = kept(1_000, cx).await;
    ui.open_menu("Go");
    ui.press("secondary-f");
    ui.settle();
    assert!(ui.open_menus().is_empty(), "Find: a menu is open");
    ui.type_text("77");
    assert_eq!(ui.find_text(), "77");
    ui.open_menu("Go");
    ui.press("secondary-alt-f");
    ui.settle();
    assert!(ui.open_menus().is_empty(), "Add Filter: a menu is open");
    ui.type_text("88");
    assert_eq!(ui.field(), "88");
}

/// As the one for a file that cannot be opened, which may take a while.
#[gpui_kit::test]
async fn m9_2_ac5_a_dialog_that_comes_by_itself_closes_the_menu(cx: &mut TestAppContext) {
    let (_dir, mut ui) = kept(1_000, cx).await;
    ui.open_menu("Go");
    let main = ui.main.clone();
    ui.act(|window, cx| main.update(cx, |main, cx| main.file_dialog_failed(window, cx)));
    ui.settle();
    assert!(ui.open_menus().is_empty(), "a menu is open");
    assert!(ui.alert().is_some(), "no dialog");
    ui.press("escape");
    ui.settle();
    assert_eq!(ui.alert(), None, "after Escape");
    assert_moves_a_line(&mut ui, Pane::Upper, "after the dialog");
}
