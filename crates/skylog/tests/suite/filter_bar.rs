//! The filter bar and its chips: adding, switching, removing and changing
//! them, and what a chip shows. Spec M3-2, AC-1 to AC-9, AC-15 to AC-28 and
//! AC-42.
//!
//! The bar itself does not tell its colors: for AC-42 only what must stay is
//! checked.

use gpui_kit::{
    Role, ScrollDelta, TestAppContext, component::ThemeMode, point, px, test::TestWindowExt as _,
};
use skylog::filter_bar::{BAR, CHIP, EXCLUDE, FIELD, INCLUDE, MATCH_CASE, REGEX, REMOVE, SWITCH};
use skylog_core::filter::{Case, Pattern, PatternError};

use crate::files::{huge_file, numbered, temp_dir, write_file};
use crate::filter_ui::{
    Chip, Kind, Ui, Way, bar_and_log, count_of, cut, file, generated, menu_item, menu_names,
    text_field,
};

fn kind_name(kind: Kind) -> &'static str {
    match kind {
        Kind::Include => "Include",
        Kind::Exclude => "Exclude",
    }
}

/// `Invalid regex: ` and the reason `PatternError` gives for `text`.
fn invalid(text: &str) -> String {
    match Pattern::regex(text, Case::Insensitive) {
        Err(PatternError::Invalid(reason)) => format!("Invalid regex: {reason}"),
        other => panic!("{text:?} is not an invalid regex: {other:?}"),
    }
}

// The bar

#[gpui_kit::test]
async fn ac1_without_a_log_there_is_no_bar(cx: &mut TestAppContext) {
    let mut ui = Ui::start(Default::default(), cx).await;
    assert!(!ui.has(BAR), "a bar without a log");
    assert!(!ui.has(FIELD), "a filter field without a log");
    assert!(!ui.has(INCLUDE), "a button Include without a log");
}

#[track_caller]
fn assert_bar(ui: &mut Ui, what: &str) {
    ui.read(|window, _| {
        let field = window.find(FIELD);
        assert_eq!(field.role(), Some(Role::TextInput), "{what}: the field");
        assert_eq!(field.label(), Some("Filter"), "{what}: the field");
        assert_eq!(field.value().unwrap_or_default(), "", "{what}: the field");
        for (id, label) in [(REGEX, "Regex"), (MATCH_CASE, "Match case")] {
            let toggle = window.find(id);
            assert_eq!(toggle.label(), Some(label), "{what}: the toggle {id}");
            assert_eq!(toggle.checked(), Some(false), "{what}: {label} is on");
        }
        for (id, label) in [(INCLUDE, "Include"), (EXCLUDE, "Exclude")] {
            let button = window.find(id);
            assert_eq!(button.role(), Some(Role::Button), "{what}: {id}");
            assert_eq!(button.label(), Some(label), "{what}: {id}");
            assert!(button.visible(), "{what}: {label} is not visible");
        }
        let (bar, log) = bar_and_log(window);
        assert!(bar.size.height > px(0.), "{what}: the bar has no height");
        assert!(
            bar.bottom() <= log.top() + px(0.5),
            "{what}: the bar {bar:?} is not above the log {log:?}"
        );
    });
}

#[gpui_kit::test]
async fn ac1_a_file_has_the_bar(cx: &mut TestAppContext) {
    let (_dir, mut ui) = Ui::table(cx).await;
    assert_bar(&mut ui, "a file");
    assert_eq!(ui.chip_count(), 0);
}

#[gpui_kit::test]
async fn ac1_an_empty_file_has_the_bar(cx: &mut TestAppContext) {
    let dir = temp_dir();
    let path = write_file(&dir, "empty.log", b"");
    let mut ui = Ui::start(file(&path), cx).await;
    ui.wait_until_indexed("0 lines", &path).await;
    assert_bar(&mut ui, "an empty file");
}

#[gpui_kit::test]
async fn ac1_a_generated_log_has_the_bar(cx: &mut TestAppContext) {
    let mut ui = Ui::start(generated(1_000), cx).await;
    ui.wait_for_status("1,000 lines").await;
    assert_bar(&mut ui, "a generated log");
}

#[gpui_kit::test]
async fn ac2_cmd_option_f_gives_the_keys_to_the_field(cx: &mut TestAppContext) {
    let mut ui = Ui::start(generated(1_000), cx).await;
    ui.wait_for_status("1,000 lines").await;
    ui.wait_for_log_focus().await;
    assert!(!ui.field_focused(), "the field has the keys at the start");
    ui.press("secondary-alt-f");
    ui.type_text("abc");
    assert_eq!(ui.field(), "abc", "typed without a click");
    assert!(ui.field_focused());
    assert_eq!(ui.position(), (0, 0.0), "the log moved");
}

#[gpui_kit::test]
async fn ac2_the_menu_filter_lies_between_edit_and_go(cx: &mut TestAppContext) {
    let _ui = Ui::start(Default::default(), cx).await;
    let names = cx.update(menu_names);
    let at = |name: &str| {
        names
            .iter()
            .position(|found| found == name)
            .unwrap_or_else(|| panic!("no menu {name} in {names:?}"))
    };
    assert_eq!(at("Filter"), at("Edit") + 1, "menus {names:?}");
    assert_eq!(at("Go"), at("Filter") + 1, "menus {names:?}");
    cx.update(|cx| menu_item("Filter", "Add Filter", cx));
}

#[gpui_kit::test]
async fn ac2_the_item_add_filter_gives_the_keys_to_the_field(cx: &mut TestAppContext) {
    let mut ui = Ui::start(generated(1_000), cx).await;
    ui.wait_for_status("1,000 lines").await;
    ui.wait_for_log_focus().await;
    ui.menu("Filter", "Add Filter");
    ui.type_text("xyz");
    assert_eq!(ui.field(), "xyz", "typed without a click");
    assert!(ui.field_focused());
}

#[gpui_kit::test]
async fn ac2_without_a_log_both_ways_do_nothing(cx: &mut TestAppContext) {
    let mut ui = Ui::start(Default::default(), cx).await;
    ui.press("secondary-alt-f");
    ui.menu("Filter", "Add Filter");
    ui.type_text("abc");
    assert!(!ui.has(FIELD), "a field was shown");
    assert_eq!(ui.alert(), None);
    assert!(ui.shows("No file open"));
}

#[gpui_kit::test]
async fn ac2_while_go_to_line_is_open_both_ways_do_nothing(cx: &mut TestAppContext) {
    let mut ui = Ui::start(generated(1_000), cx).await;
    ui.wait_for_status("1,000 lines").await;
    ui.press("secondary-l");
    ui.settle();
    assert!(
        ui.read(|window, _| text_field(window, "Line")).is_some(),
        "no dialog Go to Line"
    );
    ui.press("secondary-alt-f");
    ui.type_text("5");
    ui.menu("Filter", "Add Filter");
    ui.type_text("6");
    let line = ui.read(|window, _| text_field(window, "Line"));
    assert_eq!(
        line,
        Some(("56".to_string(), true)),
        "the dialog lost the keys"
    );
    assert_eq!(ui.field(), "", "the filter field got the text");
    assert!(!ui.field_focused());
}

#[gpui_kit::test]
async fn ac3_each_way_adds_a_chip_with_the_text_as_it_is(cx: &mut TestAppContext) {
    let (_dir, mut ui) = Ui::table(cx).await;
    let mut labels = Vec::new();
    for (index, way) in Way::ALL.into_iter().enumerate() {
        let text = format!("  {index} b  ");
        ui.enter(&text, false, false, way);
        labels.push(format!("{} {text}", kind_name(way.kind())));
        assert_eq!(ui.labels(), labels, "after {way:?}");
        let last = ui.chip(index);
        assert!(last.on, "{way:?}: the chip is off");
    }
}

#[gpui_kit::test]
async fn ac3_the_chip_has_the_state_of_both_toggles(cx: &mut TestAppContext) {
    let (_dir, mut ui) = Ui::table(cx).await;
    let chips = [
        Chip::include("a.b").regex(),
        Chip::exclude("a.b").case(),
        Chip::include("a.b").regex().case(),
        Chip::exclude("a.b"),
    ];
    for (index, chip) in chips.iter().enumerate() {
        ui.add(chip);
        assert_eq!(ui.chip_count(), index + 1, "{chip:?} was not added");
        let shown = ui.chip(index);
        assert_eq!(shown.label, chip.label());
        assert!(shown.on, "{chip:?} is off");
    }
}

#[gpui_kit::test]
async fn ac4_after_adding_the_field_is_empty_and_has_the_keys(cx: &mut TestAppContext) {
    let (_dir, mut ui) = Ui::table(cx).await;
    for (index, way) in Way::ALL.into_iter().enumerate() {
        let (regex, case) = (index % 2 == 0, index >= 2);
        ui.enter(&format!("w{index}"), regex, case, way);
        assert_eq!(ui.chip_count(), index + 1, "{way:?} added no chip");
        assert_eq!(ui.field(), "", "{way:?}: the field");
        assert!(ui.field_focused(), "{way:?}: the field lost the keys");
        assert_eq!(ui.toggles(), (regex, case), "{way:?}: the toggles");
        ui.type_text("next");
        assert_eq!(ui.field(), "next", "{way:?}: typed without a click");
    }
}

#[gpui_kit::test]
async fn ac5_an_empty_field_adds_nothing(cx: &mut TestAppContext) {
    let (_dir, mut ui) = Ui::table(cx).await;
    ui.focus_field();
    for way in Way::ALL {
        ui.submit(way);
        assert_eq!(ui.chip_count(), 0, "{way:?} added a chip");
    }
}

#[gpui_kit::test]
async fn ac5_one_space_makes_a_chip(cx: &mut TestAppContext) {
    let (_dir, mut ui) = Ui::table(cx).await;
    ui.enter(" ", false, false, Way::Enter);
    assert_eq!(ui.labels(), vec!["Include  ".to_string()]);
}

#[gpui_kit::test]
async fn ac6_an_invalid_regex_adds_no_chip_and_tells_why(cx: &mut TestAppContext) {
    let (_dir, mut ui) = Ui::table(cx).await;
    assert_eq!(invalid("("), "Invalid regex: unclosed group");
    for way in Way::ALL {
        ui.enter("(", true, false, way);
        assert_eq!(ui.chip_count(), 0, "{way:?} added a chip");
        assert_eq!(ui.field(), "(", "{way:?}: the text");
        assert_eq!(ui.message(), Some(invalid("(")), "{way:?}");
    }
    for text in ["(?=a)", "(a)\\1"] {
        ui.enter(text, true, false, Way::Enter);
        assert_eq!(ui.chip_count(), 0, "{text} made a chip");
        assert_eq!(ui.field(), text);
        assert_eq!(ui.message(), Some(invalid(text)), "for {text}");
    }
}

#[gpui_kit::test]
async fn ac6_the_message_goes_away_on_typing_and_on_each_toggle(cx: &mut TestAppContext) {
    let (_dir, mut ui) = Ui::table(cx).await;
    ui.enter("(", true, false, Way::Enter);
    assert!(ui.message().is_some(), "no message");
    ui.type_text("x");
    assert_eq!(ui.message(), None, "the message stays after typing");

    ui.enter("(", true, false, Way::Enter);
    assert!(ui.message().is_some(), "no message");
    ui.click(REGEX);
    assert_eq!(ui.message(), None, "the message stays after Regex");

    ui.enter("(", true, false, Way::Enter);
    assert!(ui.message().is_some(), "no message");
    ui.click(MATCH_CASE);
    assert_eq!(ui.message(), None, "the message stays after Match case");
}

#[gpui_kit::test]
async fn ac6_the_same_text_without_regex_makes_a_chip(cx: &mut TestAppContext) {
    let (_dir, mut ui) = Ui::table(cx).await;
    ui.enter("(", true, false, Way::Enter);
    assert_eq!(ui.chip_count(), 0);
    ui.click(REGEX);
    if !ui.field_focused() {
        ui.focus_field();
    }
    assert_eq!(ui.field(), "(");
    ui.submit(Way::Enter);
    assert_eq!(ui.labels(), vec!["Include (".to_string()]);
    assert_eq!(ui.message(), None);
}

#[gpui_kit::test]
async fn ac7_an_equal_chip_is_not_added_twice(cx: &mut TestAppContext) {
    let (_dir, mut ui) = Ui::table(cx).await;
    let error = Chip::include("error");
    ui.add(&error);
    ui.add_in(&error, Way::IncludeButton);
    assert_eq!(ui.labels(), vec![error.label()], "equal and on");
    assert!(ui.chip(0).on);
    assert_eq!(ui.field(), "");
    assert!(ui.field_focused());

    ui.click_chip(0);
    assert!(!ui.chip(0).on, "the click did not switch it off");
    ui.add(&error);
    assert_eq!(ui.labels(), vec![error.label()], "equal and off");
    assert!(ui.chip(0).on, "the equal chip is still off");
    assert_eq!(ui.field(), "");
    assert!(ui.field_focused());
}

#[gpui_kit::test]
async fn ac7_another_kind_or_toggle_is_a_second_chip(cx: &mut TestAppContext) {
    let (_dir, mut ui) = Ui::table(cx).await;
    let chips = [
        Chip::include("error"),
        Chip::exclude("error"),
        Chip::include("error").case(),
        Chip::include("error").regex(),
    ];
    for chip in &chips {
        ui.add(chip);
    }
    let labels: Vec<String> = chips.iter().map(Chip::label).collect();
    assert_eq!(ui.labels(), labels);
}

#[gpui_kit::test]
async fn ac8_escape_empties_the_field_and_gives_the_keys_to_the_log(cx: &mut TestAppContext) {
    let mut ui = Ui::start(generated(1_000), cx).await;
    ui.wait_for_status("1,000 lines").await;
    ui.focus_field();
    ui.type_text("abc");
    ui.press("escape");
    ui.settle();
    assert_eq!(ui.field(), "");
    assert_eq!(ui.chip_count(), 0);
    ui.wait_for_log_focus().await;
    ui.press("down");
    assert_eq!(ui.position(), (1, 0.0), "Down did not scroll the log");
}

#[gpui_kit::test]
async fn ac8_escape_takes_the_message_away(cx: &mut TestAppContext) {
    let mut ui = Ui::start(generated(1_000), cx).await;
    ui.wait_for_status("1,000 lines").await;
    ui.enter("(", true, false, Way::Enter);
    assert!(ui.message().is_some(), "no message");
    ui.press("escape");
    ui.settle();
    assert_eq!(ui.message(), None);
    assert_eq!(ui.field(), "");
    ui.wait_for_log_focus().await;
    ui.press("down");
    assert_eq!(ui.position(), (1, 0.0), "Down did not scroll the log");
}

#[gpui_kit::test]
async fn escape_with_the_keys_on_a_toggle_a_button_or_a_chip(cx: &mut TestAppContext) {
    let (_dir, mut ui) = Ui::table(cx).await;
    let chip = Chip::include("error").case();
    ui.add(&chip);
    ui.set_toggles(true, false);
    for (tabs, id) in (1..).zip([REGEX, MATCH_CASE, INCLUDE, EXCLUDE, SWITCH, REMOVE]) {
        // While the chip is changed, with a message.
        ui.double_click_chip(0);
        ui.enter("(", true, true, Way::Enter);
        assert!(ui.message().is_some(), "no message");
        for _ in 0..tabs {
            ui.press("tab");
        }
        let focused = ui.read(|window, _| {
            if [SWITCH, REMOVE].contains(&id) {
                window.within((CHIP, 0usize)).find(id).focused()
            } else {
                window.find(id).focused()
            }
        });
        assert_eq!(focused, Some(true), "{tabs} times Tab: {id} has no keys");
        ui.press("escape");
        assert_eq!(ui.field(), "", "Escape on {id}");
        ui.wait_for_log_focus().await;
        assert_eq!(ui.message(), None, "Escape on {id}");
        assert_eq!(ui.toggles(), (true, false), "Escape on {id}");
        assert_eq!(ui.labels(), [chip.label()], "Escape on {id}");
        // The change is over.
        ui.add(&Chip::include("disk"));
        assert_eq!(ui.chip_count(), 2, "Escape on {id}");
        ui.remove_chip(1);
        ui.set_toggles(true, false);
    }
}

#[gpui_kit::test]
async fn ac9_line_breaks_at_the_end_of_a_paste_are_left_out(cx: &mut TestAppContext) {
    let dir = temp_dir();
    let path = write_file(&dir, "disk.log", b"INFO start\nERROR disk\nWARN slow\n");
    let mut ui = Ui::start(file(&path), cx).await;
    ui.wait_until_indexed("3 lines", &path).await;
    for ending in ["\n", "\r\n"] {
        ui.remove_all();
        ui.set_clipboard(&format!("ERROR disk{ending}"));
        ui.focus_field();
        ui.press("secondary-v");
        ui.submit(Way::Enter);
        assert_eq!(
            ui.labels(),
            vec!["Include ERROR disk".to_string()],
            "pasted with {ending:?}"
        );
        ui.wait_for_shown(&[2]).await;
    }
}

#[gpui_kit::test]
async fn line_breaks_at_the_start_of_a_paste_are_left_out(cx: &mut TestAppContext) {
    let dir = temp_dir();
    let path = write_file(&dir, "disk.log", b"INFO start\nERROR disk\nWARN slow\n");
    let mut ui = Ui::start(file(&path), cx).await;
    ui.wait_until_indexed("3 lines", &path).await;
    // As a drag from the end of the line before copies it.
    for text in ["\nERROR disk", "\r\nERROR disk\r\n"] {
        ui.remove_all();
        ui.set_clipboard(text);
        ui.focus_field();
        ui.press("secondary-v");
        ui.submit(Way::Enter);
        assert_eq!(ui.labels(), ["Include ERROR disk"], "pasted {text:?}");
        ui.wait_for_shown(&[2]).await;
    }
    // Spaces are part of the text.
    ui.set_clipboard("\n  disk \n");
    ui.focus_field();
    ui.press("secondary-v");
    assert_eq!(ui.field(), "  disk ");
}

#[gpui_kit::test]
async fn a_pasted_text_with_a_tab_finds_its_line(cx: &mut TestAppContext) {
    let dir = temp_dir();
    let lines = b"ERRORdisk (a.b)\nERROR\tdisk (a.b)\nERROR\tdisk (axb)\n";
    let path = write_file(&dir, "tab.log", lines);
    let mut ui = Ui::start(file(&path), cx).await;
    ui.wait_until_indexed("3 lines", &path).await;
    ui.click_number(2);
    assert_eq!(ui.copy().await, "ERROR\tdisk (a.b)");
    // With `Regex` on it is still just this text.
    for regex in [false, true] {
        ui.remove_all();
        ui.set_toggles(regex, false);
        ui.focus_field();
        ui.press("secondary-v");
        assert_eq!(ui.field(), r"ERROR\tdisk \(a\.b\)", "Regex was {regex}");
        assert_eq!(ui.toggles(), (true, false), "Regex was {regex}");
        ui.submit(Way::Enter);
        ui.wait_for_shown(&[2]).await;
    }
}

#[gpui_kit::test]
async fn a_text_with_a_tab_pasted_into_other_text(cx: &mut TestAppContext) {
    let (_dir, mut ui) = Ui::table(cx).await;
    // What was typed as a text stays one, and what was a regex stays that.
    for (regex, expected) in [(false, r"\[1\]a\tb\.!"), (true, r"[1]a\tb\.!")] {
        ui.clear();
        ui.set_toggles(regex, true);
        ui.focus_field();
        ui.type_text("[1]xx");
        ui.press("shift-left");
        ui.press("shift-left");
        ui.set_clipboard("a\tb.\n");
        ui.press("secondary-v");
        ui.type_text("!");
        assert_eq!(ui.field(), expected, "Regex was {regex}");
        assert_eq!(ui.toggles(), (true, true), "Regex was {regex}");
    }
    // With text after it. Typing goes on right behind the paste.
    ui.clear();
    ui.set_toggles(false, false);
    ui.focus_field();
    ui.type_text("a.b.");
    ui.press("left");
    ui.press("left");
    ui.set_clipboard("\t");
    ui.press("secondary-v");
    ui.type_text("-");
    assert_eq!(ui.field(), r"a\.\t-b\.");
}

#[gpui_kit::test]
async fn a_pasted_text_without_a_tab_stays_as_it_is(cx: &mut TestAppContext) {
    let (_dir, mut ui) = Ui::table(cx).await;
    for text in ["a.b (c)", "a.b (c)\n"] {
        ui.clear();
        ui.set_clipboard(text);
        ui.focus_field();
        ui.press("secondary-v");
        assert_eq!(ui.field(), "a.b (c)", "pasted {text:?}");
        assert_eq!(ui.toggles(), (false, false), "pasted {text:?}");
    }
}

// The most text

const TOO_LONG: &str = "Text is longer than 10,000 bytes";

#[gpui_kit::test]
async fn a_text_over_10_000_bytes_makes_no_chip(cx: &mut TestAppContext) {
    let (_dir, mut ui) = Ui::table(cx).await;
    // 5,000 characters, 10,000 bytes.
    let fits = "é".repeat(5_000);
    for (regex, case) in [(false, false), (false, true), (true, false), (true, true)] {
        ui.set_toggles(regex, case);
        ui.focus_field();
        ui.set_clipboard(&fits);
        ui.press("secondary-v");
        ui.type_text("x");
        for way in [Way::Enter, Way::ShiftEnter] {
            ui.submit(way);
            assert!(ui.shows(TOO_LONG), "{way:?} gave no message");
            assert_eq!(ui.chip_count(), 0, "{way:?}");
        }
        assert_eq!(ui.field(), format!("{fits}x"), "the text stays");
        ui.press("backspace");
        assert!(!ui.shows(TOO_LONG), "the message is there after a change");
        ui.submit(Way::Enter);
        assert_eq!(ui.chip_count(), 1, "10,000 bytes");
        ui.remove_all();
    }
}

#[gpui_kit::test]
async fn a_chip_changed_to_a_text_over_10_000_bytes_stays(cx: &mut TestAppContext) {
    let (_dir, mut ui) = Ui::table(cx).await;
    ui.add(&Chip::include("disk"));
    ui.double_click_chip(0);
    ui.set_clipboard(&"a\t".repeat(4_000));
    ui.press("secondary-v");
    // 8,000 bytes, but 12,000 with `\\t` for each tab.
    ui.submit(Way::Enter);
    assert!(ui.shows(TOO_LONG), "no message");
    assert_eq!(ui.labels(), ["Include disk"]);
}

// The chips

#[gpui_kit::test]
async fn ac15_a_chip_counts_its_own_matches(cx: &mut TestAppContext) {
    let (_dir, mut ui) = Ui::table(cx).await;
    ui.add(&Chip::include("error"));
    ui.add(&Chip::include("disk"));
    ui.add(&Chip::exclude("debug"));
    ui.wait_until_scanned().await;
    let counts: Vec<String> = ui.chips().into_iter().map(|chip| chip.count).collect();
    assert_eq!(counts, ["3", "2", "2"]);
}

#[gpui_kit::test]
async fn ac15_a_chip_that_is_off_shows_no_number(cx: &mut TestAppContext) {
    let (_dir, mut ui) = Ui::table(cx).await;
    ui.add(&Chip::include("error"));
    ui.add(&Chip::include("disk"));
    ui.wait_until_scanned().await;
    ui.click_chip(1);
    assert_eq!(ui.chip(1).count, "", "the chip that is off");
    assert_eq!(ui.chip(0).count, "3");
}

#[gpui_kit::test]
async fn ac15_the_number_has_commas(cx: &mut TestAppContext) {
    let dir = temp_dir();
    let mut bytes = numbered("hit", 1_234);
    bytes.extend(numbered("miss", 10));
    let path = write_file(&dir, "hits.log", &bytes);
    let mut ui = Ui::start(file(&path), cx).await;
    ui.wait_until_indexed("1,244 lines", &path).await;
    ui.add(&Chip::include("hit"));
    ui.wait_until_scanned().await;
    assert_eq!(ui.chip(0).count, "1,234");
}

#[gpui_kit::test]
async fn ac15_the_number_of_an_endless_scan_ends_with_an_ellipsis(cx: &mut TestAppContext) {
    let mut ui = Ui::start(generated(u64::MAX), cx).await;
    ui.wait_for_lines(1).await;
    ui.add(&Chip::include("INFO"));
    ui.wait_for_chip(0, |count| count.ends_with('…') && count != "0…")
        .await;
    assert!(count_of(&ui.chip(0).count) > 0);
    ui.idle(20).await;
    let count = ui.chip(0).count;
    assert!(count.ends_with('…'), "the number {count:?}");
    ui.close();
}

#[gpui_kit::test]
async fn ac15_the_number_while_the_file_is_indexed_ends_with_an_ellipsis(cx: &mut TestAppContext) {
    let huge = huge_file();
    let mut ui = Ui::start(file(&huge.path), cx).await;
    ui.wait_for_lines(1).await;
    ui.add(&Chip::include("first"));
    ui.wait_for_chip(0, |count| count == "300…").await;
    ui.idle(20).await;
    assert_eq!(ui.chip(0).count, "300…");
    ui.close();
}

#[gpui_kit::test]
async fn ac16_a_click_switches_a_chip_off_and_on(cx: &mut TestAppContext) {
    let (_dir, mut ui) = Ui::table(cx).await;
    ui.add(&Chip::include("error"));
    ui.wait_for_shown(&[2, 4, 5]).await;
    ui.click_chip(0);
    assert!(!ui.chip(0).on, "still on");
    ui.wait_for_shown(&[1, 2, 3, 4, 5, 6]).await;
    ui.click_chip(0);
    assert!(ui.chip(0).on, "still off");
    ui.wait_for_shown(&[2, 4, 5]).await;
}

#[gpui_kit::test]
async fn ac17_switching_off_and_on_does_not_scan_again(cx: &mut TestAppContext) {
    let (dir, mut ui) = Ui::table(cx).await;
    ui.add(&Chip::include("error"));
    ui.wait_for_shown(&[2, 4, 5]).await;
    assert_eq!(ui.left_status(), "3 of 6 lines");
    cut(&dir.path().join("table.log"), 0);

    ui.click_chip(0);
    ui.wait_for_line_count(6).await;
    ui.click_chip(0);
    ui.wait_for_shown(&[2, 4, 5]).await;
    ui.idle(20).await;
    assert_eq!(ui.chip(0).count, "3");
    assert_eq!(ui.shown(), (3, vec![2, 4, 5]));
    assert_eq!(ui.left_status(), "3 of 6 lines");
}

#[gpui_kit::test]
async fn ac18_a_removed_chip_no_longer_counts(cx: &mut TestAppContext) {
    let (_dir, mut ui) = Ui::table(cx).await;
    let chips = [
        Chip::include("start"),
        Chip::include("axb"),
        Chip::include("idle"),
    ];
    let numbers = [1, 3, 6];
    for removed in 0..3 {
        for chip in &chips {
            ui.add(chip);
        }
        ui.wait_for_shown(&numbers).await;
        ui.remove_chip(removed);
        let labels: Vec<String> = (0..3)
            .filter(|&index| index != removed)
            .map(|index| chips[index].label())
            .collect();
        assert_eq!(ui.labels(), labels, "after removing chip {removed}");
        let shown: Vec<u64> = (0..3)
            .filter(|&index| index != removed)
            .map(|index| numbers[index])
            .collect();
        ui.wait_for_shown(&shown).await;
        ui.remove_all();
        ui.wait_for_shown(&[1, 2, 3, 4, 5, 6]).await;
    }
}

#[gpui_kit::test]
async fn ac19_after_a_click_on_a_chip_the_log_keeps_the_keys(cx: &mut TestAppContext) {
    let (_dir, _path, mut ui) = Ui::keep_drop(1_000, cx).await;
    ui.add(&Chip::include("p"));
    ui.press("escape");
    ui.wait_for_log_focus().await;
    ui.wait_for_line_count(1_000).await;

    ui.click_chip(0);
    ui.press("down");
    assert_eq!(ui.position(), (1, 0.0), "after a click on the chip");
    ui.click_chip(0);
    ui.press("down");
    assert_eq!(ui.position(), (2, 0.0), "after a second click");
    ui.remove_chip(0);
    ui.press("down");
    assert_eq!(ui.position(), (3, 0.0), "after removing the chip");
}

#[gpui_kit::test]
async fn ac19_after_a_click_on_a_chip_the_field_keeps_the_keys(cx: &mut TestAppContext) {
    let (_dir, mut ui) = Ui::table(cx).await;
    ui.add(&Chip::include("error"));
    ui.add(&Chip::include("disk"));
    ui.focus_field();
    ui.type_text("ab");
    ui.click_chip(0);
    ui.type_text("c");
    assert_eq!(ui.field(), "abc", "after a click on the chip");
    ui.remove_chip(1);
    ui.type_text("d");
    assert_eq!(ui.field(), "abcd", "after removing a chip");
}

#[gpui_kit::test]
async fn ac20_the_accessible_label_tells_what_a_chip_does(cx: &mut TestAppContext) {
    let (_dir, mut ui) = Ui::table(cx).await;
    ui.add(&Chip::include("error"));
    ui.add(&Chip::include("error").case());
    ui.add(&Chip::exclude("a.b").regex());
    ui.add(&Chip::exclude("a.b").regex().case());
    assert_eq!(
        ui.labels(),
        [
            "Include error",
            "Include error, match case",
            "Exclude regex a.b",
            "Exclude regex a.b, match case",
        ]
    );
}

#[gpui_kit::test]
async fn ac21_chips_have_colors_of_their_own_and_keep_them(cx: &mut TestAppContext) {
    let (_dir, mut ui) = Ui::table(cx).await;
    for index in 0..8 {
        ui.add(&Chip::include(&format!("c{index}")));
    }
    let colors: Vec<_> = (0..8)
        .map(|n| {
            ui.chip_color(n)
                .unwrap_or_else(|| panic!("chip {n} has no color"))
        })
        .collect();
    for a in 0..8 {
        for b in a + 1..8 {
            assert_ne!(colors[a], colors[b], "chips {a} and {b}");
        }
    }

    ui.click_chip(3);
    assert_eq!(ui.chip_color(3), Some(colors[3]), "after switching it off");
    ui.double_click_chip(4);
    ui.clear();
    ui.type_text("changed");
    ui.submit(Way::Enter);
    assert_eq!(ui.chip(4).label, "Include changed");
    assert_eq!(ui.chip_color(4), Some(colors[4]), "after changing it");

    ui.remove_chip(1);
    let kept: Vec<_> = (0..7).map(|n| ui.chip_color(n)).collect();
    let expected: Vec<_> = colors
        .iter()
        .enumerate()
        .filter(|(index, _)| *index != 1)
        .map(|(_, color)| Some(*color))
        .collect();
    assert_eq!(kept, expected, "after removing the second chip");

    ui.add(&Chip::include("new"));
    let new = ui.chip_color(7).expect("the new chip has no color");
    for (n, color) in expected.iter().enumerate() {
        assert_ne!(Some(new), *color, "the new chip has the color of chip {n}");
    }
}

#[gpui_kit::test]
async fn ac22_fifty_chips_leave_room_for_the_log_and_can_all_be_reached(cx: &mut TestAppContext) {
    let (_dir, mut ui) = Ui::table(cx).await;
    for index in 0..50 {
        ui.add(&Chip::include(&format!("chip{index}")));
    }
    assert_eq!(ui.chip_count(), 50);
    let (log, window) = ui.read(|window, _| {
        let (_, log) = bar_and_log(window);
        (log.size.height, window.viewport_size().height)
    });
    assert!(
        log >= window / 2.,
        "the log is {log:?} high in a window of {window:?}"
    );

    let mut seen = [false; 50];
    for _ in 0..200 {
        ui.read(|window, _| {
            for (n, seen) in seen.iter_mut().enumerate() {
                if window.within((CHIP, n)).find(SWITCH).visible() {
                    *seen = true;
                }
            }
        });
        ui.act(|window, cx| {
            window.scroll(BAR, ScrollDelta::Pixels(point(px(0.), px(-60.))), cx);
            window.scroll(BAR, ScrollDelta::Pixels(point(px(-60.), px(0.))), cx);
        });
    }
    let unseen: Vec<usize> = (0..50).filter(|&n| !seen[n]).collect();
    assert!(unseen.is_empty(), "chips never visible: {unseen:?}");

    ui.click_chip(49);
    assert!(!ui.chip(49).on, "the last chip could not be clicked");
}

// Changing a chip

#[gpui_kit::test]
async fn ac23_a_double_click_puts_the_chip_in_the_field(cx: &mut TestAppContext) {
    let (_dir, mut ui) = Ui::table(cx).await;
    let on = Chip::include("ERROR").regex().case();
    let off = Chip::exclude("idle");
    ui.add(&on);
    ui.add(&off);
    ui.click_chip(1);
    ui.wait_for_shown(&[2, 4]).await;
    ui.set_toggles(false, false);
    ui.focus_field();
    ui.type_text("typed");

    ui.double_click_chip(0);
    assert_eq!(ui.field(), "ERROR", "the field");
    assert_eq!(ui.toggles(), (true, true), "the toggles");
    assert!(ui.field_focused(), "the field has no keys");
    assert_eq!(ui.labels(), [on.label(), off.label()]);
    assert!(ui.chip(0).on, "the chip that was on");
    assert!(!ui.chip(1).on, "the chip that was off");
    ui.wait_for_shown(&[2, 4]).await;

    ui.press("escape");
    ui.settle();
    ui.double_click_chip(1);
    assert_eq!(ui.field(), "idle", "the field");
    assert_eq!(ui.toggles(), (false, false), "the toggles");
    assert!(ui.field_focused(), "the field has no keys");
    assert!(ui.chip(0).on, "the chip that was on");
    assert!(!ui.chip(1).on, "the chip that was off");
    ui.wait_for_shown(&[2, 4]).await;
}

#[gpui_kit::test]
async fn ac24_each_way_changes_the_chip_in_place(cx: &mut TestAppContext) {
    let (_dir, mut ui) = Ui::table(cx).await;
    ui.add(&Chip::include("error"));
    ui.add(&Chip::include("idle"));
    let color = ui.chip_color(0);
    let rounds = [
        (Way::Enter, "disk", false, true),
        (Way::ShiftEnter, "slow", true, false),
        (Way::IncludeButton, "axb", true, true),
        (Way::ExcludeButton, "start", false, false),
    ];
    for (round, (way, text, regex, case)) in rounds.into_iter().enumerate() {
        if round == 2 {
            ui.click_chip(0);
            assert!(!ui.chip(0).on);
        }
        ui.double_click_chip(0);
        ui.enter(text, regex, case, way);
        let chip = Chip {
            text: text.to_string(),
            kind: way.kind(),
            regex,
            case,
        };
        assert_eq!(
            ui.labels(),
            [chip.label(), Chip::include("idle").label()],
            "{way:?}"
        );
        assert!(ui.chip(0).on, "{way:?}: the chip is off");
        assert_eq!(ui.chip_color(0), color, "{way:?}: the color");
    }
}

#[gpui_kit::test]
async fn ac24_the_changed_chip_filters(cx: &mut TestAppContext) {
    let (_dir, mut ui) = Ui::table(cx).await;
    ui.add(&Chip::include("error"));
    ui.wait_for_shown(&[2, 4, 5]).await;
    ui.double_click_chip(0);
    ui.enter("debug", false, false, Way::ShiftEnter);
    ui.wait_for_shown(&[1, 2, 4, 5]).await;
    assert_eq!(ui.chip(0).count, "2");
}

#[gpui_kit::test]
async fn ac25_escape_ends_a_change_without_changing_the_chip(cx: &mut TestAppContext) {
    let (_dir, mut ui) = Ui::table(cx).await;
    let chip = Chip::include("error").case();
    ui.add(&chip);
    ui.set_toggles(true, false);
    ui.double_click_chip(0);
    assert_eq!(ui.toggles(), (false, true));
    ui.clear();
    ui.type_text("other");
    ui.press("escape");
    ui.settle();
    assert_eq!(ui.labels(), [chip.label()]);
    assert_eq!(ui.field(), "");
    assert_eq!(ui.toggles(), (true, false), "the toggles of before");

    ui.focus_field();
    ui.type_text("start");
    ui.submit(Way::Enter);
    assert_eq!(
        ui.labels(),
        [chip.label(), Chip::include("start").regex().label()],
        "Enter did not add a chip"
    );
}

#[gpui_kit::test]
async fn ac25_after_a_change_the_next_enter_adds(cx: &mut TestAppContext) {
    let (_dir, mut ui) = Ui::table(cx).await;
    ui.add(&Chip::include("error").case());
    ui.set_toggles(true, false);
    ui.double_click_chip(0);
    ui.clear();
    ui.type_text("disk");
    ui.submit(Way::Enter);
    assert_eq!(ui.labels(), [Chip::include("disk").case().label()]);
    assert_eq!(ui.field(), "");
    assert_eq!(ui.toggles(), (true, false), "the toggles of before");

    ui.type_text("start");
    ui.submit(Way::Enter);
    assert_eq!(
        ui.labels(),
        [
            Chip::include("disk").case().label(),
            Chip::include("start").regex().label()
        ],
        "Enter did not add a chip"
    );
}

#[gpui_kit::test]
async fn ac26_an_invalid_regex_leaves_the_chip_and_the_change_goes_on(cx: &mut TestAppContext) {
    let (_dir, mut ui) = Ui::table(cx).await;
    ui.add(&Chip::include("error"));
    ui.double_click_chip(0);
    ui.enter("(", true, false, Way::Enter);
    assert_eq!(ui.message(), Some(invalid("(")));
    assert_eq!(ui.field(), "(");
    assert_eq!(ui.labels(), [Chip::include("error").label()]);

    ui.enter("disk", true, false, Way::Enter);
    assert_eq!(
        ui.labels(),
        [Chip::include("disk").regex().label()],
        "the change did not go on"
    );
}

#[gpui_kit::test]
async fn ac27_a_chip_changed_into_another_one_is_removed(cx: &mut TestAppContext) {
    let (_dir, mut ui) = Ui::table(cx).await;
    ui.add(&Chip::include("error"));
    ui.add(&Chip::include("debug"));
    ui.click_chip(1);
    assert!(!ui.chip(1).on);
    ui.double_click_chip(0);
    ui.enter("debug", false, false, Way::Enter);
    assert_eq!(ui.labels(), [Chip::include("debug").label()]);
    assert!(ui.chip(0).on, "the other one is off");
    ui.wait_for_shown(&[3, 6]).await;
}

#[gpui_kit::test]
async fn ac28_removing_the_chip_being_changed_ends_the_change(cx: &mut TestAppContext) {
    let (_dir, mut ui) = Ui::table(cx).await;
    ui.add(&Chip::include("error"));
    ui.add(&Chip::include("idle").case());
    ui.set_toggles(true, false);
    ui.double_click_chip(1);
    assert_eq!(ui.toggles(), (false, true));
    ui.remove_chip(1);
    assert_eq!(ui.labels(), [Chip::include("error").label()]);
    assert_eq!(ui.field(), "");
    assert_eq!(ui.toggles(), (true, false), "the toggles of before");
    assert!(ui.field_focused(), "the keys left the field");
    ui.type_text("start");
    ui.submit(Way::Enter);
    assert_eq!(
        ui.labels(),
        [
            Chip::include("error").label(),
            Chip::include("start").regex().label()
        ],
        "Enter did not add a chip"
    );
}

#[gpui_kit::test]
async fn ac28_a_double_click_on_another_chip_changes_that_one(cx: &mut TestAppContext) {
    let (_dir, mut ui) = Ui::table(cx).await;
    ui.add(&Chip::include("error"));
    ui.add(&Chip::include("idle"));
    ui.double_click_chip(0);
    ui.clear();
    ui.type_text("typed");
    ui.double_click_chip(1);
    assert_eq!(ui.field(), "idle");
    assert_eq!(ui.labels()[0], Chip::include("error").label());
    ui.enter("axb", false, false, Way::Enter);
    assert_eq!(
        ui.labels(),
        [Chip::include("error").label(), Chip::include("axb").label()]
    );
}

#[gpui_kit::test]
async fn ac42_light_and_dark_keep_chips_lines_text_and_a_change(cx: &mut TestAppContext) {
    let (_dir, mut ui) = Ui::table(cx).await;
    ui.add(&Chip::include("error"));
    ui.add(&Chip::exclude("debug"));
    ui.click_chip(1);
    ui.wait_for_shown(&[2, 4, 5]).await;
    ui.double_click_chip(0);
    ui.clear();
    ui.type_text("dis");
    let chips = ui.chips();
    for mode in [ThemeMode::Dark, ThemeMode::Light] {
        ui.set_theme(mode);
        assert_eq!(ui.chips(), chips, "{mode:?}: the chips");
        assert_eq!(ui.field(), "dis", "{mode:?}: the typed text");
        assert!(ui.field_focused(), "{mode:?}: the keys");
        assert_eq!(ui.shown(), (3, vec![2, 4, 5]), "{mode:?}: the lines");
    }
    ui.type_text("k");
    ui.submit(Way::Enter);
    assert_eq!(
        ui.labels(),
        [
            Chip::include("disk").label(),
            Chip::exclude("debug").label()
        ],
        "the change did not go on"
    );
}
