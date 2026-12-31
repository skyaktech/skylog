//! The dialog `Highlighters`, where the rules of the app are edited. Every
//! change counts at once: the log behind the dialog shows it.

use gpui_kit::{
    AnyElement, AnyWindowHandle, App, AppContext as _, Context, Entity, Global, Hsla, IntoElement,
    KeyBinding, NoAction, Render, ScrollHandle, SharedString, Subscription, TestSupportExt as _,
    Window,
    component::{
        ActiveTheme as _, Disableable as _, IconName, Selectable as _, Sizable as _,
        WindowExt as _,
        button::{Button, ButtonVariants as _},
        dialog::DialogId,
        h_flex,
        input::{Input, InputEvent, InputState},
        label::Label,
        scroll::ScrollableElement as _,
        switch::Switch,
        v_flex,
    },
    div, hsla,
    prelude::*,
    px,
};
use skylog_core::{
    filter::PatternError,
    rules::{MAX_RULES, Rule, RuleColor},
};

use crate::{
    filter_bar::{invalid, paste, toggle},
    rule_store::{self, Rules},
};

/// The title of the dialog.
pub const TITLE: &str = "Highlighters";
/// The element ids. The row of rule `n`, counted from 0, is `(RULE, n)`.
pub const RULE: &str = "highlight-rule";
/// Within a row: the switch, the text field, the toggles, the element around
/// the eight buttons for the color, the other buttons, and why the pattern
/// cannot be used.
pub const ON: &str = "on";
pub const PATTERN: &str = "pattern";
pub const REGEX: &str = "regex";
pub const MATCH_CASE: &str = "match-case";
pub const WHOLE_LINE: &str = "whole-line";
pub const COLORS: &str = "colors";
pub const UP: &str = "up";
pub const DOWN: &str = "down";
pub const REMOVE: &str = "remove";
pub const MESSAGE: &str = "message";
/// The buttons below the rows.
pub const ADD: &str = "highlight-add";
pub const DONE: &str = "highlight-done";

/// Shown in place of the rows.
const NO_RULES: &str = "No rules yet.";
/// The key context of what is in the dialog.
const KEY_CONTEXT: &str = "Highlighters";
/// How wide the dialog is, if the window is wide enough.
const WIDTH: f32 = 640.;
/// The rows take this part of the height of the window at most, and leave
/// this many pixels for the rest of the dialog and the space around it.
const MAX_HEIGHT: f32 = 0.6;
const HEIGHT_OF_REST: f32 = 144.;
const RING_ROOM: f32 = 3.;
/// How wide and high a button for a color is, and the color in it.
const COLOR_BUTTON: f32 = 20.;
const COLOR_DOT: f32 = 14.;

/// The color of a rule, without opacity.
pub fn color(color: RuleColor) -> Hsla {
    let hue = match color {
        RuleColor::Red => 0.,
        RuleColor::Orange => 28.,
        RuleColor::Yellow => 52.,
        RuleColor::Green => 125.,
        RuleColor::Teal => 178.,
        RuleColor::Blue => 214.,
        RuleColor::Purple => 270.,
        RuleColor::Pink => 322.,
    };
    hsla(hue / 360., 0.8, 0.5, 1.)
}

/// Registers the keys of the dialog. Call once at startup.
pub(crate) fn bind_keys(cx: &mut App) {
    // A dialog takes Enter for its own. Here it is for the button or the
    // toggle that has the keys.
    cx.bind_keys([KeyBinding::new("enter", NoAction, Some(KEY_CONTEXT))]);
}

/// The dialog that was shown last, and its window. It may be closed.
#[derive(Clone, Copy)]
struct Shown {
    window: AnyWindowHandle,
    dialog: DialogId,
}

impl Global for Shown {}

/// Shows the dialog in this window, and closes it in every other.
pub(crate) fn open(window: &mut Window, cx: &mut App) {
    let this = window.window_handle();
    let earlier = cx.try_global::<Shown>().copied();
    if let Some(Shown { window, dialog }) = earlier.filter(|earlier| earlier.window != this) {
        // An error tells that the window is closed.
        let _ = window.update(cx, |_, window, cx| window.close_dialog_by_id(dialog, cx));
    }
    let form = cx.new(|cx| Form::new(window, cx));
    let dialog = window.open_dialog(cx, move |dialog, _, _| {
        dialog
            .title(TITLE)
            .w(px(WIDTH))
            .close_button(false)
            // Enter in a text field does not close it.
            .on_ok(|_, _, _| false)
            .child(form.clone())
    });
    cx.set_global(Shown {
        window: this,
        dialog,
    });
}

/// What the dialog shows below its title: the rules, `Add Rule` and `Done`.
struct Form {
    /// The text field of each rule, in their order.
    fields: Vec<Field>,
    scroll: ScrollHandle,
    _rules_changed: Subscription,
}

struct Field {
    input: Entity<InputState>,
    _typed: Subscription,
}

impl Form {
    fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let rules_changed = cx.observe_global_in::<Rules>(window, |this, window, cx| {
            this.sync_fields(window, cx);
            cx.notify();
        });
        let mut form = Self {
            fields: Vec::new(),
            scroll: ScrollHandle::new(),
            _rules_changed: rules_changed,
        };
        form.sync_fields(window, cx);
        form
    }

    /// Gives each rule a field with its text.
    fn sync_fields(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let rules = rule_store::rules(cx);
        self.fields.truncate(rules.len());
        for (n, rule) in rules.into_iter().enumerate() {
            if n == self.fields.len() {
                self.fields.push(Self::field(window, cx));
            }
            let input = &self.fields[n].input;
            if input.read(cx).value() != rule.text {
                input.update(cx, |input, cx| input.set_value(rule.text, window, cx));
            }
        }
    }

    fn field(window: &mut Window, cx: &mut Context<Self>) -> Field {
        let input = cx.new(|cx| InputState::new(window, cx));
        let typed = cx.subscribe(&input, |this, input, event: &InputEvent, cx| {
            if matches!(event, InputEvent::Change)
                && let Some(n) = this.fields.iter().position(|field| field.input == input)
            {
                let text = input.read(cx).value().to_string();
                this.change(n, |rule| rule.text = text, cx);
            }
        });
        Field {
            input,
            _typed: typed,
        }
    }

    /// Changes rule `n`.
    fn change(&mut self, n: usize, change: impl FnOnce(&mut Rule), cx: &mut Context<Self>) {
        let mut rules = rule_store::rules(cx);
        let Some(rule) = rules.get_mut(n) else { return };
        let before = rule.clone();
        change(rule);
        if *rule == before {
            return;
        }
        let on = rule.on;
        rule_store::set_rules(rules, cx);
        // The row may have got higher by the message.
        let error = cx.global::<Rules>().error(n);
        if message(on, error).is_some() {
            self.scroll.scroll_to_item(n);
        }
    }

    /// Tells whether it took the paste in the field of rule `n`, see [`paste`].
    fn paste(&mut self, n: usize, text: &str, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let Some(rule) = cx.global::<Rules>().list().get(n) else {
            return false;
        };
        let (regex, input) = (rule.regex, self.fields[n].input.clone());
        let Some(regex) = paste(&input, text, regex, window, cx) else {
            return false;
        };
        // Both at once: the text is never looked for the other way.
        let text = input.read(cx).value().to_string();
        self.change(
            n,
            |rule| {
                rule.text = text;
                rule.regex = regex;
            },
            cx,
        );
        true
    }

    /// Adds a rule at the end, and gives the keys to its field.
    fn add(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let mut rules = rule_store::rules(cx);
        if rules.len() >= MAX_RULES {
            return;
        }
        rules.push(Rule {
            text: String::new(),
            regex: false,
            match_case: false,
            whole_line: false,
            color: free_color(&rules),
            on: true,
        });
        rule_store::set_rules(rules, cx);
        self.sync_fields(window, cx);
        if let Some(field) = self.fields.last() {
            field.input.update(cx, |input, cx| input.focus(window, cx));
        }
        self.scroll.scroll_to_bottom();
    }

    /// Lets rule `n` and the one after it change places.
    fn swap_with_next(&mut self, n: usize, cx: &mut Context<Self>) {
        let mut rules = rule_store::rules(cx);
        if n + 1 >= rules.len().min(self.fields.len()) {
            return;
        }
        rules.swap(n, n + 1);
        self.fields.swap(n, n + 1);
        rule_store::set_rules(rules, cx);
    }

    fn remove(&mut self, n: usize, cx: &mut Context<Self>) {
        let mut rules = rule_store::rules(cx);
        if n >= rules.len().min(self.fields.len()) {
            return;
        }
        rules.remove(n);
        self.fields.remove(n);
        rule_store::set_rules(rules, cx);
    }

    /// The row of rule `n` of `count`. `error` tells why its pattern cannot
    /// be used.
    fn row(
        &self,
        n: usize,
        count: usize,
        rule: &Rule,
        error: Option<&PatternError>,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let theme = cx.theme();
        let (border, danger, foreground) = (theme.border, theme.danger, theme.foreground);
        let input = &self.fields[n].input;
        let on = Switch::new(ON)
            .small()
            .checked(rule.on)
            .accessibility_label("On")
            .on_click(cx.listener(move |this, on: &bool, _, cx| {
                this.change(n, |rule| rule.on = *on, cx);
            }));
        let field = Input::new(input)
            .id(PATTERN)
            .aria_label("Pattern")
            .small()
            .on_paste({
                let this = cx.weak_entity();
                move |clipboard, window, cx| {
                    let Some(text) = clipboard.text() else {
                        return false;
                    };
                    this.upgrade().is_some_and(|form| {
                        form.update(cx, |form, cx| form.paste(n, &text, window, cx))
                    })
                }
            });
        let button = |id, icon: IconName, label| {
            Button::new(id)
                .ghost()
                .small()
                .icon(icon)
                .accessibility_label(label)
        };
        let up = button(UP, IconName::ChevronUp, "Move up")
            .disabled(n == 0)
            .on_click(cx.listener(move |this, _, _, cx| {
                if let Some(before) = n.checked_sub(1) {
                    this.swap_with_next(before, cx);
                }
            }));
        let down = button(DOWN, IconName::ChevronDown, "Move down")
            .disabled(n + 1 == count)
            .on_click(cx.listener(move |this, _, _, cx| this.swap_with_next(n, cx)));
        let remove = button(REMOVE, IconName::Close, "Remove")
            .on_click(cx.listener(move |this, _, _, cx| this.remove(n, cx)));
        let regex = toggle(REGEX, "Regex", rule.regex, cx).on_click(cx.listener(
            move |this, on: &bool, _, cx| {
                this.change(n, |rule| rule.regex = *on, cx);
            },
        ));
        let match_case = toggle(MATCH_CASE, "Match case", rule.match_case, cx).on_click(
            cx.listener(move |this, on: &bool, _, cx| {
                this.change(n, |rule| rule.match_case = *on, cx);
            }),
        );
        let whole_line = toggle(WHOLE_LINE, "Whole line", rule.whole_line, cx).on_click(
            cx.listener(move |this, on: &bool, _, cx| {
                this.change(n, |rule| rule.whole_line = *on, cx);
            }),
        );
        let colors = RuleColor::ALL.map(|each| {
            let selected = each == rule.color;
            Button::new(each.name())
                .ghost()
                .size(px(COLOR_BUTTON))
                .p_0()
                .selected(selected)
                .aria_selected(selected)
                .accessibility_label(each.name())
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.change(n, |rule| rule.color = each, cx);
                }))
                .child(
                    div()
                        .size(px(COLOR_DOT))
                        .rounded_full()
                        .bg(color(each))
                        .when(selected, |dot| dot.border_2().border_color(foreground)),
                )
        });
        let message = message(rule.on, error);
        v_flex()
            .id((RULE, n))
            .test_support()
            .flex_shrink_0()
            .gap_1()
            .py_2()
            .when(n > 0, |row| row.border_t_1().border_color(border))
            .child(
                h_flex()
                    .gap_1()
                    .child(on)
                    .child(div().flex_1().min_w_0().ml_1().child(field))
                    .child(up)
                    .child(down)
                    .child(remove),
            )
            .child(
                h_flex()
                    .flex_wrap()
                    .gap_1()
                    .child(regex)
                    .child(match_case)
                    .child(whole_line)
                    .child(
                        h_flex()
                            .id(COLORS)
                            .test_support()
                            .flex_shrink_0()
                            .children(colors),
                    ),
            )
            .when_some(message, |row, message| {
                row.child(
                    div()
                        .id(MESSAGE)
                        .test_support()
                        .text_sm()
                        .child(Label::new(message).text_color(danger)),
                )
            })
            .into_any_element()
    }
}

/// What the row of a rule tells of `error`, if the rule is `on`. An empty text
/// is no error: it is yet to be typed.
fn message(on: bool, error: Option<&PatternError>) -> Option<SharedString> {
    error
        .filter(|error| on && **error != PatternError::Empty)
        .map(|error| invalid(error.clone()))
}

/// The first of the colors that the fewest rules have.
fn free_color(rules: &[Rule]) -> RuleColor {
    RuleColor::ALL
        .into_iter()
        .min_by_key(|color| rules.iter().filter(|rule| rule.color == *color).count())
        .unwrap_or(RuleColor::Red)
}

impl Render for Form {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let (rules, errors): (Vec<Rule>, Vec<Option<PatternError>>) = {
            let rules = cx.global::<Rules>();
            let errors = (0..self.fields.len()).map(|n| rules.error(n).cloned());
            (rules.list().to_vec(), errors.collect())
        };
        let count = rules.len();
        // The fields follow at once when the rules change, see `new`.
        let rows: Vec<_> = rules
            .iter()
            .zip(&errors)
            .enumerate()
            .map(|(n, (rule, error))| self.row(n, count, rule, error.as_ref(), cx))
            .collect();
        let height = window.viewport_size().height;
        let max_height = (height - px(HEIGHT_OF_REST)).min(height * MAX_HEIGHT);
        v_flex()
            .key_context(KEY_CONTEXT)
            .gap_2()
            .when(rows.is_empty(), |form| {
                form.child(Label::new(NO_RULES).text_color(cx.theme().muted_foreground))
            })
            .when(!rows.is_empty(), |form| {
                form.child(
                    div()
                        .relative()
                        // Room for the ring around a control that has the
                        // keys. The rows are cut off at the edge.
                        .ml(px(-RING_ROOM))
                        .child(
                            v_flex()
                                .id("highlight-rules")
                                .pl(px(RING_ROOM))
                                .max_h(max_height)
                                .overflow_y_scroll()
                                .track_scroll(&self.scroll)
                                // Beside the scrollbar.
                                .pr_3()
                                .children(rows),
                        )
                        .vertical_scrollbar(&self.scroll),
                )
            })
            .child(
                h_flex()
                    .justify_between()
                    .child(
                        Button::new(ADD)
                            .label("Add Rule")
                            .disabled(count >= MAX_RULES)
                            .on_click(cx.listener(|this, _, window, cx| this.add(window, cx))),
                    )
                    .child(
                        Button::new(DONE)
                            .primary()
                            .label("Done")
                            .on_click(|_, window, cx| window.close_dialog(cx)),
                    ),
            )
    }
}
