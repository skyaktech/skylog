//! The dialog that asks for a line to go to, and how what was typed is read.

use gpui_kit::{
    App, AppContext as _, Context, Entity, FocusHandle, Focusable, IntoElement, KeyBinding,
    NoAction, Render, SharedString, Subscription, Window,
    component::{
        ActiveTheme as _,
        input::{Input, InputEvent, InputState},
        label::Label,
        v_flex,
    },
    div,
    prelude::*,
};

use crate::{filter_bar::count_copies, status};

/// The title of the dialog.
pub const TITLE: &str = "Go to Line";
/// The label of the field.
pub const FIELD: &str = "Line";
/// What is said when the text is not a line number.
pub const INVALID: &str = "Enter a line number, such as 1200.";

/// The key context around `Cancel`.
pub(crate) const CANCEL_CONTEXT: &str = "GoToLineCancel";

/// Registers the keys of the dialog. Call once at startup.
pub(crate) fn bind_keys(cx: &mut App) {
    // A dialog takes Enter for its own, which goes to the line. On `Cancel` it
    // is for the button.
    cx.bind_keys([KeyBinding::new("enter", NoAction, Some(CANCEL_CONTEXT))]);
}

/// The line number in `typed`, counted from 1. Spaces around it and commas
/// anywhere in it are left out. A number too large for 64 bits is
/// `u64::MAX`, which is past the last line of any log. `None` if it is not a
/// line number.
pub fn parse(typed: &str) -> Option<u64> {
    let digits: String = typed.trim().chars().filter(|&c| c != ',').collect();
    if digits.is_empty() || !digits.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    let digits = digits.trim_start_matches('0');
    if digits.is_empty() {
        return None;
    }
    Some(digits.parse().unwrap_or(u64::MAX))
}

/// Why a line past the last one cannot be gone to, in a log of `lines`
/// lines, which may still be `indexing`.
pub fn past_the_end(lines: u64, indexing: bool) -> String {
    match (lines, indexing) {
        (0, false) => "There are no lines.".into(),
        (1, false) => "There is only 1 line.".into(),
        (_, false) => format!("There are only {}.", status::lines(lines)),
        (0, true) => "No lines are indexed yet.".into(),
        (1, true) => "Only 1 line is indexed so far.".into(),
        (_, true) => format!("Only {} are indexed so far.", status::lines(lines)),
    }
}

/// Why `line`, counted from 1, is not shown: the filters looked at it and
/// left it out.
pub fn hidden(line: u64) -> String {
    format!("Line {} is hidden by the filters.", status::grouped(line))
}

/// Why `line`, counted from 1, is not shown: not every filter has looked at
/// it yet.
pub fn not_filtered(line: u64) -> String {
    format!("Line {} is not filtered yet.", status::grouped(line))
}

/// Why `line`, counted from 1, is not shown: a scan that failed never
/// looked at it.
pub fn could_not_filter(line: u64) -> String {
    format!(
        "Line {} was not filtered: the log could not be read that far.",
        status::grouped(line)
    )
}

/// What the dialog shows between its title and its buttons: the field, and
/// why the line cannot be gone to.
pub struct Form {
    input: Entity<InputState>,
    message: Option<SharedString>,
    _changed: Subscription,
}

impl Form {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let input = cx.new(|cx| InputState::new(window, cx));
        let changed = cx.subscribe(&input, |this: &mut Self, _, event: &InputEvent, cx| {
            if matches!(event, InputEvent::Change) && this.message.take().is_some() {
                cx.notify();
            }
        });
        Self {
            input,
            message: None,
            _changed: changed,
        }
    }

    /// What is in the field.
    pub fn text(&self, cx: &App) -> SharedString {
        self.input.read(cx).value()
    }

    /// Shows why the line cannot be gone to, until the text changes.
    pub fn refuse(&mut self, message: String, cx: &mut Context<Self>) {
        self.message = Some(message.into());
        cx.notify();
    }
}

/// The field.
impl Focusable for Form {
    fn focus_handle(&self, cx: &App) -> FocusHandle {
        self.input.focus_handle(cx)
    }
}

impl Render for Form {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let danger = cx.theme().danger;
        v_flex()
            .gap_2()
            .child(Label::new(FIELD))
            .child(count_copies(div()).child(Input::new(&self.input).aria_label(FIELD)))
            .when_some(self.message.clone(), |form, message| {
                form.child(Label::new(message).text_color(danger))
            })
    }
}
