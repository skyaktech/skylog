//! A window of the app that is split, for the tests of spec M3-3 in the
//! modules `split_*.rs`: the whole log in the upper pane, the lines that pass
//! the chips in the lower one.
//!
//! The window is the `Ui` of `filter_ui.rs`, opened without the switch to in
//! place that `Ui::start` makes. Its methods that read the log read the upper
//! pane. [`Split`] reads either pane.

use std::ops::Range;

use gpui_kit::{
    Bounds, ClipboardItem, ElementId, Entity, Focusable as _, Modifiers, MouseButton,
    OwnedMenuItem, Pixels, Point, Role, ScrollDelta, TestAppContext, Window,
    base::test_support::texts,
    component::ActiveTheme as _,
    point, px,
    test::{TestEventExt as _, TestQueryExt as _, TestWindowExt as _},
};
use skylog::{
    app,
    args::Options,
    log_view::{self, LogView},
    main_view::{LOG_PANE, MATCHES_PANE},
    status,
};
use skylog_core::{
    scroll::{ColumnPosition, ScrollPosition},
    selection::TextPosition,
    source::{LineSource, SyntheticLog},
};
use tempfile::TempDir;

use crate::files::{temp_dir, write_file};
use crate::filter_ui::{Chip, Ui, file, generated, keep_drop, keep_drop_line};

/// What the clipboard holds before a copy.
pub const SENTINEL: &str = "on the clipboard before the copy";
/// Between line numbers and text, as in `log_view.rs`.
const GUTTER_PADDING: f32 = 10.0;
/// What a line of [`wide_line`] has after its words.
const WIDE: usize = 300;

/// One of the two panes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pane {
    Upper,
    Lower,
}

impl Pane {
    pub const BOTH: [Self; 2] = [Self::Upper, Self::Lower];

    pub fn other(self) -> Self {
        match self {
            Self::Upper => Self::Lower,
            Self::Lower => Self::Upper,
        }
    }

    pub fn id(self) -> &'static str {
        match self {
            Self::Upper => LOG_PANE,
            Self::Lower => MATCHES_PANE,
        }
    }
}

/// Where a pane is and what it selects.
#[derive(Clone, Debug, PartialEq)]
pub struct State {
    pub position: (u64, f32),
    pub column: ColumnPosition,
    pub selection: Option<Range<TextPosition>>,
}

/// Line `index` of a file of [`wide`]: as [`keep_drop_line`], and then 300
/// `x`, wider than a pane.
pub fn wide_line(index: u64) -> String {
    format!("{} {}", keep_drop_line(index), "x".repeat(WIDE))
}

/// `count` lines of [`wide_line`].
pub fn wide(count: u64) -> Vec<u8> {
    (0..count)
        .flat_map(|index| format!("{}\n", wide_line(index)).into_bytes())
        .collect()
}

/// Line `index` of a file of [`hits`]: the chip `hit` shows line 1 and
/// every 1,000th line after it, and the last line of 100,000.
pub fn hit_line(index: u64) -> String {
    if index.is_multiple_of(1_000) || index == HIT_LINES - 1 {
        format!("hit {index}")
    } else {
        format!("miss {index}")
    }
}

/// Lines of a file of [`hits`].
pub const HIT_LINES: u64 = 100_000;

/// The numbers of the lines that the chip `hit` shows.
pub fn hit_numbers() -> Vec<u64> {
    (0..HIT_LINES)
        .filter(|index| hit_line(*index).starts_with("hit"))
        .map(|index| index + 1)
        .collect()
}

/// [`HIT_LINES`] lines of [`hit_line`].
pub fn hits() -> Vec<u8> {
    (0..HIT_LINES)
        .flat_map(|index| format!("{}\n", hit_line(index)).into_bytes())
        .collect()
}

/// The numbers of the first `count` lines of the generated log that `text`
/// matches in any case.
pub fn generated_matches(text: &str, count: usize) -> Vec<u64> {
    let log = SyntheticLog::new(u64::MAX);
    let text = text.to_lowercase();
    (0..)
        .filter(|&index| {
            log.line(index)
                .expect("a generated line")
                .to_lowercase()
                .contains(&text)
        })
        .take(count)
        .map(|index| index + 1)
        .collect()
}

/// Sets the app up and opens its window, which is split.
pub async fn split(options: Options, cx: &mut TestAppContext) -> Ui {
    cx.update(app::init);
    let opened = cx.update(|cx| app::open(options, cx));
    let (window, main) = opened.await.expect("the window did not open");
    let mut ui = Ui {
        cx: cx.clone(),
        window,
        main,
    };
    ui.act(|_, _| {});
    ui
}

/// A split window on a file of `bytes` with `lines` lines, indexed.
pub async fn split_file(
    name: &str,
    bytes: &[u8],
    lines: u64,
    cx: &mut TestAppContext,
) -> (TempDir, Ui) {
    let dir = temp_dir();
    let path = write_file(&dir, name, bytes);
    let mut ui = split(file(&path), cx).await;
    ui.wait_until_indexed(&status::lines(lines), &path).await;
    (dir, ui)
}

/// A split window on `count` lines of `keep_drop_line`, with the chip
/// `keep` on, its scan ended, and the keys in the upper pane.
pub async fn kept(count: u64, cx: &mut TestAppContext) -> (TempDir, Ui) {
    let (dir, mut ui) = split_file("keep.log", &keep_drop(count), count, cx).await;
    ui.add(&Chip::include("keep"));
    ui.press("escape");
    ui.wait_for_log_focus().await;
    ui.wait_for_lower_count(count.div_ceil(3)).await;
    (dir, ui)
}

/// As [`kept`], with the lines of [`wide`].
pub async fn wide_kept(count: u64, cx: &mut TestAppContext) -> (TempDir, Ui) {
    let (dir, mut ui) = split_file("wide.log", &wide(count), count, cx).await;
    ui.add(&Chip::include("keep"));
    ui.press("escape");
    ui.wait_for_log_focus().await;
    ui.wait_for_lower_count(count.div_ceil(3)).await;
    (dir, ui)
}

/// A split window on the lines of [`hits`] with the chip `hit` on, its scan
/// ended, and the keys in the upper pane.
pub async fn hit(cx: &mut TestAppContext) -> (TempDir, Ui) {
    let (dir, mut ui) = split_file("hit.log", &hits(), HIT_LINES, cx).await;
    ui.add(&Chip::include("hit"));
    ui.press("escape");
    ui.wait_for_log_focus().await;
    ui.wait_for_lower_count(hit_numbers().len() as u64).await;
    (dir, ui)
}

/// The generated log of `u64::MAX` lines, split, with the chip `INFO`, at
/// least `lines` lines in the lower pane, and the keys in the upper pane.
pub async fn endless(lines: u64, cx: &mut TestAppContext) -> Ui {
    let mut ui = split(generated(u64::MAX), cx).await;
    ui.wait_for_lines(1).await;
    ui.add(&Chip::include("INFO"));
    ui.press("escape");
    ui.wait_for_log_focus().await;
    ui.wait_for_lower_at_least(lines).await;
    ui
}

/// The texts of the lines numbered `numbers` of a file, joined as a copy
/// joins them.
pub fn joined(numbers: impl IntoIterator<Item = u64>, line: impl Fn(u64) -> String) -> String {
    numbers
        .into_iter()
        .map(|number| line(number - 1))
        .collect::<Vec<_>>()
        .join("\n")
}

fn row_number(row: &log_view::Row) -> u64 {
    let text = row.number.text.trim();
    text.parse()
        .unwrap_or_else(|_| panic!("the row number {text:?} is not a number"))
}

/// Whether the menu item is checked.
#[track_caller]
pub fn menu_checked(menu: &str, item: &str, cx: &mut gpui_kit::App) -> bool {
    let menus = cx.get_menus().expect("the app has menus");
    let found = menus
        .iter()
        .find(|found| found.name.as_ref() == menu)
        .unwrap_or_else(|| panic!("no menu {menu}"));
    found
        .items
        .iter()
        .find_map(|found| match found {
            OwnedMenuItem::Action { name, checked, .. } if name == item => Some(*checked),
            _ => None,
        })
        .unwrap_or_else(|| panic!("no item {item} in the menu {menu}"))
}

/// The names of the items of the menu `menu` that run an action, in order.
pub fn menu_items(menu: &str, cx: &mut gpui_kit::App) -> Vec<String> {
    let menus = cx.get_menus().expect("the app has menus");
    let found = menus
        .iter()
        .find(|found| found.name.as_ref() == menu)
        .unwrap_or_else(|| panic!("no menu {menu}"));
    found
        .items
        .iter()
        .filter_map(|found| match found {
            OwnedMenuItem::Action { name, .. } => Some(name.to_string()),
            _ => None,
        })
        .collect()
}

/// How many dialogs `Go to Line` are shown.
pub fn go_to_line_dialogs(window: &Window) -> usize {
    window
        .find_all_by_role(Role::Dialog)
        .into_iter()
        .filter(|dialog| dialog.label() == Some("Go to Line"))
        .count()
}

/// The colors of the theme, as `log_style` takes them: background, text,
/// line numbers, thumb, selection.
pub fn theme_colors(cx: &gpui_kit::App) -> [gpui_kit::Hsla; 5] {
    let theme = cx.theme();
    [
        theme.background,
        theme.foreground,
        theme.muted_foreground,
        theme.muted_foreground.opacity(0.5),
        theme.selection,
    ]
}

pub fn log_colors(view: &LogView) -> [gpui_kit::Hsla; 5] {
    let style = view.style();
    [
        style.background,
        style.text,
        style.line_number,
        style.thumb,
        style.selection,
    ]
}

/// What a split window tells about its panes.
pub trait Split {
    fn is_in_place(&mut self) -> bool;
    /// Switches the mode with Cmd-Option-S.
    fn switch(&mut self);
    fn lower(&mut self) -> Option<Entity<LogView>>;
    fn has_lower(&mut self) -> bool;
    fn pane(&mut self, pane: Pane) -> Entity<LogView>;
    fn count_in(&mut self, pane: Pane) -> u64;
    fn lower_count(&mut self) -> Option<u64>;
    async fn wait_for_lower_count(&mut self, lines: u64);
    async fn wait_for_lower_at_least(&mut self, lines: u64);
    fn state(&mut self, pane: Pane) -> State;
    fn position_in(&mut self, pane: Pane) -> (u64, f32);
    fn end_in(&mut self, pane: Pane) -> (u64, f32);
    fn column_in(&mut self, pane: Pane) -> ColumnPosition;
    fn selection_in(&mut self, pane: Pane) -> Option<Range<TextPosition>>;
    fn scroll_in(&mut self, pane: Pane, line: u64, offset: f32);
    fn scroll_column_in(&mut self, pane: Pane, column: u64);
    /// Line counted from 0, number in the whole log, text.
    fn rows_in(&mut self, pane: Pane) -> Vec<(u64, u64, String)>;
    fn numbers_in(&mut self, pane: Pane) -> Vec<u64>;
    fn focused(&mut self, pane: Pane) -> bool;
    async fn wait_for_focus(&mut self, pane: Pane);
    /// The bounds of the element around the pane.
    fn bounds_of(&mut self, pane: Pane) -> Bounds<Pixels>;
    /// The bounds of the `LogView` element within the element of the pane.
    fn view_bounds(&mut self, pane: Pane) -> Bounds<Pixels>;
    fn frame_bounds(&mut self, pane: Pane) -> Bounds<Pixels>;
    fn text_left_in(&mut self, pane: Pane) -> f32;
    fn on_number_in(&mut self, pane: Pane, number: u64) -> Point<Pixels>;
    fn on_text_in(&mut self, pane: Pane, number: u64, column: u64) -> Point<Pixels>;
    fn height_in(&mut self, pane: Pane, number: u64) -> Option<f32>;
    fn assert_height_in(&mut self, pane: Pane, number: u64, height: f32, when: &str);
    fn off_center(&mut self, pane: Pane, number: u64) -> f32;
    /// Asserts that the pane went to the line numbered `number`.
    fn assert_went_to(&mut self, pane: Pane, number: u64, when: &str);
    fn click_number_in(&mut self, pane: Pane, number: u64);
    fn click_text_in(&mut self, pane: Pane, number: u64, column: u64);
    fn double_click_in(&mut self, pane: Pane, number: u64, column: u64);
    fn wheel_in(&mut self, pane: Pane, x: f32, y: f32);
    fn drag(&mut self, from: Point<Pixels>, to: Point<Pixels>);
    /// Drags the border between the panes to `y`.
    fn drag_border_to(&mut self, y: f32);
    fn upper_height(&mut self) -> f32;
    fn window_height(&mut self) -> f32;
    fn window_width(&mut self) -> f32;
    async fn copy_with(&mut self, copy: impl FnOnce(&mut Self)) -> String;
    fn go_to(&mut self, typed: &str);
    fn dialogs(&mut self) -> usize;
}

impl Split for Ui {
    fn is_in_place(&mut self) -> bool {
        let main = self.main.clone();
        self.read(|_, cx| main.read(cx).is_in_place())
    }

    fn switch(&mut self) {
        self.press("secondary-alt-s");
        self.settle();
    }

    fn lower(&mut self) -> Option<Entity<LogView>> {
        let main = self.main.clone();
        self.read(|_, cx| main.read(cx).matches_view().cloned())
    }

    fn has_lower(&mut self) -> bool {
        self.lower().is_some()
    }

    #[track_caller]
    fn pane(&mut self, pane: Pane) -> Entity<LogView> {
        match pane {
            Pane::Upper => self.view(),
            Pane::Lower => self.lower().expect("there is no lower pane"),
        }
    }

    fn count_in(&mut self, pane: Pane) -> u64 {
        let view = self.pane(pane);
        self.read(|_, cx| view.read(cx).viewport().line_count)
    }

    fn lower_count(&mut self) -> Option<u64> {
        let view = self.lower()?;
        Some(self.read(|_, cx| view.read(cx).viewport().line_count))
    }

    async fn wait_for_lower_count(&mut self, lines: u64) {
        self.wait_for(
            "the lines of the lower pane",
            Some(lines),
            Self::lower_count,
        )
        .await;
    }

    async fn wait_for_lower_at_least(&mut self, lines: u64) {
        let main = self.main.clone();
        self.wait(move |_, cx| {
            main.read(cx)
                .matches_view()
                .is_some_and(|view| view.read(cx).viewport().line_count >= lines)
        })
        .await;
    }

    fn state(&mut self, pane: Pane) -> State {
        State {
            position: self.position_in(pane),
            column: self.column_in(pane),
            selection: self.selection_in(pane),
        }
    }

    fn position_in(&mut self, pane: Pane) -> (u64, f32) {
        let view = self.pane(pane);
        self.read(|_, cx| {
            let position = view.read(cx).position();
            (position.line, position.offset)
        })
    }

    fn end_in(&mut self, pane: Pane) -> (u64, f32) {
        let view = self.pane(pane);
        self.read(|_, cx| {
            let end = view.read(cx).viewport().end();
            (end.line, end.offset)
        })
    }

    fn column_in(&mut self, pane: Pane) -> ColumnPosition {
        let view = self.pane(pane);
        self.read(|_, cx| view.read(cx).column_position())
    }

    fn selection_in(&mut self, pane: Pane) -> Option<Range<TextPosition>> {
        let view = self.pane(pane);
        self.read(|_, cx| view.read(cx).selection())
    }

    fn scroll_in(&mut self, pane: Pane, line: u64, offset: f32) {
        let view = self.pane(pane);
        self.act(|_, cx| {
            view.update(cx, |view, cx| {
                view.scroll_to(ScrollPosition { line, offset }, cx)
            })
        });
        self.act(|_, _| {});
    }

    fn scroll_column_in(&mut self, pane: Pane, column: u64) {
        let view = self.pane(pane);
        self.act(|_, cx| {
            view.update(cx, |view, cx| {
                view.scroll_to_column(ColumnPosition { column, offset: 0. }, cx)
            })
        });
        self.act(|_, _| {});
    }

    fn rows_in(&mut self, pane: Pane) -> Vec<(u64, u64, String)> {
        let view = self.pane(pane);
        self.read(|_, cx| {
            view.read(cx)
                .frame()
                .map(|frame| {
                    frame
                        .rows
                        .iter()
                        .map(|row| {
                            (
                                row.line,
                                row_number(row),
                                row.text
                                    .iter()
                                    .map(|piece| piece.text.text.to_string())
                                    .collect(),
                            )
                        })
                        .collect()
                })
                .unwrap_or_default()
        })
    }

    fn numbers_in(&mut self, pane: Pane) -> Vec<u64> {
        self.rows_in(pane).into_iter().map(|row| row.1).collect()
    }

    fn focused(&mut self, pane: Pane) -> bool {
        let Some(view) = (match pane {
            Pane::Upper => self.log(),
            Pane::Lower => self.lower(),
        }) else {
            return false;
        };
        self.read(|window, cx| view.read(cx).focus_handle(cx).is_focused(window))
    }

    async fn wait_for_focus(&mut self, pane: Pane) {
        let main = self.main.clone();
        self.wait(move |window, cx| {
            let main = main.read(cx);
            let view = match pane {
                Pane::Upper => main.log_view(),
                Pane::Lower => main.matches_view(),
            };
            view.is_some_and(|view| view.read(cx).focus_handle(cx).is_focused(window))
        })
        .await;
    }

    #[track_caller]
    fn bounds_of(&mut self, pane: Pane) -> Bounds<Pixels> {
        self.read(|window, _| window.find(pane.id()).bounds())
    }

    #[track_caller]
    fn view_bounds(&mut self, pane: Pane) -> Bounds<Pixels> {
        self.read(|window, _| window.within(pane.id()).find(log_view::ID).bounds())
    }

    fn frame_bounds(&mut self, pane: Pane) -> Bounds<Pixels> {
        let view = self.pane(pane);
        self.read(|_, cx| view.read(cx).frame().expect("no frame yet").bounds)
    }

    fn text_left_in(&mut self, pane: Pane) -> f32 {
        let view = self.pane(pane);
        self.read(|_, cx| f32::from(view.read(cx).frame().expect("no frame yet").text.left()))
    }

    #[track_caller]
    fn on_number_in(&mut self, pane: Pane, number: u64) -> Point<Pixels> {
        let view = self.pane(pane);
        self.read(|_, cx| {
            let view = view.read(cx);
            let frame = view.frame().expect("no frame yet");
            let row = frame
                .rows
                .iter()
                .find(|row| row_number(row) == number)
                .unwrap_or_else(|| panic!("line {number} is not drawn in the {pane:?} pane"));
            let y = row.top + px(view.viewport().line_height / 2.0);
            let right = frame.text.left() - px(GUTTER_PADDING);
            point(right - row.number.width() / 2., y)
        })
    }

    #[track_caller]
    fn on_text_in(&mut self, pane: Pane, number: u64, column: u64) -> Point<Pixels> {
        let view = self.pane(pane);
        self.read(|_, cx| {
            let view = view.read(cx);
            let frame = view.frame().expect("no frame yet");
            let row = frame
                .rows
                .iter()
                .find(|row| row_number(row) == number)
                .unwrap_or_else(|| panic!("line {number} is not drawn in the {pane:?} pane"));
            let y = row.top + px(view.viewport().line_height / 2.0);
            let shown = view.column_position();
            let x = frame.text.left() - frame.column_width * shown.column as f32 - px(shown.offset)
                + frame.column_width * (column as f32 + 0.5);
            point(x, y)
        })
    }

    fn height_in(&mut self, pane: Pane, number: u64) -> Option<f32> {
        let view = self.pane(pane);
        self.read(|_, cx| {
            let frame = view.read(cx).frame()?;
            frame
                .rows
                .iter()
                .find(|row| row_number(row) == number)
                .map(|row| f32::from(row.top - frame.bounds.top()))
        })
    }

    #[track_caller]
    fn assert_height_in(&mut self, pane: Pane, number: u64, height: f32, when: &str) {
        let found = self.height_in(pane, number);
        let position = self.position_in(pane);
        let found = found.unwrap_or_else(|| {
            panic!("{when}: line {number} is not drawn in the {pane:?} pane, at {position:?}")
        });
        assert!(
            (found - height).abs() <= 1.0,
            "{when}: line {number} is {found} px below the top of the {pane:?} pane, not {height}"
        );
    }

    #[track_caller]
    fn off_center(&mut self, pane: Pane, number: u64) -> f32 {
        let view = self.pane(pane);
        let position = self.position_in(pane);
        self.read(|_, cx| {
            let view = view.read(cx);
            let frame = view.frame().expect("no frame yet");
            let row = frame
                .rows
                .iter()
                .find(|row| row_number(row) == number)
                .unwrap_or_else(|| {
                    panic!("line {number} is not drawn in the {pane:?} pane, at {position:?}")
                });
            let middle = f32::from(row.top) + view.viewport().line_height / 2.0;
            middle - f32::from(frame.bounds.center().y)
        })
    }

    #[track_caller]
    fn assert_went_to(&mut self, pane: Pane, number: u64, when: &str) {
        let off = self.off_center(pane, number);
        if off.abs() <= 1.0 {
            return;
        }
        let position = self.position_in(pane);
        let end = self.end_in(pane);
        let as_near = (off < 0.0 && position == (0, 0.0)) || (off > 0.0 && position == end);
        assert!(
            as_near,
            "{when}: line {number} is {off} px from the middle of the {pane:?} pane, at \
             {position:?}, which ends at {end:?}"
        );
    }

    #[track_caller]
    fn click_number_in(&mut self, pane: Pane, number: u64) {
        let at = self.on_number_in(pane, number);
        self.click_at(at, 1, Modifiers::default());
    }

    #[track_caller]
    fn click_text_in(&mut self, pane: Pane, number: u64, column: u64) {
        let at = self.on_text_in(pane, number, column);
        self.click_at(at, 1, Modifiers::default());
    }

    #[track_caller]
    fn double_click_in(&mut self, pane: Pane, number: u64, column: u64) {
        let at = self.on_text_in(pane, number, column);
        self.click_at(at, 2, Modifiers::default());
    }

    fn wheel_in(&mut self, pane: Pane, x: f32, y: f32) {
        let delta = ScrollDelta::Pixels(point(px(x), px(y)));
        self.act(|window, cx| window.within(pane.id()).scroll(log_view::ID, delta, cx));
    }

    fn drag(&mut self, from: Point<Pixels>, to: Point<Pixels>) {
        self.act(|window, cx| window.pointer_move(from, None, cx));
        self.act(|window, cx| window.pointer_down(from, MouseButton::Left, cx));
        self.act(|window, cx| window.pointer_move(to, Some(MouseButton::Left), cx));
        self.act(|window, cx| window.pointer_up(to, MouseButton::Left, cx));
        self.act(|_, _| {});
    }

    fn drag_border_to(&mut self, y: f32) {
        let lower = self.bounds_of(Pane::Lower);
        let x = lower.center().x;
        let from = point(x, lower.top() - px(1.));
        self.drag(from, point(x, px(y) - px(1.)));
    }

    fn upper_height(&mut self) -> f32 {
        f32::from(self.bounds_of(Pane::Upper).size.height)
    }

    fn window_height(&mut self) -> f32 {
        self.read(|window, _| f32::from(window.viewport_size().height))
    }

    fn window_width(&mut self) -> f32 {
        self.read(|window, _| f32::from(window.viewport_size().width))
    }

    async fn copy_with(&mut self, copy: impl FnOnce(&mut Self)) -> String {
        self.cx
            .write_to_clipboard(ClipboardItem::new_string(SENTINEL.to_string()));
        copy(self);
        self.wait(|_, cx| {
            cx.read_from_clipboard()
                .and_then(|item| item.text())
                .as_deref()
                != Some(SENTINEL)
        })
        .await;
        self.cx
            .read_from_clipboard()
            .and_then(|item| item.text())
            .expect("text on the clipboard")
    }

    /// Types `typed` into `Go to Line`, shown with Cmd-L if it is not, and
    /// presses Enter.
    fn go_to(&mut self, typed: &str) {
        if self.dialogs() == 0 {
            self.press("secondary-l");
            self.settle();
        }
        self.press("secondary-a");
        self.press("backspace");
        self.type_text(typed);
        self.press("enter");
        self.settle();
    }

    fn dialogs(&mut self) -> usize {
        self.read(|window, _| go_to_line_dialogs(window))
    }
}

/// Whether `text` is drawn, visible, within the element `id`.
pub fn shows_within(window: &Window, text: &str, id: &'static str) -> bool {
    let id = ElementId::from(id);
    texts(window)
        .iter()
        .any(|drawn| drawn.text() == text && drawn.visible() && drawn.path().contains(&id))
}

/// Whether `inner` lies within `outer`, to 1 px.
pub fn lies_within(inner: Bounds<Pixels>, outer: Bounds<Pixels>) -> bool {
    let tolerance = px(1.);
    inner.left() >= outer.left() - tolerance
        && inner.right() <= outer.right() + tolerance
        && inner.top() >= outer.top() - tolerance
        && inner.bottom() <= outer.bottom() + tolerance
}
