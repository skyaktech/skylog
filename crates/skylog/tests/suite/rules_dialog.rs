//! The dialog `Highlighters`: how it opens, its rows, and what each control
//! does to the rules. Spec M6-2, AC-22 to AC-26 and AC-28.

use std::fs;

use gpui_kit::{
    TestAppContext, px, size,
    test::{TestQueryExt as _, TestWindowExt as _},
};
use skylog::{
    app,
    highlighters::{
        ADD, COLORS, DONE, DOWN, MATCH_CASE, MESSAGE, ON, PATTERN, REGEX, REMOVE, RULE, UP,
        WHOLE_LINE,
    },
};
use skylog_core::rules::{MAX_RULES, Rule, RuleColor, from_json};

use crate::files::temp_dir;
use crate::filter_ui::{Ui, menu_names};
use crate::find_ui::Find as _;
use crate::marks_ui::{Marks as _, split_disk};
use crate::match_ui::split_table;
use crate::rules_ui::{
    Close, ITEM, KEY, MENU, NO_RULES, Rules as _, UNCLOSED, case, close_alert, off, regex, rule,
    whole,
};
use crate::scan_ui::empty;
use crate::split_ui::{Pane, Split as _, menu_items, split_file};

use RuleColor::{Blue, Green, Orange, Pink, Purple, Red, Teal, Yellow};

/// Three rules that differ in everything.
fn three() -> [Rule; 3] {
    [
        whole("error", Orange),
        off(regex(rule("d.sk", Pink))),
        case(rule("idle", Teal)),
    ]
}

/// The dialog on the file of the table, with these rules.
async fn dialog_with(rules: &[Rule], cx: &mut TestAppContext) -> (tempfile::TempDir, Ui) {
    let (dir, mut ui) = split_table(cx).await;
    ui.set_rules(rules);
    ui.open_highlighters();
    ui.assert_rules(rules, "opened");
    (dir, ui)
}

// AC-22

#[gpui_kit::test]
async fn ac22_the_menu_view(cx: &mut TestAppContext) {
    let (_dir, mut ui) = split_table(cx).await;
    let names = ui.read(|_, cx| menu_names(cx));
    let at = |name: &str| names.iter().position(|found| found == name);
    assert!(at(MENU).is_some(), "no menu {MENU} in {names:?}");
    assert!(at(MENU) > at("Edit"), "the menus {names:?}");
    assert_eq!(ui.read(|_, cx| menu_items(MENU, cx)), [ITEM]);
    // The menus are set anew when what they show changes.
    ui.switch();
    assert_eq!(ui.read(|_, cx| menu_items(MENU, cx)), [ITEM], "in place");
}

#[derive(Clone, Copy, Debug)]
enum Keys {
    Upper,
    Lower,
    FilterField,
    FindField,
}

impl Keys {
    const ALL: [Self; 4] = [Self::Upper, Self::Lower, Self::FilterField, Self::FindField];

    fn give(self, ui: &mut Ui) {
        match self {
            Self::Upper => ui.keys_to(Pane::Upper),
            Self::Lower => ui.keys_to(Pane::Lower),
            Self::FilterField => ui.focus_field(),
            Self::FindField => ui.open_find(),
        }
    }
}

#[gpui_kit::test]
async fn ac22_the_key_and_the_item_from_each_place_of_the_keys(cx: &mut TestAppContext) {
    for keys in Keys::ALL {
        let (_dir, mut ui) = split_disk(cx).await;
        keys.give(&mut ui);
        ui.press(KEY);
        ui.settle();
        assert_eq!(ui.highlighters(), 1, "the key, with the keys in {keys:?}");
        ui.close_highlighters(Close::Escape).await;
        keys.give(&mut ui);
        ui.menu(MENU, ITEM);
        assert_eq!(ui.highlighters(), 1, "the item, with the keys in {keys:?}");
        assert_eq!(ui.rules(), [], "opening made a rule");
    }
}

#[gpui_kit::test]
async fn ac22_without_a_log(cx: &mut TestAppContext) {
    let mut ui = empty(cx).await;
    ui.open_highlighters();
    ui.close_highlighters(Close::Done).await;
    ui.menu(MENU, ITEM);
    assert_eq!(ui.highlighters(), 1, "the item");
    ui.click(ADD);
    ui.type_text("disk");
    assert_eq!(ui.rules(), [rule("disk", Red)]);
}

#[gpui_kit::test]
async fn ac22_nothing_while_a_dialog_is_open(cx: &mut TestAppContext) {
    let (dir, mut ui) = split_table(cx).await;
    ui.press("secondary-l");
    ui.settle();
    assert_eq!(ui.dialogs(), 1, "Go to Line is not open");
    ui.press(KEY);
    ui.settle();
    assert_eq!(ui.highlighters(), 0, "the key over Go to Line");
    ui.menu(MENU, ITEM);
    assert_eq!(ui.highlighters(), 0, "the item over Go to Line");
    assert_eq!(ui.dialogs(), 1, "Go to Line has gone");
    ui.press("escape");
    ui.wait(|window, _| crate::split_ui::go_to_line_dialogs(window) == 0)
        .await;
    ui.settle();

    // An alert.
    ui.wait_for_log_focus().await;
    let missing = dir.path().join("missing.log");
    let main = ui.main.clone();
    ui.act(|window, cx| main.update(cx, |main, cx| main.open_file(missing, window, cx)));
    ui.wait_for_alert().await;
    ui.press(KEY);
    ui.settle();
    ui.menu(MENU, ITEM);
    assert_eq!(ui.highlighters(), 0, "over an alert");
    close_alert(&mut ui).await;
    ui.wait_for_log_focus().await;

    // Itself, also with the keys in a field.
    ui.open_highlighters();
    ui.click(ADD);
    ui.type_text("disk");
    ui.press(KEY);
    ui.settle();
    ui.menu(MENU, ITEM);
    assert_eq!(ui.highlighters(), 1, "over itself");
    ui.assert_rules(&[rule("disk", Red)], "over itself");
    ui.close_highlighters(Close::Done).await;
}

// AC-23

#[gpui_kit::test]
async fn ac23_a_row_for_each_rule(cx: &mut TestAppContext) {
    let rules = three();
    let (_dir, mut ui) = dialog_with(&rules, cx).await;
    assert!(!ui.shows(NO_RULES), "{NO_RULES} with rules");
    let names = RuleColor::ALL.map(RuleColor::name);
    for n in 0..rules.len() {
        ui.read(|window, _| {
            let mut row = window.within((RULE, n));
            for id in [UP, DOWN, REMOVE] {
                assert!(row.find(id).visible(), "rule {n}: {id} is not visible");
            }
            let colors = row.within(COLORS);
            let mut found: Vec<_> = names.map(|name| colors.find_by_label(name)).into();
            assert!(found.iter().all(|button| button.visible()), "rule {n}");
            found.sort_by_key(|button| (button.bounds().top(), button.bounds().left()));
            let found: Vec<_> = found.iter().filter_map(|button| button.label()).collect();
            assert_eq!(found, names, "rule {n}: the order of the colors");
        });
    }
    // Each rule alone too, so that nothing comes from another row.
    ui.close_highlighters(Close::Done).await;
    for rule in rules {
        ui.set_rules(std::slice::from_ref(&rule));
        ui.open_highlighters();
        ui.assert_rules(&[rule], "alone");
        ui.close_highlighters(Close::Done).await;
    }
}

#[gpui_kit::test]
async fn ac23_without_rules(cx: &mut TestAppContext) {
    let (_dir, mut ui) = dialog_with(&[], cx).await;
    assert!(ui.shows(NO_RULES), "no text {NO_RULES}");
    ui.click(ADD);
    assert!(!ui.shows(NO_RULES), "{NO_RULES} with a rule");
    ui.click_in_rule(0, REMOVE);
    assert!(ui.shows(NO_RULES), "no text {NO_RULES} after the last");
    ui.assert_rules(&[], "removed");
}

// AC-24

#[gpui_kit::test]
async fn ac24_rules_are_added_at_the_end(cx: &mut TestAppContext) {
    let (_dir, mut ui) = dialog_with(&[], cx).await;
    let mut expected = Vec::new();
    for (n, color) in [Red, Orange, Yellow, Green].into_iter().enumerate() {
        ui.click(ADD);
        expected.push(rule("", color));
        ui.assert_rules(&expected, "added");
        assert!(ui.pattern_focused(n), "the field of rule {n} has no keys");
        let text = format!("text {n}");
        ui.type_text(&text);
        expected[n].text = text;
        ui.assert_rules(&expected, "typed right after it");
    }
}

#[gpui_kit::test]
async fn ac24_the_first_color_that_the_fewest_rules_have(cx: &mut TestAppContext) {
    for (used, expected) in [
        (vec![Orange, Red], Yellow),
        (vec![Orange], Red),
        // A rule that is off counts too.
        (
            vec![Red, Red, Orange, Yellow, Green, Blue, Purple, Pink],
            Teal,
        ),
        (RuleColor::ALL.to_vec(), Red),
        (
            [RuleColor::ALL.to_vec(), vec![Red, Yellow]].concat(),
            Orange,
        ),
    ] {
        let mut rules: Vec<Rule> = used.iter().map(|color| off(rule("a", *color))).collect();
        let (_dir, mut ui) = dialog_with(&rules, cx).await;
        ui.click(ADD);
        rules.push(rule("", expected));
        assert_eq!(ui.rules(), rules, "with {used:?}");
    }
}

#[gpui_kit::test]
async fn ac24_32_rules_are_the_most(cx: &mut TestAppContext) {
    let mut rules: Vec<Rule> = (0..MAX_RULES - 1)
        .map(|n| rule(&format!("rule {n}"), Red))
        .collect();
    let (_dir, mut ui) = split_table(cx).await;
    ui.set_rules(&rules);
    ui.open_highlighters();
    let disabled = |ui: &mut Ui| ui.read(|window, _| window.find(ADD).disabled());
    assert_ne!(disabled(&mut ui), Some(true), "with 31 rules");
    ui.click(ADD);
    ui.type_text("last");
    rules.push(rule("last", Orange));
    assert_eq!(ui.rules(), rules, "the last one");
    assert_eq!(disabled(&mut ui), Some(true), "with 32 rules");
    ui.click(ADD);
    ui.settle();
    assert_eq!(ui.rules(), rules, "a click on the disabled button");
}

// AC-25

#[gpui_kit::test]
async fn ac25_each_key_changes_the_rule_at_once(cx: &mut TestAppContext) {
    let mut rules = three();
    let (_dir, mut ui) = dialog_with(&rules, cx).await;
    ui.type_pattern(1, "");
    rules[1].text.clear();
    ui.assert_rules(&rules, "emptied");
    for key in "disk".chars() {
        ui.type_text(&key.to_string());
        rules[1].text.push(key);
        assert_eq!(ui.rules(), rules, "after {key}");
    }
    ui.press("backspace");
    rules[1].text.pop();
    ui.assert_rules(&rules, "after Backspace");
    // Spaces count.
    ui.type_text(" x ");
    rules[1].text.push_str(" x ");
    ui.assert_rules(&rules, "with spaces");
}

#[gpui_kit::test]
async fn line_breaks_at_both_ends_of_a_paste_are_left_out(cx: &mut TestAppContext) {
    let (_dir, mut ui) = dialog_with(&[rule("", Orange)], cx).await;
    for text in ["error disk\n", "\nerror disk", "\r\nerror\r\ndisk\r\n"] {
        ui.type_pattern(0, "");
        ui.set_clipboard(text);
        ui.press("secondary-v");
        ui.assert_rules(&[rule("error disk", Orange)], &format!("pasted {text:?}"));
    }
}

#[gpui_kit::test]
async fn a_pasted_text_with_a_tab_becomes_a_regex(cx: &mut TestAppContext) {
    let rules = [rule("first", Red), rule("(", Orange)];
    let (_dir, mut ui) = dialog_with(&rules, cx).await;
    ui.click_in_rule(1, PATTERN);
    ui.press("end");
    ui.set_clipboard("a.b\tc\n");
    ui.press("secondary-v");
    let pasted = regex(rule(r"\(a\.b\tc", Orange));
    ui.assert_rules(&[rules[0].clone(), pasted], "pasted after a text");
    assert_eq!(ui.shown_rules()[1].message, None);
    ui.press("secondary-v");
    let twice = regex(rule(r"\(a\.b\tca\.b\tc", Orange));
    ui.assert_rules(&[rules[0].clone(), twice], "pasted after a regex");
}

#[gpui_kit::test]
async fn ac25_the_switch_and_the_toggles(cx: &mut TestAppContext) {
    let mut rules = three();
    let (_dir, mut ui) = dialog_with(&rules, cx).await;
    for round in ["once", "twice"] {
        for id in [ON, REGEX, MATCH_CASE, WHOLE_LINE] {
            ui.click_in_rule(1, id);
            let rule = &mut rules[1];
            let value = match id {
                ON => &mut rule.on,
                REGEX => &mut rule.regex,
                MATCH_CASE => &mut rule.match_case,
                _ => &mut rule.whole_line,
            };
            *value = !*value;
            ui.assert_rules(&rules, &format!("{id} clicked {round}"));
        }
    }
    assert_eq!(rules, three());
}

#[gpui_kit::test]
async fn ac25_the_colors(cx: &mut TestAppContext) {
    let mut rules = three();
    let (_dir, mut ui) = dialog_with(&rules, cx).await;
    for color in RuleColor::ALL {
        ui.click_color(1, color);
        rules[1].color = color;
        ui.assert_rules(&rules, color.name());
    }
    ui.click_color(1, Pink);
    ui.assert_rules(&rules, "the same color again");
}

// AC-26

#[gpui_kit::test]
async fn ac26_up_down_and_remove(cx: &mut TestAppContext) {
    let [a, b, c] = three();
    let all = [a.clone(), b.clone(), c.clone()];
    for (id, n, expected) in [
        (UP, 0, vec![&a, &b, &c]),
        (UP, 1, vec![&b, &a, &c]),
        (UP, 2, vec![&a, &c, &b]),
        (DOWN, 0, vec![&b, &a, &c]),
        (DOWN, 1, vec![&a, &c, &b]),
        (DOWN, 2, vec![&a, &b, &c]),
        (REMOVE, 0, vec![&b, &c]),
        (REMOVE, 1, vec![&a, &c]),
        (REMOVE, 2, vec![&a, &b]),
    ] {
        let (_dir, mut ui) = dialog_with(&all, cx).await;
        ui.click_in_rule(n, id);
        let mut expected: Vec<Rule> = expected.into_iter().cloned().collect();
        let when = format!("{id} of rule {n}");
        ui.assert_rules(&expected, &when);
        // Each field belongs to the rule in its row.
        for (n, rule) in expected.clone().into_iter().enumerate() {
            ui.type_pattern(n, "new");
            expected[n] = Rule {
                text: "new".into(),
                ..rule
            };
            ui.assert_rules(&expected, &format!("{when}, then typed into row {n}"));
        }
    }
}

#[gpui_kit::test]
async fn ac26_one_rule_moved_all_the_way(cx: &mut TestAppContext) {
    let [a, b, c] = three();
    let (_dir, mut ui) = dialog_with(&[a.clone(), b.clone(), c.clone()], cx).await;
    ui.click_in_rule(0, DOWN);
    ui.click_in_rule(1, DOWN);
    ui.assert_rules(&[b.clone(), c.clone(), a.clone()], "down twice");
    ui.click_in_rule(2, DOWN);
    ui.assert_rules(&[b.clone(), c.clone(), a.clone()], "down at the end");
    ui.click_in_rule(2, UP);
    ui.click_in_rule(1, UP);
    ui.click_in_rule(0, UP);
    ui.assert_rules(&[a, b, c], "up again");
}

// AC-28

fn messages(ui: &mut Ui) -> Vec<Option<String>> {
    ui.shown_rules()
        .into_iter()
        .map(|row| row.message)
        .collect()
}

#[gpui_kit::test]
async fn ac28_an_invalid_regex(cx: &mut TestAppContext) {
    let dir = temp_dir();
    let path = dir.path().join("highlighters.json");
    let (_dir, mut ui) = split_table(cx).await;
    cx.update(|cx| app::keep_highlighters(path.clone(), cx));
    ui.set_rules(&[rule("disk", Red), rule("(", Blue)]);
    ui.open_highlighters();
    let unclosed = [None, Some(UNCLOSED.to_string())];
    assert_eq!(messages(&mut ui), [None, None], "as a text");
    ui.click_in_rule(1, REGEX);
    assert_eq!(messages(&mut ui), unclosed, "Regex on");
    let rules = [rule("disk", Red), regex(rule("(", Blue))];
    ui.assert_rules(&rules, "Regex on");
    ui.settle();
    let saved = fs::read_to_string(&path).expect("the file of the rules");
    assert_eq!(from_json(&saved), Ok(rules.to_vec()), "saved");

    ui.click_in_rule(1, REGEX);
    assert_eq!(messages(&mut ui), [None, None], "Regex off again");
    ui.click_in_rule(1, REGEX);
    assert_eq!(messages(&mut ui), unclosed, "Regex on again");
    ui.type_pattern(1, "(a");
    assert_eq!(messages(&mut ui), unclosed, "a longer text");
    ui.type_text(")");
    assert_eq!(messages(&mut ui), [None, None], "closed");
    ui.press("backspace");
    assert_eq!(messages(&mut ui), unclosed, "open again");
    ui.click_in_rule(1, ON);
    assert_eq!(messages(&mut ui), [None, None], "switched off");
    ui.click_in_rule(1, ON);
    assert_eq!(messages(&mut ui), unclosed, "switched on");
    // It stays with its rule.
    ui.click_in_rule(1, UP);
    let first = [Some(UNCLOSED.to_string()), None];
    assert_eq!(messages(&mut ui), first, "moved up");
}

/// Rules with the text `(`, which is no regex, but none of them is one.
fn unclosed_texts(count: usize) -> Vec<Rule> {
    (0..count)
        .map(|n| rule("(", RuleColor::ALL[n % 8]))
        .collect()
}

/// Asserts that all of the message of rule `n` can be seen: the rows are cut
/// off right above the buttons.
#[track_caller]
fn assert_message_in_sight(ui: &mut Ui, n: usize, when: &str) {
    ui.settle();
    let (message, add) = ui.read(|window, _| {
        (
            window.within((RULE, n)).find(MESSAGE).bounds(),
            window.find(ADD).bounds(),
        )
    });
    assert!(
        message.bottom() <= add.top(),
        "{when}: the message is at {message:?}, the buttons at {add:?}"
    );
}

#[gpui_kit::test]
async fn ac28_the_message_of_an_added_rule_is_in_sight(cx: &mut TestAppContext) {
    // One more does not fit without the message either.
    for count in [5, 6, 7, 12] {
        let (_dir, mut ui) = dialog_with(&unclosed_texts(count), cx).await;
        ui.click(ADD);
        ui.settle();
        ui.click_in_rule(count, REGEX);
        ui.type_pattern(count, "(");
        assert_message_in_sight(&mut ui, count, &format!("{count} rules and one more"));
        ui.close();
    }
}

#[gpui_kit::test]
async fn ac28_the_message_of_a_rule_at_the_lower_edge_is_in_sight(cx: &mut TestAppContext) {
    let rules = unclosed_texts(12);
    let (_dir, mut ui) = dialog_with(&rules, cx).await;
    // The edge is at another place in a row each time.
    for height in (560..=760).step_by(20) {
        ui.cx
            .simulate_window_resize(ui.window, size(px(1100.), px(height as f32)));
        ui.settle();
        // The last one that can be seen whole.
        let last = ui.read(|window, _| {
            let add = window.find(ADD).bounds().top();
            (0..rules.len())
                .rfind(|&n| window.find((RULE, n)).bounds().bottom() <= add)
                .expect("a row in sight")
        });
        ui.click_in_rule(last, REGEX);
        assert_message_in_sight(&mut ui, last, &format!("rule {last}, {height} px high"));
        ui.click_in_rule(last, REGEX);
    }
}

#[gpui_kit::test]
async fn a_text_over_10_000_bytes_colors_nothing(cx: &mut TestAppContext) {
    let (_dir, mut ui) = split_file("disk.log", b"disk\n", 1, cx).await;
    ui.set_rules(&[regex(rule("", Red))]);
    ui.open_highlighters();
    // A regex of 10,000 bytes.
    let fits = format!("disk|{}", "k".repeat(9_995));
    ui.click_in_rule(0, PATTERN);
    ui.set_clipboard(&fits);
    ui.press("secondary-v");
    assert_eq!(messages(&mut ui), [None], "10,000 bytes");
    ui.assert_matched(Pane::Upper, &[(1, &[(0..4, Red)])], "10,000 bytes");
    ui.type_text("k");
    let message = [Some("Text is longer than 10,000 bytes".to_string())];
    for id in [MATCH_CASE, REGEX, MATCH_CASE] {
        assert_eq!(messages(&mut ui), message, "before {id}");
        ui.assert_matched(Pane::Upper, &[], &format!("before {id}"));
        ui.click_in_rule(0, id);
    }
    assert_eq!(messages(&mut ui), message, "without `Regex`");
    assert_eq!(ui.rules()[0].text, format!("{fits}k"), "the text stays");
}

#[gpui_kit::test]
async fn ac28_a_rule_that_is_off_shows_no_message(cx: &mut TestAppContext) {
    let rules = [off(regex(rule("(", Red))), regex(whole("[", Blue))];
    let (_dir, mut ui) = dialog_with(&rules, cx).await;
    let shown = messages(&mut ui);
    assert_eq!(shown[0], None, "the rule that is off");
    let message = shown[1].as_deref().expect("no message");
    assert!(message.starts_with("Invalid regex: "), "{message:?}");
    ui.read(|window, _| {
        let done = window.find(DONE);
        assert_eq!(done.label(), Some("Done"));
        assert_eq!(window.find(ADD).label(), Some("Add Rule"));
        assert_eq!(window.find_all_by_label("Done").len(), 1);
    });
}
