//! The bar below the log: a field for a text or a regular expression to find,
//! and a notice about the search. It makes the pattern. Searching, and going
//! to what was found, is up to `MainView`.

use gpui_kit::{
    App, AppContext as _, Context, Div, Entity, EventEmitter, IntoElement, KeyBinding, Render,
    SharedString, Stateful, Subscription, TestSupportExt as _, Window,
    component::{
        ActiveTheme as _, IconName, Sizable as _,
        button::{Button, ButtonVariants as _},
        h_flex,
        input::{Escape, Input, InputEvent, InputState},
        label::Label,
        tooltip::Tooltip,
    },
    div,
    prelude::*,
    px,
};
use skylog_core::{filter::Pattern, search::Direction};

use crate::filter_bar::{around_field, paste, pattern, toggle};

/// The element ids.
pub const BAR: &str = "find-bar";
pub const FIELD: &str = "find-field";
pub const REGEX: &str = "find-regex";
pub const MATCH_CASE: &str = "find-match-case";
pub const PREVIOUS: &str = "find-previous";
pub const NEXT: &str = "find-next";
pub const CLOSE: &str = "find-close";
/// The element around the notice. Always there with the bar.
pub const NOTICE: &str = "find-notice";

/// The key context of the bar.
const KEY_CONTEXT: &str = "FindBar";
/// The label of the field.
const FIELD_LABEL: &str = "Find";
const FIELD_MIN_WIDTH: f32 = 100.;

/// Registers the keys of the bar. Call once at startup.
pub(crate) fn bind_keys(cx: &mut App) {
    // The kit binds it in a field only. Here it is for the toggles and the
    // buttons, too.
    cx.bind_keys([KeyBinding::new("escape", Escape, Some(KEY_CONTEXT))]);
}

/// What the bar tells `MainView`.
pub enum FindEvent {
    /// The text or a toggle changed.
    Changed,
    /// To the next hit, or the previous one.
    Go(Direction),
    Close,
}

/// What is looked for: the text, `Regex` and `Match case`.
type Wanted = (SharedString, bool, bool);

pub struct FindBar {
    input: Entity<InputState>,
    regex: bool,
    case: bool,
    /// What `pattern` was made of.
    wanted: Wanted,
    /// `None` without a text, or why it cannot be used.
    pattern: Result<Option<Pattern>, SharedString>,
    /// New whenever the pattern is.
    version: u64,
    /// About the search. Shown while the pattern can be used.
    notice: SharedString,
    _subscription: Subscription,
}

impl EventEmitter<FindEvent> for FindBar {}

impl FindBar {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let input = cx.new(|cx| InputState::new(window, cx));
        let subscription = cx.subscribe(&input, |this, _, event, cx| match event {
            InputEvent::Change => this.changed(cx),
            InputEvent::PressEnter { shift, .. } => {
                let direction = if *shift {
                    Direction::Backward
                } else {
                    Direction::Forward
                };
                cx.emit(FindEvent::Go(direction));
            }
            InputEvent::Focus | InputEvent::Blur => {}
        });
        Self {
            input,
            regex: false,
            case: false,
            wanted: Wanted::default(),
            pattern: Ok(None),
            version: 0,
            notice: SharedString::default(),
            _subscription: subscription,
        }
    }

    /// The pattern to look for, with a number that tells it apart from the
    /// ones before. `None` without a text, or if it cannot be used.
    pub fn pattern(&self) -> Option<(&Pattern, u64)> {
        let pattern = self.pattern.as_ref().ok()?.as_ref()?;
        Some((pattern, self.version))
    }

    pub fn is_empty(&self) -> bool {
        self.wanted.0.is_empty()
    }

    /// Whether something in the bar has the keys.
    pub fn has_keys(window: &Window) -> bool {
        window
            .context_stack()
            .iter()
            .any(|context| context.contains(KEY_CONTEXT))
    }

    /// Gives the keys to the field, with all of its text selected.
    pub fn focus_field(&self, window: &mut Window, cx: &mut Context<Self>) {
        self.input.update(cx, |input, cx| {
            input.focus(window, cx);
            input.select_all(window, cx);
        });
    }

    /// Puts `text` in the field, as it is and not as a regex. Tells whether
    /// that changes what is looked for. Sends no event.
    pub fn fill(&mut self, text: String, window: &mut Window, cx: &mut Context<Self>) -> bool {
        self.regex = false;
        self.input
            .update(cx, |input, cx| input.set_value(text, window, cx));
        self.update_pattern(cx)
    }

    /// Shows `notice` about the search, or none if it is empty.
    pub fn set_notice(&mut self, notice: impl Into<SharedString>, cx: &mut Context<Self>) {
        let notice = notice.into();
        if self.notice != notice {
            self.notice = notice;
            cx.notify();
        }
    }

    fn changed(&mut self, cx: &mut Context<Self>) {
        if self.update_pattern(cx) {
            cx.emit(FindEvent::Changed);
        }
    }

    /// Tells whether it took the paste, see [`paste`]. The field then tells of
    /// its change.
    fn paste(&mut self, text: &str, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let Some(regex) = paste(&self.input, text, self.regex, window, cx) else {
            return false;
        };
        self.regex = regex;
        true
    }

    /// Makes the pattern anew if the text or a toggle changed.
    fn update_pattern(&mut self, cx: &mut Context<Self>) -> bool {
        let wanted = (self.input.read(cx).value(), self.regex, self.case);
        if wanted == self.wanted {
            return false;
        }
        self.pattern = if wanted.0.is_empty() {
            Ok(None)
        } else {
            pattern(&wanted.0, self.regex, self.case).map(Some)
        };
        self.wanted = wanted;
        self.version += 1;
        cx.notify();
        true
    }
}

impl Render for FindBar {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        let (border, background, muted, danger) = (
            theme.border,
            theme.background,
            theme.muted_foreground,
            theme.danger,
        );
        let this = cx.weak_entity();
        let field = Input::new(&self.input)
            .id(FIELD)
            .aria_label(FIELD_LABEL)
            .small()
            .on_paste(move |clipboard, window, cx| {
                let Some(text) = clipboard.text() else {
                    return false;
                };
                this.upgrade()
                    .is_some_and(|bar| bar.update(cx, |bar, cx| bar.paste(&text, window, cx)))
            });
        let regex = toggle(REGEX, "Regex", self.regex, cx).on_click(cx.listener(
            |this, checked: &bool, _, cx| {
                this.regex = *checked;
                this.changed(cx);
            },
        ));
        let case = toggle(MATCH_CASE, "Match case", self.case, cx).on_click(cx.listener(
            |this, checked: &bool, _, cx| {
                this.case = *checked;
                this.changed(cx);
            },
        ));
        let button = |id, icon: IconName, label| {
            Button::new(id)
                .ghost()
                .small()
                .icon(icon)
                .accessibility_label(label)
        };
        let go = |direction| {
            cx.listener(move |_, _, _, cx: &mut Context<Self>| cx.emit(FindEvent::Go(direction)))
        };
        let previous =
            button(PREVIOUS, IconName::ChevronUp, "Previous").on_click(go(Direction::Backward));
        let next = button(NEXT, IconName::ChevronDown, "Next").on_click(go(Direction::Forward));
        let close = button(CLOSE, IconName::Close, "Close")
            .on_click(cx.listener(|_, _, _, cx| cx.emit(FindEvent::Close)));
        let (notice, color) = match &self.pattern {
            Ok(_) => (self.notice.clone(), muted),
            Err(message) => (message.clone(), danger),
        };
        let whole_notice = notice.clone();
        h_flex()
            .id(BAR)
            .test_support()
            .key_context(KEY_CONTEXT)
            .flex_shrink_0()
            .gap_1()
            .p_1()
            .border_t_1()
            .border_color(border)
            .bg(background)
            .on_action(cx.listener(|_, _: &Escape, _, cx| cx.emit(FindEvent::Close)))
            .child(around_field(&self.input, field).min_w(px(FIELD_MIN_WIDTH)))
            .child(
                controls("find-controls")
                    .child(regex)
                    .child(case)
                    .child(previous)
                    .child(next),
            )
            // As much of it as there is room for: the bar is always equally
            // high, and the field equally wide.
            .child(
                div()
                    .id(NOTICE)
                    .test_support()
                    .flex_1()
                    .min_w_0()
                    .text_sm()
                    .when(!notice.is_empty(), |element| {
                        element
                            .child(Label::new(notice).text_color(color).truncate())
                            .tooltip(move |window, cx| {
                                Tooltip::new(whole_notice.clone()).build(window, cx)
                            })
                    }),
            )
            .child(controls("find-close-control").child(close))
    }
}

/// An element for controls that leave the keys where they are when clicked.
fn controls(id: &'static str) -> Stateful<Div> {
    h_flex()
        .id(id)
        .capture_any_mouse_down(|_, window, _| window.prevent_default())
        .flex_shrink_0()
        .gap_1()
}
