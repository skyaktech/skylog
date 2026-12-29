//! What the tests of spec M6-2 in the modules `rules_*.rs` share: rules, what
//! they color in a pane, and the dialog `Highlighters`.
//!
//! The window is the `Ui` of `filter_ui.rs`, in place or split. Lines have
//! the numbers on screen, counted from 1, and columns count from 0. Rules and
//! their rows in the dialog count from 0.

use std::{collections::BTreeMap, ops::Range};

use gpui_kit::{
    ElementId, Hsla, Modifiers, Role, Window,
    base::test_support::{ElementSnapshot, texts},
    test::{TestQueryExt as _, TestWindowExt as _},
};
use skylog::{
    app,
    highlighters::{
        self, COLORS, DONE, MATCH_CASE, MESSAGE, ON, PATTERN, REGEX, RULE, TITLE, WHOLE_LINE,
    },
};
use skylog_core::rules::{Rule, RuleColor};

use crate::filter_ui::Ui;
use crate::match_ui::{Colors as _, by_chip, number_of, which_chip};
use crate::split_ui::{Pane, Split as _};

pub const KEY: &str = "secondary-shift-h";
pub const MENU: &str = "View";
pub const ITEM: &str = "Highlighters…";
pub const NO_RULES: &str = "No rules yet.";
pub const UNCLOSED: &str = "Invalid regex: unclosed group";
/// Frames that are more than enough for a dialog to fade.
const FADE: usize = 500;

/// Columns of one row in the color of a rule.
pub type RuleRun = (Range<u64>, RuleColor);

/// A rule that is on, with all toggles off.
pub fn rule(text: &str, color: RuleColor) -> Rule {
    Rule {
        text: text.to_string(),
        regex: false,
        match_case: false,
        whole_line: false,
        color,
        on: true,
    }
}

/// The same with `Whole line`.
pub fn whole(text: &str, color: RuleColor) -> Rule {
    Rule {
        whole_line: true,
        ..rule(text, color)
    }
}

/// `rule` with `Regex`.
pub fn regex(rule: Rule) -> Rule {
    Rule {
        regex: true,
        ..rule
    }
}

/// `rule` with `Match case`.
pub fn case(rule: Rule) -> Rule {
    Rule {
        match_case: true,
        ..rule
    }
}

/// `rule`, switched off.
pub fn off(rule: Rule) -> Rule {
    Rule { on: false, ..rule }
}

/// Which of the eight colors it is. Checks its opacity too.
#[track_caller]
pub fn which_color(color: Hsla) -> RuleColor {
    let colors = RuleColor::ALL.map(highlighters::color);
    RuleColor::ALL[which_chip(color, &colors)]
}

/// The ways to close the dialog.
#[derive(Clone, Copy, Debug)]
pub enum Close {
    Done,
    Escape,
}

/// What a row of the dialog shows.
#[derive(Clone, Debug, PartialEq)]
pub struct ShownRule {
    pub rule: Rule,
    pub message: Option<String>,
}

/// What the tests of spec M6-2 do and read.
pub trait Rules {
    /// Puts `rules` in place of the rules. Draws no frame.
    fn set_rules(&mut self, rules: &[Rule]);
    /// `app::rules`, without drawing a frame.
    fn rules(&mut self) -> Vec<Rule>;
    /// `Row::tint` of each row of `pane`, with its number.
    fn tints_in(&mut self, pane: Pane) -> Vec<(u64, Option<Hsla>)>;
    /// The rows of `pane` with a tint, and its color.
    fn tinted_in(&mut self, pane: Pane) -> BTreeMap<u64, RuleColor>;
    /// The rows of `pane` with a `Highlighted`, by color. For a window
    /// without chips and hits.
    fn matched_in(&mut self, pane: Pane) -> BTreeMap<u64, Vec<RuleRun>>;
    /// Asserts that just these rows of `pane` have a tint.
    fn assert_tinted(&mut self, pane: Pane, expected: &[(u64, RuleColor)], what: &str);
    /// Asserts that just these columns of `pane` have a `Highlighted`.
    fn assert_matched(&mut self, pane: Pane, expected: &[(u64, &[RuleRun])], what: &str);

    /// How many dialogs `Highlighters` the window shows.
    fn highlighters(&mut self) -> usize;
    /// Shows the dialog with its key.
    fn open_highlighters(&mut self);
    /// Closes the dialog, and waits until it is gone.
    async fn close_highlighters(&mut self, way: Close);
    /// Waits until the window shows no such dialog.
    async fn wait_highlighters_gone(&mut self, when: &str);
    /// The rows of the dialog, from top to bottom.
    fn shown_rules(&mut self) -> Vec<ShownRule>;
    /// Asserts that `app::rules` and the rows of the dialog are `rules`.
    fn assert_rules(&mut self, rules: &[Rule], when: &str);
    /// Clicks the control `id` in the row of rule `n`.
    fn click_in_rule(&mut self, n: usize, id: &'static str);
    fn click_color(&mut self, n: usize, color: RuleColor);
    /// Whether the text field of rule `n` has the keys.
    fn pattern_focused(&mut self, n: usize) -> bool;
    /// Clicks the text field of rule `n` and types `text` in place of its
    /// text.
    fn type_pattern(&mut self, n: usize, text: &str);
}

impl Rules for Ui {
    fn set_rules(&mut self, rules: &[Rule]) {
        self.cx.update(|cx| app::set_rules(rules.to_vec(), cx));
    }

    fn rules(&mut self) -> Vec<Rule> {
        self.cx.read(app::rules)
    }

    fn tints_in(&mut self, pane: Pane) -> Vec<(u64, Option<Hsla>)> {
        let view = self.pane(pane);
        self.read(|_, cx| {
            let frame = view.read(cx).frame().expect("no frame yet");
            frame
                .rows
                .iter()
                .map(|row| (number_of(row), row.tint))
                .collect()
        })
    }

    #[track_caller]
    fn tinted_in(&mut self, pane: Pane) -> BTreeMap<u64, RuleColor> {
        self.tints_in(pane)
            .into_iter()
            .filter_map(|(number, tint)| Some((number, which_color(tint?))))
            .collect()
    }

    #[track_caller]
    fn matched_in(&mut self, pane: Pane) -> BTreeMap<u64, Vec<RuleRun>> {
        let colors = RuleColor::ALL.map(highlighters::color);
        by_chip(&self.painted_in(pane), &colors)
            .into_iter()
            .map(|(number, runs)| {
                let runs = runs
                    .into_iter()
                    .map(|(columns, n)| (columns, RuleColor::ALL[n]));
                (number, runs.collect())
            })
            .collect()
    }

    #[track_caller]
    fn assert_tinted(&mut self, pane: Pane, expected: &[(u64, RuleColor)], what: &str) {
        let shown = self.numbers_in(pane);
        for (number, _) in expected {
            assert!(
                shown.contains(number),
                "{what}: line {number} is not drawn in the {pane:?} pane, only {shown:?}"
            );
        }
        assert_eq!(
            self.tinted_in(pane),
            expected.iter().copied().collect(),
            "{what}: the rows of the {pane:?} pane with a tint"
        );
    }

    #[track_caller]
    fn assert_matched(&mut self, pane: Pane, expected: &[(u64, &[RuleRun])], what: &str) {
        let shown = self.numbers_in(pane);
        for (number, _) in expected {
            assert!(
                shown.contains(number),
                "{what}: line {number} is not drawn in the {pane:?} pane, only {shown:?}"
            );
        }
        assert_eq!(
            self.matched_in(pane),
            expected
                .iter()
                .map(|(number, runs)| (*number, runs.to_vec()))
                .collect(),
            "{what}: the colored columns of the {pane:?} pane"
        );
    }

    fn highlighters(&mut self) -> usize {
        self.read(|window, _| highlighters_in(window))
    }

    #[track_caller]
    fn open_highlighters(&mut self) {
        assert_eq!(self.highlighters(), 0, "the dialog is open already");
        self.press(KEY);
        self.settle();
        assert_eq!(self.highlighters(), 1, "Cmd-Shift-H shows no dialog");
    }

    async fn close_highlighters(&mut self, way: Close) {
        match way {
            Close::Done => self.click(DONE),
            Close::Escape => self.press("escape"),
        }
        self.wait_highlighters_gone(&format!("{way:?}")).await;
        // The keys come back once it has faded.
        self.idle(20).await;
        self.settle();
    }

    async fn wait_highlighters_gone(&mut self, when: &str) {
        for _ in 0..FADE {
            if self.highlighters() == 0 {
                return;
            }
            self.idle(1).await;
        }
        panic!("{when}: the dialog is still there");
    }

    #[track_caller]
    fn shown_rules(&mut self) -> Vec<ShownRule> {
        self.read(|window, _| {
            let count = rule_count(window);
            let tops: Vec<_> = (0..count)
                .map(|n| window.find((RULE, n)).bounds().top())
                .collect();
            assert!(
                tops.is_sorted_by(|above, below| above < below),
                "the rows are not one below the other: {tops:?}"
            );
            (0..count).map(|n| shown_rule(window, n)).collect()
        })
    }

    #[track_caller]
    fn assert_rules(&mut self, rules: &[Rule], when: &str) {
        assert_eq!(self.rules(), rules, "{when}: the rules");
        let shown: Vec<Rule> = self.shown_rules().into_iter().map(|row| row.rule).collect();
        assert_eq!(shown, rules, "{when}: the rows");
    }

    #[track_caller]
    fn click_in_rule(&mut self, n: usize, id: &'static str) {
        self.act(|window, cx| window.within((RULE, n)).click(id, cx));
    }

    #[track_caller]
    fn click_color(&mut self, n: usize, color: RuleColor) {
        let button = self.read(|window, _| color_button(window, n, color));
        assert!(button.visible(), "{color:?} of rule {n} is not visible");
        self.click_at(button.bounds().center(), 1, Modifiers::default());
    }

    #[track_caller]
    fn pattern_focused(&mut self, n: usize) -> bool {
        self.read(|window, _| {
            let field = window.within((RULE, n)).find(PATTERN);
            field.focused() == Some(true)
        })
    }

    #[track_caller]
    fn type_pattern(&mut self, n: usize, text: &str) {
        self.click_in_rule(n, PATTERN);
        assert!(self.pattern_focused(n), "a click gave field {n} no keys");
        self.press("secondary-a");
        self.press("backspace");
        self.type_text(text);
    }
}

pub fn highlighters_in(window: &Window) -> usize {
    window
        .find_all_by_role(Role::Dialog)
        .into_iter()
        .filter(|dialog| dialog.label() == Some(TITLE))
        .count()
}

/// How many rows the dialog has.
pub fn rule_count(window: &Window) -> usize {
    (0usize..)
        .take_while(|&n| window.try_find((RULE, n)).is_some())
        .count()
}

/// The button of `color` in the row of rule `n`.
#[track_caller]
pub fn color_button(window: &mut Window, n: usize, color: RuleColor) -> ElementSnapshot {
    window
        .within((RULE, n))
        .within(COLORS)
        .find_by_label(color.name())
}

/// The text in `MESSAGE` of the row of rule `n`, if there is any.
fn message_in(window: &Window, n: usize) -> Option<String> {
    let (row, message) = (ElementId::from((RULE, n)), ElementId::from(MESSAGE));
    let text: String = texts(window)
        .iter()
        .filter(|text| {
            text.visible() && text.path().contains(&row) && text.path().contains(&message)
        })
        .map(|text| text.text())
        .collect();
    (!text.is_empty()).then_some(text)
}

#[track_caller]
fn shown_rule(window: &mut Window, n: usize) -> ShownRule {
    let selected: Vec<RuleColor> = RuleColor::ALL
        .into_iter()
        .filter(|color| color_button(window, n, *color).selected() == Some(true))
        .collect();
    let [color] = selected[..] else {
        panic!("rule {n}: the colors {selected:?} are selected, not one");
    };
    let message = message_in(window, n);
    let row = window.within((RULE, n));
    let checked = |id: &'static str| {
        row.find(id)
            .checked()
            .unwrap_or_else(|| panic!("rule {n}: {id} is neither on nor off"))
    };
    let rule = Rule {
        text: row.find(PATTERN).value().unwrap_or_default().to_string(),
        regex: checked(REGEX),
        match_case: checked(MATCH_CASE),
        whole_line: checked(WHOLE_LINE),
        color,
        on: checked(ON),
    };
    ShownRule { rule, message }
}

/// Title and text of the alerts that all of `windows` show.
pub fn alerts(windows: &mut [&mut Ui]) -> Vec<(String, String)> {
    windows.iter_mut().filter_map(|ui| ui.alert()).collect()
}

/// Closes the alert of a window with Enter, and waits until it is gone.
pub async fn close_alert(ui: &mut Ui) {
    assert!(ui.alert().is_some(), "no alert to close");
    ui.press("enter");
    for _ in 0..FADE {
        if ui.alert().is_none() {
            ui.idle(20).await;
            ui.settle();
            return;
        }
        ui.idle(1).await;
    }
    panic!("Enter did not close the alert");
}
