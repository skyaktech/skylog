//! The dialog `Highlighters` and what is around it: the log behind it, where
//! the keys go, a small window, and other windows. Spec M6-2, AC-27 and AC-29
//! to AC-31.

use gpui_kit::{
    Bounds, InputEvent as _, Pixels, ScrollDelta, ScrollEvent, TestAppContext, Window, point, px,
    size, test::TestWindowExt as _,
};
use skylog::{
    app::{MIN_WINDOW_HEIGHT, MIN_WINDOW_WIDTH},
    highlighters::{
        ADD, COLORS, DONE, DOWN, MATCH_CASE, ON, PATTERN, REGEX, REMOVE, RULE, UP, WHOLE_LINE,
    },
};
use skylog_core::rules::{MAX_RULES, Rule, RuleColor};

use crate::filter_ui::Ui;
use crate::find_ui::Find as _;
use crate::follow_ui::window_on;
use crate::marks_ui::{Marks as _, split_disk};
use crate::match_ui::{Colors as _, split_table};
use crate::rules_ui::{Close, Rules as _, highlighters_in, regex, rule, whole};
use crate::scan_ui::Mode;
use crate::split_ui::{Pane, Split as _};

use RuleColor::{Blue, Green, Orange, Red};

// AC-27

#[gpui_kit::test]
async fn ac27_the_log_behind_the_dialog(cx: &mut TestAppContext) {
    let (_dir, mut ui) = split_table(cx).await;
    ui.open_highlighters();
    ui.click(ADD);
    assert!(!ui.any_highlight_in(Pane::Upper), "an empty rule");
    ui.type_text("dis");
    let lines = |color, until: u64| [(2, [(6..until, color)]), (5, [(11..until + 5, color)])];
    let assert_disk = |ui: &mut Ui, color, until, when: &str| {
        let [(first, one), (second, other)] = lines(color, until);
        ui.assert_matched(Pane::Upper, &[(first, &one), (second, &other)], when);
        ui.assert_tinted(Pane::Upper, &[], when);
    };
    assert_disk(&mut ui, Red, 9, "dis typed");
    ui.type_text("k");
    assert_disk(&mut ui, Red, 10, "disk typed");
    ui.click_color(0, Blue);
    assert_disk(&mut ui, Blue, 10, "another color");
    ui.click_in_rule(0, WHOLE_LINE);
    ui.assert_tinted(Pane::Upper, &[(2, Blue), (5, Blue)], "Whole line");
    assert!(!ui.any_highlight_in(Pane::Upper), "Whole line");
    ui.click_in_rule(0, MATCH_CASE);
    ui.assert_tinted(Pane::Upper, &[(2, Blue), (5, Blue)], "Match case");
    ui.click_in_rule(0, ON);
    ui.assert_tinted(Pane::Upper, &[], "off");
    ui.click_in_rule(0, ON);
    ui.assert_tinted(Pane::Upper, &[(2, Blue), (5, Blue)], "on");
    ui.click_in_rule(0, REMOVE);
    ui.assert_tinted(Pane::Upper, &[], "removed");
    assert_eq!(ui.highlighters(), 1, "the dialog is still open");
}

#[gpui_kit::test]
async fn ac27_the_order_of_the_rules(cx: &mut TestAppContext) {
    let (_dir, mut ui) = split_disk(cx).await;
    ui.set_rules(&[whole("error", Red), whole("info", Green)]);
    ui.open_highlighters();
    ui.assert_tinted(Pane::Lower, &[(2, Red), (5, Red)], "error first");
    ui.click_in_rule(1, UP);
    ui.assert_tinted(Pane::Lower, &[(2, Red), (5, Green)], "info first");
    ui.assert_tinted(
        Pane::Upper,
        &[(1, Green), (2, Red), (4, Red), (5, Green)],
        "info first",
    );
    ui.click_in_rule(0, DOWN);
    ui.assert_tinted(Pane::Lower, &[(2, Red), (5, Red)], "error first again");
}

// AC-29

const WAYS: [Close; 2] = [Close::Done, Close::Escape];

/// Waits for the keys, which come back once the dialog has faded.
async fn wait_for_keys(ui: &mut Ui, when: &str, has_keys: impl Fn(&mut Ui) -> bool) {
    ui.wait_until(&format!("{when}: the keys"), true, has_keys)
        .await;
}

/// Opens the dialog, adds a rule, and closes it. The keys are in the text
/// field of the rule, or on what was clicked if `leave_field`.
async fn add_and_close(ui: &mut Ui, way: Close, leave_field: bool) {
    let mut rules = ui.rules();
    ui.open_highlighters();
    ui.click(ADD);
    ui.type_text("disk");
    let n = rules.len();
    let mut added = ui.rules()[n].clone();
    assert_eq!(added.text, "disk");
    if leave_field {
        ui.click_in_rule(n, WHOLE_LINE);
        added.whole_line = true;
    }
    rules.push(added);
    ui.close_highlighters(way).await;
    assert_eq!(ui.rules(), rules, "{way:?} took something back");
}

#[gpui_kit::test]
async fn ac29_the_keys_go_back_to_each_pane(cx: &mut TestAppContext) {
    let (_dir, mut ui) = split_disk(cx).await;
    for way in WAYS {
        for leave_field in [false, true] {
            for pane in Pane::BOTH {
                // Few rows, so that each control is on screen.
                ui.set_rules(&[whole("error", Red)]);
                ui.keys_to(pane);
                add_and_close(&mut ui, way, leave_field).await;
                let when = format!("{way:?}, the {pane:?} pane");
                wait_for_keys(&mut ui, &when, |ui| ui.focused(pane)).await;
            }
        }
    }
}

#[gpui_kit::test]
async fn ac29_the_keys_go_back_to_the_filter_field(cx: &mut TestAppContext) {
    let (_dir, mut ui) = split_table(cx).await;
    for way in WAYS {
        ui.focus_field();
        ui.clear();
        ui.type_text("abc");
        add_and_close(&mut ui, way, false).await;
        wait_for_keys(&mut ui, &format!("{way:?}"), Ui::field_focused).await;
        assert_eq!(ui.field(), "abc", "{way:?}: the text in the field");
        ui.type_text("d");
        assert!(ui.field().contains('d'), "{way:?}: typed without a click");
    }
}

#[gpui_kit::test]
async fn ac29_the_keys_go_back_to_the_find_field(cx: &mut TestAppContext) {
    let (_dir, mut ui) = split_table(cx).await;
    ui.type_find("error");
    ui.wait_hit(Pane::Upper, 2, 0..5, "error").await;
    for way in WAYS {
        add_and_close(&mut ui, way, false).await;
        assert!(ui.bar_open(), "{way:?} closed the find bar");
        wait_for_keys(&mut ui, &format!("{way:?}"), |ui| ui.find_focused()).await;
        assert_eq!(ui.find_text(), "error", "{way:?}: the text in the field");
    }
}

/// Escape right after opening, and with nothing changed.
#[gpui_kit::test]
async fn ac29_closed_as_it_was_opened(cx: &mut TestAppContext) {
    let (_dir, mut ui) = split_table(cx).await;
    ui.wait_for_log_focus().await;
    let rules = [whole("error", Red), regex(rule("(", Blue))];
    ui.set_rules(&rules);
    for way in WAYS {
        ui.open_highlighters();
        ui.close_highlighters(way).await;
        assert_eq!(ui.rules(), rules, "{way:?}");
        wait_for_keys(&mut ui, &format!("{way:?}"), |ui| ui.focused(Pane::Upper)).await;
    }
}

// AC-30

/// How far bounds may be off.
const TOLERANCE: f32 = 0.5;
/// The parts of a row besides its colors.
const PARTS: [&str; 8] = [ON, PATTERN, REGEX, MATCH_CASE, WHOLE_LINE, UP, DOWN, REMOVE];
/// The parts of a row, with its eight colors.
const PART_COUNT: usize = PARTS.len() + RuleColor::ALL.len();

fn within_sides(inner: Bounds<Pixels>, outer: Bounds<Pixels>) -> bool {
    inner.left() >= outer.left() - px(TOLERANCE) && inner.right() <= outer.right() + px(TOLERANCE)
}

fn within_height(inner: Bounds<Pixels>, outer: Bounds<Pixels>) -> bool {
    inner.top() >= outer.top() - px(TOLERANCE) && inner.bottom() <= outer.bottom() + px(TOLERANCE)
}

fn window_bounds(window: &Window) -> Bounds<Pixels> {
    Bounds::new(point(px(0.), px(0.)), window.viewport_size())
}

/// The box of the dialog. Its content is cut off there.
fn surface(window: &mut Window) -> Bounds<Pixels> {
    let found = window.within("dialog").find_all("surface");
    let first = found.first().expect("the dialog has no box");
    found
        .iter()
        .fold(first.bounds(), |all, each| all.intersect(&each.bounds()))
}

#[track_caller]
fn assert_buttons_inside(ui: &mut Ui, when: &str) {
    ui.read(|window, _| {
        let (all, surface) = (window_bounds(window), surface(window));
        for id in [ADD, DONE] {
            let button = window.find(id);
            let bounds = button.bounds();
            assert!(button.visible(), "{when}: {id} is not visible");
            for outer in [all, surface] {
                assert!(
                    within_sides(bounds, outer) && within_height(bounds, outer),
                    "{when}: {id} at {bounds:?} is not inside {outer:?}"
                );
            }
        }
    });
}

/// Which parts of which rows are inside the window. Asserts that no part of a
/// row that is there is cut off at its sides.
#[track_caller]
fn parts_inside(ui: &mut Ui) -> Vec<(usize, usize)> {
    ui.read(|window, _| {
        let (all, surface) = (window_bounds(window), surface(window));
        let mut inside = Vec::new();
        for n in 0..MAX_RULES {
            let Some(row) = window.try_find((RULE, n)) else {
                continue;
            };
            if !row.visible() {
                continue;
            }
            let mut parts: Vec<_> = PARTS
                .iter()
                .map(|id| window.within((RULE, n)).find(*id))
                .collect();
            let colors = window.within((RULE, n)).within(COLORS).elements();
            parts.extend(RuleColor::ALL.map(|color| {
                let button = colors
                    .iter()
                    .find(|each| each.label() == Some(color.name()));
                button.expect("a button for each color").clone()
            }));
            for (at, part) in parts.iter().enumerate() {
                let bounds = part.bounds();
                for outer in [all, surface, row.bounds()] {
                    assert!(
                        within_sides(bounds, outer),
                        "rule {n}: {:?} at {bounds:?} is cut off at the sides of {outer:?}",
                        part.path().last()
                    );
                }
                assert!(
                    bounds.size.width > px(0.),
                    "rule {n}: part {at} has no width"
                );
                if part.visible() && within_height(bounds, all) {
                    inside.push((n, at));
                }
            }
        }
        inside
    })
}

/// Turns the wheel over the row that is nearest to the middle of the window.
fn scroll_rows(ui: &mut Ui, y: f32) {
    ui.act(|window, cx| {
        let middle = window_bounds(window).center();
        let row = (0..MAX_RULES)
            .filter_map(|n| window.try_find((RULE, n)))
            .filter(|row| row.visible())
            .map(|row| row.bounds())
            .min_by(|one, other| {
                let off = |bounds: &Bounds<Pixels>| (bounds.center().y - middle.y).abs();
                off(one).partial_cmp(&off(other)).expect("a number")
            })
            .expect("no row is visible");
        let position = point(row.center().x, row.center().y);
        let event = ScrollEvent {
            position,
            delta: ScrollDelta::Pixels(point(px(0.), px(y))),
            ..Default::default()
        };
        window.dispatch_event(event.to_platform_input(), cx);
    });
}

#[gpui_kit::test]
async fn ac30_32_rules_in_the_smallest_window(cx: &mut TestAppContext) {
    let (_dir, mut ui) = split_table(cx).await;
    let mut rules: Vec<Rule> = (0..MAX_RULES)
        .map(|n| rule(&format!("a text of rule {n}"), RuleColor::ALL[n % 8]))
        .collect();
    // One with a message, and one with a long text.
    rules[3] = regex(rule("(", Red));
    rules[5].text = "x".repeat(300);
    ui.set_rules(&rules);
    let smallest = size(px(MIN_WINDOW_WIDTH), px(MIN_WINDOW_HEIGHT));
    ui.cx.simulate_window_resize(ui.window, smallest);
    ui.settle();
    ui.open_highlighters();
    ui.idle(30).await;
    ui.read(|window, _| {
        assert_eq!(
            window.viewport_size(),
            size(px(480.), px(MIN_WINDOW_HEIGHT))
        );
    });
    assert_buttons_inside(&mut ui, "opened");

    let mut seen = [[false; PART_COUNT]; MAX_RULES];
    let mut note = |ui: &mut Ui| {
        for (n, part) in parts_inside(ui) {
            seen[n][part] = true;
        }
        seen.iter()
            .enumerate()
            .find(|(_, parts)| parts.contains(&false))
            .map(|(n, parts)| (n, *parts))
    };
    let mut missing = note(&mut ui);
    // More than enough for 32 rows of the height of the window.
    for _ in 0..400 {
        if missing.is_none() {
            break;
        }
        scroll_rows(&mut ui, -30.);
        missing = note(&mut ui);
    }
    assert_eq!(
        missing, None,
        "a row that cannot be scrolled into the window"
    );
    for _ in 0..10 {
        scroll_rows(&mut ui, -2_000.);
    }
    assert_buttons_inside(&mut ui, "scrolled to the end");

    // The last row can be used there.
    let last = MAX_RULES - 1;
    ui.click_in_rule(last, WHOLE_LINE);
    rules[last].whole_line = true;
    assert_eq!(ui.rules(), rules, "a toggle of the last rule");
    ui.click_in_rule(last, REMOVE);
    rules.pop();
    assert_eq!(ui.rules(), rules, "the last rule removed");
    assert_buttons_inside(&mut ui, "with 31 rules");
    ui.close_highlighters(Close::Done).await;
}

// AC-31

#[gpui_kit::test]
async fn ac31_one_window_shows_the_dialog(cx: &mut TestAppContext) {
    let (dir, mut first) = split_table(cx).await;
    let path = dir.path().join("table.log");
    let mut second = window_on(Mode::Split, &path, &[], cx).await;
    first.open_highlighters();
    first.click(ADD);
    first.type_text("disk");

    second.open_highlighters();
    first.wait_highlighters_gone("opened in the second").await;
    second.assert_rules(&[rule("disk", Red)], "in the second");
    second.type_pattern(0, "error");
    second.click_in_rule(0, WHOLE_LINE);
    second.click(ADD);
    let rules = [whole("error", Red), rule("", Orange)];
    second.assert_rules(&rules, "changed in the second");
    for ui in [&mut first, &mut second] {
        ui.assert_tinted(Pane::Upper, &[(2, Red), (4, Red), (5, Red)], "a window");
    }
    assert_eq!(first.highlighters(), 0, "the first");

    first.open_highlighters();
    second.wait_highlighters_gone("opened in the first").await;
    first.assert_rules(&rules, "back in the first");
    assert_eq!(first.read(|window, _| highlighters_in(window)), 1);
}
