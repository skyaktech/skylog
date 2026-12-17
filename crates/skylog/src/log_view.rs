//! The log pane: draws the visible part of the visible lines, scrolls both
//! ways with wheel, keys and scrollbars. Uses gpui only, no component library,
//! and knows nothing about where lines come from.

use std::{
    rc::Rc,
    time::{Duration, Instant},
};

use gpui_kit::{
    App, Bounds, ContentMask, Context, DispatchPhase, Element, ElementId, Entity, FocusHandle,
    Focusable, Font, GlobalElementId, Hitbox, HitboxBehavior, Hsla, InspectorElementId,
    IntoElement, KeyBinding, LayoutId, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent,
    Pixels, Point, Render, ScrollEvent, ShapedLine, SharedString, Style, TestSupportExt as _,
    TextAlign, TextRun, Window, actions, div, fill, point, prelude::*, px, relative, size,
};
use skylog_core::{
    columns,
    scroll::{ColumnPosition, ScrollPosition, Viewport},
    source::{LinePart, LineSource},
};

actions!(
    log_view,
    [
        LineUp,
        LineDown,
        PageUp,
        PageDown,
        GoToStart,
        GoToEnd,
        ColumnsLeft,
        ColumnsRight,
        PageLeft,
        PageRight,
        GoToLeftEnd,
        GoToRightEnd
    ]
);

/// The element id of the pane.
pub const ID: &str = "log-view";
const KEY_CONTEXT: &str = "LogView";

const GUTTER_PADDING: Pixels = px(10.);
const SCROLLBAR_WIDTH: Pixels = px(12.);
const MIN_THUMB_HEIGHT: Pixels = px(24.);
/// Columns that Left and Right move.
const ARROW_COLUMNS: i64 = 10;
/// How far a character may be from its column and still share a piece with
/// the characters around it.
const ALIGNED: f32 = 0.1;

/// Registers the pane's keys. Call once at startup.
pub fn bind_keys(cx: &mut App) {
    let context = Some(KEY_CONTEXT);
    cx.bind_keys([
        KeyBinding::new("up", LineUp, context),
        KeyBinding::new("down", LineDown, context),
        KeyBinding::new("pageup", PageUp, context),
        KeyBinding::new("pagedown", PageDown, context),
        KeyBinding::new("home", GoToStart, context),
        KeyBinding::new("end", GoToEnd, context),
        KeyBinding::new("cmd-up", GoToStart, context),
        KeyBinding::new("cmd-down", GoToEnd, context),
        KeyBinding::new("left", ColumnsLeft, context),
        KeyBinding::new("right", ColumnsRight, context),
        KeyBinding::new("alt-left", PageLeft, context),
        KeyBinding::new("alt-right", PageRight, context),
        KeyBinding::new("cmd-left", GoToLeftEnd, context),
        KeyBinding::new("cmd-right", GoToRightEnd, context),
    ]);
}

#[derive(Clone, Debug)]
pub struct LogStyle {
    /// Must be monospaced.
    pub font: Font,
    pub font_size: Pixels,
    pub line_height: Pixels,
    pub background: Hsla,
    pub text: Hsla,
    pub line_number: Hsla,
    pub thumb: Hsla,
}

pub struct LogView {
    source: Rc<dyn LineSource>,
    style: LogStyle,
    position: ScrollPosition,
    viewport: Viewport,
    column: ColumnPosition,
    focus_handle: FocusHandle,
    /// While a thumb is dragged: which, and how far from its top or left edge
    /// it was grabbed.
    grabbed: Option<Grab>,
    /// What the last frame tells about moving sideways.
    sideways: Sideways,
    frame: Option<Rc<Frame>>,
    draw_time: Duration,
}

#[derive(Clone, Copy, Debug)]
enum Grab {
    Right(Pixels),
    Bottom(BottomGrab),
}

/// The thumb at the bottom, held.
#[derive(Clone, Copy, Debug)]
struct BottomGrab {
    /// How far from its left edge it is held.
    at: Pixels,
    /// Its left edge when it was pressed.
    left: Pixels,
    /// Where the log was when it was pressed.
    column: ColumnPosition,
}

/// The text of the last frame, in pixels.
#[derive(Clone, Copy, Debug, Default)]
struct Sideways {
    /// `W`, the width of a column.
    column_width: f64,
    /// The width of the text.
    width: f64,
    /// Columns of the longest visible line.
    longest: u64,
}

/// What one frame shows. Painting and mouse handling both read it, so a click
/// always lands on what is on screen.
pub struct Frame {
    /// The rows, their numbers and the scrollbar on the right. The scrollbar
    /// at the bottom is below it.
    pub bounds: Bounds<Pixels>,
    pub rows: Vec<Row>,
    /// Where log text may appear: between line numbers and scrollbar.
    pub text: Bounds<Pixels>,
    pub track: Bounds<Pixels>,
    /// `None` when the whole log fits.
    pub thumb: Option<Bounds<Pixels>>,
    /// `W`: the advance of `0`. Every column is this wide.
    pub column_width: Pixels,
    pub bottom_track: Bounds<Pixels>,
    /// `None` when every visible line fits and the log is at column 0.
    pub bottom_thumb: Option<Bounds<Pixels>>,
}

pub struct Row {
    /// Counted from 0. On screen it is one more.
    pub line: u64,
    /// Top edge in window coordinates. Above the pane for a partly hidden line.
    pub top: Pixels,
    pub number: ShapedLine,
    /// From left to right, together the visible part of the line.
    pub text: Vec<Piece>,
}

/// Characters shaped together.
pub struct Piece {
    /// The column of its first character.
    pub column: u64,
    /// Its left edge in window coordinates.
    pub left: Pixels,
    pub text: ShapedLine,
}

impl LogView {
    pub fn new(source: Rc<dyn LineSource>, style: LogStyle, cx: &mut Context<Self>) -> Self {
        let viewport = Viewport {
            line_count: source.line_count(),
            line_height: style.line_height.into(),
            height: 0.,
        };
        Self {
            source,
            style,
            position: ScrollPosition::TOP,
            viewport,
            column: ColumnPosition::default(),
            focus_handle: cx.focus_handle(),
            grabbed: None,
            sideways: Sideways::default(),
            frame: None,
            draw_time: Duration::ZERO,
        }
    }

    pub fn position(&self) -> ScrollPosition {
        self.position
    }

    pub fn viewport(&self) -> Viewport {
        self.viewport
    }

    /// The last frame drawn.
    pub fn frame(&self) -> Option<&Frame> {
        self.frame.as_deref()
    }

    /// How long the last frame took to lay out and paint, on the CPU.
    pub fn draw_time(&self) -> Duration {
        self.draw_time
    }

    /// Shows other lines at the same position, or at the nearest one in range.
    pub fn set_source(&mut self, source: Rc<dyn LineSource>, cx: &mut Context<Self>) {
        self.viewport.line_count = source.line_count();
        self.source = source;
        self.position = self.viewport.clamp(self.position);
        cx.notify();
    }

    /// Scrolls to a position, or to the nearest one in range.
    pub fn scroll_to(&mut self, position: ScrollPosition, cx: &mut Context<Self>) {
        let position = self.viewport.clamp(position);
        if position != self.position {
            self.position = position;
            cx.notify();
        }
    }

    /// Scrolls by a distance. Positive goes toward the end of the log.
    pub fn scroll_by(&mut self, distance: Pixels, cx: &mut Context<Self>) {
        let position = self.viewport.scroll_by(self.position, distance.into());
        self.scroll_to(position, cx);
    }

    fn scroll_by_lines(&mut self, lines: i64, cx: &mut Context<Self>) {
        let position = self.viewport.scroll_by_lines(self.position, lines);
        self.scroll_to(position, cx);
    }

    fn scroll_by_pages(&mut self, pages: i64, cx: &mut Context<Self>) {
        let position = self.viewport.scroll_by_pages(self.position, pages);
        self.scroll_to(position, cx);
    }

    pub fn column_position(&self) -> ColumnPosition {
        self.column
    }

    /// Scrolls sideways to a position. It keeps the limits of AC-9, seen from
    /// the position the log has now: never left of column 0, and right of
    /// where the longest visible line ends only as far as the log is already.
    pub fn scroll_to_column(&mut self, position: ColumnPosition, cx: &mut Context<Self>) {
        let end = self.right_end();
        let position = if !is_right_of(position, end) {
            position
        } else if is_right_of(self.column, end) {
            if is_right_of(position, self.column) {
                self.column
            } else {
                position
            }
        } else {
            end
        };
        self.set_column(position, cx);
    }

    fn set_column(&mut self, position: ColumnPosition, cx: &mut Context<Self>) {
        if position != self.column {
            self.column = position;
            cx.notify();
        }
    }

    /// Where the end of the longest visible line touches the right edge of the
    /// text, or column 0 if the line fits.
    fn right_end(&self) -> ColumnPosition {
        let sideways = self.sideways;
        self.column_at(sideways.longest as f64 * sideways.column_width - sideways.width)
    }

    /// The position `pixels` right of column 0.
    fn column_at(&self, pixels: f64) -> ColumnPosition {
        let width = self.sideways.column_width;
        if !(pixels > 0. && width > 0.) {
            return ColumnPosition::default();
        }
        let column = (pixels / width).floor();
        let offset = (pixels - column * width) as f32;
        // Rounding to `f32` can make the offset a whole column.
        if offset >= width as f32 {
            ColumnPosition {
                column: column as u64 + 1,
                offset: 0.,
            }
        } else {
            ColumnPosition {
                column: column as u64,
                offset: offset.max(0.),
            }
        }
    }

    /// How far a position is right of column 0. An `f64` is exact enough: at
    /// a billion columns it still resolves a millionth of a pixel.
    fn pixels(&self, position: ColumnPosition) -> f64 {
        position.column as f64 * self.sideways.column_width + f64::from(position.offset)
    }

    /// Columns as the lines of a viewport without an end, for moving by a
    /// distance from a position.
    fn columns(&self) -> Option<Viewport> {
        let line_height = self.sideways.column_width as f32;
        (line_height > 0.).then_some(Viewport {
            line_count: u64::MAX,
            line_height,
            height: 0.,
        })
    }

    /// Scrolls sideways by a distance. Positive shows what is further right.
    fn scroll_sideways(&mut self, distance: Pixels, cx: &mut Context<Self>) {
        let Some(columns) = self.columns() else {
            return;
        };
        let moved = columns.scroll_by(as_lines(self.column), distance.into());
        self.scroll_to_column(as_columns(moved), cx);
    }

    fn scroll_by_columns(&mut self, count: i64, cx: &mut Context<Self>) {
        let Some(columns) = self.columns() else {
            return;
        };
        let moved = columns.scroll_by_lines(as_lines(self.column), count);
        self.scroll_to_column(as_columns(moved), cx);
    }

    /// Moves by the whole columns that are visible, less 1, but at least 1.
    fn scroll_by_text_widths(&mut self, count: i64, cx: &mut Context<Self>) {
        let sideways = self.sideways;
        if sideways.column_width <= 0. {
            return;
        }
        let whole = (sideways.width / sideways.column_width).floor() as i64;
        self.scroll_by_columns(count.saturating_mul((whole - 1).max(1)), cx);
    }

    /// Grabs the thumb. A press next to it first centers it on the pointer.
    fn press_scrollbar(&mut self, y: Pixels, cx: &mut Context<Self>) {
        let Some(thumb) = self.frame.as_ref().and_then(|frame| frame.thumb) else {
            return;
        };
        let on_thumb = (thumb.top()..thumb.bottom()).contains(&y);
        self.grabbed = Some(Grab::Right(if on_thumb {
            y - thumb.top()
        } else {
            thumb.size.height / 2.
        }));
        self.drag_scrollbar(y, cx);
    }

    /// Grabs the thumb at the bottom. A press next to it first centers it on
    /// the pointer.
    fn press_bottom_scrollbar(&mut self, x: Pixels, cx: &mut Context<Self>) {
        let Some(frame) = self.frame.clone() else {
            return;
        };
        let Some(thumb) = frame.bottom_thumb else {
            return;
        };
        let at = if (thumb.left()..thumb.right()).contains(&x) {
            x - thumb.left()
        } else if is_right_of(self.column, self.right_end()) {
            let track = frame.bottom_track;
            let bar = BottomBar::new(self.sideways, track);
            px(bar.grab_centered_on(f32::from(x - track.left()).into()) as f32)
        } else {
            // Up to where the longest visible line ends, the thumb keeps its
            // length.
            thumb.size.width / 2.
        };
        self.grabbed = Some(Grab::Bottom(BottomGrab {
            at,
            left: thumb.left(),
            column: self.column,
        }));
        self.drag_bottom_scrollbar(x, cx);
    }

    fn drag(&mut self, at: Point<Pixels>, cx: &mut Context<Self>) {
        match self.grabbed {
            Some(Grab::Right(_)) => self.drag_scrollbar(at.y, cx),
            Some(Grab::Bottom(_)) => self.drag_bottom_scrollbar(at.x, cx),
            None => {}
        }
    }

    /// Moves the log so that the left edge of the thumb is where the pointer
    /// puts it, or as near as it can get. Never further right than where the
    /// longest visible line ends, or than the log was when the thumb was
    /// pressed, so that it can always be dragged back there.
    fn drag_bottom_scrollbar(&mut self, x: Pixels, cx: &mut Context<Self>) {
        let (Some(Grab::Bottom(grab)), Some(frame)) = (self.grabbed, self.frame.clone()) else {
            return;
        };
        let end = self.right_end();
        let limit = if is_right_of(grab.column, end) {
            grab.column
        } else {
            end
        };
        let left = x - grab.at;
        // A press that does not move the thumb must not move the log, and
        // the thumb dragged back to where it was pressed puts it back.
        let position = if left == grab.left {
            grab.column
        } else {
            let track = frame.bottom_track;
            let bar = BottomBar::new(self.sideways, track);
            let start = f64::from(f32::from(left - track.left()));
            let position = bar
                .position_for_start(start)
                .map_or(limit, |pixels| self.column_at(pixels));
            // The log moves the way the thumb did, if at all.
            if (left > grab.left) == is_right_of(grab.column, position) {
                grab.column
            } else {
                position
            }
        };
        let position = if is_right_of(position, limit) {
            limit
        } else {
            position
        };
        self.set_column(position, cx);
    }

    fn drag_scrollbar(&mut self, y: Pixels, cx: &mut Context<Self>) {
        let (Some(Grab::Right(grabbed_at)), Some(frame)) = (self.grabbed, self.frame.clone())
        else {
            return;
        };
        let Some(thumb) = frame.thumb else { return };
        // A press that does not move the thumb must not move the log: one pixel
        // of the track can stand for millions of lines.
        let top = y - grabbed_at;
        if top == thumb.top() {
            return;
        }
        let position = self.viewport.position_for_thumb(
            (top - frame.track.top()).into(),
            thumb.size.height.into(),
            frame.track.size.height.into(),
        );
        self.scroll_to(position, cx);
    }

    fn release_scrollbar(&mut self) {
        self.grabbed = None;
    }

    /// Fits the scroll position to `bounds` and shapes the visible part of
    /// the visible lines.
    fn lay_out(&mut self, bounds: Bounds<Pixels>, window: &mut Window) -> Rc<Frame> {
        // The scrollbar at the bottom is always there, so that rows never jump.
        let pane = Bounds::new(
            bounds.origin,
            size(
                bounds.size.width,
                (bounds.size.height - SCROLLBAR_WIDTH).max(px(0.)),
            ),
        );
        self.viewport.line_count = self.source.line_count();
        self.viewport.height = pane.size.height.into();
        self.position = self.viewport.clamp(self.position);

        let style = &self.style;
        let text_system = window.text_system();
        let shape = |text: String, color: Hsla| {
            let run = TextRun {
                len: text.len(),
                font: style.font.clone(),
                color,
                ..Default::default()
            };
            text_system.shape_line(SharedString::from(text), style.font_size, &[run], None)
        };

        // As wide as the last line number, so that text does not shift sideways.
        let last_number = self.viewport.line_count.max(1).to_string();
        let gutter_width = shape(last_number, style.line_number).width();
        let column_width = shape("0".to_string(), style.text).width();

        let track = Bounds::new(
            point(pane.right() - SCROLLBAR_WIDTH, pane.top()),
            size(SCROLLBAR_WIDTH, pane.size.height),
        );
        let text_left = pane.left() + gutter_width + GUTTER_PADDING * 2.;
        let text = Bounds::from_corners(
            point(text_left, pane.top()),
            point(track.left().max(text_left), pane.bottom()),
        );

        // The columns that are at least partly visible.
        let width = f32::from(column_width);
        let text_width = f32::from(text.size.width);
        let first = self.column;
        let visible = if width > 0. {
            ((first.offset + text_width) / width).ceil() as u64
        } else {
            0
        };
        let columns = first.column..first.column.saturating_add(visible);
        let left_of = |column: u64| {
            let columns = (i128::from(column) - i128::from(first.column)) as f32;
            text.left() + px(columns * width - first.offset)
        };

        let mut top = pane.top() - px(self.position.offset);
        let mut longest = 0;
        let visible_lines = self.viewport.visible_lines(self.position);
        let rows = visible_lines
            .map(|line| {
                let part = self
                    .source
                    .part(line, columns.clone())
                    .unwrap_or_else(|| LinePart {
                        column: columns.start,
                        text: String::new(),
                        line_columns: 0,
                    });
                longest = longest.max(part.line_columns);
                let text = if part.text.is_empty() {
                    Vec::new()
                } else {
                    pieces(part.column, shape(part.text, style.text), width, left_of)
                };
                let row = Row {
                    line,
                    top,
                    number: shape((line + 1).to_string(), style.line_number),
                    text,
                };
                top += style.line_height;
                row
            })
            .collect();

        let thumb = self
            .viewport
            .thumb(
                self.position,
                track.size.height.into(),
                MIN_THUMB_HEIGHT.into(),
            )
            .map(|thumb| {
                Bounds::new(
                    point(track.left(), track.top() + px(thumb.start)),
                    size(track.size.width, px(thumb.length)),
                )
            });

        let bottom_track = Bounds::from_corners(
            point(text.left(), pane.bottom()),
            point(track.left().max(text.left()), bounds.bottom()),
        );
        self.sideways = Sideways {
            column_width: width.into(),
            width: text_width.into(),
            longest,
        };
        let bar = BottomBar::new(self.sideways, bottom_track);
        let bottom_thumb = (bar.ends > bar.width || self.column != ColumnPosition::default())
            .then(|| bar.thumb(self.pixels(self.column)))
            .flatten()
            .map(|(start, length)| {
                Bounds::new(
                    point(bottom_track.left() + px(start as f32), bottom_track.top()),
                    size(px(length as f32), bottom_track.size.height),
                )
            });

        let frame = Rc::new(Frame {
            bounds: pane,
            rows,
            text,
            track,
            thumb,
            column_width,
            bottom_track,
            bottom_thumb,
        });
        self.frame = Some(frame.clone());
        frame
    }
}

/// The scrollbar at the bottom, in pixels from the left end of its track.
///
/// Its thumb shows the visible part of the range from column 0 to where the
/// longest visible line ends, or to the right edge of the text if that is
/// further right. Up to where that line ends, the thumb keeps its length and
/// moves along the track. Further right, the range grows with the position:
/// the thumb stays at the right end of the track and gets shorter.
#[derive(Clone, Copy, Debug)]
struct BottomBar {
    /// The length of the track.
    track: f64,
    /// The width of the text.
    width: f64,
    /// How far right of column 0 the longest visible line ends.
    ends: f64,
}

impl BottomBar {
    fn new(sideways: Sideways, track: Bounds<Pixels>) -> Self {
        Self {
            track: f32::from(track.size.width).into(),
            width: sideways.width,
            ends: sideways.longest as f64 * sideways.column_width,
        }
    }

    /// The length of the thumb when the range ends `range` right of column 0,
    /// as it is drawn.
    fn length(&self, range: f64) -> f64 {
        let length = (self.track * self.width / range)
            .max(f64::from(f32::from(MIN_THUMB_HEIGHT)))
            .min(self.track);
        f64::from(length as f32)
    }

    /// The length of the thumb, and the room it moves in, up to where the
    /// longest visible line ends.
    fn within_line(&self) -> (f64, f64) {
        let length = self.length(self.ends.max(self.width));
        // As the room left by the thumb drawn, in `f32`.
        let room = f64::from(self.track as f32 - length as f32);
        (length, room)
    }

    /// Where the thumb starts and how long it is, for a log `position` pixels
    /// right of column 0.
    fn thumb(&self, position: f64) -> Option<(f64, f64)> {
        let range = self.ends.max(position + self.width);
        if self.track <= 0. || range <= 0. {
            return None;
        }
        let length = self.length(range);
        let room = range - self.width;
        let fraction = if room > 0. {
            (position / room).min(1.)
        } else {
            0.
        };
        Some(((self.track - length) * fraction, length))
    }

    /// How far right of column 0 the log is when the thumb starts at
    /// `start`, or as near to it as the thumb can get. `None` where the
    /// thumb is as short as it gets: there it stands for every position from
    /// some way right of where the longest visible line ends on.
    fn position_for_start(&self, start: f64) -> Option<f64> {
        let line_end = (self.ends - self.width).max(0.);
        let (_, room) = self.within_line();
        if start <= 0. {
            Some(0.)
        } else if start < room {
            Some(line_end * (start / room))
        } else if start < self.track - self.length(f64::INFINITY) {
            // Right of where the line ends, the thumb is `track - start` long.
            Some(line_end.max(self.width * start / (self.track - start)))
        } else {
            None
        }
    }

    /// How far from its left edge a thumb that is centered on `x` is
    /// grabbed, for a log right of where the longest visible line ends. The
    /// thumb is shorter there: it is centered if it can be, else as far right
    /// as it gets.
    fn grab_centered_on(&self, x: f64) -> f64 {
        let (length, _) = self.within_line();
        if x <= self.track - length / 2. {
            return length / 2.;
        }
        let length = (2. * (self.track - x)).max(self.length(f64::INFINITY));
        x - (self.track - length)
    }
}

/// Splits a shaped part of a line, from `first_column` on, into pieces that
/// each keep to the columns: a character that the font does not draw in
/// exactly its columns is put into a piece of its own. `left_of` tells where
/// a column starts.
fn pieces(
    first_column: u64,
    line: ShapedLine,
    column_width: f32,
    left_of: impl Fn(u64) -> Pixels,
) -> Vec<Piece> {
    let text = line.text.clone();
    // Where the glyph of each byte starts, as `x_for_index` tells, but
    // walking the glyphs only once.
    let mut glyphs: Vec<(usize, f32)> = line
        .runs
        .iter()
        .flat_map(|run| run.glyphs.iter())
        .map(|glyph| (glyph.index, f32::from(glyph.position.x)))
        .collect();
    if !glyphs.is_sorted_by_key(|glyph| glyph.0) {
        // Right-to-left text. Where it is drawn is not specified.
        glyphs.sort_by_key(|glyph| glyph.0);
    }
    let line_width = f32::from(line.width());
    let mut next_glyph = 0;
    let mut x_at = |byte: usize| {
        while glyphs.get(next_glyph).is_some_and(|glyph| glyph.0 < byte) {
            next_glyph += 1;
        }
        glyphs.get(next_glyph).map_or(line_width, |glyph| glyph.1)
    };

    let mut pieces = Vec::new();
    let mut cursor = None;
    // Where the piece being built starts: byte, column and x in `line`.
    let mut piece = (0, first_column, x_at(0));
    let mut column = first_column;
    let mut chars = text.char_indices().peekable();
    while let Some((start, c)) = chars.next() {
        // A character with those without a width that follow it.
        let width = columns::width(c);
        let mut end = start + c.len_utf8();
        while let Some(&(at, next)) = chars.peek() {
            if columns::width(next) != 0 {
                break;
            }
            end = at + next.len_utf8();
            chars.next();
        }
        let (x, x_end) = (x_at(start), x_at(end));
        let expected = piece.2 + (column - piece.1) as f32 * column_width;
        let aligned = (x - expected).abs() <= ALIGNED
            && (x_end - expected - width as f32 * column_width).abs() <= ALIGNED;
        if !aligned {
            let cursor = cursor.get_or_insert_with(|| line.cursor());
            if start > piece.0 {
                pieces.push(Piece {
                    column: piece.1,
                    left: left_of(piece.1),
                    text: cursor.take_until(start),
                });
            }
            pieces.push(Piece {
                column,
                left: left_of(column),
                text: cursor.take_until(end),
            });
            piece = (end, column + width, x_end);
        }
        column += width;
    }
    match cursor {
        None => vec![Piece {
            column: first_column,
            left: left_of(first_column),
            text: line,
        }],
        Some(mut cursor) => {
            if piece.0 < text.len() {
                pieces.push(Piece {
                    column: piece.1,
                    left: left_of(piece.1),
                    text: cursor.take_until(text.len()),
                });
            }
            pieces
        }
    }
}

fn is_right_of(position: ColumnPosition, other: ColumnPosition) -> bool {
    (position.column, position.offset) > (other.column, other.offset)
}

fn as_lines(position: ColumnPosition) -> ScrollPosition {
    ScrollPosition {
        line: position.column,
        offset: position.offset,
    }
}

fn as_columns(position: ScrollPosition) -> ColumnPosition {
    ColumnPosition {
        column: position.line,
        offset: position.offset,
    }
}

impl Focusable for LogView {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl Render for LogView {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .id(ID)
            .test_support()
            .track_focus(&self.focus_handle)
            .key_context(KEY_CONTEXT)
            .size_full()
            .on_action(cx.listener(|this, _: &LineUp, _, cx| this.scroll_by_lines(-1, cx)))
            .on_action(cx.listener(|this, _: &LineDown, _, cx| this.scroll_by_lines(1, cx)))
            .on_action(cx.listener(|this, _: &PageUp, _, cx| this.scroll_by_pages(-1, cx)))
            .on_action(cx.listener(|this, _: &PageDown, _, cx| this.scroll_by_pages(1, cx)))
            .on_action(cx.listener(|this, _: &GoToStart, _, cx| {
                this.scroll_to(ScrollPosition::TOP, cx);
            }))
            .on_action(cx.listener(|this, _: &GoToEnd, _, cx| {
                this.scroll_to(this.viewport.end(), cx);
            }))
            .on_action(cx.listener(|this, _: &ColumnsLeft, _, cx| {
                this.scroll_by_columns(-ARROW_COLUMNS, cx);
            }))
            .on_action(cx.listener(|this, _: &ColumnsRight, _, cx| {
                this.scroll_by_columns(ARROW_COLUMNS, cx);
            }))
            .on_action(cx.listener(|this, _: &PageLeft, _, cx| this.scroll_by_text_widths(-1, cx)))
            .on_action(cx.listener(|this, _: &PageRight, _, cx| this.scroll_by_text_widths(1, cx)))
            .on_action(cx.listener(|this, _: &GoToLeftEnd, _, cx| {
                this.set_column(ColumnPosition::default(), cx);
            }))
            .on_action(cx.listener(|this, _: &GoToRightEnd, _, cx| {
                this.set_column(this.right_end(), cx);
            }))
            .child(LogElement { view: cx.entity() })
    }
}

/// Draws a [`LogView`] without creating an element per line.
struct LogElement {
    view: Entity<LogView>,
}

struct Prepainted {
    started: Instant,
    frame: Rc<Frame>,
    pane: Hitbox,
    scrollbar: Hitbox,
    bottom_scrollbar: Hitbox,
}

impl Element for LogElement {
    type RequestLayoutState = ();
    type PrepaintState = Prepainted;

    fn id(&self) -> Option<ElementId> {
        None
    }

    fn source_location(&self) -> Option<&'static std::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, ()) {
        let mut style = Style::default();
        style.size.width = relative(1.).into();
        style.size.height = relative(1.).into();
        (window.request_layout(style, [], cx), ())
    }

    fn prepaint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        _: &mut (),
        window: &mut Window,
        cx: &mut App,
    ) -> Prepainted {
        let started = Instant::now();
        let frame = self.view.update(cx, |view, _| view.lay_out(bounds, window));
        Prepainted {
            started,
            pane: window.insert_hitbox(bounds, HitboxBehavior::Normal),
            scrollbar: window.insert_hitbox(frame.track, HitboxBehavior::Normal),
            bottom_scrollbar: window.insert_hitbox(frame.bottom_track, HitboxBehavior::Normal),
            frame,
        }
    }

    fn paint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        _: &mut (),
        prepainted: &mut Prepainted,
        window: &mut Window,
        cx: &mut App,
    ) {
        let style = self.view.read(cx).style.clone();
        let frame = &prepainted.frame;
        let mask = Some(ContentMask { bounds });
        window.with_content_mask(mask, |window| {
            window.paint_quad(fill(bounds, style.background));
            // Painting fails only if a glyph cannot be rasterized. The rest of
            // the log is still worth showing.
            let mut paint = |line: &ShapedLine, left, top, window: &mut Window| {
                let origin = point(left, top);
                let _ = line.paint(origin, style.line_height, TextAlign::Left, None, window, cx);
            };
            // The rows end above the scrollbar at the bottom, and so do
            // their numbers.
            let numbers_right = frame.text.left() - GUTTER_PADDING;
            let mask = Some(ContentMask {
                bounds: frame.bounds,
            });
            window.with_content_mask(mask, |window| {
                for row in &frame.rows {
                    let left = numbers_right - row.number.width();
                    paint(&row.number, left, row.top, window);
                }
            });
            let mask = Some(ContentMask { bounds: frame.text });
            window.with_content_mask(mask, |window| {
                for row in &frame.rows {
                    for piece in &row.text {
                        paint(&piece.text, piece.left, row.top, window);
                    }
                }
            });
            if let Some(thumb) = frame.thumb {
                let thumb = thumb.inset(px(2.));
                window.paint_quad(fill(thumb, style.thumb).corner_radii(thumb.size.width / 2.));
            }
            if let Some(thumb) = frame.bottom_thumb {
                let thumb = thumb.inset(px(2.));
                window.paint_quad(fill(thumb, style.thumb).corner_radii(thumb.size.height / 2.));
            }
        });
        self.handle_mouse(prepainted, window);
        self.view.update(cx, |view, _| {
            view.draw_time = prepainted.started.elapsed();
        });
    }
}

impl LogElement {
    fn handle_mouse(&self, prepainted: &Prepainted, window: &mut Window) {
        let view = self.view.clone();
        let pane = prepainted.pane.clone();
        window.on_mouse_event(move |event: &ScrollEvent, phase, window, cx| {
            if phase == DispatchPhase::Bubble && pane.should_handle_scroll(window) {
                view.update(cx, |view, cx| {
                    // Along one axis only, so that a trackpad that drifts a
                    // little does not move the log both ways.
                    let delta = event.delta.pixel_delta(view.style.line_height);
                    if delta.x.abs() > delta.y.abs() {
                        view.scroll_sideways(-delta.x, cx);
                    } else {
                        view.scroll_by(-delta.y, cx);
                    }
                });
                cx.stop_propagation();
            }
        });

        let view = self.view.clone();
        let scrollbar = prepainted.scrollbar.clone();
        let bottom_scrollbar = prepainted.bottom_scrollbar.clone();
        window.on_mouse_event(move |event: &MouseDownEvent, phase, window, cx| {
            if phase != DispatchPhase::Bubble || event.button != MouseButton::Left {
                return;
            }
            if scrollbar.is_hovered(window) {
                view.update(cx, |view, cx| view.press_scrollbar(event.position.y, cx));
                cx.stop_propagation();
            } else if bottom_scrollbar.is_hovered(window) {
                view.update(cx, |view, cx| {
                    view.press_bottom_scrollbar(event.position.x, cx);
                });
                cx.stop_propagation();
            }
        });

        // A drag goes on when the pointer leaves the scrollbar, so these two
        // look at no hitbox.
        let view = self.view.clone();
        window.on_mouse_event(move |event: &MouseMoveEvent, phase, _, cx| {
            if phase == DispatchPhase::Capture {
                view.update(cx, |view, cx| {
                    if event.pressed_button == Some(MouseButton::Left) {
                        view.drag(event.position, cx);
                    } else {
                        view.release_scrollbar();
                    }
                });
            }
        });
        let view = self.view.clone();
        window.on_mouse_event(move |event: &MouseUpEvent, phase, _, cx| {
            if phase == DispatchPhase::Capture && event.button == MouseButton::Left {
                view.update(cx, |view, _| view.release_scrollbar());
            }
        });
    }
}
