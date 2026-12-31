//! Selecting text with the mouse and Cmd-A, showing the selection, and
//! copying it with Cmd-C. Spec M2-3.
//!
//! In tests gpui draws with a made-up font: at the font size of 10 used here
//! a column is 6 pixels wide.
//!
//! A place is written `(line, column)`. A place past the end of a line stands
//! for its end, so places are compared with their column cut to the end of
//! the line.
//!
//! Copying and scrolling by itself may take several frames: the tests move
//! the clock of the tests on by a frame and draw a frame in a loop. Loops that
//! wait for work on other threads also sleep 1 ms of real time on each try,
//! and fail after `GUARD`: a guard against a hang, not a speed limit.

use std::{
    cell::{Cell, RefCell},
    fmt::Write as _,
    fs::{self, OpenOptions},
    ops::Range,
    path::Path,
    rc::Rc,
    thread,
    time::{Duration, Instant},
};

use gpui_kit::{
    Action, AnyWindowHandle, App, AppContext as _, ClipboardItem, Context, ElementId, Entity,
    Focusable as _, InputEvent as _, IntoElement, Modifiers, MouseButton, MouseDownEvent,
    MouseMoveEvent, MouseUpEvent, OwnedMenuItem, ParentElement as _, Pixels, Point, Render, Role,
    ScrollDelta, Styled as _, TestAppContext, Window,
    base::{Root, test_support::texts},
    black,
    component::input::{Input, InputState},
    div, font, point, px, size,
    test::{TestAppContextExt as _, TestEventExt as _, TestQueryExt as _, TestWindowExt as _},
};
use skylog::{
    app,
    args::{Options, Start},
    log_view::{self, Frame, LogStyle, LogView, MarginPressed, Pressed},
    main_view::{MainView, STATUS_LEFT, STATUS_RIGHT},
    status,
};
use skylog_core::{
    file::FileLog,
    scroll::{ColumnPosition, ScrollPosition},
    selection::{CopyError, TextPosition},
    source::{LineSource, SyntheticLog},
};

use crate::files::{GUARD, numbered, temp_dir, write_file};

const FONT_SIZE: f32 = 10.0;
const LINE: f32 = 20.0;
/// Height of the rows: 10 lines.
const HEIGHT: f32 = 200.0;
/// Height of the scrollbar at the bottom.
const BOTTOM: f32 = 12.0;
const WIDTH: f32 = 600.0;
/// Strips around the pane that belong to nobody, so that the pointer can be
/// far above, below, left and right of the rows and still in the window.
const ABOVE: f32 = 50.0;
const BELOW: f32 = 100.0;
const LEFT: f32 = 100.0;
const RIGHT: f32 = 100.0;
/// Between line numbers and text, as in `log_view.rs`.
const GUTTER_PADDING: f32 = 10.0;

/// One frame of the clock of the tests.
const FRAME: Duration = Duration::from_millis(16);
/// What the clipboard holds before Cmd-C.
const SENTINEL: &str = "on the clipboard before";

/// A place, with its column cut to the end of its line.
type Place = (u64, u64);
type Selected = Option<(Place, Place)>;

struct Host {
    view: Entity<LogView>,
}

impl Render for Host {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
            .size_full()
            .flex()
            .flex_col()
            .child(div().h(px(ABOVE)).flex_none())
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .flex()
                    .flex_row()
                    .child(div().w(px(LEFT)).flex_none())
                    .child(div().flex_1().min_w_0().h_full().child(self.view.clone()))
                    .child(div().w(px(RIGHT)).flex_none()),
            )
            .child(div().h(px(BELOW)).flex_none())
    }
}

fn window_size(width: f32, height: f32) -> gpui_kit::Size<Pixels> {
    size(
        px(LEFT + width + RIGHT),
        px(ABOVE + height + BOTTOM + BELOW),
    )
}

struct Pane<'a> {
    cx: &'a mut TestAppContext,
    window: AnyWindowHandle,
    view: Entity<LogView>,
    source: Rc<dyn LineSource>,
}

impl<'a> Pane<'a> {
    fn new(source: impl LineSource + 'static, cx: &'a mut TestAppContext) -> Self {
        cx.update(|cx| {
            gpui_kit::init(cx);
            log_view::bind_keys(cx);
        });
        let style = LogStyle {
            font: font("Menlo"),
            font_size: px(FONT_SIZE),
            line_height: px(LINE),
            background: black(),
            text: black(),
            line_number: black(),
            thumb: black(),
            selection: black(),
        };
        let source: Rc<dyn LineSource> = Rc::new(source);
        let mut view = None;
        let window = cx.open_window(window_size(WIDTH, HEIGHT), |window, cx| {
            let log = cx.new(|cx| LogView::new(source.clone(), style, cx));
            log.focus_handle(cx).focus(window, cx);
            view = Some(log.clone());
            let host = cx.new(|_| Host { view: log });
            Root::new(host, window, cx)
        });
        let mut pane = Self {
            cx,
            window: window.into(),
            view: view.unwrap(),
            source,
        };
        pane.act(|_, _| {});
        pane
    }

    fn lines(lines: &[&str], cx: &'a mut TestAppContext) -> Self {
        Self::new(Lines::new(lines.iter().map(|line| line.to_string())), cx)
    }

    fn owned(lines: Vec<String>, cx: &'a mut TestAppContext) -> Self {
        Self::new(Lines::new(lines), cx)
    }

    /// Does something in the window, then draws a frame.
    fn act(&mut self, act: impl FnOnce(&mut Window, &mut App)) {
        self.cx
            .update_window(self.window, |_, window, cx| {
                act(window, cx);
                window.render_frame(cx);
            })
            .unwrap();
    }

    /// Moves the clock on by a frame, runs what is due and draws a frame.
    fn tick(&mut self) {
        self.cx.executor().advance_clock(FRAME);
        self.cx.run_until_parked();
        self.act(|window, cx| {
            window.simulate_next_frame(cx);
        });
    }

    fn frames(&mut self, count: usize) {
        for _ in 0..count {
            self.tick();
        }
    }

    /// Draws frames until `ready`, at most `max` of them.
    #[track_caller]
    fn frames_until(&mut self, max: usize, what: &str, mut ready: impl FnMut(&Self) -> bool) {
        for _ in 0..max {
            if ready(self) {
                return;
            }
            self.tick();
        }
        assert!(ready(self), "{what} after {max} frames");
    }

    /// Draws frames until `ready`, for work that may run on other threads.
    #[track_caller]
    fn wait_until(&mut self, what: &str, mut ready: impl FnMut(&Self) -> bool) {
        let start = Instant::now();
        loop {
            self.tick();
            if ready(self) {
                return;
            }
            assert!(start.elapsed() < GUARD, "waited {GUARD:?} for {what}");
            thread::sleep(Duration::from_millis(1));
        }
    }

    fn press(&mut self, key: &str) {
        self.act(|window, cx| window.press(key, cx));
    }

    fn frame<R>(&self, read: impl FnOnce(&Frame) -> R) -> R {
        self.cx
            .read(|cx| read(self.view.read(cx).frame().expect("no frame yet")))
    }

    fn position(&self) -> (u64, f32) {
        self.cx.read(|cx| {
            let position = self.view.read(cx).position();
            (position.line, position.offset)
        })
    }

    fn end(&self) -> (u64, f32) {
        self.cx.read(|cx| {
            let end = self.view.read(cx).viewport().end();
            (end.line, end.offset)
        })
    }

    /// How far the log is scrolled down, in pixels.
    fn scrolled(&self) -> f64 {
        let (line, offset) = self.position();
        line as f64 * f64::from(LINE) + f64::from(offset)
    }

    fn column(&self) -> ColumnPosition {
        self.cx.read(|cx| self.view.read(cx).column_position())
    }

    fn column_width(&self) -> f64 {
        self.frame(|frame| f64::from(f32::from(frame.column_width)))
    }

    /// How far the log is scrolled right, in pixels.
    fn sideways(&self) -> f64 {
        let position = self.column();
        position.column as f64 * self.column_width() + f64::from(position.offset)
    }

    fn text_bounds(&self) -> (f32, f32) {
        self.frame(|frame| (f32::from(frame.text.left()), f32::from(frame.text.right())))
    }

    fn scroll_to(&mut self, line: u64, offset: f32) {
        let view = self.view.clone();
        self.act(|_, cx| {
            view.update(cx, |view, cx| {
                view.scroll_to(ScrollPosition { line, offset }, cx);
            });
        });
    }

    fn scroll_to_column(&mut self, column: u64, offset: f32) {
        let view = self.view.clone();
        self.act(|_, cx| {
            view.update(cx, |view, cx| {
                view.scroll_to_column(ColumnPosition { column, offset }, cx);
            });
        });
    }

    fn set_source(&mut self, source: impl LineSource + 'static) {
        let view = self.view.clone();
        let source: Rc<dyn LineSource> = Rc::new(source);
        self.source = source.clone();
        self.act(|_, cx| view.update(cx, |view, cx| view.set_source(source, cx)));
    }

    fn resize(&mut self, width: f32, height: f32) {
        self.cx
            .simulate_window_resize(self.window, window_size(width, height));
        self.act(|_, _| {});
    }

    /// Where column `column` starts, in window coordinates, also out of sight.
    fn x(&self, column: f64) -> f32 {
        let position = self.column();
        let width = self.column_width();
        let (left, _) = self.text_bounds();
        let right_of_left = (column - position.column as f64) * width - f64::from(position.offset);
        left + right_of_left as f32
    }

    /// The middle of the row of `line`.
    fn y(&self, line: u64) -> f32 {
        self.frame(|frame| {
            let row = frame
                .rows
                .iter()
                .find(|row| row.line == line)
                .unwrap_or_else(|| panic!("line {line} is not drawn"));
            f32::from(row.top) + LINE / 2.0
        })
    }

    /// A pointer on line `line`, `column` columns right of column 0.
    fn at(&self, line: u64, column: f64) -> Point<Pixels> {
        point(px(self.x(column)), px(self.y(line)))
    }

    /// On the number of line `line`.
    fn on_number(&self, line: u64) -> Point<Pixels> {
        let y = self.y(line);
        self.frame(|frame| {
            let row = frame.rows.iter().find(|row| row.line == line).unwrap();
            let right = frame.text.left() - px(GUTTER_PADDING);
            point(right - row.number.width() / 2., px(y))
        })
    }

    /// `distance` below the rows, at column `column`.
    fn below_rows(&self, distance: f32, column: f64) -> Point<Pixels> {
        let bottom = self.frame(|frame| frame.bounds.bottom());
        point(px(self.x(column)), bottom + px(distance))
    }

    /// `distance` above the rows, at column `column`.
    fn above_rows(&self, distance: f32, column: f64) -> Point<Pixels> {
        let top = self.frame(|frame| frame.bounds.top());
        point(px(self.x(column)), top - px(distance))
    }

    /// In the pane, `y` below its top, at column `column`.
    fn in_pane(&self, y: f32, column: f64) -> Point<Pixels> {
        let top = self.frame(|frame| frame.bounds.top());
        point(px(self.x(column)), top + px(y))
    }

    /// In the middle of the scrollbar on the right, `y` below its top.
    fn on_scrollbar(&self, y: f32) -> Point<Pixels> {
        self.frame(|frame| point(frame.track.center().x, frame.track.top() + px(y)))
    }

    /// In the middle of the scrollbar at the bottom, `x` right of its left end.
    fn on_bottom_scrollbar(&self, x: f32) -> Point<Pixels> {
        self.frame(|frame| {
            let track = frame.bottom_track;
            point(track.left() + px(x), track.center().y)
        })
    }

    fn down_with(
        &mut self,
        at: Point<Pixels>,
        button: MouseButton,
        click_count: usize,
        modifiers: Modifiers,
        first_mouse: bool,
    ) {
        self.act(|window, cx| {
            window.dispatch_event(
                MouseDownEvent {
                    button,
                    position: at,
                    modifiers,
                    click_count,
                    first_mouse,
                }
                .to_platform_input(),
                cx,
            );
        });
    }

    fn up_with(
        &mut self,
        at: Point<Pixels>,
        button: MouseButton,
        click_count: usize,
        modifiers: Modifiers,
    ) {
        self.act(|window, cx| {
            window.dispatch_event(
                MouseUpEvent {
                    button,
                    position: at,
                    modifiers,
                    click_count,
                }
                .to_platform_input(),
                cx,
            );
        });
    }

    fn move_with(&mut self, to: Point<Pixels>, button: Option<MouseButton>) {
        self.act(|window, cx| {
            let modifiers = window.modifiers();
            window.dispatch_event(
                MouseMoveEvent {
                    position: to,
                    pressed_button: button,
                    modifiers,
                }
                .to_platform_input(),
                cx,
            );
        });
    }

    /// Press `count` of a click: 1 for the first, 2 for the second.
    fn down(&mut self, at: Point<Pixels>, count: usize) {
        self.down_with(at, MouseButton::Left, count, Modifiers::default(), false);
    }

    fn up(&mut self, at: Point<Pixels>, count: usize) {
        self.up_with(at, MouseButton::Left, count, Modifiers::default());
    }

    /// Moves the pointer with the left button held.
    fn drag_to(&mut self, to: Point<Pixels>) {
        self.move_with(to, Some(MouseButton::Left));
    }

    /// `count` presses and releases at one place: 1 is a click, 2 a
    /// double-click, 3 a triple-click.
    fn click(&mut self, at: Point<Pixels>, count: usize) {
        for press in 1..=count {
            self.down(at, press);
            self.up(at, press);
        }
    }

    /// Presses at `from`, drags to `to` and releases there.
    fn drag(&mut self, from: Point<Pixels>, to: Point<Pixels>) {
        self.down(from, 1);
        self.drag_to(to);
        self.up(to, 1);
    }

    fn shift_click(&mut self, at: Point<Pixels>) {
        let shift = Modifiers {
            shift: true,
            ..Modifiers::default()
        };
        self.act(|window, cx| window.change_modifiers(shift, cx));
        self.down_with(at, MouseButton::Left, 1, shift, false);
        self.up_with(at, MouseButton::Left, 1, shift);
        self.act(|window, cx| window.change_modifiers(Modifiers::default(), cx));
    }

    fn selection(&self) -> Option<Range<TextPosition>> {
        self.cx.read(|cx| self.view.read(cx).selection())
    }

    /// Columns of line `line`.
    fn line_columns(&self, line: u64) -> u64 {
        self.source
            .part(line, 0..0)
            .map_or(0, |part| part.line_columns)
    }

    fn place(&self, position: TextPosition) -> Place {
        (
            position.line,
            position.column.min(self.line_columns(position.line)),
        )
    }

    /// The selection, with places cut to the end of their lines.
    fn selected(&self) -> Selected {
        self.selection()
            .map(|range| (self.place(range.start), self.place(range.end)))
    }

    /// Lines `first` to `last`, as whole lines.
    fn whole(&self, first: u64, last: u64) -> Selected {
        Some(((first, 0), (last, self.line_columns(last))))
    }

    #[track_caller]
    fn assert_selected(&self, expected: Selected, when: &str) {
        assert_eq!(self.selected(), expected, "{when}");
    }

    fn set_clipboard(&mut self, text: &str) {
        self.cx
            .write_to_clipboard(ClipboardItem::new_string(text.to_string()));
    }

    fn clipboard(&self) -> Option<String> {
        self.cx.read_from_clipboard().and_then(|item| item.text())
    }

    /// Presses Cmd-C and returns what it put on the clipboard.
    #[track_caller]
    fn copy(&mut self) -> String {
        self.set_clipboard(SENTINEL);
        self.press("secondary-c");
        self.wait_until("Cmd-C to fill the clipboard", |pane| {
            pane.clipboard().as_deref() != Some(SENTINEL)
        });
        self.clipboard().expect("text on the clipboard")
    }

    /// Where the selection color is in the row of `line`: left and right edge,
    /// after checking that it is within the row and the text area.
    fn color(&self, line: u64) -> Option<(f32, f32)> {
        self.frame(|frame| {
            let row = frame
                .rows
                .iter()
                .find(|row| row.line == line)
                .unwrap_or_else(|| panic!("line {line} is not drawn"));
            let bounds = row.selected?;
            let slack = px(0.01);
            assert!(
                bounds.top() >= row.top - slack
                    && bounds.bottom() <= row.top + px(LINE) + slack
                    && bounds.bottom() > bounds.top(),
                "line {line}: the color {bounds:?} is not within its row at {:?}",
                row.top
            );
            assert!(
                bounds.left() >= frame.text.left() - slack
                    && bounds.right() <= frame.text.right() + slack,
                "line {line}: the color {bounds:?} is outside the text area {:?}",
                frame.text
            );
            Some((f32::from(bounds.left()), f32::from(bounds.right())))
        })
    }

    #[track_caller]
    fn assert_color(&self, line: u64, expected: Option<(f32, f32)>, when: &str) {
        let got = self.color(line);
        match (got, expected) {
            (Some(got), Some(expected)) => assert!(
                (got.0 - expected.0).abs() < 0.5 && (got.1 - expected.1).abs() < 0.5,
                "{when}: line {line} has the color at {got:?}, not {expected:?}"
            ),
            (None, None) => {}
            _ => panic!("{when}: line {line} has the color at {got:?}, not {expected:?}"),
        }
    }
}

/// A source with only `line`.
#[derive(Clone)]
struct Lines(Rc<Vec<String>>);

impl Lines {
    fn new(lines: impl IntoIterator<Item = String>) -> Self {
        Self(Rc::new(lines.into_iter().collect()))
    }
}

impl LineSource for Lines {
    fn line_count(&self) -> u64 {
        self.0.len() as u64
    }

    fn line(&self, index: u64) -> Option<String> {
        self.0.get(usize::try_from(index).ok()?).cloned()
    }
}

/// `columns` letters, starting at another letter for each `seed`.
fn ascii(columns: usize, seed: usize) -> String {
    (0..columns)
        .map(|index| char::from(b'a' + ((index + seed) % 26) as u8))
        .collect()
}

fn long_lines(count: usize, columns: usize) -> Vec<String> {
    (0..count).map(|index| ascii(columns, index)).collect()
}

/// `line 0` to `line {count - 1}`.
fn numbered_lines(count: u64) -> Vec<String> {
    (0..count).map(|index| format!("line {index}")).collect()
}

/// The text of `lines`, joined as Cmd-C joins them.
fn joined(lines: &[String]) -> String {
    lines.join("\n")
}

const WORDS: [&str; 3] = ["alpha beta gamma delta", "one two three", "the last line"];

// AC-1

#[gpui_kit::test]
fn ac1_dragging_forward_within_a_line(cx: &mut TestAppContext) {
    let mut pane = Pane::lines(&WORDS, cx);
    pane.down(pane.at(0, 1.4), 1);
    pane.drag_to(pane.at(0, 6.6));
    pane.assert_selected(Some(((0, 1), (0, 7))), "while dragging");
    pane.up(pane.at(0, 6.6), 1);
    pane.assert_selected(Some(((0, 1), (0, 7))), "after the release");
    assert_eq!(pane.copy(), "lpha b");

    pane.drag(pane.at(0, 1.6), pane.at(0, 6.4));
    pane.assert_selected(Some(((0, 2), (0, 6))), "right and left of the middles");
    assert_eq!(pane.copy(), "pha ");
}

#[gpui_kit::test]
fn ac1_dragging_backward_within_a_line(cx: &mut TestAppContext) {
    let mut pane = Pane::lines(&WORDS, cx);
    pane.down(pane.at(0, 6.6), 1);
    pane.drag_to(pane.at(0, 1.4));
    pane.assert_selected(Some(((0, 1), (0, 7))), "while dragging");
    pane.up(pane.at(0, 1.4), 1);
    pane.assert_selected(Some(((0, 1), (0, 7))), "after the release");
    assert_eq!(pane.copy(), "lpha b");
}

#[gpui_kit::test]
fn ac1_dragging_across_lines_both_ways(cx: &mut TestAppContext) {
    let mut pane = Pane::lines(&WORDS, cx);
    pane.drag(pane.at(0, 11.7), pane.at(2, 2.2));
    pane.assert_selected(Some(((0, 12), (2, 2))), "down");
    assert_eq!(pane.copy(), "amma delta\none two three\nth");

    pane.drag(pane.at(2, 2.2), pane.at(0, 11.7));
    pane.assert_selected(Some(((0, 12), (2, 2))), "up");
    assert_eq!(pane.copy(), "amma delta\none two three\nth");
}

#[gpui_kit::test]
fn ac1_tabs_wide_characters_and_accents_are_selected_whole(cx: &mut TestAppContext) {
    // a: 0, tab: 1 to 8, b: 8, 要: 9 and 10, c: 11, e with accent: 12, f: 13.
    let mut pane = Pane::lines(&["a\tb要ce\u{301}f", "next"], cx);

    pane.drag(pane.at(0, 3.0), pane.at(0, 10.2));
    pane.assert_selected(Some(((0, 1), (0, 11))), "the start of a tab");
    assert_eq!(pane.copy(), "\tb要");

    pane.drag(pane.at(0, 5.0), pane.at(0, 12.7));
    pane.assert_selected(Some(((0, 8), (0, 13))), "the end of a tab");
    assert_eq!(pane.copy(), "b要ce\u{301}");

    pane.drag(pane.at(0, 9.8), pane.at(0, 12.4));
    pane.assert_selected(Some(((0, 9), (0, 12))), "without the accented e");
    assert_eq!(pane.copy(), "要c");

    pane.drag(pane.at(0, 12.4), pane.at(1, 1.4));
    pane.assert_selected(Some(((0, 12), (1, 1))), "the accented e");
    assert_eq!(pane.copy(), "e\u{301}f\nn");
}

#[gpui_kit::test]
fn ac1_dragging_in_a_log_scrolled_sideways(cx: &mut TestAppContext) {
    let lines = long_lines(20, 300);
    let mut pane = Pane::owned(lines.clone(), cx);
    pane.scroll_to_column(50, 2.0);
    pane.drag(pane.at(1, 55.4), pane.at(3, 60.6));
    pane.assert_selected(Some(((1, 55), (3, 61))), "scrolled sideways");
    assert_eq!(
        pane.copy(),
        format!("{}\n{}\n{}", &lines[1][55..], lines[2], &lines[3][..61])
    );

    pane.drag(pane.at(4, 80.6), pane.at(4, 70.4));
    pane.assert_selected(Some(((4, 70), (4, 81))), "backward");
    assert_eq!(pane.copy(), &lines[4][70..81]);
}

/// Lines come while the end is kept, and the log moves sideways. The button is
/// pressed after that, but before the next frame shows it.
#[gpui_kit::test]
fn ac1_a_press_before_the_next_frame_is_on_what_is_on_screen(cx: &mut TestAppContext) {
    let mut pane = Pane::owned(long_lines(100, 300), cx);
    let pressed = Rc::new(RefCell::new(Vec::new()));
    let (on_line, in_margin) = (pressed.clone(), pressed.clone());
    let view = pane.view.clone();
    let _subscriptions = pane.cx.update(|cx| {
        [
            cx.subscribe(&view, move |_, event: &Pressed, _| {
                on_line.borrow_mut().push(("line", event.line));
            }),
            cx.subscribe(&view, move |_, event: &MarginPressed, _| {
                in_margin.borrow_mut().push(("margin", event.line));
            }),
        ]
    });
    pane.act(|_, cx| view.update(cx, |view, cx| view.keep_at_end(true, cx)));

    // Line 93 is on screen, and 5 lines come each time.
    let mut count = 100;
    let mut press = |pane: &mut Pane, at: Point<Pixels>| {
        count += 5;
        let more: Rc<dyn LineSource> = Rc::new(Lines::new(long_lines(count, 300)));
        pane.act(|window, cx| {
            view.update(cx, |view, cx| {
                view.set_source(more, cx);
                let column = view.column_position().column + 7;
                view.scroll_to_column(ColumnPosition { column, offset: 0. }, cx);
            });
            let down = MouseDownEvent {
                button: MouseButton::Left,
                position: at,
                modifiers: Modifiers::default(),
                click_count: 1,
                first_mouse: false,
            };
            window.dispatch_event(down.to_platform_input(), cx);
        });
        pane.up(at, 1);
    };

    let at = pane.at(93, 4.2);
    press(&mut pane, at);
    // From where the click was to somewhere else.
    pane.shift_click(pane.at(98, 14.0));
    pane.assert_selected(Some(((93, 4), (98, 14))), "a press on the text");

    let at = pane.on_number(98);
    press(&mut pane, at);
    assert_eq!(pane.selected(), pane.whole(98, 98), "a press on a number");

    let at = pane.at(103, 14.0);
    let margin = pane.frame(|frame| frame.marks.center().x);
    press(&mut pane, point(margin, at.y));
    assert_eq!(
        *pressed.borrow(),
        [("line", 93), ("line", 98), ("line", 98), ("margin", 103)],
        "the lines that were pressed"
    );
}

// AC-2

#[gpui_kit::test]
fn ac2_right_of_the_end_of_a_line_is_its_end(cx: &mut TestAppContext) {
    let mut pane = Pane::lines(&["short", "a much longer line of text"], cx);
    pane.drag(pane.at(0, 1.4), pane.at(0, 30.0));
    pane.assert_selected(Some(((0, 1), (0, 5))), "forward");
    assert_eq!(pane.copy(), "hort");

    pane.drag(pane.at(1, 2.4), pane.at(0, 30.0));
    pane.assert_selected(Some(((0, 5), (1, 2))), "backward from the next line");
    assert_eq!(pane.copy(), "\na ");
}

#[gpui_kit::test]
fn ac2_below_the_last_line_is_the_end_of_the_last_line(cx: &mut TestAppContext) {
    let mut pane = Pane::lines(&["one", "two", "three"], cx);
    pane.drag(pane.at(0, 1.4), pane.in_pane(150.0, 1.0));
    pane.assert_selected(Some(((0, 1), (2, 5))), "dragged below");
    assert_eq!(pane.copy(), "ne\ntwo\nthree");

    pane.drag(pane.in_pane(150.0, 0.4), pane.at(1, 1.4));
    pane.assert_selected(Some(((1, 1), (2, 5))), "pressed below");
    assert_eq!(pane.copy(), "wo\nthree");
}

#[gpui_kit::test]
fn ac2_an_empty_line(cx: &mut TestAppContext) {
    let mut pane = Pane::lines(&["abc", "", "def"], cx);
    pane.drag(pane.at(1, 3.0), pane.at(2, 1.6));
    pane.assert_selected(Some(((1, 0), (2, 2))), "from the empty line");
    assert_eq!(pane.copy(), "\nde");

    pane.drag(pane.at(0, 1.4), pane.at(1, 5.0));
    pane.assert_selected(Some(((0, 1), (1, 0))), "to the empty line");
    assert_eq!(pane.copy(), "bc\n");
}

#[gpui_kit::test]
fn ac2_nothing_can_be_selected_in_an_empty_log(cx: &mut TestAppContext) {
    let mut pane = Pane::lines(&[], cx);
    pane.drag(pane.in_pane(30.0, 1.0), pane.in_pane(120.0, 20.0));
    assert_eq!(pane.selection(), None, "after a drag");
    pane.click(pane.in_pane(30.0, 1.0), 2);
    assert_eq!(pane.selection(), None, "after a double-click");
    pane.press("secondary-a");
    assert_eq!(pane.selection(), None, "after Cmd-A");
    pane.set_clipboard(SENTINEL);
    pane.press("secondary-c");
    pane.frames(30);
    assert_eq!(pane.clipboard().as_deref(), Some(SENTINEL));
}

// AC-3

#[gpui_kit::test]
fn ac3_a_click_removes_the_selection(cx: &mut TestAppContext) {
    let mut pane = Pane::lines(&WORDS, cx);
    pane.drag(pane.at(0, 1.4), pane.at(0, 6.6));
    pane.assert_selected(Some(((0, 1), (0, 7))), "after the drag");
    pane.click(pane.at(1, 3.4), 1);
    assert_eq!(pane.selection(), None);
}

#[gpui_kit::test]
fn ac3_a_drag_back_to_where_it_started_removes_the_selection(cx: &mut TestAppContext) {
    let mut pane = Pane::lines(&WORDS, cx);
    pane.drag(pane.at(1, 1.4), pane.at(1, 4.6));
    pane.down(pane.at(0, 2.2), 1);
    pane.drag_to(pane.at(0, 8.0));
    pane.assert_selected(Some(((0, 2), (0, 8))), "while dragging");
    pane.drag_to(pane.at(0, 2.4));
    pane.up(pane.at(0, 2.4), 1);
    assert_eq!(pane.selection(), None);
}

#[gpui_kit::test]
fn ac3_a_drag_between_two_places_right_of_the_end_selects_nothing(cx: &mut TestAppContext) {
    let mut pane = Pane::lines(&["short", "a much longer line of text"], cx);
    pane.drag(pane.at(1, 1.4), pane.at(1, 4.6));
    pane.assert_selected(Some(((1, 1), (1, 5))), "after the first drag");
    pane.drag(pane.at(0, 20.0), pane.at(0, 40.0));
    assert_eq!(pane.selection(), None);
}

// AC-4

#[gpui_kit::test]
fn ac4_the_examples(cx: &mut TestAppContext) {
    let mut pane = Pane::lines(
        &[
            "user=70205 from 10.0.0.1:8080",
            "open /var/log/my-app_1.log, ok",
            "id 3f2b-41aa \u{17E}\u{107}\u{161}",
        ],
        cx,
    );
    for (line, column, expected, text) in [
        (0, 5, ((0, 5), (0, 10)), "70205"),
        (0, 17, ((0, 16), (0, 24)), "10.0.0.1"),
        (0, 4, ((0, 4), (0, 5)), "="),
        (1, 17, ((1, 5), (1, 26)), "/var/log/my-app_1.log"),
        (2, 14, ((2, 13), (2, 16)), "\u{17E}\u{107}\u{161}"),
    ] {
        pane.click(pane.at(line, column as f64 + 0.5), 2);
        pane.assert_selected(Some(expected), &format!("on line {line}, column {column}"));
        assert_eq!(pane.copy(), text);
    }
}

#[gpui_kit::test]
fn ac4_spaces_and_tabs(cx: &mut TestAppContext) {
    // a: 0, spaces: 1 and 2, tab: 3 to 8, spaces: 8 and 9, b: 10.
    let mut pane = Pane::lines(&["a  \t  b", "x"], cx);
    pane.click(pane.at(0, 4.5), 2);
    pane.assert_selected(Some(((0, 1), (0, 10))), "on the tab");
    assert_eq!(pane.copy(), "  \t  ");
    pane.click(pane.at(0, 8.5), 2);
    pane.assert_selected(Some(((0, 1), (0, 10))), "on a space");
}

#[gpui_kit::test]
fn ac4_a_word_is_cut_4096_columns_from_the_pointer(cx: &mut TestAppContext) {
    let mut pane = Pane::owned(vec!["x".repeat(10_000), "end".to_string()], cx);
    // Column 50 is in sight without scrolling.
    pane.click(pane.at(0, 50.5), 2);
    let ((_, start), (_, end)) = pane.selected().expect("a word near the start");
    assert_eq!(start, 0, "the word starts within the limit");
    assert!(
        (4_145..=4_148).contains(&end),
        "near the start the word ends at {end}"
    );

    pane.scroll_to_column(4_990, 0.0);
    pane.click(pane.at(0, 5_000.5), 2);
    let ((line, start), (_, end)) = pane.selected().expect("a word in the middle");
    assert_eq!(line, 0);
    assert!(
        (903..=906).contains(&start),
        "in the middle the word starts at {start}"
    );
    assert!(
        (9_095..=9_098).contains(&end),
        "in the middle the word ends at {end}"
    );
}

#[gpui_kit::test]
fn ac4_right_of_the_end_and_below_the_last_line_nothing_is_selected(cx: &mut TestAppContext) {
    let mut pane = Pane::lines(&["word here", "more"], cx);
    pane.click(pane.at(0, 1.5), 2);
    pane.assert_selected(Some(((0, 0), (0, 4))), "on a word");
    pane.click(pane.at(0, 30.0), 2);
    assert_eq!(pane.selection(), None, "right of the end");

    pane.click(pane.at(1, 1.5), 2);
    pane.assert_selected(Some(((1, 0), (1, 4))), "on a word");
    pane.click(pane.in_pane(150.0, 1.5), 2);
    assert_eq!(pane.selection(), None, "below the last line");
}

// AC-5

#[gpui_kit::test]
fn ac5_a_triple_click_selects_the_whole_line(cx: &mut TestAppContext) {
    let mut pane = Pane::lines(&["alpha beta", "second line", "x"], cx);
    pane.click(pane.at(1, 3.5), 3);
    pane.assert_selected(pane.whole(1, 1), "after the triple-click");
    assert_eq!(pane.copy(), "second line");
}

#[gpui_kit::test]
fn ac5_a_click_on_a_line_number_selects_the_whole_line(cx: &mut TestAppContext) {
    let mut pane = Pane::lines(&["alpha beta", "second line", "x"], cx);
    pane.click(pane.on_number(2), 1);
    pane.assert_selected(pane.whole(2, 2), "after the click");
    assert_eq!(pane.copy(), "x");
    pane.click(pane.on_number(0), 1);
    pane.assert_selected(pane.whole(0, 0), "after another click");
    assert_eq!(pane.copy(), "alpha beta");
}

#[gpui_kit::test]
fn ac5_a_click_on_the_line_numbers_below_the_last_line_changes_nothing(cx: &mut TestAppContext) {
    let mut pane = Pane::lines(&["alpha beta", "second line", "x"], cx);
    // In the column of the line numbers, in the row of line 7, which the log
    // does not have.
    let below = point(pane.on_number(2).x, pane.in_pane(7.5 * LINE, 0.0).y);

    pane.click(below, 1);
    assert_eq!(pane.selection(), None, "without a selection");

    pane.drag(pane.at(1, 1.4), pane.at(1, 5.4));
    pane.assert_selected(Some(((1, 1), (1, 5))), "after the drag");
    pane.click(below, 1);
    pane.assert_selected(Some(((1, 1), (1, 5))), "with a selection");
    assert_eq!(pane.copy(), "econ");
}

// AC-6

#[gpui_kit::test]
fn ac6_dragging_from_a_line_number_selects_whole_lines(cx: &mut TestAppContext) {
    let lines = numbered_lines(10);
    let mut pane = Pane::owned(lines.clone(), cx);
    pane.down(pane.on_number(3), 1);
    pane.assert_selected(pane.whole(3, 3), "after the press");
    pane.drag_to(pane.at(6, 2.0));
    pane.assert_selected(pane.whole(3, 6), "down");
    pane.drag_to(pane.at(1, 2.0));
    pane.assert_selected(pane.whole(1, 3), "back up past the start");
    pane.up(pane.at(1, 2.0), 1);
    pane.assert_selected(pane.whole(1, 3), "after the release");
    assert_eq!(pane.copy(), joined(&lines[1..=3]));
}

#[gpui_kit::test]
fn ac6_dragging_after_a_double_click_goes_by_words(cx: &mut TestAppContext) {
    let mut pane = Pane::lines(&WORDS, cx);
    let beta = pane.at(0, 7.5);
    pane.click(beta, 1);
    pane.down(beta, 2);
    pane.assert_selected(Some(((0, 6), (0, 10))), "after the second press");
    pane.drag_to(pane.at(0, 13.5));
    pane.assert_selected(Some(((0, 6), (0, 16))), "to the next word");
    pane.drag_to(pane.at(1, 5.5));
    pane.assert_selected(Some(((0, 6), (1, 7))), "to a word of the next line");
    pane.drag_to(pane.at(0, 2.5));
    pane.assert_selected(Some(((0, 0), (0, 10))), "back past the start");
    pane.up(pane.at(0, 2.5), 2);
    pane.assert_selected(Some(((0, 0), (0, 10))), "after the release");
    assert_eq!(pane.copy(), "alpha beta");
}

#[gpui_kit::test]
fn ac6_dragging_after_a_triple_click_goes_by_lines(cx: &mut TestAppContext) {
    let lines = numbered_lines(10);
    let mut pane = Pane::owned(lines.clone(), cx);
    let at = pane.at(4, 2.5);
    pane.click(at, 2);
    pane.down(at, 3);
    pane.assert_selected(pane.whole(4, 4), "after the third press");
    pane.drag_to(pane.at(6, 1.0));
    pane.assert_selected(pane.whole(4, 6), "down");
    pane.drag_to(pane.at(2, 1.0));
    pane.assert_selected(pane.whole(2, 4), "back up past the start");
    pane.up(pane.at(2, 1.0), 3);
    pane.assert_selected(pane.whole(2, 4), "after the release");
    assert_eq!(pane.copy(), joined(&lines[2..=4]));
}

// AC-7

#[gpui_kit::test]
fn ac7_a_shift_click_before_any_click_is_a_click(cx: &mut TestAppContext) {
    let mut pane = Pane::lines(&WORDS, cx);
    pane.shift_click(pane.at(0, 3.4));
    assert_eq!(pane.selection(), None, "after the first shift-click");
    pane.shift_click(pane.at(0, 8.4));
    pane.assert_selected(Some(((0, 3), (0, 8))), "after the second shift-click");
    assert_eq!(pane.copy(), "ha be");
}

#[gpui_kit::test]
fn ac7_without_a_selection_it_starts_at_the_last_click(cx: &mut TestAppContext) {
    let mut pane = Pane::lines(&WORDS, cx);
    pane.drag(pane.at(0, 1.4), pane.at(0, 6.6));
    pane.click(pane.at(1, 2.4), 1);
    assert_eq!(pane.selection(), None, "after the click");
    pane.shift_click(pane.at(2, 4.4));
    pane.assert_selected(Some(((1, 2), (2, 4))), "after the shift-click");
    assert_eq!(pane.copy(), "e two three\nthe ");
}

#[gpui_kit::test]
fn ac7_a_shift_click_moves_the_end_by_characters(cx: &mut TestAppContext) {
    let mut pane = Pane::lines(&WORDS, cx);
    pane.drag(pane.at(0, 2.4), pane.at(0, 5.4));
    pane.assert_selected(Some(((0, 2), (0, 5))), "after the drag");
    pane.shift_click(pane.at(2, 4.4));
    pane.assert_selected(Some(((0, 2), (2, 4))), "down");
    pane.shift_click(pane.at(0, 0.6));
    pane.assert_selected(Some(((0, 1), (0, 2))), "before the first press");
    assert_eq!(pane.copy(), "l");
}

#[gpui_kit::test]
fn ac7_a_shift_click_goes_on_by_words(cx: &mut TestAppContext) {
    let mut pane = Pane::lines(&WORDS, cx);
    pane.click(pane.at(0, 7.5), 2);
    pane.assert_selected(Some(((0, 6), (0, 10))), "after the double-click");
    pane.shift_click(pane.at(1, 9.5));
    pane.assert_selected(Some(((0, 6), (1, 13))), "after the shift-click");
    assert_eq!(pane.copy(), "beta gamma delta\none two three");
}

#[gpui_kit::test]
fn ac7_a_shift_click_goes_on_by_lines(cx: &mut TestAppContext) {
    let mut pane = Pane::lines(&WORDS, cx);
    pane.click(pane.at(0, 1.5), 3);
    pane.assert_selected(pane.whole(0, 0), "after the triple-click");
    pane.shift_click(pane.at(2, 3.5));
    pane.assert_selected(pane.whole(0, 2), "after the shift-click");
    assert_eq!(pane.copy(), joined(&WORDS.map(String::from)));
}

#[gpui_kit::test]
fn ac7_a_shift_click_on_a_line_number_selects_whole_lines(cx: &mut TestAppContext) {
    let mut pane = Pane::lines(&WORDS, cx);
    pane.drag(pane.at(1, 1.4), pane.at(1, 3.4));
    pane.assert_selected(Some(((1, 1), (1, 3))), "after the drag");
    pane.shift_click(pane.on_number(2));
    pane.assert_selected(pane.whole(1, 2), "down");
    pane.shift_click(pane.on_number(0));
    pane.assert_selected(pane.whole(0, 1), "up");
    assert_eq!(pane.copy(), format!("{}\n{}", WORDS[0], WORDS[1]));
}

#[gpui_kit::test]
fn ac7_a_shift_click_after_scrolling_far_away(cx: &mut TestAppContext) {
    let mut pane = Pane::new(SyntheticLog::new(1_000_000), cx);
    pane.drag(pane.at(5, 3.4), pane.at(5, 8.4));
    pane.assert_selected(Some(((5, 3), (5, 8))), "after the drag");
    pane.scroll_to(900_000, 0.0);
    pane.shift_click(pane.at(900_003, 7.4));
    pane.assert_selected(Some(((5, 3), (900_003, 7))), "far below");

    pane.scroll_to(0, 0.0);
    pane.click(pane.at(2, 4.4), 1);
    assert_eq!(pane.selection(), None, "after the click");
    pane.scroll_to(900_000, 0.0);
    pane.shift_click(pane.at(900_003, 7.4));
    pane.assert_selected(
        Some(((2, 4), (900_003, 7))),
        "from the last click, far below",
    );
}

#[gpui_kit::test]
fn ac7_ac8_a_shift_click_after_cmd_a_moves_the_end(cx: &mut TestAppContext) {
    // More lines than fit, so that all of them differ from those on screen.
    let lines = numbered_lines(30);
    let mut pane = Pane::owned(lines.clone(), cx);
    pane.press("secondary-a");
    pane.assert_selected(pane.whole(0, 29), "after Cmd-A");
    pane.shift_click(pane.at(3, 2.4));
    pane.assert_selected(pane.whole(0, 3), "after the shift-click");
    pane.shift_click(pane.at(1, 4.4));
    pane.assert_selected(pane.whole(0, 1), "after another shift-click");
    assert_eq!(pane.copy(), joined(&lines[..=1]));
}

// AC-8

#[gpui_kit::test]
fn ac8_cmd_a_selects_all_lines_found_so_far(cx: &mut TestAppContext) {
    let lines = numbered_lines(8);
    let mut pane = Pane::owned(lines[..5].to_vec(), cx);
    pane.press("secondary-a");
    pane.assert_selected(pane.whole(0, 4), "after Cmd-A");

    pane.set_source(Lines::new(lines.clone()));
    pane.assert_selected(Some(((0, 0), (4, 6))), "after more lines were found");
    assert_eq!(pane.copy(), joined(&lines[..5]));
}

// AC-9

#[gpui_kit::test]
fn ac9_the_log_scrolls_down_by_itself_faster_from_further_away(cx: &mut TestAppContext) {
    let mut pane = Pane::new(SyntheticLog::new(100_000), cx);

    let start = pane.at(2, 3.4);
    pane.down(start, 1);
    pane.drag_to(pane.below_rows(4.0, 3.0));
    pane.frames(30);
    let near = pane.scrolled();
    assert!(near > 0.0, "the log did not scroll from near the rows");
    let (first, (line, _)) = pane.selected().expect("a selection");
    assert_eq!(first, (2, 3), "the start moved");
    let visible =
        pane.frame(|frame| frame.rows.first().unwrap().line..=frame.rows.last().unwrap().line + 1);
    assert!(
        visible.contains(&line),
        "the selection ends on line {line}, out of the visible {visible:?}"
    );
    pane.up(pane.below_rows(4.0, 3.0), 1);

    pane.scroll_to(0, 0.0);
    pane.down(start, 1);
    pane.drag_to(pane.below_rows(90.0, 3.0));
    pane.frames(30);
    let far = pane.scrolled();
    pane.up(pane.below_rows(90.0, 3.0), 1);
    assert!(
        far > near,
        "from far away it got {far} px in the time it got {near} px from near"
    );
}

#[gpui_kit::test]
fn ac9_it_stops_on_release_and_when_the_pointer_is_back_on_the_rows(cx: &mut TestAppContext) {
    let mut pane = Pane::new(SyntheticLog::new(100_000), cx);
    pane.down(pane.at(2, 3.4), 1);
    pane.drag_to(pane.below_rows(60.0, 3.0));
    pane.frames(10);
    assert!(pane.scrolled() > 0.0, "the log did not scroll");

    let on_rows = pane.in_pane(5.0 * LINE + 10.0, 4.4);
    pane.drag_to(on_rows);
    let stopped = pane.position();
    let selected = pane.selected();
    pane.frames(30);
    assert_eq!(pane.position(), stopped, "with the pointer on the rows");
    assert_eq!(pane.selected(), selected, "with the pointer on the rows");

    pane.drag_to(pane.below_rows(60.0, 3.0));
    pane.frames(10);
    pane.up(pane.below_rows(60.0, 3.0), 1);
    let released = pane.position();
    assert_ne!(released, stopped, "the log did not scroll again");
    let selected = pane.selected();
    pane.frames(30);
    assert_eq!(pane.position(), released, "after the release");
    assert_eq!(pane.selected(), selected, "after the release");
}

#[gpui_kit::test]
fn ac9_scrolling_up_ends_at_the_first_line(cx: &mut TestAppContext) {
    let mut pane = Pane::new(SyntheticLog::new(100_000), cx);
    pane.scroll_to(100, 0.0);
    pane.down(pane.at(105, 3.4), 1);
    pane.drag_to(pane.above_rows(5.0, 3.0));
    pane.frames(10);
    let (line, _) = pane.position();
    assert!(line < 100, "the log did not scroll up");
    pane.drag_to(pane.above_rows(30.0, 3.0));
    pane.frames_until(20_000, "the log is not at the first line", |pane| {
        pane.position() == (0, 0.0)
    });
    let ((start, _), end) = pane.selected().expect("a selection");
    assert_eq!(start, 0, "the selection does not start on the first line");
    assert_eq!(end, (105, 3), "the end moved");
    pane.frames(10);
    assert_eq!(pane.position(), (0, 0.0));
    pane.up(pane.above_rows(30.0, 3.0), 1);
}

#[gpui_kit::test]
fn ac9_scrolling_down_ends_at_the_last_line(cx: &mut TestAppContext) {
    let mut pane = Pane::owned(numbered_lines(60), cx);
    pane.down(pane.at(2, 3.4), 1);
    pane.drag_to(pane.below_rows(90.0, 3.0));
    let end = pane.end();
    pane.frames_until(20_000, "the log is not at its end", |pane| {
        pane.position() == end
    });
    pane.frames(10);
    assert_eq!(pane.position(), end);
    pane.assert_selected(Some(((2, 3), (59, 7))), "at the end");
    pane.up(pane.below_rows(90.0, 3.0), 1);
}

#[gpui_kit::test]
fn ac9_after_a_press_on_a_line_number(cx: &mut TestAppContext) {
    let mut pane = Pane::new(SyntheticLog::new(100_000), cx);
    pane.down(pane.on_number(2), 1);
    pane.drag_to(pane.below_rows(60.0, 3.0));
    pane.frames(30);
    assert!(pane.scrolled() > 0.0, "the log did not scroll");
    let (start, (last, column)) = pane.selected().expect("a selection");
    assert_eq!(start, (2, 0));
    assert!(
        last >= pane.position().0,
        "the selection ends on line {last}, above the rows"
    );
    assert_eq!(column, pane.line_columns(last), "not whole lines");
    pane.up(pane.below_rows(60.0, 3.0), 1);
}

// AC-10

#[gpui_kit::test]
fn ac10_the_log_scrolls_right_by_itself_faster_from_further_away(cx: &mut TestAppContext) {
    let mut pane = Pane::owned(long_lines(20, 1_000), cx);
    let start = pane.at(1, 5.4);
    let (_, right) = pane.text_bounds();
    let near = point(px(right + 4.0), start.y);
    let far = point(px(right + 82.0), start.y);

    pane.down(start, 1);
    pane.drag_to(near);
    pane.frames(30);
    let near_distance = pane.sideways();
    assert!(
        near_distance > 0.0,
        "the log did not scroll from near the text"
    );
    let (first, (line, column)) = pane.selected().expect("a selection");
    assert_eq!(first, (1, 5));
    assert_eq!(line, 1);
    assert!(column > 5, "the selection did not go along");
    pane.up(near, 1);

    pane.scroll_to_column(0, 0.0);
    pane.down(start, 1);
    pane.drag_to(far);
    pane.frames(30);
    let far_distance = pane.sideways();
    pane.up(far, 1);
    assert!(
        far_distance > near_distance,
        "from far away it got {far_distance} px in the time it got {near_distance} px from near"
    );
}

#[gpui_kit::test]
fn ac10_it_keeps_the_limits_both_ways(cx: &mut TestAppContext) {
    let mut pane = Pane::owned(long_lines(20, 1_000), cx);
    let start = pane.at(1, 5.4);
    let (left, right) = pane.text_bounds();
    let width = f64::from(right - left);
    let end = 1_000.0 * pane.column_width() - width;

    pane.down(start, 1);
    pane.drag_to(point(px(right + 82.0), start.y));
    pane.frames_until(20_000, "the log is not at the end of the lines", |pane| {
        (pane.sideways() - end).abs() < 0.01
    });
    pane.frames(10);
    assert!(
        (pane.sideways() - end).abs() < 0.01,
        "the log went past the end of the lines"
    );
    pane.assert_selected(Some(((1, 5), (1, 1_000))), "at the right end");

    pane.drag_to(point(px(left - 60.0), start.y));
    pane.frames_until(20_000, "the log is not at column 0", |pane| {
        pane.column() == ColumnPosition::default()
    });
    pane.frames(10);
    assert_eq!(pane.column(), ColumnPosition::default());
    pane.assert_selected(Some(((1, 0), (1, 5))), "at column 0");
    pane.up(point(px(left - 60.0), start.y), 1);
}

// AC-11

/// A pane of 40 lines of 300 columns, with lines 1 to 3 selected.
fn pane_with_a_selection(cx: &mut TestAppContext) -> Pane<'_> {
    let mut pane = Pane::owned(long_lines(40, 300), cx);
    pane.drag(pane.at(1, 2.4), pane.at(3, 4.4));
    pane.assert_selected(Some(((1, 2), (3, 4))), "after the drag");
    pane
}

#[gpui_kit::test]
fn ac11_scrolling_does_not_change_the_selection(cx: &mut TestAppContext) {
    let mut pane = pane_with_a_selection(cx);
    let selected = pane.selected();
    for (x, y) in [(0.0, -45.0), (-80.0, 0.0), (0.0, 45.0), (80.0, 0.0)] {
        let delta = ScrollDelta::Pixels(point(px(x), px(y)));
        pane.act(|window, cx| window.scroll(log_view::ID, delta, cx));
        pane.assert_selected(selected, &format!("after the wheel by {x}, {y}"));
    }
    for key in [
        "down",
        "pagedown",
        "end",
        "up",
        "pageup",
        "home",
        "secondary-down",
        "secondary-up",
        "right",
        "alt-right",
        "secondary-right",
        "left",
        "alt-left",
        "secondary-left",
    ] {
        pane.press(key);
        pane.assert_selected(selected, &format!("after {key}"));
    }
}

#[gpui_kit::test]
fn ac11_scrollbars_do_not_change_the_selection(cx: &mut TestAppContext) {
    let mut pane = pane_with_a_selection(cx);
    let selected = pane.selected();

    pane.drag(pane.on_scrollbar(5.0), pane.on_scrollbar(120.0));
    pane.assert_selected(selected, "after dragging the thumb on the right");
    pane.drag(pane.on_scrollbar(150.0), pane.on_scrollbar(60.0));
    pane.assert_selected(selected, "after a press on the track on the right");

    pane.drag(
        pane.on_bottom_scrollbar(5.0),
        pane.on_bottom_scrollbar(200.0),
    );
    pane.assert_selected(selected, "after dragging the thumb at the bottom");
    pane.drag(
        pane.on_bottom_scrollbar(400.0),
        pane.on_bottom_scrollbar(100.0),
    );
    pane.assert_selected(selected, "after a press on the track at the bottom");
}

#[gpui_kit::test]
fn ac11_other_buttons_do_not_change_the_selection(cx: &mut TestAppContext) {
    let mut pane = pane_with_a_selection(cx);
    let selected = pane.selected();
    for button in [MouseButton::Right, MouseButton::Middle] {
        let (from, to) = (pane.at(5, 2.4), pane.at(7, 9.4));
        pane.down_with(from, button, 1, Modifiers::default(), false);
        pane.move_with(to, Some(button));
        pane.up_with(to, button, 1, Modifiers::default());
        pane.assert_selected(selected, &format!("after a drag with {button:?}"));

        let at = pane.at(2, 3.5);
        for press in 1..=3 {
            pane.down_with(at, button, press, Modifiers::default(), false);
            pane.up_with(at, button, press, Modifiers::default());
        }
        pane.assert_selected(selected, &format!("after a triple-click with {button:?}"));

        let number = pane.on_number(6);
        pane.down_with(number, button, 1, Modifiers::default(), false);
        pane.up_with(number, button, 1, Modifiers::default());
        pane.assert_selected(selected, &format!("after {button:?} on a line number"));
    }
}

#[gpui_kit::test]
fn ac11_the_click_that_brings_the_window_to_the_front(cx: &mut TestAppContext) {
    let mut pane = pane_with_a_selection(cx);
    let selected = pane.selected();
    let at = pane.at(6, 3.4);
    pane.down_with(at, MouseButton::Left, 1, Modifiers::default(), true);
    pane.up_with(at, MouseButton::Left, 1, Modifiers::default());
    pane.assert_selected(selected, "after the click");
}

#[gpui_kit::test]
fn ac11_more_lines_do_not_change_the_selection(cx: &mut TestAppContext) {
    let mut pane = pane_with_a_selection(cx);
    let selected = pane.selected();
    pane.set_source(Lines::new(long_lines(400, 300)));
    pane.assert_selected(selected, "after more lines");
}

#[gpui_kit::test]
fn ac11_another_window_size_does_not_change_the_selection(cx: &mut TestAppContext) {
    let mut pane = pane_with_a_selection(cx);
    let selected = pane.selected();
    pane.resize(300.0, 100.0);
    pane.assert_selected(selected, "in a smaller window");
    pane.resize(900.0, 500.0);
    pane.assert_selected(selected, "in a larger window");
}

// AC-12

#[gpui_kit::test]
fn ac12_first_middle_and_last_line_of_a_selection(cx: &mut TestAppContext) {
    let mut pane = Pane::lines(
        &[
            "alpha beta gamma",
            "second line here",
            "",
            "third line",
            "after",
        ],
        cx,
    );
    pane.drag(pane.at(0, 6.4), pane.at(3, 5.4));
    pane.assert_selected(Some(((0, 6), (3, 5))), "after the drag");
    let (left, right) = pane.text_bounds();
    pane.assert_color(0, Some((pane.x(6.0), right)), "the first line");
    pane.assert_color(1, Some((left, right)), "a middle line");
    pane.assert_color(2, Some((left, right)), "an empty middle line");
    pane.assert_color(3, Some((left, pane.x(5.0))), "the last line");
    pane.assert_color(4, None, "a line after the selection");
}

#[gpui_kit::test]
fn ac12_within_one_line_and_around_wide_characters(cx: &mut TestAppContext) {
    let mut pane = Pane::lines(&["a\tb要ce\u{301}f", "next"], cx);
    pane.drag(pane.at(0, 3.0), pane.at(0, 10.2));
    pane.assert_color(0, Some((pane.x(1.0), pane.x(11.0))), "a tab to a 要");
    pane.assert_color(1, None, "the next line");

    pane.drag(pane.at(0, 9.8), pane.at(0, 12.7));
    pane.assert_color(0, Some((pane.x(9.0), pane.x(13.0))), "a 要 to an accent");

    pane.drag(pane.at(0, 1.4), pane.at(0, 40.0));
    pane.assert_color(
        0,
        Some((pane.x(1.0), pane.x(14.0))),
        "to the end of the line",
    );
}

#[gpui_kit::test]
fn ac12_an_empty_line_at_either_end(cx: &mut TestAppContext) {
    let mut pane = Pane::lines(&["abc", "", "def"], cx);
    let (_, right) = pane.text_bounds();
    pane.drag(pane.at(1, 3.0), pane.at(2, 1.6));
    pane.assert_color(1, Some((pane.x(0.0), right)), "an empty first line");
    pane.assert_color(2, Some((pane.x(0.0), pane.x(2.0))), "the last line");
    pane.assert_color(0, None, "the line before");
}

#[gpui_kit::test]
fn ac12_whole_lines_go_to_the_right_edge(cx: &mut TestAppContext) {
    let mut pane = Pane::lines(&["abc", "", "def", "the last line"], cx);
    let (left, right) = pane.text_bounds();
    pane.click(pane.at(2, 1.5), 3);
    pane.assert_color(2, Some((left, right)), "a triple-click");
    for line in [0, 1, 3] {
        pane.assert_color(line, None, "a triple-click");
    }

    pane.press("secondary-a");
    for line in 0..4 {
        pane.assert_color(line, Some((left, right)), "Cmd-A");
    }
}

#[gpui_kit::test]
fn ac12_scrolled_sideways_so_that_the_start_or_the_end_is_out_of_sight(cx: &mut TestAppContext) {
    let mut pane = Pane::owned(long_lines(10, 300), cx);
    pane.click(pane.at(0, 10.4), 1);
    pane.scroll_to_column(100, 3.0);
    pane.shift_click(pane.at(2, 150.4));
    pane.assert_selected(Some(((0, 10), (2, 150))), "after the shift-click");

    let (left, right) = pane.text_bounds();
    pane.assert_color(0, Some((left, right)), "the start out of sight");
    pane.assert_color(1, Some((left, right)), "a middle line");
    pane.assert_color(2, Some((left, pane.x(150.0))), "the end in sight");
    pane.assert_color(3, None, "a line after the selection");

    pane.scroll_to_column(0, 0.0);
    pane.assert_color(0, Some((pane.x(10.0), right)), "the start in sight");
    pane.assert_color(2, Some((left, right)), "the end out of sight");
}

// AC-13

#[gpui_kit::test]
fn ac13_cmd_c_copies_the_text_as_it_is_in_the_file(cx: &mut TestAppContext) {
    let dir = temp_dir();
    let path = write_file(&dir, "a.log", b"a\tb\x01c\r\nd\xFFe\n\nlast\r\n");
    let log = FileLog::open(&path).expect("open the test file");
    let mut pane = Pane::new(log, cx);

    pane.press("secondary-a");
    let selected = pane.selected();
    assert_eq!(pane.copy(), "a\tb\x01c\nd\u{FFFD}e\n\nlast");
    assert_eq!(pane.selected(), selected, "the selection did not stay");

    pane.drag(pane.at(0, 0.6), pane.at(1, 1.4));
    assert_eq!(pane.copy(), "\tb\x01c\nd");
    pane.assert_selected(Some(((0, 1), (1, 1))), "after copying");
}

// AC-14

#[gpui_kit::test]
fn ac14_without_a_selection_cmd_c_leaves_the_clipboard(cx: &mut TestAppContext) {
    let mut pane = Pane::lines(&WORDS, cx);
    pane.drag(pane.at(0, 1.4), pane.at(0, 6.6));
    assert_eq!(pane.copy(), "lpha b");
    pane.click(pane.at(1, 2.4), 1);
    assert_eq!(pane.selection(), None);

    pane.set_clipboard(SENTINEL);
    pane.press("secondary-c");
    pane.frames(30);
    assert_eq!(pane.clipboard().as_deref(), Some(SENTINEL));
}

// AC-17

#[gpui_kit::test]
fn ac17_what_is_copied_is_what_was_selected_at_cmd_c(cx: &mut TestAppContext) {
    let mut pane = Pane::lines(&WORDS, cx);
    pane.drag(pane.at(0, 1.4), pane.at(1, 2.6));
    pane.set_clipboard(SENTINEL);
    pane.press("secondary-c");
    pane.drag(pane.at(2, 0.4), pane.at(2, 5.6));
    pane.wait_until("Cmd-C to fill the clipboard", |pane| {
        pane.clipboard().as_deref() != Some(SENTINEL)
    });
    pane.frames(30);
    assert_eq!(
        pane.clipboard().as_deref(),
        Some("lpha beta gamma delta\none")
    );
}

#[gpui_kit::test]
fn ac17_only_the_later_of_two_cmd_c_counts(cx: &mut TestAppContext) {
    let mut pane = Pane::new(SyntheticLog::new(100_000), cx);
    pane.set_clipboard(SENTINEL);
    pane.press("secondary-a");
    pane.press("secondary-c");
    pane.drag(pane.at(1, 0.4), pane.at(1, 10.6));
    pane.press("secondary-c");
    let expected = SyntheticLog::new(100_000).line(1).unwrap()[..11].to_string();
    pane.wait_until("the later Cmd-C to fill the clipboard", |pane| {
        pane.clipboard().as_deref() == Some(expected.as_str())
    });
    pane.frames(60);
    thread::sleep(Duration::from_millis(200));
    pane.frames(60);
    assert_eq!(pane.clipboard(), Some(expected));
}

/// A window with nothing but a text field.
struct Field {
    input: Entity<InputState>,
}

impl Render for Field {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div().size_full().child(Input::new(&self.input))
    }
}

/// Copies all of a log, then presses `keys` in a field with the text `typed`
/// before that is done. Returns what the clipboard has once it is done.
fn copy_then_press_in_a_field(keys: &[&str], cx: &mut TestAppContext) -> Option<String> {
    let log = SyntheticLog::new(100_000);
    let mut pane = Pane::new(log, cx);
    pane.set_clipboard(SENTINEL);
    let field = pane.cx.open_window(size(px(300.), px(100.)), |window, cx| {
        let input = cx.new(|cx| InputState::new(window, cx));
        input.update(cx, |input, cx| {
            input.set_value("typed", window, cx);
            input.focus(window, cx);
        });
        let host = cx.new(|_| Field { input });
        Root::new(host, window, cx)
    });
    pane.press("secondary-a");
    pane.press("secondary-c");
    for key in keys {
        pane.cx
            .update_window(field.into(), |_, window, cx| {
                window.render_frame(cx);
                window.press(key, cx);
            })
            .expect("the window with the field is open");
    }
    // Copying holds the lines it reads until it is done or gives up.
    let copied = Rc::downgrade(&pane.source);
    pane.set_source(SyntheticLog::new(1));
    pane.wait_until("copying to end", |_| copied.strong_count() == 0);
    pane.clipboard()
}

#[gpui_kit::test]
fn ac17_a_later_copy_in_a_text_field_counts(cx: &mut TestAppContext) {
    let clipboard = copy_then_press_in_a_field(&["secondary-a", "secondary-c"], cx);
    assert_eq!(clipboard.map(|text| text.len()), Some("typed".len()));
}

#[gpui_kit::test]
fn ac17_a_later_cut_in_a_text_field_counts(cx: &mut TestAppContext) {
    let clipboard = copy_then_press_in_a_field(&["secondary-a", "secondary-x"], cx);
    assert_eq!(clipboard.map(|text| text.len()), Some("typed".len()));
}

/// It copies nothing, so the one before is still the last.
#[gpui_kit::test]
fn ac17_cmd_c_in_a_text_field_with_nothing_selected_does_not_count(cx: &mut TestAppContext) {
    let clipboard = copy_then_press_in_a_field(&["secondary-c"], cx).expect("a text");
    assert!(clipboard.len() > 1_000_000, "{} bytes", clipboard.len());
}

// AC-19

/// A line of more than 10 MB: `000000000:000000001:…`, then `|END`.
fn ten_mb_line() -> String {
    let mut line = String::with_capacity(10_000_016);
    let mut index = 0;
    while line.len() < 10_000_000 {
        write!(line, "{index:09}:").unwrap();
        index += 1;
    }
    line.push_str("|END");
    line
}

#[gpui_kit::test]
fn ac19_in_the_middle_of_a_line_of_10_mb(cx: &mut TestAppContext) {
    let long = ten_mb_line();
    let dir = temp_dir();
    let path = write_file(
        &dir,
        "long.log",
        format!("first\n{long}\nlast\n").as_bytes(),
    );
    let log = FileLog::open(&path).expect("open the test file");
    let mut pane = Pane::new(log, cx);
    let middle = long.len() / 2 / 10 * 10;
    pane.scroll_to_column(middle as u64 - 20, 0.0);

    let m = middle as f64;
    pane.drag(pane.at(1, m + 3.4), pane.at(1, m + 21.6));
    pane.assert_selected(
        Some(((1, middle as u64 + 3), (1, middle as u64 + 22))),
        "after the drag",
    );
    assert_eq!(pane.copy(), &long[middle + 3..middle + 22]);

    pane.click(pane.at(1, m + 5.5), 2);
    pane.assert_selected(
        Some(((1, middle as u64), (1, middle as u64 + 9))),
        "after the double-click",
    );
    assert_eq!(pane.copy(), &long[middle..middle + 9]);
}

#[gpui_kit::test]
fn ac19_at_the_end_of_a_line_of_10_mb(cx: &mut TestAppContext) {
    let long = ten_mb_line();
    let len = long.len();
    let dir = temp_dir();
    let path = write_file(
        &dir,
        "long.log",
        format!("first\n{long}\nlast\n").as_bytes(),
    );
    let log = FileLog::open(&path).expect("open the test file");
    let mut pane = Pane::new(log, cx);
    pane.press("secondary-right");
    assert!(pane.column().column > 0, "the log is not at the end");

    let end = len as f64;
    pane.click(pane.at(1, end - 1.5), 2);
    pane.assert_selected(
        Some(((1, len as u64 - 3), (1, len as u64))),
        "after the double-click",
    );
    assert_eq!(pane.copy(), "END");

    pane.drag(pane.at(1, end - 12.4), pane.at(1, end - 0.4));
    pane.assert_selected(
        Some(((1, len as u64 - 12), (1, len as u64))),
        "after the drag",
    );
    assert_eq!(pane.copy(), &long[len - 12..]);

    pane.drag(pane.at(1, end - 4.4), pane.in_pane(150.0, end - 10.0));
    pane.assert_selected(Some(((1, len as u64 - 4), (2, 4))), "below the last line");
    assert_eq!(pane.copy(), "|END\nlast");
}

// Through the whole app: AC-11, AC-15, AC-16, AC-17 and AC-18.

/// How long a wait may take, in test time.
const LIMIT: Duration = Duration::from_secs(600);

fn file(path: &Path) -> Options {
    Options {
        start: Start::File(path.to_owned()),
        bench: None,
        session: true,
    }
}

fn generated(lines: u64) -> Options {
    Options {
        start: Start::Generated { lines },
        bench: None,
        session: true,
    }
}

/// One window of the app.
struct Ui {
    cx: TestAppContext,
    window: AnyWindowHandle,
    main: Entity<MainView>,
}

impl Ui {
    async fn start(options: Options, cx: &mut TestAppContext) -> Self {
        cx.update(app::init);
        let opened = cx.update(|cx| app::open(options, cx));
        let (window, main) = opened.await.expect("the window did not open");
        let mut ui = Self {
            cx: cx.clone(),
            window,
            main,
        };
        ui.act(|_, _| {});
        ui
    }

    fn act<R>(&mut self, act: impl FnOnce(&mut Window, &mut App) -> R) -> R {
        self.cx
            .update_window(self.window, |_, window, cx| {
                let result = act(window, cx);
                window.render_frame(cx);
                result
            })
            .expect("the window is open")
    }

    fn read<R>(&mut self, read: impl FnOnce(&mut Window, &mut App) -> R) -> R {
        self.cx
            .update_window(self.window, |_, window, cx| {
                window.render_frame(cx);
                read(window, cx)
            })
            .expect("the window is open")
    }

    fn press(&mut self, key: &str) {
        self.act(|window, cx| window.press(key, cx));
    }

    /// Polls `ready` after each frame until it holds.
    async fn wait(&mut self, mut ready: impl FnMut(&mut Window, &mut App) -> bool) {
        let mut cx = self.cx.clone();
        cx.wait_for(self.window, LIMIT, move |window, cx| {
            window.simulate_next_frame(cx);
            let ready = ready(window, cx);
            if !ready {
                thread::sleep(Duration::from_millis(1));
            }
            ready
        })
        .await;
    }

    async fn wait_for_status(&mut self, left: &str) {
        let left = left.to_string();
        self.wait(move |window, _| status_text(window, STATUS_LEFT) == left)
            .await;
    }

    async fn wait_until_indexed(&mut self, lines: &str, path: &Path) {
        let left = lines.to_string();
        let right = status::size(fs::metadata(path).unwrap().len());
        self.wait(move |window, _| {
            status_text(window, STATUS_LEFT) == left && status_text(window, STATUS_RIGHT) == right
        })
        .await;
    }

    fn dialog_pending(&mut self) -> bool {
        if !self.cx.did_prompt_for_paths() {
            self.cx.run_until_parked();
        }
        self.cx.did_prompt_for_paths()
    }

    /// Shows the file dialog with Cmd-Shift-O and answers it with `path`, or
    /// cancels it.
    fn choose(&mut self, path: Option<&Path>) {
        self.press("secondary-shift-o");
        assert!(self.dialog_pending(), "no file dialog was shown");
        let path = path.map(Path::to_path_buf);
        self.cx
            .simulate_path_prompt_response(|_| path.map(|path| vec![path]));
        self.cx.run_until_parked();
        self.act(|_, _| {});
    }

    fn alert(&mut self) -> Option<(String, String)> {
        self.read(|window, _| alert(window))
    }

    async fn wait_for_alert(&mut self) -> (String, String) {
        self.wait(|window, _| alert(window).is_some()).await;
        self.alert().unwrap()
    }

    fn log(&mut self) -> Option<Entity<LogView>> {
        let main = self.main.clone();
        self.cx.read(|cx| main.read(cx).log_view().cloned())
    }

    fn selection(&mut self) -> Option<Range<TextPosition>> {
        let log = self.log().expect("a log is open");
        self.read(|_, cx| log.read(cx).selection())
    }

    fn set_clipboard(&mut self, text: &str) {
        self.cx
            .write_to_clipboard(ClipboardItem::new_string(text.to_string()));
    }

    fn clipboard(&self) -> Option<String> {
        self.cx.read_from_clipboard().and_then(|item| item.text())
    }

    async fn wait_for_clipboard_change(&mut self) -> String {
        self.wait(|_, cx| {
            cx.read_from_clipboard()
                .and_then(|item| item.text())
                .as_deref()
                != Some(SENTINEL)
        })
        .await;
        self.clipboard().expect("text on the clipboard")
    }

    /// Lets the app run for `frames` frames.
    async fn idle(&mut self, frames: usize) {
        let mut count = 0;
        self.wait(move |_, _| {
            count += 1;
            count > frames
        })
        .await;
    }
}

/// The texts drawn inside the element `id`, joined.
fn status_text(window: &Window, id: &'static str) -> String {
    let id = ElementId::from(id);
    texts(window)
        .iter()
        .filter(|text| text.path().contains(&id))
        .map(|text| text.text())
        .collect()
}

/// Title and text of the dialog.
fn alert(window: &Window) -> Option<(String, String)> {
    window
        .find_all_by_role(Role::AlertDialog)
        .into_iter()
        .find(|dialog| dialog.label().is_some())
        .map(|dialog| {
            (
                dialog.label().unwrap_or_default().to_string(),
                dialog.description().unwrap_or_default().to_string(),
            )
        })
}

/// The action of the item `item` in the menu `menu`.
fn menu_item(menu: &str, item: &str, cx: &mut App) -> Box<dyn Action> {
    let menus = cx.get_menus().expect("the app has menus");
    let found = menus
        .iter()
        .find(|found| found.name.as_ref() == menu)
        .unwrap_or_else(|| panic!("no menu {menu}"));
    found
        .items
        .iter()
        .find_map(|found| match found {
            OwnedMenuItem::Action { name, action, .. } if name == item => {
                Some(action.boxed_clone())
            }
            _ => None,
        })
        .unwrap_or_else(|| panic!("no item {item} in the menu {menu}"))
}

/// The text of lines `prefix 0` to `prefix {count - 1}` joined by `\n`.
fn numbered_text(prefix: &str, count: u64) -> String {
    (0..count)
        .map(|index| format!("{prefix} {index}"))
        .collect::<Vec<_>>()
        .join("\n")
}

#[gpui_kit::test]
async fn ac11_cancelling_the_file_dialog_does_not_change_the_selection(cx: &mut TestAppContext) {
    let mut ui = Ui::start(generated(1_000), cx).await;
    ui.wait_for_status("1,000 lines").await;
    ui.press("secondary-a");
    let selection = ui.selection();
    assert!(selection.is_some(), "Cmd-A selected nothing");
    ui.choose(None);
    assert_eq!(ui.selection(), selection);
}

#[gpui_kit::test]
async fn ac11_a_file_that_cannot_be_opened_does_not_change_the_selection(cx: &mut TestAppContext) {
    let dir = temp_dir();
    let missing = dir.path().join("missing.log");
    let mut ui = Ui::start(generated(1_000), cx).await;
    ui.wait_for_status("1,000 lines").await;
    ui.press("secondary-a");
    let selection = ui.selection();
    assert!(selection.is_some(), "Cmd-A selected nothing");
    ui.choose(Some(&missing));
    ui.wait_for_alert().await;
    assert_eq!(ui.selection(), selection, "while the error is shown");
    ui.press("escape");
    ui.wait(|window, _| alert(window).is_none()).await;
    assert_eq!(ui.selection(), selection, "after the error was closed");
}

#[gpui_kit::test]
async fn ac11_a_newly_opened_file_starts_without_a_selection(cx: &mut TestAppContext) {
    let dir = temp_dir();
    let first = write_file(&dir, "first.log", &numbered("first", 50));
    let second = write_file(&dir, "second.log", &numbered("second", 60));
    let mut ui = Ui::start(file(&first), cx).await;
    ui.wait_until_indexed("50 lines", &first).await;
    ui.press("secondary-a");
    assert!(ui.selection().is_some(), "Cmd-A selected nothing");
    ui.choose(Some(&second));
    ui.wait_until_indexed("60 lines", &second).await;
    assert_eq!(ui.selection(), None);
}

#[gpui_kit::test]
async fn ac15_a_selection_larger_than_100_mb_is_not_copied(cx: &mut TestAppContext) {
    let mut ui = Ui::start(generated(2_000_000), cx).await;
    ui.wait_for_status("2,000,000 lines").await;
    ui.set_clipboard(SENTINEL);
    ui.press("secondary-a");
    ui.press("secondary-c");
    let (title, text) = ui.wait_for_alert().await;
    assert_eq!(title, "Cannot copy");
    assert_eq!(text, "The selection is larger than 100 MB.");
    ui.idle(30).await;
    assert_eq!(ui.clipboard().as_deref(), Some(SENTINEL));
}

/// gpui tells the name of the display. X11 takes a text of 16 MiB at most.
#[test]
fn ac15_on_x11_a_selection_larger_than_16_mb_is_not_copied() {
    assert_eq!(log_view::copy_limit("X11"), 16_000_000);
    // The last is macOS, and a window of a test.
    for display in ["Wayland", ""] {
        assert_eq!(log_view::copy_limit(display), 100_000_000, "{display:?}");
    }
}

#[gpui_kit::test]
async fn ac16_lines_that_can_no_longer_be_read_are_not_copied(cx: &mut TestAppContext) {
    // 600,000 lines of 12 bytes: more than the 4 MiB read at a time, so the
    // lines after the first screen are read only when copying.
    let bytes: Vec<u8> = (0..600_000)
        .flat_map(|index| format!("line {index:06}\n").into_bytes())
        .collect();
    let dir = temp_dir();
    let path = write_file(&dir, "cut.log", &bytes);
    let mut ui = Ui::start(file(&path), cx).await;
    ui.wait_until_indexed("600,000 lines", &path).await;
    OpenOptions::new()
        .write(true)
        .open(&path)
        .expect("open the test file for writing")
        .set_len(1_000_000)
        .expect("cut the test file");

    ui.set_clipboard(SENTINEL);
    ui.press("secondary-a");
    ui.press("secondary-c");
    let (title, text) = ui.wait_for_alert().await;
    assert_eq!(title, "Cannot copy");
    assert_eq!(text, "Some of the lines can no longer be read.");
    ui.idle(30).await;
    assert_eq!(ui.clipboard().as_deref(), Some(SENTINEL));
}

#[gpui_kit::test]
async fn ac15_ac17_a_copy_that_fails_after_another_file_was_opened(cx: &mut TestAppContext) {
    let dir = temp_dir();
    let second = write_file(&dir, "second.log", &numbered("second", 10));
    // More than 100 MB: copying takes many slices before it fails.
    let mut ui = Ui::start(generated(2_000_000), cx).await;
    ui.wait_for_status("2,000,000 lines").await;

    // Whether copying failed while the generated log was still on screen,
    // once it has failed. Neither of these keeps that log alive.
    let first = ui.log().expect("a log is open");
    let first_id = first.entity_id();
    let first_alive = first.downgrade();
    let failed_on_screen = Rc::new(Cell::new(None));
    let _watch = cx.update(|cx| {
        let main = ui.main.clone();
        let failed_on_screen = failed_on_screen.clone();
        cx.subscribe(&first, move |_, _: &CopyError, cx| {
            let shown = main.read(cx).log_view().map(Entity::entity_id);
            failed_on_screen.set(Some(shown == Some(first_id)));
        })
    });
    drop(first);

    ui.set_clipboard(SENTINEL);
    ui.press("secondary-a");
    ui.press("secondary-c");
    // Nothing has run since Cmd-C: copying has only just started.
    ui.choose(Some(&second));
    ui.wait_until_indexed("10 lines", &second).await;
    // The generated log is kept only for as long as it is being copied.
    ui.wait(move |_, _| first_alive.upgrade().is_none()).await;

    assert_ne!(
        failed_on_screen.get(),
        Some(true),
        "copying failed before the other file was opened, so this proves nothing"
    );
    assert_eq!(
        ui.alert(),
        Some((
            "Cannot copy".to_string(),
            "The selection is larger than 100 MB.".to_string()
        )),
        "the dialog after copying failed"
    );
    ui.idle(30).await;
    assert_eq!(ui.clipboard().as_deref(), Some(SENTINEL));
}

#[gpui_kit::test]
async fn ac17_opening_another_file_after_cmd_c(cx: &mut TestAppContext) {
    let dir = temp_dir();
    let first = write_file(&dir, "first.log", &numbered("first", 20_000));
    let second = write_file(&dir, "second.log", &numbered("second", 10));
    let mut ui = Ui::start(file(&first), cx).await;
    ui.wait_until_indexed("20,000 lines", &first).await;
    ui.set_clipboard(SENTINEL);
    ui.press("secondary-a");
    ui.press("secondary-c");
    ui.choose(Some(&second));
    ui.wait_until_indexed("10 lines", &second).await;
    let copied = ui.wait_for_clipboard_change().await;
    assert!(
        copied == numbered_text("first", 20_000),
        "the clipboard holds {} bytes that start with {:?}",
        copied.len(),
        copied.chars().take(40).collect::<String>()
    );
}

#[gpui_kit::test]
async fn ac18_the_menu_edit_has_copy_and_select_all(cx: &mut TestAppContext) {
    let mut ui = Ui::start(generated(50), cx).await;
    ui.wait_for_status("50 lines").await;
    let select_all = cx.update(|cx| menu_item("Edit", "Select All", cx));
    let copy = cx.update(|cx| menu_item("Edit", "Copy", cx));

    ui.act(|window, cx| window.dispatch_action(select_all, cx));
    let log = SyntheticLog::new(50);
    let last = log.line(49).unwrap();
    let selection = ui.selection().expect("Select All selected nothing");
    assert_eq!(selection.start, TextPosition { line: 0, column: 0 });
    assert_eq!(selection.end.line, 49);
    assert!(
        selection.end.column >= last.len() as u64,
        "the last line is not selected as a whole"
    );

    ui.set_clipboard(SENTINEL);
    ui.act(|window, cx| window.dispatch_action(copy, cx));
    let copied = ui.wait_for_clipboard_change().await;
    let expected: Vec<String> = (0..50).map(|line| log.line(line).unwrap()).collect();
    assert_eq!(copied, expected.join("\n"));
}
