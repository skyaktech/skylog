//! The bar above the log: a field for a text or a regular expression, and the
//! chips made from it. Each chip includes or excludes lines, and can be
//! switched off and on, changed and removed. Which lines pass is up to
//! `MainView`, which tells each chip what to show as its number.

use std::{
    cell::{Cell, RefCell},
    collections::HashMap,
    rc::Rc,
};

use gpui_kit::{
    Action, App, AppContext as _, Bounds, ClickEvent, Context, Div, Entity, EventEmitter,
    FocusHandle, Focusable, Hsla, IntoElement, KeyBinding, MouseButton, MouseDownEvent, Pixels,
    Render, SharedString, Subscription, TestSupportExt as _, Window,
    base::Toggle as BaseToggle,
    component::{
        ActiveTheme as _, IconName, Sizable as _,
        button::{Button, ButtonVariants as _, Toggle, ToggleVariants as _},
        h_flex,
        input::{self, Escape, Input, InputEvent, InputState},
        label::Label,
        progress::Progress,
        v_flex,
    },
    div, hsla,
    prelude::*,
    px, relative,
};
use skylog_core::{
    filter::{Pattern, PatternError, Role, escape},
    session::ChipSession,
};

use crate::{keys::CUT_CONTEXT, log_view};

/// The element ids.
pub const BAR: &str = "filter-bar";
pub const FIELD: &str = "filter-field";
pub const REGEX: &str = "filter-regex";
pub const MATCH_CASE: &str = "filter-match-case";
pub const INCLUDE: &str = "filter-include";
pub const EXCLUDE: &str = "filter-exclude";
/// Chip `n`, counted from 0 in the order on screen, is `(CHIP, n)`.
pub const CHIP: &str = "filter-chip";
/// Within a chip: what a click switches, with the accessible label and
/// `checked`, the mark of `Match case`, the number, and the button that
/// removes the chip.
pub const SWITCH: &str = "switch";
pub const CASE: &str = "case";
pub const COUNT: &str = "count";
pub const REMOVE: &str = "remove";
/// Within a chip: the bar of a chip that scans or is stopped.
pub const PROGRESS: &str = "progress";

/// The accessible label of the bar.
const PROGRESS_LABEL: &str = "Scan progress";
/// How high the bar is.
const PROGRESS_HEIGHT: f32 = 3.;

/// What a chip with `Match case` shows after its text.
const CASE_MARK: &str = "Aa";

/// The most bytes of text that a field makes a pattern of. The window stands
/// still while one is made, for about a second with a text of 1 MB.
const MAX_TEXT: usize = 10_000;
const TOO_LONG: &str = "Text is longer than 10,000 bytes";

/// The label of the field.
const FIELD_LABEL: &str = "Filter";
/// The chips area is at most this part of the window high.
const MAX_HEIGHT: f32 = 0.4;
const CHIP_MAX_WIDTH: f32 = 280.;

/// The colors of chips, as hues. Eight that are told apart easily.
const HUES: [f32; 8] = [210., 30., 130., 0., 270., 180., 320., 55.];

/// The key context of the bar.
const KEY_CONTEXT: &str = "FilterBar";

/// Registers the keys of the bar. Call once at startup.
pub(crate) fn bind_keys(cx: &mut App) {
    // The kit binds it in a field only. Here it is for the toggles, the
    // buttons and the chips, too.
    cx.bind_keys([KeyBinding::new("escape", Escape, Some(KEY_CONTEXT))]);
}

/// What the bar tells `MainView`.
pub enum BarEvent {
    /// Chips were added, switched, changed or removed.
    Changed,
    /// The field gave up the keys: they go to the log.
    Done,
}

/// A chip: what it looks for, and whether it is on.
#[derive(Clone, Debug)]
pub struct Chip {
    /// New whenever what it looks for changes, so that a changed chip is
    /// scanned anew. The role does not count.
    pub version: u64,
    /// How often a change was submitted that left the version as it was.
    pub changes: u64,
    pub text: String,
    pub role: Role,
    pub regex: bool,
    pub case: bool,
    pub on: bool,
    /// An index into the colors.
    pub color: usize,
    pub pattern: Pattern,
}

impl Chip {
    fn is_same(&self, text: &str, role: Role, regex: bool, case: bool) -> bool {
        self.role == role && self.looks_for(text, regex, case)
    }

    fn looks_for(&self, text: &str, regex: bool, case: bool) -> bool {
        self.text == text && self.regex == regex && self.case == case
    }

    /// The accessible label: `Exclude regex a.b, match case`.
    fn label(&self) -> String {
        let kind = match self.role {
            Role::Include => "Include",
            Role::Exclude => "Exclude",
        };
        let regex = if self.regex { " regex" } else { "" };
        let case = if self.case { ", match case" } else { "" };
        format!("{kind}{regex} {}{case}", self.text)
    }
}

/// What a chip that is on shows of its scan.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ChipStatus {
    /// The number: `1,234…`.
    pub count: SharedString,
    /// The value of the bar, from 0 to 100, while it scans or is stopped.
    pub progress: Option<f32>,
}

/// A chip being changed, with the toggles of before the change.
struct Editing {
    version: u64,
    toggles: (bool, bool),
}

/// How wide a chip may be drawn, so that it keeps its place.
#[derive(Clone, Copy)]
struct Hold {
    least: Pixels,
    most: Pixels,
}

/// The last click that switched a chip.
#[derive(Clone, Copy, Debug)]
pub struct Switched {
    /// Tells each such click apart from the ones before.
    pub click: u64,
    /// The version of the chip.
    version: u64,
    /// Whether the second click of a double-click switched the chip back.
    pub undone: bool,
    /// `FilterBar::presses` at the last click on the chip.
    press: u64,
}

pub struct FilterBar {
    input: Entity<InputState>,
    regex: bool,
    case: bool,
    /// Why the text in the field makes no chip.
    message: Option<SharedString>,
    chips: Vec<Chip>,
    editing: Option<Editing>,
    next_version: u64,
    /// What each chip shows of its scan, by version.
    counts: HashMap<u64, ChipStatus>,
    /// Where each chip was drawn last, in the order on screen.
    places: Rc<RefCell<Vec<Bounds<Pixels>>>>,
    /// Where the rows of chips ended then, at the right.
    row_end: Rc<Cell<Pixels>>,
    /// Chips switched by a click, by version: each keeps its place until the
    /// pointer leaves the chips. One switched off keeps its width, though its
    /// number is gone, so no other chip moves while the pointer is on its way
    /// there. One switched on stays in its row, though its number is there
    /// again. So a second click of a double click still hits it.
    held: HashMap<u64, Hold>,
    /// How wide each chip was, by version, when the button was pressed on the
    /// chips. None gets wider or narrower until it is let go: the number of a
    /// chip that scans would move the × away from under the pointer.
    pressed: HashMap<u64, Pixels>,
    switched: Option<Switched>,
    /// Counts the presses of the left button in the bar, to tell whether a
    /// click on something else came after the one that switched a chip.
    presses: u64,
    _subscriptions: [Subscription; 1],
}

impl EventEmitter<BarEvent> for FilterBar {}

impl FilterBar {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let input = cx.new(|cx| InputState::new(window, cx));
        let subscription =
            cx.subscribe_in(&input, window, |this, _, event, window, cx| match event {
                InputEvent::Change => {
                    if this.message.take().is_some() {
                        cx.notify();
                    }
                }
                InputEvent::PressEnter { shift, .. } => {
                    let role = if *shift { Role::Exclude } else { Role::Include };
                    this.submit(role, window, cx);
                }
                InputEvent::Focus | InputEvent::Blur => {}
            });
        Self {
            input,
            regex: false,
            case: false,
            message: None,
            chips: Vec::new(),
            editing: None,
            next_version: 0,
            counts: HashMap::new(),
            places: Rc::default(),
            row_end: Rc::default(),
            held: HashMap::new(),
            pressed: HashMap::new(),
            switched: None,
            presses: 0,
            _subscriptions: [subscription],
        }
    }

    pub fn chips(&self) -> &[Chip] {
        &self.chips
    }

    /// The last click that switched a chip.
    pub fn switched(&self) -> Option<Switched> {
        self.switched
    }

    /// The color of chip `n`.
    pub fn chip_color(&self, n: usize) -> Option<Hsla> {
        self.chips.get(n).map(|chip| color(chip.color))
    }

    /// What each chip shows of its scan, by version. Shown from the next
    /// frame on.
    pub fn set_counts(&mut self, counts: HashMap<u64, ChipStatus>) {
        self.counts = counts;
    }

    /// Gives the keys to the field.
    pub fn focus_field(&self, window: &mut Window, cx: &mut App) {
        self.input.update(cx, |input, cx| input.focus(window, cx));
    }

    fn version(&mut self) -> u64 {
        self.next_version += 1;
        self.next_version
    }

    /// Makes a chip of the text in the field, or changes the chip being
    /// changed.
    fn submit(&mut self, role: Role, window: &mut Window, cx: &mut Context<Self>) {
        let text = self.input.read(cx).value().to_string();
        if text.is_empty() {
            return;
        }
        let pattern = match pattern(&text, self.regex, self.case) {
            Ok(pattern) => pattern,
            Err(message) => {
                self.message = Some(message);
                cx.notify();
                return;
            }
        };
        let (regex, case) = (self.regex, self.case);
        let editing = self.editing.as_ref().and_then(|editing| {
            self.chips
                .iter()
                .position(|chip| chip.version == editing.version)
        });
        let equal = self
            .chips
            .iter()
            .enumerate()
            .find(|(index, chip)| Some(*index) != editing && chip.is_same(&text, role, regex, case))
            .map(|(index, _)| index);
        match (editing, equal) {
            (Some(edited), Some(other)) => {
                self.chips[other].on = true;
                self.chips.remove(edited);
            }
            // Only the role may differ: what it found stays.
            (Some(edited), None) if self.chips[edited].looks_for(&text, regex, case) => {
                let chip = &mut self.chips[edited];
                chip.role = role;
                chip.on = true;
                chip.changes += 1;
            }
            (Some(edited), None) => {
                let version = self.version();
                let chip = &mut self.chips[edited];
                *chip = Chip {
                    version,
                    changes: 0,
                    text,
                    role,
                    regex,
                    case,
                    on: true,
                    color: chip.color,
                    pattern,
                };
            }
            (None, Some(other)) => self.chips[other].on = true,
            (None, None) => {
                let version = self.version();
                let color = self.free_color();
                self.chips.push(Chip {
                    version,
                    changes: 0,
                    text,
                    role,
                    regex,
                    case,
                    on: true,
                    color,
                    pattern,
                });
            }
        }
        self.end_editing();
        self.clear_field(window, cx);
        self.focus_field(window, cx);
        cx.emit(BarEvent::Changed);
        cx.notify();
    }

    /// Puts the chips of a session in place of the chips, without those that
    /// cannot be used.
    pub fn bring_back(&mut self, chips: &[ChipSession]) {
        self.chips.clear();
        for chip in chips {
            let Ok(pattern) = pattern(&chip.text, chip.regex, chip.match_case) else {
                continue;
            };
            let version = self.version();
            self.chips.push(Chip {
                version,
                changes: 0,
                text: chip.text.clone(),
                role: if chip.exclude {
                    Role::Exclude
                } else {
                    Role::Include
                },
                regex: chip.regex,
                case: chip.match_case,
                on: chip.on,
                color: chip.color,
                pattern,
            });
        }
        // Only now, so that none gets the color of a later one.
        for n in 0..self.chips.len() {
            if self.chips[n].color >= HUES.len() {
                self.chips[n].color = self.free_color();
            }
        }
    }

    /// The color that the fewest chips have, the first of them.
    fn free_color(&self) -> usize {
        let mut used = [0usize; HUES.len()];
        for chip in &self.chips {
            if let Some(count) = used.get_mut(chip.color) {
                *count += 1;
            }
        }
        let fewest = used.iter().copied().min().unwrap_or(0);
        used.iter().position(|&count| count == fewest).unwrap_or(0)
    }

    /// Ends a change, and puts the toggles back as they were before it.
    fn end_editing(&mut self) {
        if let Some(editing) = self.editing.take() {
            (self.regex, self.case) = editing.toggles;
        }
    }

    fn clear_field(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.message = None;
        self.input
            .update(cx, |input, cx| input.set_value("", window, cx));
    }

    /// Escape, wherever in the bar the keys are.
    fn escape(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.end_editing();
        self.clear_field(window, cx);
        cx.emit(BarEvent::Done);
        cx.notify();
    }

    fn set_toggles(&mut self, regex: bool, case: bool, cx: &mut Context<Self>) {
        self.regex = regex;
        self.case = case;
        self.message = None;
        cx.notify();
    }

    /// The left button is pressed on the chips.
    fn press_chips(&mut self) {
        let places = self.places.borrow();
        let widths = places.iter().map(|place| place.size.width);
        self.pressed = self
            .chips
            .iter()
            .map(|chip| chip.version)
            .zip(widths)
            .collect();
    }

    /// The button is let go, wherever the pointer is.
    fn release_chips(&mut self, cx: &mut Context<Self>) {
        if !self.pressed.is_empty() {
            self.pressed.clear();
            cx.notify();
        }
    }

    /// A click on chip `version`: a first one switches it, a second one of
    /// the same series switches it back and starts to change it, and later
    /// ones do nothing. One after a click on something else is a first one.
    fn click_chip(
        &mut self,
        version: u64,
        event: &ClickEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(index) = self.chips.iter().position(|chip| chip.version == version) else {
            return;
        };
        let press = self.presses;
        let earlier = self.switched.filter(|switched| {
            event.click_count() > 1 && switched.version == version && switched.press + 1 == press
        });
        if let Some(switched) = earlier.filter(|switched| switched.undone) {
            self.switched = Some(Switched { press, ..switched });
            return;
        }
        self.switched = Some(match earlier {
            Some(first) => Switched {
                undone: true,
                press,
                ..first
            },
            None => Switched {
                click: self.switched.map_or(0, |last| last.click + 1),
                version,
                undone: false,
                press,
            },
        });
        let chip = &mut self.chips[index];
        chip.on = !chip.on;
        let place = self.places.borrow().get(index).copied();
        let hold = place.filter(|_| !event.is_keyboard()).map(|place| {
            if chip.on {
                Hold {
                    least: px(0.),
                    // Places are rounded: with the last pixel it might not fit.
                    most: self.row_end.get() - place.left() - px(1.),
                }
            } else {
                Hold {
                    least: place.size.width,
                    most: px(CHIP_MAX_WIDTH),
                }
            }
        });
        match hold {
            Some(hold) => self.held.insert(version, hold),
            None => self.held.remove(&version),
        };
        if earlier.is_some() {
            let (text, regex, case) = (chip.text.clone(), chip.regex, chip.case);
            let toggles = match self.editing.take() {
                Some(editing) => editing.toggles,
                None => (self.regex, self.case),
            };
            self.editing = Some(Editing { version, toggles });
            self.regex = regex;
            self.case = case;
            self.message = None;
            self.input
                .update(cx, |input, cx| input.set_value(text, window, cx));
            self.focus_field(window, cx);
        }
        cx.emit(BarEvent::Changed);
        cx.notify();
    }

    fn remove_chip(&mut self, version: u64, window: &mut Window, cx: &mut Context<Self>) {
        let Some(index) = self.chips.iter().position(|chip| chip.version == version) else {
            return;
        };
        self.chips.remove(index);
        if self
            .editing
            .as_ref()
            .is_some_and(|editing| editing.version == version)
        {
            self.end_editing();
            self.clear_field(window, cx);
        }
        cx.emit(BarEvent::Changed);
        cx.notify();
    }

    /// Tells whether it took the paste, see [`paste`].
    fn paste(&mut self, text: &str, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let Some(regex) = paste(&self.input, text, self.regex, window, cx) else {
            return false;
        };
        self.regex = regex;
        cx.notify();
        true
    }

    fn render_chip(&self, n: usize, chip: &Chip, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        let (fg, muted, bg, border, mono) = (
            theme.foreground,
            theme.muted_foreground,
            theme.background,
            theme.border,
            theme.mono_font_family.clone(),
        );
        let color = color(chip.color);
        let version = chip.version;
        let ChipStatus { count, progress } = self.counts.get(&version).cloned().unwrap_or_default();
        let editing = self
            .editing
            .as_ref()
            .is_some_and(|editing| editing.version == version);
        let sign = match chip.role {
            Role::Include => "+",
            Role::Exclude => "−",
        };
        let (background, foreground) = if chip.on {
            (color.opacity(0.2), fg)
        } else {
            (bg, muted)
        };
        let pressed = self.pressed.get(&version).map(|&width| Hold {
            least: width,
            most: width,
        });
        let held = pressed.or(self.held.get(&version).copied());
        let strike = chip.role == Role::Exclude;
        let switch = BaseToggle::new(SWITCH)
            .pressed(chip.on)
            .accessibility_label(chip.label())
            .on_change({
                let this = cx.weak_entity();
                move |_, event, window, cx| {
                    let _ = this.update(cx, |this, cx| this.click_chip(version, event, window, cx));
                }
            })
            .flex()
            .items_center()
            .gap_1()
            .min_w_0()
            // A number there is no room for ends before the button.
            .when(held.is_some(), |switch| switch.overflow_hidden())
            // Over the width a chip holds.
            .flex_grow(1.)
            .pl_2()
            .py_0p5()
            .text_color(foreground)
            .child(Label::new(sign).text_color(color))
            .child(
                div()
                    .min_w_0()
                    .overflow_hidden()
                    .whitespace_nowrap()
                    .text_ellipsis()
                    .when(strike, |text| text.line_through())
                    .when(chip.regex, |text| text.font_family(mono))
                    .child(chip.text.clone()),
            )
            .when(chip.case, |switch| {
                switch.child(
                    div()
                        .id(CASE)
                        .flex_shrink_0()
                        .child(Label::new(CASE_MARK).text_color(muted))
                        .test_support(),
                )
            })
            .child(
                div()
                    .id(COUNT)
                    .flex_shrink_0()
                    .text_color(muted)
                    .child(Label::new(count)),
            );
        let remove = Button::new(REMOVE)
            .ghost()
            .xsmall()
            .icon(IconName::Close)
            .accessibility_label(format!("Remove {}", chip.label()))
            .on_click(cx.listener(move |this, _, window, cx| {
                this.remove_chip(version, window, cx);
            }));
        // Along the bottom edge, inside the border, over the padding: the
        // chip is as high as without it.
        let bar = progress.map(|value| {
            Progress::new(PROGRESS)
                .value(value)
                .color(color)
                .accessibility_label(PROGRESS_LABEL)
                .absolute()
                .left_0()
                .bottom_0()
                .h(px(PROGRESS_HEIGHT))
                .rounded_none()
        });
        h_flex()
            .id((CHIP, n))
            .test_support()
            .relative()
            // A click keeps the keys where they are.
            .capture_any_mouse_down(|_, window, _| window.prevent_default())
            .max_w(px(CHIP_MAX_WIDTH))
            .min_w_0()
            .when_some(held, |chip, hold| {
                chip.min_w(hold.least)
                    .max_w(hold.most.min(px(CHIP_MAX_WIDTH)))
            })
            .rounded_md()
            .border_1()
            .when(editing, |chip| chip.border_2().border_dashed())
            .border_color(if chip.on { color } else { border })
            .bg(background)
            .text_sm()
            .child(switch)
            .child(remove)
            .children(bar)
    }
}

/// The pattern of a text in a field, or why it cannot be used.
pub(crate) fn pattern(text: &str, regex: bool, case: bool) -> Result<Pattern, SharedString> {
    if text.len() > MAX_TEXT {
        return Err(TOO_LONG.into());
    }
    Pattern::new(text, regex, case).map_err(|error| {
        let reason = match error {
            PatternError::Invalid(reason) => reason,
            PatternError::Empty => error.to_string(),
        };
        format!("Invalid regex: {reason}").into()
    })
}

/// Pastes `text` in a field whose toggle `Regex` is `regex`: without the line
/// breaks at its ends, and with spaces for the others. Gives what the toggle
/// is after that, or `None` if the field is to paste the text by itself.
///
/// A field holds no tab. So a text with one goes in as a regex that matches
/// just this text, and then the toggle is on. What was in the field as a text
/// is escaped too: it means the same as before.
pub(crate) fn paste(
    input: &Entity<InputState>,
    text: &str,
    regex: bool,
    window: &mut Window,
    cx: &mut App,
) -> Option<bool> {
    let trimmed = text.trim_matches(['\r', '\n']);
    let has_tab = trimmed.contains('\t');
    if trimmed.len() == text.len() && !has_tab {
        return None;
    }
    let pasted = trimmed.replace("\r\n", " ").replace(['\r', '\n'], " ");
    input.update(cx, |input, cx| {
        if !has_tab {
            input.replace(pasted, window, cx);
        } else if regex {
            input.replace(escape(&pasted), window, cx);
        } else {
            let value = input.value();
            let selected = input.selected_range();
            let before = escape(&value[..selected.start]) + &escape(&pasted);
            let caret = before.len();
            // In one change, which one undo takes back.
            input.select_all(window, cx);
            input.replace(before + &escape(&value[selected.end..]), window, cx);
            input.set_selected_range(caret..caret, cx);
        }
    });
    Some(regex || has_tab)
}

/// A toggle beside a field.
pub(crate) fn toggle(id: &'static str, label: &'static str, on: bool, cx: &App) -> Toggle {
    let theme = cx.theme();
    Toggle::new(id)
        .outline()
        .small()
        .label(label)
        .checked(on)
        // The colors of the kit for a toggle that is on hardly differ from
        // those of one that is off.
        .when(on, |toggle| {
            toggle
                .bg(theme.primary)
                .text_color(theme.primary_foreground)
        })
}

/// Counts copies even from the menu of the field. With nothing selected the
/// field passes `Copy` on, but consumes `Cut`, so check before it runs.
pub(crate) fn count_copies(input: &Entity<InputState>) -> Div {
    let input = input.clone();
    div()
        .key_context(CUT_CONTEXT)
        .capture_action(|_: &input::Copy, _, cx| log_view::count_copy(cx))
        .capture_action(move |_: &input::Cut, _, cx| {
            if input.read(cx).is_copyable() {
                log_view::count_copy(cx);
            }
        })
        .on_action(|_: &input::Copy, _, cx| {
            log_view::uncount_copy(cx);
            cx.propagate();
        })
}

/// The element around a field. `Copy` and `Select All` of the menu `Edit` are
/// those of the log: here they do in the field what its keys do. A menu of the
/// window gives the keys back only after its action has come, so that runs
/// later.
pub(crate) fn around_field(input: &Entity<InputState>, field: Input) -> Div {
    let later = |action: Box<dyn Action>, window: &mut Window, cx: &mut App| {
        window.defer(cx, |window, cx| window.dispatch_action(action, cx));
    };
    count_copies(input)
        .flex_1()
        .on_action(move |_: &log_view::Copy, window, cx| later(Box::new(input::Copy), window, cx))
        .on_action(move |_: &log_view::SelectAll, window, cx| {
            later(Box::new(input::SelectAll), window, cx);
        })
        .child(field)
}

/// The color of the `index`-th hue.
fn color(index: usize) -> Hsla {
    hsla(HUES[index % HUES.len()] / 360., 0.65, 0.5, 1.)
}

/// The field.
impl Focusable for FilterBar {
    fn focus_handle(&self, cx: &App) -> FocusHandle {
        self.input.focus_handle(cx)
    }
}

impl Render for FilterBar {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let (danger, border, background) = {
            let theme = cx.theme();
            (theme.danger, theme.border, theme.background)
        };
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
                this.set_toggles(*checked, this.case, cx);
            },
        ));
        let case = toggle(MATCH_CASE, "Match case", self.case, cx).on_click(cx.listener(
            |this, checked: &bool, _, cx| {
                this.set_toggles(this.regex, *checked, cx);
            },
        ));
        let include = Button::new(INCLUDE)
            .small()
            .label("Include")
            .on_click(cx.listener(|this, _, window, cx| this.submit(Role::Include, window, cx)));
        let exclude = Button::new(EXCLUDE)
            .small()
            .label("Exclude")
            .on_click(cx.listener(|this, _, window, cx| this.submit(Role::Exclude, window, cx)));
        let chips: Vec<_> = self
            .chips
            .iter()
            .enumerate()
            .map(|(n, chip)| self.render_chip(n, chip, cx).into_any_element())
            .collect();
        v_flex()
            .id(BAR)
            .test_support()
            .key_context(KEY_CONTEXT)
            .flex_shrink_0()
            .max_h(relative(MAX_HEIGHT))
            .overflow_hidden()
            .gap_1()
            .p_1()
            .border_b_1()
            .border_color(border)
            .bg(background)
            .capture_any_mouse_down(cx.listener(|this, event: &MouseDownEvent, _, _| {
                if event.button == MouseButton::Left {
                    this.presses += 1;
                }
            }))
            .on_action(cx.listener(|this, _: &Escape, window, cx| this.escape(window, cx)))
            .child(
                h_flex()
                    .flex_shrink_0()
                    .gap_1()
                    .child(around_field(&self.input, field).min_w_0())
                    .child(
                        h_flex()
                            .id("filter-controls")
                            // A click keeps the keys where they are.
                            .capture_any_mouse_down(|_, window, _| window.prevent_default())
                            .gap_1()
                            .child(regex)
                            .child(case)
                            .child(include)
                            .child(exclude),
                    ),
            )
            .when_some(self.message.clone(), |bar, message| {
                bar.child(
                    div()
                        .flex_shrink_0()
                        .px_1()
                        .text_sm()
                        .child(Label::new(message).text_color(danger)),
                )
            })
            .when(!chips.is_empty(), |bar| {
                bar.child(
                    div()
                        .on_children_prepainted({
                            let row_end = self.row_end.clone();
                            move |bounds, _, _| {
                                row_end.set(bounds.first().map_or(px(0.), Bounds::right));
                            }
                        })
                        .id("filter-chips")
                        .capture_any_mouse_down(cx.listener(
                            |this, event: &MouseDownEvent, _, _| {
                                if event.button == MouseButton::Left {
                                    this.press_chips();
                                }
                            },
                        ))
                        .capture_any_mouse_up(cx.listener(|this, _, _, cx| this.release_chips(cx)))
                        .on_mouse_up_out(
                            MouseButton::Left,
                            cx.listener(|this, _, _, cx| this.release_chips(cx)),
                        )
                        .on_hover(cx.listener(|this, hovered: &bool, _, cx| {
                            if !hovered && !this.held.is_empty() {
                                this.held.clear();
                                cx.notify();
                            }
                        }))
                        .flex_1()
                        .min_h_0()
                        .overflow_y_scroll()
                        .child(
                            h_flex()
                                .flex_wrap()
                                .gap_1()
                                .on_children_prepainted({
                                    let places = self.places.clone();
                                    move |bounds, _, _| *places.borrow_mut() = bounds
                                })
                                .children(chips),
                        ),
                )
            })
    }
}
