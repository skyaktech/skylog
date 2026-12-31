//! The find bar: how it opens and closes, its field, its toggles and its
//! buttons. Spec M4-2, AC-1 to AC-10, AC-15, AC-16 and AC-35.

use gpui_kit::{Bounds, Pixels, Role, TestAppContext, point, px, size, test::TestWindowExt as _};
use skylog::{
    app::{MIN_WINDOW_HEIGHT, MIN_WINDOW_WIDTH},
    find_bar::{BAR, CLOSE, FIELD, MATCH_CASE, NEXT, PREVIOUS, REGEX},
    main_view::STATUS_LEFT,
};
use skylog_core::filter::{Case, Pattern, PatternError};

use crate::chip_ui::{press_in, table};
use crate::filter_ui::{Chip, Ui, cut, text_field};
use crate::find_ui::{
    FROM_END, FROM_START, Find as _, NOT_FOUND, SEARCHING, UNCLOSED, UNREADABLE, WATCH,
    endless_search,
};
use crate::scan_ui::{Mode, empty};
use crate::split_ui::{Pane, Split as _, kept, menu_items, split_file, wide_kept};

const ITEMS: [&str; 3] = ["Find…", "Find Next", "Find Previous"];
const KEYS: [&str; 3] = ["secondary-f", "secondary-g", "secondary-shift-g"];

// AC-1

#[track_caller]
fn assert_new_bar(ui: &mut Ui, lowest: Pane, what: &str) {
    let above = ui.bounds_of(lowest);
    ui.read(|window, _| {
        let field = window.find(FIELD);
        assert_eq!(field.role(), Some(Role::TextInput), "{what}: the field");
        assert_eq!(field.label(), Some("Find"), "{what}: the field");
        assert_eq!(field.value().unwrap_or_default(), "", "{what}: the field");
        assert_eq!(field.focused(), Some(true), "{what}: the keys");
        for (id, label) in [(REGEX, "Regex"), (MATCH_CASE, "Match case")] {
            let toggle = window.find(id);
            assert_eq!(toggle.label(), Some(label), "{what}: the toggle {id}");
            assert_eq!(toggle.checked(), Some(false), "{what}: {label} is on");
        }
        for (id, label) in [(PREVIOUS, "Previous"), (NEXT, "Next"), (CLOSE, "Close")] {
            let button = window.find(id);
            assert_eq!(button.role(), Some(Role::Button), "{what}: {id}");
            assert_eq!(button.label(), Some(label), "{what}: {id}");
            assert!(button.visible(), "{what}: {label} is not visible");
        }
        let bar = window.find(BAR).bounds();
        let status = window.find(STATUS_LEFT).bounds();
        assert!(bar.size.height > px(0.), "{what}: the bar has no height");
        assert!(
            bar.top() >= above.bottom() - px(1.) && bar.bottom() <= status.top() + px(1.),
            "{what}: the bar {bar:?} is not between the panes {above:?} and the status \
             {status:?}"
        );
    });
}

#[gpui_kit::test]
async fn ac1_cmd_f_shows_the_bar(cx: &mut TestAppContext) {
    let (_dir, mut ui) = table(Mode::Split, cx).await;
    assert!(!ui.bar_open(), "a find bar at the start");
    ui.press("secondary-f");
    assert_new_bar(&mut ui, Pane::Upper, "one pane");
}

#[gpui_kit::test]
async fn ac1_the_item_shows_the_bar_below_both_panes(cx: &mut TestAppContext) {
    let (_dir, mut ui) = kept(1_000, cx).await;
    assert!(!ui.bar_open(), "a find bar at the start");
    ui.menu("Edit", "Find…");
    assert_new_bar(&mut ui, Pane::Lower, "two panes");
}

// AC-2

#[gpui_kit::test]
async fn ac2_the_items_of_the_menu_edit(cx: &mut TestAppContext) {
    let (_dir, mut ui) = table(Mode::Split, cx).await;
    let expected = ["Copy", "Select All", "Find…", "Find Next", "Find Previous"];
    assert_eq!(ui.read(|_, cx| menu_items("Edit", cx)), expected);
    ui.switch();
    assert_eq!(
        ui.read(|_, cx| menu_items("Edit", cx)),
        expected,
        "after the menus were set again"
    );
}

#[gpui_kit::test]
async fn ac2_find_next_and_find_previous(cx: &mut TestAppContext) {
    let (_dir, mut ui) = table(Mode::Split, cx).await;
    ui.type_find("error");
    ui.wait_hit(Pane::Upper, 2, 0..5, "typed").await;
    ui.menu("Edit", "Find Next");
    ui.wait_hit(Pane::Upper, 4, 10..15, "Find Next").await;
    ui.menu("Edit", "Find Next");
    ui.wait_hit(Pane::Upper, 5, 5..10, "Find Next").await;
    ui.menu("Edit", "Find Previous");
    ui.wait_hit(Pane::Upper, 4, 10..15, "Find Previous").await;
}

/// As its keys do. AC-18 of spec M2-3 and AC-3 of spec M9-2.
#[gpui_kit::test]
async fn copy_and_select_all_act_on_the_field_that_has_the_keys(cx: &mut TestAppContext) {
    let (_dir, mut ui) = table(Mode::Split, cx).await;
    for (key, label) in [("secondary-alt-f", "Filter"), ("secondary-f", "Find")] {
        ui.press(key);
        ui.type_text("abc");
        ui.press("secondary-a");
        ui.set_clipboard("before");
        ui.menu("Edit", "Copy");
        let copied = ui.cx.read_from_clipboard().and_then(|item| item.text());
        assert_eq!(copied.as_deref(), Some("abc"), "{label}: Copy");
        // Nothing is selected any more.
        ui.press("end");
        ui.menu("Edit", "Select All");
        ui.type_text("d");
        assert_eq!(
            ui.read(|window, _| text_field(window, label)),
            Some(("d".to_string(), true)),
            "{label}: typed after Select All"
        );
    }
}

// AC-3

#[gpui_kit::test]
async fn ac3_cmd_f_from_each_place(cx: &mut TestAppContext) {
    let (_dir, mut ui) = kept(1_000, cx).await;
    for pane in Pane::BOTH {
        press_in(&mut ui, pane);
        ui.open_find();
        ui.press("escape");
    }
    ui.focus_field();
    ui.type_text("abc");
    ui.open_find();
    assert_eq!(ui.field(), "abc", "the text in the filter field");
    ui.open_find();
}

#[gpui_kit::test]
async fn ac3_cmd_g_from_each_place(cx: &mut TestAppContext) {
    let (_dir, mut ui) = table(Mode::Split, cx).await;
    ui.type_find("error");
    ui.wait_hit(Pane::Upper, 2, 0..5, "typed").await;
    ui.press("secondary-g");
    ui.wait_hit(Pane::Upper, 4, 10..15, "Cmd-G in the find field")
        .await;
    ui.press("secondary-shift-g");
    ui.wait_hit(Pane::Upper, 2, 0..5, "Cmd-Shift-G in the find field")
        .await;
    assert!(ui.find_focused(), "the find field lost the keys");

    ui.focus_field();
    ui.press("secondary-g");
    ui.wait_hit(Pane::Upper, 4, 10..15, "Cmd-G in the filter field")
        .await;
    ui.press("secondary-shift-g");
    ui.wait_hit(Pane::Upper, 2, 0..5, "Cmd-Shift-G in the filter field")
        .await;
    assert!(ui.field_focused(), "the filter field lost the keys");

    ui.click_number(3);
    ui.press("secondary-g");
    ui.wait_hit(Pane::Upper, 4, 10..15, "Cmd-G in the pane")
        .await;
    ui.press("secondary-shift-g");
    ui.wait_hit(Pane::Upper, 2, 0..5, "Cmd-Shift-G in the pane")
        .await;
    assert!(ui.focused(Pane::Upper), "the pane lost the keys");
}

#[gpui_kit::test]
async fn ac3_without_a_log_nothing_happens(cx: &mut TestAppContext) {
    let mut ui = empty(cx).await;
    for key in KEYS {
        ui.press(key);
        ui.settle();
        assert!(!ui.bar_open(), "{key} shows a find bar");
    }
    for item in ITEMS {
        ui.menu("Edit", item);
        assert!(!ui.bar_open(), "{item} shows a find bar");
    }
    assert!(ui.shows("No file open"));
}

#[gpui_kit::test]
async fn ac3_while_go_to_line_is_open_nothing_happens(cx: &mut TestAppContext) {
    let (_dir, mut ui) = table(Mode::Split, cx).await;
    ui.type_find("error");
    ui.wait_hit(Pane::Upper, 2, 0..5, "typed").await;
    ui.press("escape");
    let states = ui.states();
    ui.press("secondary-l");
    ui.settle();
    ui.type_text("5");
    for key in KEYS {
        ui.press(key);
        ui.idle(5).await;
        assert!(!ui.bar_open(), "{key} shows a find bar");
    }
    for item in ITEMS {
        ui.menu("Edit", item);
        assert!(!ui.bar_open(), "{item} shows a find bar");
    }
    ui.assert_states_stay(&states, "with the dialog").await;
    assert_eq!(
        ui.read(|window, _| text_field(window, "Line")),
        Some(("5".to_string(), true)),
        "the dialog lost its text or the keys"
    );
}

// AC-4

#[gpui_kit::test]
async fn ac4_a_selected_word_of_each_pane_comes_into_the_field(cx: &mut TestAppContext) {
    let (_dir, mut ui) = table(Mode::Split, cx).await;
    ui.add(&Chip::include("disk"));
    ui.press("escape");
    ui.wait_for_lower_count(2).await;
    for (pane, column, word) in [(Pane::Upper, 6, "error"), (Pane::Lower, 12, "disk")] {
        ui.open_find();
        ui.set_find_toggles(true, true);
        ui.press("escape");
        ui.double_click_in(pane, 5, column);
        ui.open_find();
        assert_eq!(ui.find_text(), word, "from the {pane:?} pane");
        assert_eq!(
            ui.find_toggles(),
            (false, true),
            "the toggles after a word of the {pane:?} pane"
        );
        ui.press("escape");
    }
}

#[gpui_kit::test]
async fn ac4_selected_characters_come_into_the_field(cx: &mut TestAppContext) {
    let (_dir, mut ui) = table(Mode::Split, cx).await;
    // Nearer to the left edge of a column than to its right edge.
    let left = point(px(2.), px(0.));
    let (from, to) = (ui.on_text(2, 3) - left, ui.on_text(2, 7) - left);
    ui.drag(from, to);
    assert_eq!(ui.hit_in(Pane::Upper), Some((2, 3..7)), "the drag");
    ui.open_find();
    assert_eq!(ui.find_text(), "OR d");
}

#[gpui_kit::test]
async fn ac4_the_current_hit_leaves_the_field_as_it_is(cx: &mut TestAppContext) {
    let (_dir, mut ui) = table(Mode::Split, cx).await;
    ui.open_find();
    ui.set_find_toggles(true, false);
    ui.paste_find("disk.*");
    ui.wait_hit(Pane::Upper, 2, 6..14, "the regex").await;
    ui.open_find();
    assert_eq!(ui.find_text(), "disk.*", "with the bar open");
    assert_eq!(ui.find_toggles(), (true, false), "with the bar open");
    ui.press("escape");
    ui.open_find();
    assert_eq!(ui.find_text(), "disk.*", "with the bar closed");
    assert_eq!(ui.find_toggles(), (true, false), "with the bar closed");
}

/// Asserts that Cmd-F keeps the text and the toggles of before.
#[track_caller]
fn assert_keeps(ui: &mut Ui, what: &str) {
    ui.open_find();
    assert_eq!(ui.find_text(), "kept", "{what}: the text");
    assert_eq!(ui.find_toggles(), (true, false), "{what}: the toggles");
    ui.press("escape");
}

#[gpui_kit::test]
async fn ac4_whole_lines_and_more_than_one_line_are_not_put_in(cx: &mut TestAppContext) {
    let (_dir, mut ui) = table(Mode::Split, cx).await;
    ui.open_find();
    ui.set_find_toggles(true, false);
    ui.paste_find("kept");
    ui.press("escape");
    assert_keeps(&mut ui, "nothing selected");

    ui.click_number(2);
    assert_keeps(&mut ui, "a click on a number");
    ui.go_to("4");
    assert!(ui.selection().is_some(), "Cmd-L selected nothing");
    assert_keeps(&mut ui, "Cmd-L");
    let (from, to) = (ui.on_text(2, 3), ui.on_text(3, 4));
    ui.drag(from, to);
    let selection = ui.selection().expect("the drag selected nothing");
    assert_eq!((selection.start.line, selection.end.line), (1, 2));
    assert_keeps(&mut ui, "two lines");
}

#[gpui_kit::test]
async fn ac4_a_tab_and_a_long_text_are_not_put_in(cx: &mut TestAppContext) {
    let fits = "a".repeat(1_000);
    let long = "b".repeat(1_001);
    // 501 characters, 1,002 bytes.
    let wide = "é".repeat(501);
    let text = format!("x\ty\n{long}\n{wide}\n{fits}\n");
    let (_dir, mut ui) = split_file("odd.log", text.as_bytes(), 4, cx).await;
    ui.open_find();
    ui.set_find_toggles(true, false);
    ui.paste_find("kept");
    ui.press("escape");

    ui.double_click_word(1, 1);
    let selected = ui.hit_in(Pane::Upper).expect("the tab is not selected");
    assert_eq!((selected.0, selected.1.start), (1, 1), "the tab");
    assert_keeps(&mut ui, "a tab");
    ui.double_click_word(2, 5);
    assert_eq!(ui.hit_in(Pane::Upper), Some((2, 0..1_001)));
    assert_keeps(&mut ui, "1,001 bytes");
    ui.double_click_word(3, 5);
    assert_eq!(ui.hit_in(Pane::Upper), Some((3, 0..501)));
    assert_keeps(&mut ui, "1,002 bytes in 501 characters");

    ui.double_click_word(4, 5);
    assert_eq!(ui.hit_in(Pane::Upper), Some((4, 0..1_000)));
    ui.open_find();
    assert_eq!(ui.find_text(), fits, "1,000 bytes");
    assert_eq!(ui.find_toggles(), (false, false), "1,000 bytes");
}

#[gpui_kit::test]
async fn a_byte_that_is_not_utf_8_is_not_put_in(cx: &mut TestAppContext) {
    // In Latin-1, and a replacement sign that is in the file.
    let lines = b"user caf\xe9 logged in\nuser caf\xef\xbf\xbd logged in\n";
    let (_dir, mut ui) = split_file("latin.log", lines, 2, cx).await;
    ui.open_find();
    ui.set_find_toggles(true, false);
    ui.paste_find("kept");
    ui.press("escape");
    for number in [1, 2] {
        let (from, to) = (ui.on_text(number, 0), ui.on_text(number, 10));
        ui.drag(from, to);
        let (line, columns) = ui.hit_in(Pane::Upper).expect("the drag selected nothing");
        assert_eq!(line, number);
        assert!(columns.contains(&8), "line {number}: only {columns:?}");
        assert_keeps(&mut ui, &format!("line {number}"));
    }
}

// AC-5

#[gpui_kit::test]
async fn ac5_what_is_typed_after_cmd_f_replaces_the_text(cx: &mut TestAppContext) {
    let (_dir, mut ui) = table(Mode::Split, cx).await;
    ui.type_find("disk");
    ui.press("escape");
    ui.open_find();
    assert_eq!(ui.find_text(), "disk", "the text of before");
    ui.type_text("idle");
    assert_eq!(ui.find_text(), "idle", "with the bar closed before");
    ui.open_find();
    ui.type_text("start");
    assert_eq!(ui.find_text(), "start", "with the keys in the field");
    ui.click_number(6);
    assert!(ui.focused(Pane::Upper), "the click gave the pane no keys");
    ui.open_find();
    ui.type_text("slow");
    assert_eq!(ui.find_text(), "slow", "with the keys in the pane");
}

// AC-6

/// Asserts that opening and closing the bar moves nothing.
async fn check_moves_nothing(ui: &mut Ui, what: &str) {
    ui.settle();
    let states = ui.states();
    ui.open_find();
    ui.assert_states_stay(&states, &format!("{what}, open"))
        .await;
    ui.press("escape");
    assert!(!ui.bar_open(), "{what}: Escape did not close the bar");
    ui.assert_states_stay(&states, &format!("{what}, closed"))
        .await;
}

#[gpui_kit::test]
async fn ac6_opening_and_closing_moves_nothing_in_one_pane(cx: &mut TestAppContext) {
    let (_dir, mut ui) = wide_kept(1_000, cx).await;
    ui.click_chip(0);
    ui.wait_for("the lower pane went", false, |ui| ui.has_lower())
        .await;
    ui.scroll_in(Pane::Upper, 300, 5.0);
    ui.scroll_column_in(Pane::Upper, 20);
    check_moves_nothing(&mut ui, "nothing selected").await;
    ui.click_number_in(Pane::Upper, 305);
    check_moves_nothing(&mut ui, "a line selected").await;
    ui.double_click_in(Pane::Upper, 304, 30);
    check_moves_nothing(&mut ui, "a word selected").await;
}

#[gpui_kit::test]
async fn ac6_opening_and_closing_moves_nothing_while_split(cx: &mut TestAppContext) {
    let (_dir, mut ui) = wide_kept(1_000, cx).await;
    ui.scroll_in(Pane::Upper, 300, 5.0);
    ui.scroll_column_in(Pane::Upper, 20);
    ui.double_click_in(Pane::Upper, 304, 30);
    ui.scroll_in(Pane::Lower, 60, 3.0);
    ui.scroll_column_in(Pane::Lower, 10);
    check_moves_nothing(&mut ui, "split").await;
}

#[gpui_kit::test]
async fn ac6_a_pane_at_the_end_stays_at_the_end(cx: &mut TestAppContext) {
    let (_dir, mut ui) = kept(1_000, cx).await;
    for pane in Pane::BOTH {
        let end = ui.end_in(pane);
        ui.scroll_in(pane, end.0, end.1);
    }
    check_moves_nothing(&mut ui, "at the end before").await;
    for pane in Pane::BOTH {
        let end = ui.end_in(pane);
        assert_eq!(ui.position_in(pane), end, "{pane:?}: not at the end");
    }

    ui.open_find();
    for pane in Pane::BOTH {
        let end = ui.end_in(pane);
        ui.scroll_in(pane, end.0, end.1);
    }
    ui.press("escape");
    ui.settle();
    for pane in Pane::BOTH {
        let end = ui.end_in(pane);
        assert_eq!(
            ui.position_in(pane),
            end,
            "{pane:?}: at the end with the bar, and not without"
        );
    }
}

/// The panes do not share the room of the bar equally then.
#[gpui_kit::test]
async fn ac6_with_the_border_off_the_middle_a_pane_stays_at_the_end(cx: &mut TestAppContext) {
    let (_dir, mut ui) = kept(1_000, cx).await;
    // The last is as far down as it goes: the lower pane has its least height.
    for border in [230.0, 600.0, 700.0] {
        ui.drag_border_to(border);
        ui.settle();
        for pane in Pane::BOTH {
            let end = ui.end_in(pane);
            ui.scroll_in(pane, end.0, end.1);
        }
        ui.open_find();
        ui.settle();
        ui.press("escape");
        ui.settle();
        for pane in Pane::BOTH {
            let end = ui.end_in(pane);
            let position = ui.position_in(pane);
            assert_eq!(position, end, "{pane:?}, with the border at {border}");
        }
    }
}

// AC-7

/// The number of the line where [`find_keep`] finds its hit: the first one
/// with `keep` after the fourth row, which is line 4 above and 10 below.
fn kept_line(pane: Pane) -> u64 {
    match pane {
        Pane::Upper => 7,
        Pane::Lower => 13,
    }
}

/// Searches `keep` in `pane` of [`kept`], from the click of [`press_in`]
/// within the word of the fourth row. The keys are in the find field.
async fn find_keep(ui: &mut Ui, pane: Pane) {
    ui.scroll_in(pane, 0, 0.0);
    press_in(ui, pane);
    ui.type_find("keep");
    ui.wait_hit(pane, kept_line(pane), 0..4, "keep").await;
}

/// Asserts that the bar is closed, `pane` has the keys, and Cmd-C copies
/// the hit.
async fn assert_closed(ui: &mut Ui, pane: Pane, what: &str) {
    ui.settle();
    assert!(!ui.bar_open(), "{what}: the bar is open");
    assert!(ui.focused(pane), "{what}: the {pane:?} pane has no keys");
    assert_eq!(
        ui.hit_in(pane),
        Some((kept_line(pane), 0..4)),
        "{what}: the hit"
    );
    assert_eq!(ui.copy().await, "keep", "{what}: Cmd-C");
}

#[gpui_kit::test]
async fn ac7_escape_gives_the_keys_to_the_search_pane(cx: &mut TestAppContext) {
    let (_dir, mut ui) = kept(1_000, cx).await;
    for pane in [Pane::Lower, Pane::Upper] {
        find_keep(&mut ui, pane).await;
        ui.press("escape");
        assert_closed(&mut ui, pane, "Escape").await;
    }
}

#[gpui_kit::test]
async fn ac7_escape_with_the_keys_on_a_toggle_or_a_button(cx: &mut TestAppContext) {
    let (_dir, mut ui) = kept(1_000, cx).await;
    for (tabs, id) in (1..).zip([REGEX, MATCH_CASE, PREVIOUS, NEXT, CLOSE]) {
        for pane in [Pane::Lower, Pane::Upper] {
            find_keep(&mut ui, pane).await;
            for _ in 0..tabs {
                ui.press("tab");
            }
            let focused = ui.read(|window, _| window.find(id).focused());
            assert_eq!(focused, Some(true), "{tabs} times Tab: {id} has no keys");
            ui.press("escape");
            assert_closed(&mut ui, pane, &format!("Escape on {id}")).await;
        }
    }
}

#[gpui_kit::test]
async fn ac7_close_with_the_keys_in_the_bar(cx: &mut TestAppContext) {
    let (_dir, mut ui) = kept(1_000, cx).await;
    for pane in [Pane::Lower, Pane::Upper] {
        find_keep(&mut ui, pane).await;
        ui.click(CLOSE);
        assert_closed(&mut ui, pane, "Close").await;
    }
}

#[gpui_kit::test]
async fn ac7_close_with_the_keys_elsewhere(cx: &mut TestAppContext) {
    let (_dir, mut ui) = kept(1_000, cx).await;
    for pane in Pane::BOTH {
        ui.open_find();
        press_in(&mut ui, pane);
        ui.click(CLOSE);
        ui.settle();
        assert!(!ui.bar_open(), "{pane:?}: the bar is open");
        assert!(ui.focused(pane), "the {pane:?} pane lost the keys");
    }
    ui.open_find();
    ui.focus_field();
    ui.click(CLOSE);
    ui.settle();
    assert!(!ui.bar_open(), "the bar is open");
    assert!(ui.field_focused(), "the filter field lost the keys");
}

// AC-8

/// Asserts that all controls are in the window, side by side. Gives the
/// height of the bar.
#[track_caller]
fn assert_fits(ui: &mut Ui, what: &str) -> f32 {
    ui.read(|window, _| {
        let size = window.viewport_size();
        assert_eq!(size.width, px(480.), "{what}: the window");
        let controls: Vec<(&str, Bounds<Pixels>)> =
            [FIELD, REGEX, MATCH_CASE, PREVIOUS, NEXT, CLOSE]
                .into_iter()
                .map(|id| (id, window.find(id).bounds()))
                .collect();
        let slack = px(0.5);
        for (n, (id, bounds)) in controls.iter().enumerate() {
            assert!(
                bounds.left() >= -slack
                    && bounds.top() >= -slack
                    && bounds.right() <= size.width + slack
                    && bounds.bottom() <= size.height + slack
                    && window.find(*id).visible(),
                "{what}: {id} at {bounds:?} is not inside the window"
            );
            for (other_id, other) in &controls[n + 1..] {
                let apart = bounds.right() <= other.left() + slack
                    || other.right() <= bounds.left() + slack
                    || bounds.bottom() <= other.top() + slack
                    || other.bottom() <= bounds.top() + slack;
                assert!(
                    apart,
                    "{what}: {id} at {bounds:?} overlaps {other_id} at {other:?}"
                );
            }
        }
        let field = controls[0].1.size.width;
        assert!(field >= px(100.), "{what}: the field is {field:?} wide");
        f32::from(window.find(BAR).bounds().size.height)
    })
}

/// The regex with the longest message of some that cannot be used, and that
/// message.
fn longest_message() -> (&'static str, String) {
    [
        "(",
        "(?=a)",
        r"(a)\1",
        "a{2,1}",
        r"\p{nope}",
        "(?P<a>x)(?P<a>y)",
        "x{1000}{1000}{1000}",
        "[z-a]",
        "(?z)",
    ]
    .into_iter()
    .map(|text| match Pattern::regex(text, Case::Insensitive) {
        Err(PatternError::Invalid(reason)) => (text, format!("Invalid regex: {reason}")),
        other => panic!("{text:?} is not an invalid regex: {other:?}"),
    })
    .max_by_key(|(_, message)| message.len())
    .expect("there are some")
}

fn make_smallest(ui: &mut Ui) {
    let smallest = size(px(MIN_WINDOW_WIDTH), px(MIN_WINDOW_HEIGHT));
    ui.cx.simulate_window_resize(ui.window, smallest);
    ui.act(|_, _| {});
    ui.act(|_, _| {});
}

#[gpui_kit::test]
async fn ac8_every_notice_in_the_smallest_window(cx: &mut TestAppContext) {
    let (dir, mut ui) = table(Mode::Split, cx).await;
    make_smallest(&mut ui);
    ui.open_find();
    let height = assert_fits(&mut ui, "no notice");
    let check = |ui: &mut Ui, notice: &str| {
        let now = assert_fits(ui, notice);
        assert!(
            (now - height).abs() <= 0.5,
            "{notice}: the bar is {now} px high, and {height} px without a notice"
        );
    };

    ui.paste_find("idle");
    ui.wait_hit(Pane::Upper, 6, 6..10, "idle").await;
    ui.press("enter");
    ui.wait_notice(FROM_START, "the only hit again").await;
    check(&mut ui, FROM_START);
    ui.press("shift-enter");
    ui.wait_notice(FROM_END, "the only hit again").await;
    check(&mut ui, FROM_END);
    ui.paste_find("zebra");
    ui.wait_notice(NOT_FOUND, "zebra").await;
    check(&mut ui, NOT_FOUND);

    ui.set_find_toggles(true, false);
    ui.paste_find("(");
    ui.wait_notice(UNCLOSED, "(").await;
    check(&mut ui, UNCLOSED);
    let (regex, message) = longest_message();
    ui.paste_find(regex);
    ui.wait_until("a notice about the regex", true, |ui| {
        let notice = ui.notice();
        notice.starts_with("Invalid regex: ") && notice != UNCLOSED
    })
    .await;
    check(&mut ui, &message);

    cut(&dir.path().join("table.log"), 0);
    ui.paste_find("zebra");
    ui.wait_notice(UNREADABLE, "a file cut to nothing").await;
    check(&mut ui, UNREADABLE);
}

#[gpui_kit::test]
async fn ac8_searching_in_the_smallest_window(cx: &mut TestAppContext) {
    let mut ui = endless_search(Mode::Split, cx).await;
    make_smallest(&mut ui);
    assert_eq!(ui.notice(), SEARCHING);
    let height = assert_fits(&mut ui, SEARCHING);
    ui.empty_find();
    ui.wait_notice("", "an empty field").await;
    let without = assert_fits(&mut ui, "no notice");
    assert!(
        (height - without).abs() <= 0.5,
        "the bar is {height} px high with {SEARCHING}, and {without} px without"
    );
    ui.close();
}

// AC-9

#[gpui_kit::test]
async fn ac9_a_click_leaves_the_keys(cx: &mut TestAppContext) {
    let (_dir, mut ui) = kept(1_000, cx).await;
    ui.type_find("keep");
    ui.wait_hit(Pane::Upper, 1, 0..4, "typed").await;
    for id in [REGEX, MATCH_CASE, PREVIOUS, NEXT] {
        ui.click(id);
        assert!(ui.find_focused(), "{id}: the field lost the keys");
        ui.idle(WATCH).await;
        assert!(ui.find_focused(), "{id}: the field lost the keys later");
    }
    for pane in Pane::BOTH {
        press_in(&mut ui, pane);
        for id in [REGEX, MATCH_CASE, PREVIOUS, NEXT] {
            ui.click(id);
            assert!(ui.focused(pane), "{id}: the {pane:?} pane lost the keys");
            ui.idle(WATCH).await;
            assert!(ui.focused(pane), "{id}: the {pane:?} pane lost them later");
        }
    }
}

// AC-10

#[gpui_kit::test]
async fn ac10_line_breaks_at_the_end_of_a_paste_are_left_out(cx: &mut TestAppContext) {
    let (_dir, mut ui) = table(Mode::Split, cx).await;
    for ending in ["\n", "\r\n"] {
        ui.empty_find();
        ui.set_clipboard(&format!("error disk{ending}"));
        ui.press("secondary-v");
        assert_eq!(ui.find_text(), "error disk", "pasted with {ending:?}");
        ui.wait_hit(Pane::Upper, 2, 0..10, "pasted").await;
    }
}

#[gpui_kit::test]
async fn line_breaks_at_the_start_of_a_paste_are_left_out(cx: &mut TestAppContext) {
    let (_dir, mut ui) = table(Mode::Split, cx).await;
    for text in ["\nerror disk", "\r\nerror disk\r\n", "\n\nerror\ndisk\n"] {
        ui.empty_find();
        ui.set_clipboard(text);
        ui.press("secondary-v");
        assert_eq!(ui.find_text(), "error disk", "pasted {text:?}");
        ui.wait_hit(Pane::Upper, 2, 0..10, "pasted").await;
    }
}

#[gpui_kit::test]
async fn a_pasted_text_with_a_tab_is_found(cx: &mut TestAppContext) {
    let lines = b"ERRORdisk a.b\nERROR\tdisk axb\nERROR\tdisk a.b\n";
    let (_dir, mut ui) = split_file("tab.log", lines, 3, cx).await;
    ui.click_number(3);
    assert_eq!(ui.copy().await, "ERROR\tdisk a.b");
    // With `Regex` on it is still just this text.
    for regex in [false, true] {
        ui.empty_find();
        ui.set_find_toggles(regex, false);
        ui.press("secondary-v");
        assert_eq!(ui.find_text(), r"ERROR\tdisk a\.b", "Regex was {regex}");
        assert_eq!(ui.find_toggles(), (true, false), "Regex was {regex}");
        ui.wait_until("the line of the hit", Some(3), |ui| {
            ui.hit_in(Pane::Upper).map(|(number, _)| number)
        })
        .await;
        assert_eq!(ui.notice(), "", "Regex was {regex}");
    }
}

const TOO_LONG: &str = "Text is longer than 10,000 bytes";

#[gpui_kit::test]
async fn a_text_over_10_000_bytes_is_not_looked_for(cx: &mut TestAppContext) {
    let fits: String = (0..2_000).map(|n| format!("{n:05}")).collect();
    let long = format!("{fits}k");
    let lines = format!("one\n{fits}\n{long}\n");
    let (_dir, mut ui) = split_file("long.log", lines.as_bytes(), 3, cx).await;
    for (regex, case) in [(false, false), (false, true), (true, false), (true, true)] {
        ui.empty_find();
        ui.set_find_toggles(regex, case);
        ui.paste_find("one");
        ui.wait_hit(Pane::Upper, 1, 0..3, "a short text").await;
        ui.paste_find(&long);
        assert_eq!(ui.notice(), TOO_LONG, "pasted");
        ui.press("enter");
        ui.idle(WATCH).await;
        assert_eq!(ui.notice(), TOO_LONG, "after Enter");
        assert_eq!(ui.hit_in(Pane::Upper), Some((1, 0..3)), "it was looked for");
        ui.press("backspace");
        ui.wait_hit(Pane::Upper, 2, 0..10_000, "10,000 bytes").await;
        assert_eq!(ui.notice(), "", "10,000 bytes");
        // Typed on to more than that.
        ui.type_text("k");
        assert_eq!(ui.notice(), TOO_LONG, "typed");
    }
}

// AC-15

#[gpui_kit::test]
async fn ac15_an_empty_field_searches_and_colors_nothing(cx: &mut TestAppContext) {
    let (_dir, mut ui) = table(Mode::Split, cx).await;
    ui.click_number(3);
    let states = ui.states();
    ui.open_find();
    type Way = (&'static str, fn(&mut Ui));
    let ways: [Way; 4] = [
        ("Enter", |ui| ui.press("enter")),
        ("Shift-Enter", |ui| ui.press("shift-enter")),
        ("Next", |ui| ui.click(NEXT)),
        ("Previous", |ui| ui.click(PREVIOUS)),
    ];
    for (what, way) in ways {
        way(&mut ui);
        ui.assert_states_stay(&states, what).await;
        assert_eq!(ui.notice(), "", "{what}: the notice");
        assert!(ui.cells_in(Pane::Upper).is_empty(), "{what}: colors");
    }
}

#[gpui_kit::test]
async fn ac15_emptying_the_field_leaves_the_log_where_it_is(cx: &mut TestAppContext) {
    let (_dir, mut ui) = wide_kept(1_000, cx).await;
    ui.paste_find("keep 600");
    ui.wait_hit(Pane::Upper, 601, 0..8, "keep 600").await;
    let place = |ui: &mut Ui| {
        ui.states()
            .into_iter()
            .map(|state| (state.position, state.column))
            .collect::<Vec<_>>()
    };
    let before = place(&mut ui);
    assert_ne!(before[0].0, (0, 0.0), "the hit did not move the pane");
    ui.empty_find();
    ui.idle(WATCH).await;
    assert_eq!(place(&mut ui), before);
}

#[gpui_kit::test]
async fn ac15_cmd_g_with_an_empty_field_does_what_cmd_f_does(cx: &mut TestAppContext) {
    let (_dir, mut ui) = table(Mode::Split, cx).await;
    for key in ["secondary-g", "secondary-shift-g"] {
        ui.click_number(1);
        ui.press(key);
        assert!(ui.bar_open(), "{key} shows no bar");
        assert!(ui.find_focused(), "{key} gave the field no keys");
        ui.press("escape");
        ui.open_find();
        ui.click_number(3);
        ui.press(key);
        assert!(ui.find_focused(), "{key} with the bar open");
        assert_eq!(ui.find_text(), "");
        ui.press("escape");

        ui.double_click_word(4, 6);
        ui.press(key);
        assert_eq!(ui.find_text(), "slow", "{key} with a word selected");
        assert!(ui.find_focused(), "{key} with a word selected");
        ui.empty_find();
        ui.press("escape");
    }
}

// AC-16

#[gpui_kit::test]
async fn ac16_cmd_g_opens_the_bar_with_its_text(cx: &mut TestAppContext) {
    let (_dir, mut ui) = table(Mode::Split, cx).await;
    ui.type_find("error");
    ui.wait_hit(Pane::Upper, 2, 0..5, "typed").await;
    ui.press("escape");
    for (key, number, columns) in [("secondary-g", 4, 10..15), ("secondary-shift-g", 2, 0..5)] {
        assert!(!ui.bar_open());
        assert!(ui.focused(Pane::Upper), "the pane has no keys");
        ui.press(key);
        assert!(ui.bar_open(), "{key} shows no bar");
        assert_eq!(ui.find_text(), "error", "{key}: the text");
        ui.wait_hit(Pane::Upper, number, columns, key).await;
        assert!(ui.focused(Pane::Upper), "{key}: the pane lost the keys");
        ui.click(CLOSE);
    }
    ui.focus_field();
    ui.press("secondary-g");
    ui.wait_hit(Pane::Upper, 4, 10..15, "from the filter field")
        .await;
    assert!(ui.bar_open());
    assert!(ui.field_focused(), "the filter field lost the keys");
}

// AC-35

#[gpui_kit::test]
async fn ac35_the_border_stays_where_it_is(cx: &mut TestAppContext) {
    let (_dir, mut ui) = kept(1_000, cx).await;
    let top = f32::from(ui.bounds_of(Pane::Upper).top());
    for dragged in [None, Some(200.0), Some(450.0)] {
        if let Some(height) = dragged {
            ui.drag_border_to(top + height);
            ui.settle();
        }
        let before = ui.upper_height();
        for round in 0..3 {
            ui.open_find();
            ui.settle();
            ui.press("escape");
            ui.settle();
            let after = ui.upper_height();
            assert!(
                (after - before).abs() <= 1.0,
                "dragged {dragged:?}, round {round}: the upper pane is {after} px high, and \
                 was {before}"
            );
        }
    }
}
