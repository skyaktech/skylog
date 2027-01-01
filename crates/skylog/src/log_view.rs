//! The log pane: draws the visible part of the visible lines, scrolls both
//! ways with wheel, keys and scrollbars. Uses gpui only, no component library,
//! and knows nothing about where lines come from.

use std::{
    future, mem,
    ops::Range,
    rc::Rc,
    task::Poll,
    time::{Duration, Instant},
};

use gpui_kit::{
    App, Bounds, ClipboardItem, ContentMask, Context, CursorStyle, DispatchPhase, Element,
    ElementId, Entity, EventEmitter, FocusHandle, Focusable, Font, Global, GlobalElementId, Hitbox,
    HitboxBehavior, Hsla, InspectorElementId, IntoElement, KeyBinding, LayoutId, MouseButton,
    MouseDownEvent, MouseMoveEvent, MouseUpEvent, Pixels, Point, Render, ScrollEvent, ShapedLine,
    SharedString, Style, TestSupportExt as _, TextAlign, TextRun, Window, actions, div, fill,
    point, prelude::*, px, relative, size,
};
use skylog_core::{
    columns,
    filter::{Matches, Pattern},
    marks::Marks,
    scroll::{ColumnPosition, ScrollPosition, Viewport},
    selection::{self, COPY_LIMIT, CopyError, Copying, TextPosition},
    source::{LinePart, LineSource},
    ticks::{self, Lines},
};

use crate::{
    app::watched_clipboard_count,
    keys::{copies_in_a_field, system_key},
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
        GoToRightEnd,
        Copy,
        SelectAll
    ]
);

/// The element id of the pane.
pub const ID: &str = "log-view";
/// The key context of the pane.
pub const KEY_CONTEXT: &str = "LogView";

/// How wide the margin at the left edge is, left of the line numbers.
const MARGIN_WIDTH: Pixels = px(16.);
/// How wide and how high the dot of a marked line is.
const MARK_SIZE: Pixels = px(8.);
/// Between the line numbers and the text.
const GUTTER_PADDING: Pixels = px(10.);
/// How wide the strip at the left edge is.
const STRIP_WIDTH: Pixels = px(3.);
const SCROLLBAR_WIDTH: Pixels = px(12.);
const MIN_THUMB_HEIGHT: Pixels = px(24.);
/// How far above or below a tick a press still goes to a line of it.
const TICK_REACH: Pixels = px(3.);
/// Columns that Left and Right move.
const ARROW_COLUMNS: i64 = 10;
/// How far a character may be from its column and still share a piece with
/// the characters around it.
const ALIGNED: f32 = 0.1;
/// How fast the log scrolls by itself while text is selected outside the
/// rows: pixels a second for each pixel the pointer is away, and more the
/// further it is.
const AUTO_SCROLL_SPEED: f32 = 10.;
const AUTO_SCROLL_GROWTH: f32 = 0.1;
/// The longest step of scrolling by itself, for frames that come late.
const AUTO_SCROLL_MAX_STEP: f32 = 0.1;
/// How long copying works at a time before the window gets to draw.
const COPY_SLICE: Duration = Duration::from_millis(4);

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
        system_key("secondary-up", GoToStart, context, cx),
        system_key("secondary-down", GoToEnd, context, cx),
        KeyBinding::new("left", ColumnsLeft, context),
        KeyBinding::new("right", ColumnsRight, context),
        KeyBinding::new("alt-left", PageLeft, context),
        KeyBinding::new("alt-right", PageRight, context),
        system_key("secondary-left", GoToLeftEnd, context, cx),
        system_key("secondary-right", GoToRightEnd, context, cx),
        system_key("secondary-a", SelectAll, context, cx),
        system_key("secondary-c", Copy, context, cx),
    ]);
}

/// The most bytes Cmd-C copies on a display, by the name gpui gives it.
///
/// On X11, gpui sends a copied text in one request, which can have 16 MiB. With
/// a larger one the clipboard gives nothing, and no copy works after it.
pub fn copy_limit(display: &str) -> usize {
    if display == "X11" {
        16_000_000
    } else {
        COPY_LIMIT
    }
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
    /// Behind selected text.
    pub selection: Hsla,
}

pub struct LogView {
    source: Rc<dyn LineSource>,
    style: LogStyle,
    /// What the rules color, under the highlights.
    rules: Rc<RuleColors>,
    /// What to color in every line. Later ones lie over earlier ones.
    highlights: Vec<Highlight>,
    /// The hits to color in every line, over the highlights.
    hits: Option<Hits>,
    strips: Option<Strips>,
    /// The color of the strips, kept while there are none.
    strip_color: Hsla,
    /// The lines that get a dot. `None` if there are none.
    marks: Option<Rc<Marks>>,
    /// The ticks of the last frame, until the lines they stand for change.
    mark_ticks: Option<Placed>,
    pass_ticks: Option<Placed>,
    position: ScrollPosition,
    /// Where [`LogView::show_at`] was to put it, until the next frame. That may
    /// have another height, and reach further down.
    wanted: Option<ScrollPosition>,
    viewport: Viewport,
    column: ColumnPosition,
    focus_handle: FocusHandle,
    /// While a thumb is dragged: which, and how far from its top or left edge
    /// it was grabbed.
    grabbed: Option<Grab>,
    /// What the last frame tells about moving sideways.
    sideways: Sideways,
    frame: Option<Rc<Frame>>,
    /// Where a press finds the log: where the last frame has it, also when
    /// lines came since. Where it is now if it shows other lines since then.
    on_screen: Corner,
    draw_time: Duration,
    /// Since the first click. Kept also while it selects nothing, so that a
    /// shift-click can start at the last click.
    selecting: Option<Selecting>,
    /// While the left button is held after a press on the text or on a line
    /// number.
    selection_drag: Option<SelectionDrag>,
    /// While the log scrolls by itself: when it last did.
    auto_scroll: Option<Instant>,
    /// Whether it stays at its end when its lines or its size change, until
    /// it is scrolled away from there.
    kept_at_end: bool,
    /// How often it was scrolled or its selection changed, other than by
    /// [`LogView::show_at`], [`LogView::put_back`] or by fitting the position
    /// to a new size.
    moves: u64,
    /// How often its position, its sideways position or its selection changed
    /// in a way that `moves` may not count.
    shifts: u64,
}

/// A selection as it is made: from what the first press selected to what
/// the pointer selects now, by characters, words or lines.
#[derive(Clone, Debug)]
pub struct Selecting {
    anchor: Range<TextPosition>,
    head: Range<TextPosition>,
    unit: Unit,
    /// For the hit a search went to: `Hits::version` then.
    hit: Option<u64>,
}

impl Selecting {
    fn new(range: Range<TextPosition>, unit: Unit) -> Self {
        Self {
            anchor: range.clone(),
            head: range,
            unit,
            hit: None,
        }
    }

    /// From the earlier to the later place. Empty if it selects nothing.
    pub fn range(&self) -> Range<TextPosition> {
        self.anchor.start.min(self.head.start)..self.anchor.end.max(self.head.end)
    }

    /// The line it lies in. `None` if it covers more than one.
    pub fn line(&self) -> Option<u64> {
        let range = self.range();
        (range.start.line == range.end.line).then_some(range.start.line)
    }

    /// The same columns in `line`, for one that lies in one line.
    pub fn on_line(&self, line: u64) -> Self {
        let moved = |range: &Range<TextPosition>| {
            TextPosition {
                line,
                ..range.start
            }..TextPosition { line, ..range.end }
        };
        Self {
            anchor: moved(&self.anchor),
            head: moved(&self.head),
            unit: self.unit,
            hit: self.hit,
        }
    }

    /// Whether it is of whole lines, not of characters or words.
    pub fn is_of_lines(&self) -> bool {
        self.unit == Unit::Lines
    }

    /// Whether it is the hit a search went to, as [`LogView::go_to_hit`]
    /// selected it.
    pub fn is_hit(&self) -> bool {
        self.hit.is_some()
    }
}

/// Where a view was and how its selection was made, for
/// [`LogView::put_back`].
#[derive(Clone, Debug)]
pub struct Place {
    position: ScrollPosition,
    /// How high the rows were.
    height: f32,
    selecting: Option<Selecting>,
    moves: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Unit {
    Characters,
    Words,
    Lines,
}

#[derive(Clone, Copy, Debug)]
struct SelectionDrag {
    pointer: Point<Pixels>,
    /// Pressed on the text, not on a line number: the log scrolls sideways
    /// too.
    on_text: bool,
}

/// Which copy came last, in the whole app. Only that one copies. One in a text
/// field counts while a log is being copied.
#[derive(Default)]
struct LatestCopy(u64);

impl Global for LatestCopy {}

/// Something is copied in a text field: a copy from a log that runs gives way.
pub(crate) fn count_copy(cx: &mut App) {
    cx.default_global::<LatestCopy>().0 += 1;
}

/// Takes the last [`count_copy`] back, as nothing was copied. Only in the same
/// dispatch of an action, before anything else can count.
pub(crate) fn uncount_copy(cx: &mut App) {
    cx.default_global::<LatestCopy>().0 -= 1;
}

/// Ticks, and what they were computed for.
struct Placed {
    /// The lines of the pane.
    count: u64,
    shown: Option<Matches>,
    /// The height of the track.
    height: Pixels,
    /// Below the top of the track, from top to bottom.
    ticks: Vec<Range<f32>>,
}

#[derive(Clone, Copy, Debug)]
enum Grab {
    Right(RightGrab),
    Bottom(BottomGrab),
}

/// The thumb at the right, held.
#[derive(Clone, Copy, Debug)]
struct RightGrab {
    /// How far below its top edge it is held.
    at: Pixels,
    /// How high the pointer was when the log last went to it. The log does
    /// not move until the pointer goes up or down from there: lines that came
    /// have made the thumb shorter, and it would jump. `None` for a press that
    /// has yet to move the log.
    still: Option<Pixels>,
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

/// What is at the top left of the text.
#[derive(Clone, Copy, Debug, Default)]
struct Corner {
    position: ScrollPosition,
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

/// A pattern whose matches get a color in every line.
#[derive(Clone, Debug)]
pub struct Highlight {
    pub pattern: Pattern,
    pub color: Hsla,
}

/// What rules color in every line. Of each list, earlier ones win.
#[derive(Clone, Debug, Default)]
pub struct RuleColors {
    /// These color the whole line, behind everything else, if they match in
    /// it.
    pub lines: Vec<Highlight>,
    /// These color what they match, under every other [`Highlight`].
    pub matches: Vec<Highlight>,
}

/// A pattern that is searched. Its matches get a color in every line, over
/// those of every [`Highlight`].
#[derive(Clone, Debug)]
pub struct Hits {
    pub pattern: Pattern,
    /// Tells the pattern apart from the ones before.
    pub version: u64,
    pub color: Hsla,
    /// For the hit that is selected, see [`LogView::go_to_hit`].
    pub current_color: Hsla,
}

/// The lines that get a strip, by their index in the source.
#[derive(Clone)]
pub struct Strips {
    pub lines: Matches,
    pub color: Hsla,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TickKind {
    /// Marked lines. Painted in `Frame::mark_color`.
    Mark,
    /// Lines that pass the chips. Painted in `Frame::strip_color`.
    Pass,
}

/// Where lines are, on the scrollbar at the right.
#[derive(Clone, Debug, PartialEq)]
pub struct Tick {
    pub kind: TickKind,
    /// Inside `Frame::track`.
    pub bounds: Bounds<Pixels>,
}

/// Columns of a row with a color.
#[derive(Clone, Debug, PartialEq)]
pub struct Highlighted {
    pub columns: Range<u64>,
    /// Where the columns are drawn, within the text area.
    pub bounds: Bounds<Pixels>,
    pub color: Hsla,
}

/// What one frame shows. Painting and mouse handling both read it, so a click
/// always lands on what is on screen.
pub struct Frame {
    /// The rows, their numbers and the scrollbar on the right. The scrollbar
    /// at the bottom is below it.
    pub bounds: Bounds<Pixels>,
    pub rows: Vec<Row>,
    /// The margin for marks, at the left edge of the pane.
    pub marks: Bounds<Pixels>,
    /// Where log text may appear: between line numbers and scrollbar.
    pub text: Bounds<Pixels>,
    pub track: Bounds<Pixels>,
    /// `None` when the whole log fits.
    pub thumb: Option<Bounds<Pixels>>,
    /// What the scrollbar at the right shows of marks and of lines that
    /// pass. From top to bottom within a kind.
    pub ticks: Vec<Tick>,
    /// `W`: the advance of `0`. Every column is this wide.
    pub column_width: Pixels,
    pub bottom_track: Bounds<Pixels>,
    /// `None` when every visible line fits and the log is at column 0.
    pub bottom_thumb: Option<Bounds<Pixels>>,
    pub strip_color: Hsla,
    pub mark_color: Hsla,
    /// Whether the selection is a hit with a color of its own, which is
    /// drawn over the color of the selection.
    pub selection_is_hit: bool,
}

pub struct Row {
    /// Counted from 0. On screen it is one more.
    pub line: u64,
    /// Top edge in window coordinates. Above the pane for a partly hidden line.
    pub top: Pixels,
    pub number: ShapedLine,
    /// From left to right, together the visible part of the line.
    pub text: Vec<Piece>,
    /// The color behind the row of a line that a rule with `Whole line`
    /// matches.
    pub tint: Option<Hsla>,
    /// Where the selection color is, within the text area.
    pub selected: Option<Bounds<Pixels>>,
    /// What is colored in this row, without overlaps.
    pub highlights: Vec<Highlighted>,
    /// At the left edge of the pane, if the line has a strip.
    pub strip: Option<Bounds<Pixels>>,
    /// The dot, if the line is marked.
    pub mark: Option<Bounds<Pixels>>,
}

/// Characters shaped together.
pub struct Piece {
    /// The column of its first character.
    pub column: u64,
    /// Where it is painted from, in window coordinates: its left edge, or
    /// left of it where text goes from right to left.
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
            rules: Rc::default(),
            highlights: Vec::new(),
            hits: None,
            strips: None,
            strip_color: Hsla::transparent_black(),
            marks: None,
            mark_ticks: None,
            pass_ticks: None,
            position: ScrollPosition::TOP,
            wanted: None,
            viewport,
            column: ColumnPosition::default(),
            // Tab gives it the keys, too.
            focus_handle: cx.focus_handle().tab_stop(true),
            grabbed: None,
            sideways: Sideways::default(),
            frame: None,
            on_screen: Corner::default(),
            draw_time: Duration::ZERO,
            selecting: None,
            selection_drag: None,
            auto_scroll: None,
            kept_at_end: false,
            moves: 0,
            shifts: 0,
        }
    }

    /// The lines it shows.
    pub fn source(&self) -> &Rc<dyn LineSource> {
        &self.source
    }

    /// How often it was scrolled or its selection changed, other than by
    /// [`LogView::show_at`], by [`LogView::put_back`], by
    /// [`LogView::set_source`] or by fitting the position to a new size.
    pub fn moves(&self) -> u64 {
        self.moves
    }

    /// Changes whenever its position, its sideways position or its selection
    /// does, for whatever reason. A click that selects nothing counts, too.
    pub(crate) fn changes(&self) -> (u64, u64) {
        (self.moves, self.shifts)
    }

    /// Shows other lines at `position`, or the nearest one in range for the
    /// height that the next frame has, with `selecting` as its selection.
    /// Counts as no move. While it is kept at its end, it stays there.
    pub fn show_at(
        &mut self,
        source: Rc<dyn LineSource>,
        position: ScrollPosition,
        selecting: Option<Selecting>,
        cx: &mut Context<Self>,
    ) {
        self.viewport.line_count = source.line_count();
        self.source = source;
        self.wanted = Some(position);
        self.fit(position);
        self.on_screen = self.corner();
        self.replace_selecting(selecting);
        cx.notify();
    }

    /// Shows the lines of another log from the first one and from column 0,
    /// or its end while it is kept there, with nothing selected. Counts as no
    /// move.
    pub fn start_over(&mut self, source: Rc<dyn LineSource>, cx: &mut Context<Self>) {
        self.release();
        self.column = ColumnPosition::default();
        self.show_at(source, ScrollPosition::TOP, None, cx);
    }

    /// Goes to the end and stays there, whatever lines are shown and whatever
    /// its size is, until it is scrolled away from there. That is told by
    /// [`LeftEnd`]. Or leaves it where it is, and keeps it no longer. Counts
    /// as no move.
    pub fn keep_at_end(&mut self, keep: bool, cx: &mut Context<Self>) {
        self.kept_at_end = keep;
        self.wanted = None;
        self.fit(self.position);
        cx.notify();
    }

    /// Goes to the end if it is kept there, or else to `position`, or to the
    /// nearest one in range.
    fn fit(&mut self, position: ScrollPosition) {
        let position = if self.kept_at_end {
            self.viewport.end()
        } else {
            self.viewport.clamp(position)
        };
        if position != self.position {
            self.position = position;
            self.shifts += 1;
        }
    }

    /// Takes another selection, which counts as no move.
    fn replace_selecting(&mut self, selecting: Option<Selecting>) {
        let range = |selecting: &Option<Selecting>| selecting.as_ref().map(Selecting::range);
        if range(&selecting) != range(&self.selecting) {
            self.shifts += 1;
        }
        self.selecting = selecting;
    }

    /// Where it is and how its selection was made.
    pub fn place(&self) -> Place {
        Place {
            position: self.position,
            height: self.viewport.height,
            selecting: self.selecting.clone(),
            moves: self.moves,
        }
    }

    /// Goes back to `place`, where it was with the lines it shows now,
    /// unless it moved since. Tells whether it did. Counts as no move.
    pub fn put_back(&mut self, place: Place, cx: &mut Context<Self>) -> bool {
        if self.moves != place.moves {
            return false;
        }
        // The next frame fits it to the height it has then.
        self.viewport.height = place.height;
        self.wanted = None;
        self.fit(place.position);
        self.on_screen = self.corner();
        self.replace_selecting(place.selecting);
        cx.notify();
        true
    }

    /// How the selection was made, also when it selects nothing since the
    /// last click. `None` before the first click.
    pub fn selecting(&self) -> Option<&Selecting> {
        self.selecting.as_ref()
    }

    /// From the earlier to the later place. `None` if nothing is selected. For
    /// whole lines, the end is at or past the end of the last line.
    pub fn selection(&self) -> Option<Range<TextPosition>> {
        let range = self.selecting.as_ref()?.range();
        (range.start < range.end).then_some(range)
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

    /// The fonts and colors it is drawn with now.
    pub fn style(&self) -> &LogStyle {
        &self.style
    }

    /// Draws with other fonts and colors from the next frame on.
    pub fn set_style(&mut self, style: LogStyle, cx: &mut Context<Self>) {
        self.viewport.line_height = style.line_height.into();
        self.style = style;
        self.fit(self.position);
        cx.notify();
    }

    /// What the rules color in every line. The same `Rc` as before changes
    /// nothing.
    pub fn set_rules(&mut self, rules: Rc<RuleColors>, cx: &mut Context<Self>) {
        if !Rc::ptr_eq(&self.rules, &rules) {
            self.rules = rules;
            cx.notify();
        }
    }

    /// What to color in every line. Later ones lie over earlier ones.
    pub fn set_highlights(&mut self, highlights: Vec<Highlight>, cx: &mut Context<Self>) {
        self.highlights = highlights;
        cx.notify();
    }

    /// The hits to color in every line, or none.
    pub fn set_hits(&mut self, hits: Option<Hits>, cx: &mut Context<Self>) {
        self.hits = hits;
        cx.notify();
    }

    /// The lines that get a strip at the left edge, or none. Strips without
    /// lines only set their color.
    pub fn set_strips(&mut self, strips: Option<Strips>, cx: &mut Context<Self>) {
        if let Some(strips) = &strips {
            self.strip_color = strips.color;
        }
        let strips = strips.filter(|strips| !strips.lines.is_empty());
        let same = match (&self.strips, &strips) {
            (Some(before), Some(strips)) => strips.lines.is_same(&before.lines),
            _ => false,
        };
        if !same {
            self.pass_ticks = None;
        }
        self.strips = strips;
        cx.notify();
    }

    /// The lines that get a dot in the margin, by their number in the whole
    /// log, see [`LineSource::number`].
    pub fn set_marks(&mut self, marks: Option<Rc<Marks>>, cx: &mut Context<Self>) {
        self.marks = marks.filter(|marks| !marks.is_empty());
        self.mark_ticks = None;
        cx.notify();
    }

    /// Selects `line`, counted from 0, as a click on its number does, and
    /// scrolls its middle to the middle of the rows, or as far as scrolling
    /// goes. Does nothing past the last line.
    pub fn go_to_line(&mut self, line: u64, cx: &mut Context<Self>) {
        if line >= self.source.line_count() {
            return;
        }
        self.selecting = Some(Selecting::new(TextPosition::whole_line(line), Unit::Lines));
        self.center(line, cx);
    }

    /// Selects nothing, and scrolls the middle of `line`, counted from 0, to
    /// the middle of the rows, or as far as scrolling goes. Does nothing past
    /// the last line.
    pub fn show_line(&mut self, line: u64, cx: &mut Context<Self>) {
        if line >= self.source.line_count() {
            return;
        }
        self.selecting = None;
        self.center(line, cx);
    }

    /// Selects `columns` of `line`, counted from 0, as a hit of the pattern
    /// of [`LogView::set_hits`]. Scrolls as [`LogView::go_to_line`] unless
    /// the line is completely visible, and sideways unless the columns are.
    /// Does nothing past the last line.
    pub fn go_to_hit(&mut self, line: u64, columns: Range<u64>, cx: &mut Context<Self>) {
        if line >= self.source.line_count() {
            return;
        }
        let at = |column| TextPosition { line, column };
        self.selecting = Some(Selecting {
            hit: Some(self.hits.as_ref().map_or(0, |hits| hits.version)),
            ..Selecting::new(at(columns.start)..at(columns.end), Unit::Characters)
        });
        if self.shows_whole_line(line) {
            self.moves += 1;
        } else {
            self.center(line, cx);
        }
        self.show_columns(columns, cx);
        cx.notify();
    }

    fn shows_whole_line(&self, line: u64) -> bool {
        let Viewport {
            line_height,
            height,
            ..
        } = self.viewport;
        self.is_visible(line) && {
            let top = (line - self.position.line) as f32 * line_height - self.position.offset;
            top >= 0. && top + line_height <= height
        }
    }

    /// Whether `line` is at least partly visible.
    fn is_visible(&self, line: u64) -> bool {
        self.viewport.visible_lines(self.position).contains(&line)
    }

    /// Scrolls sideways to where all of `columns` are visible, or the first
    /// of them if they are wider than the text: to column 0 if that will do.
    /// Not limited by the longest visible line, which is that of the last
    /// frame.
    fn show_columns(&mut self, columns: Range<u64>, cx: &mut Context<Self>) {
        let Sideways {
            column_width,
            width,
            ..
        } = self.sideways;
        let start = columns.start as f64 * column_width;
        let end = columns.end as f64 * column_width;
        let left = self.pixels(self.column);
        if left <= start && end <= left + width {
            return;
        }
        // Some of the columns after them are visible, too.
        let room = (width - (end - start)).max(0.);
        let after = (ARROW_COLUMNS as f64 * column_width).min(room / 2.);
        let left = if end <= width {
            0.
        } else {
            (end + after - width).min(start)
        };
        self.set_column(self.column_at(left), cx);
    }

    /// Where a search from here starts: before the first place for one back,
    /// and after the second for one forward. That is the selection if its
    /// first line is at least partly visible, or else where the last click
    /// selected nothing, or else the start of the top line. For whole lines,
    /// both are the start of the first one.
    pub fn search_place(&self) -> Range<TextPosition> {
        self.chosen_place().unwrap_or_else(|| {
            let top = TextPosition {
                line: self.position.line,
                column: 0,
            };
            top..top
        })
    }

    /// The place of [`LogView::search_place`] if a selection or a click made
    /// it. `None` if it is the start of the top line.
    pub fn chosen_place(&self) -> Option<Range<TextPosition>> {
        let selecting = self.selecting.as_ref()?;
        let range = selecting.range();
        self.is_visible(range.start.line).then(|| {
            let end = if selecting.is_of_lines() {
                range.start
            } else {
                range.end
            };
            range.start..end
        })
    }

    /// The lines of the selection: those of which copying takes a character
    /// or the line ending. If nothing is selected, the line where the last
    /// click selected nothing, if it is at least partly visible.
    pub fn selected_lines(&self) -> Option<Range<u64>> {
        let Range { start, end } = self.selecting.as_ref()?.range();
        let after = if start == end {
            if !self.is_visible(start.line) {
                return None;
            }
            start.line + 1
        } else if end.column == 0 {
            end.line
        } else {
            end.line + 1
        };
        let lines = start.line..after.min(self.source.line_count());
        (!lines.is_empty()).then_some(lines)
    }

    fn center(&mut self, line: u64, cx: &mut Context<Self>) {
        self.moves += 1;
        let viewport = self.viewport;
        let top = ScrollPosition { line, offset: 0. };
        let position = viewport.scroll_by(top, (viewport.line_height - viewport.height) / 2.);
        self.scroll_to(position, cx);
        cx.notify();
    }

    /// How long the last frame took to lay out and paint, on the CPU.
    pub fn draw_time(&self) -> Duration {
        self.draw_time
    }

    /// Shows other lines at the same position, or at the nearest one in range.
    pub fn set_source(&mut self, source: Rc<dyn LineSource>, cx: &mut Context<Self>) {
        self.viewport.line_count = source.line_count();
        self.source = source;
        self.fit(self.position);
        cx.notify();
    }

    /// Scrolls to a position, or to the nearest one in range.
    pub fn scroll_to(&mut self, position: ScrollPosition, cx: &mut Context<Self>) {
        self.wanted = None;
        let position = self.viewport.clamp(position);
        if position != self.position {
            self.position = position;
            self.moves += 1;
            // It was at the end, so this is somewhere else.
            if mem::take(&mut self.kept_at_end) {
                cx.emit(LeftEnd);
            }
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
            self.shifts += 1;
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

    /// Grabs the thumb. A press next to it first goes to the line of the tick
    /// there, or else centers the thumb on the pointer.
    fn press_scrollbar(&mut self, pointer: Point<Pixels>, cx: &mut Context<Self>) {
        let Some(frame) = self.frame.clone() else {
            return;
        };
        let Some(thumb) = frame.thumb else { return };
        let y = pointer.y;
        let on_thumb = (thumb.top()..thumb.bottom()).contains(&y);
        if !on_thumb && let Some(line) = self.tick_line_at(&frame, pointer) {
            self.center(line, cx);
            let top = self.thumb_on(frame.track).map_or(y, |thumb| thumb.top());
            self.grabbed = Some(Grab::Right(RightGrab {
                at: y - top,
                still: Some(y),
            }));
            return;
        }
        self.grabbed = Some(Grab::Right(RightGrab {
            at: if on_thumb {
                y - thumb.top()
            } else {
                thumb.size.height / 2.
            },
            still: None,
        }));
        self.drag_scrollbar(y, cx);
    }

    /// The line that a press on the track goes to, at or near a tick: of those
    /// that the ticks of this half of the track stand for, the one nearest to
    /// the pointer.
    fn tick_line_at(&self, frame: &Frame, pointer: Point<Pixels>) -> Option<u64> {
        let track = frame.track;
        let kind = if pointer.x < track.center().x {
            TickKind::Mark
        } else {
            TickKind::Pass
        };
        let is_near = frame.ticks.iter().any(|tick| {
            let (top, bottom) = (tick.bounds.top(), tick.bounds.bottom());
            tick.kind == kind && (top - TICK_REACH..=bottom + TICK_REACH).contains(&pointer.y)
        });
        if !is_near {
            return None;
        }
        ticks::nearest(
            self.tick_lines(kind)?,
            self.viewport.line_count,
            track.size.height.into(),
            (pointer.y - track.top()).into(),
        )
    }

    /// What the ticks of a kind stand for. `None` if there are none.
    fn tick_lines(&self, kind: TickKind) -> Option<Lines<'_>> {
        match kind {
            TickKind::Mark => self.marks.as_ref().map(|marks| Lines::Marked {
                marks,
                shown: self.source.shown(),
            }),
            TickKind::Pass => {
                let strips = self.strips.as_ref();
                strips.map(|strips| Lines::Passing(&strips.lines))
            }
        }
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

    fn drag(&mut self, at: Point<Pixels>, window: &mut Window, cx: &mut Context<Self>) {
        match self.grabbed {
            Some(Grab::Right(_)) => self.drag_scrollbar(at.y, cx),
            Some(Grab::Bottom(_)) => self.drag_bottom_scrollbar(at.x, cx),
            None => self.drag_selection(at, window, cx),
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
        let (Some(Grab::Right(grab)), Some(frame)) = (self.grabbed, self.frame.clone()) else {
            return;
        };
        let Some(thumb) = frame.thumb else { return };
        // While it is kept at its end, only a way up leads away from there.
        let stays = |still| y == still || (self.kept_at_end && y > still);
        if grab.still.is_some_and(stays) {
            return;
        }
        self.grabbed = Some(Grab::Right(RightGrab {
            still: Some(y),
            ..grab
        }));
        // A press that does not move the thumb must not move the log: one pixel
        // of the track can stand for millions of lines.
        let top = y - grab.at;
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

    /// The left button is up, or the log goes off screen.
    pub(crate) fn release(&mut self) {
        self.grabbed = None;
        self.selection_drag = None;
    }

    /// Where the log is now. The next frame shows it there.
    fn corner(&self) -> Corner {
        Corner {
            position: self.position,
            column: self.column,
        }
    }

    /// The line and the column under the pointer with the log at `corner`,
    /// held within the rows and the text. The column has parts, and counts
    /// from the left end of the line. The line may be past the last one.
    fn under(&self, at: Point<Pixels>, corner: Corner) -> Option<(u64, f64)> {
        let frame = self.frame.as_ref()?;
        let rows = frame.bounds;
        let y = at.y.clamp(rows.top(), rows.bottom());
        let below_top = f64::from(f32::from(y - rows.top())) + f64::from(corner.position.offset);
        let lines = (below_top / f64::from(f32::from(self.style.line_height))).floor();
        let line = corner.position.line.saturating_add(lines.max(0.) as u64);
        let text = frame.text;
        let x = at.x.clamp(text.left(), text.right().max(text.left()));
        let pixels = self.pixels(corner.column) + f64::from(f32::from(x - text.left()));
        let width = self.sideways.column_width;
        let column = if width > 0. { pixels / width } else { 0. };
        Some((line, column))
    }

    /// The place nearest to the pointer. Below the last line, the end of
    /// the last line. `None` in an empty log.
    fn place_at(&self, at: Point<Pixels>, corner: Corner) -> Option<TextPosition> {
        let last = self.source.line_count().checked_sub(1)?;
        let (line, column) = self.under(at, corner)?;
        let source = self.source.as_ref();
        Some(if line > last {
            selection::end_of_line(source, last)
        } else {
            selection::nearest_place(source, line, column)
        })
    }

    /// What the pointer selects, by `unit`.
    fn unit_at(
        &self,
        unit: Unit,
        at: Point<Pixels>,
        corner: Corner,
    ) -> Option<Range<TextPosition>> {
        let last = self.source.line_count().checked_sub(1)?;
        let (line, column) = self.under(at, corner)?;
        let word = || {
            let column = column.max(0.).floor() as u64;
            (line <= last)
                .then(|| selection::word(self.source.as_ref(), line, column))
                .flatten()
        };
        let place = || self.place_at(at, corner).map(|place| place..place);
        match unit {
            Unit::Characters => place(),
            Unit::Words => word().or_else(place),
            Unit::Lines => Some(TextPosition::whole_line(line.min(last))),
        }
    }

    /// A press of the left button on the text.
    fn press_text(&mut self, event: &MouseDownEvent, cx: &mut Context<Self>) {
        let at = event.position;
        if event.modifiers.shift
            && let Some(unit) = self.selecting.as_ref().map(|selecting| selecting.unit)
        {
            let head = self.unit_at(unit, at, self.on_screen);
            if let (Some(selecting), Some(head)) = (&mut self.selecting, head) {
                selecting.head = head;
                selecting.hit = None;
            }
        } else {
            let unit = match event.click_count {
                0 | 1 => Unit::Characters,
                2 => Unit::Words,
                _ => Unit::Lines,
            };
            let Some(range) = self.unit_at(unit, at, self.on_screen) else {
                return;
            };
            self.selecting = Some(Selecting::new(range, unit));
        }
        self.moves += 1;
        self.selection_drag = Some(SelectionDrag {
            pointer: at,
            on_text: true,
        });
        if let Some((line, _)) = self.under(at, self.on_screen)
            && line < self.source.line_count()
        {
            cx.emit(Pressed { line });
        }
        cx.notify();
    }

    /// A press of the left button in the margin. Below the last line nothing
    /// happens.
    fn press_margin(&mut self, at: Point<Pixels>, cx: &mut Context<Self>) {
        if let Some((line, _)) = self.under(at, self.on_screen)
            && line < self.source.line_count()
        {
            cx.emit(MarginPressed { line });
        }
    }

    /// A press of the left button on a line number. Below the last line
    /// there is none, and nothing happens.
    fn press_number(&mut self, event: &MouseDownEvent, cx: &mut Context<Self>) {
        let at = event.position;
        let Some(line) = self
            .under(at, self.on_screen)
            .filter(|&(line, _)| line < self.source.line_count())
            .map(|(line, _)| TextPosition::whole_line(line))
        else {
            return;
        };
        let pressed = line.start.line;
        match &mut self.selecting {
            Some(selecting) if event.modifiers.shift => {
                // From the line of the first press.
                selecting.anchor = TextPosition::whole_line(selecting.anchor.start.line);
                selecting.head = line;
                selecting.unit = Unit::Lines;
                selecting.hit = None;
            }
            _ => self.selecting = Some(Selecting::new(line, Unit::Lines)),
        }
        self.moves += 1;
        self.selection_drag = Some(SelectionDrag {
            pointer: at,
            on_text: false,
        });
        cx.emit(Pressed { line: pressed });
        cx.notify();
    }

    fn drag_selection(&mut self, at: Point<Pixels>, window: &mut Window, cx: &mut Context<Self>) {
        let Some(drag) = &mut self.selection_drag else {
            return;
        };
        drag.pointer = at;
        self.follow_pointer(cx);
        if self.outside() != (0., 0.) && self.auto_scroll.is_none() {
            self.auto_scroll = Some(cx.background_executor().now());
            self.auto_scroll_next_frame(window, cx);
        }
    }

    /// Moves the end of the selection to what the pointer selects.
    fn follow_pointer(&mut self, cx: &mut Context<Self>) {
        let (Some(drag), Some(selecting)) = (self.selection_drag, &self.selecting) else {
            return;
        };
        let Some(head) = self.unit_at(selecting.unit, drag.pointer, self.corner()) else {
            return;
        };
        if let Some(selecting) = &mut self.selecting
            && selecting.head != head
        {
            selecting.head = head;
            selecting.hit = None;
            self.moves += 1;
            cx.notify();
        }
    }

    /// How far the pointer of a selection is outside the rows, in pixels:
    /// sideways, then up or down. Negative is left or up. Sideways only for
    /// a press on the text.
    fn outside(&self) -> (f32, f32) {
        let (Some(drag), Some(frame)) = (self.selection_drag, self.frame.as_ref()) else {
            return (0., 0.);
        };
        let beyond = |at: Pixels, low: Pixels, high: Pixels| {
            f32::from(if at < low {
                at - low
            } else if at > high {
                at - high
            } else {
                px(0.)
            })
        };
        let at = drag.pointer;
        let rows = frame.bounds;
        let x = if drag.on_text {
            beyond(at.x, frame.text.left(), frame.text.right())
        } else {
            0.
        };
        (x, beyond(at.y, rows.top(), rows.bottom()))
    }

    fn auto_scroll_next_frame(&self, window: &mut Window, cx: &mut Context<Self>) {
        let view = cx.weak_entity();
        window.on_next_frame(move |window, cx| {
            let _ = view.update(cx, |view, cx| view.auto_scroll_step(window, cx));
        });
    }

    /// Scrolls by itself while the pointer of a selection is outside the
    /// rows, and the selection goes along. Ends when the pointer is back,
    /// the button is up, or the log cannot go further.
    fn auto_scroll_step(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(last) = self.auto_scroll.take() else {
            return;
        };
        let (x, y) = self.outside();
        if (x, y) == (0., 0.) {
            return;
        }
        let now = cx.background_executor().now();
        let seconds = (now - last).as_secs_f32().min(AUTO_SCROLL_MAX_STEP);
        let speed = |distance: f32| {
            distance * (AUTO_SCROLL_SPEED + AUTO_SCROLL_GROWTH * distance.abs()) * seconds
        };
        let before = (self.position, self.column);
        if y != 0. {
            self.scroll_by(px(speed(y)), cx);
        }
        if x != 0. {
            self.scroll_sideways(px(speed(x)), cx);
        }
        if seconds > 0. && (self.position, self.column) == before {
            return;
        }
        self.follow_pointer(cx);
        self.auto_scroll = Some(now);
        self.auto_scroll_next_frame(window, cx);
    }

    fn select_all(&mut self, cx: &mut Context<Self>) {
        let Some(last) = self.source.line_count().checked_sub(1) else {
            return;
        };
        // From the first line, as if it was pressed, to the last.
        self.selecting = Some(Selecting {
            anchor: TextPosition::whole_line(0),
            head: TextPosition::whole_line(last),
            unit: Unit::Lines,
            hit: None,
        });
        self.moves += 1;
        cx.notify();
    }

    /// Puts the selected text on the clipboard. It is taken a piece at a
    /// time, and only if nothing else was copied meanwhile.
    fn copy(&mut self, cx: &mut Context<Self>) {
        let Some(range) = self.selection() else {
            return;
        };
        let source = self.source.clone();
        let limit = copy_limit(cx.compositor_name());
        let latest = cx.default_global::<LatestCopy>();
        latest.0 += 1;
        let this_copy = latest.0;
        let count = watched_clipboard_count(cx);
        // Another app may have copied, which only the change count tells. The
        // clipboard itself is not looked at: reading it can wait for another
        // app.
        let is_latest = move |cx: &App| {
            cx.global::<LatestCopy>().0 == this_copy
                && count
                    .zip(watched_clipboard_count(cx))
                    .is_none_or(|(before, now)| before == now)
        };
        // A key that copies or cuts in a text field counts, too. If nothing is
        // selected there, no action is told. What comes without a key is
        // counted by the element around the field.
        let in_fields = cx.observe_keystrokes(|_, event, _, cx| {
            if copies_in_a_field(event) {
                count_copy(cx);
            }
        });
        // Kept until copying is done, so that a failure is still told when
        // another log is shown meanwhile.
        let view = cx.entity();
        cx.spawn(async move |_, cx| {
            let mut copying = Copying::new(range, limit);
            let outcome = loop {
                let started = Instant::now();
                let mut outcome = None;
                while outcome.is_none() && started.elapsed() < COPY_SLICE {
                    outcome = copying.step(source.as_ref());
                }
                if let Some(outcome) = outcome {
                    break outcome;
                }
                if !cx.update(|cx| is_latest(cx)) {
                    return;
                }
                yield_now().await;
            };
            cx.update(|cx| {
                if !is_latest(cx) {
                    return;
                }
                match outcome {
                    Ok(text) => cx.write_to_clipboard(ClipboardItem::new_string(text)),
                    Err(error) => view.update(cx, |_, cx| cx.emit(error)),
                }
            });
            drop(in_fields);
        })
        .detach();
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
        let position = self.wanted.take().unwrap_or(self.position);
        self.fit(position);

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

        // As wide as the last line number of the whole log, so that text does
        // not shift sideways.
        let last_number = self.source.number_count().max(1).to_string();
        let gutter_width = shape(last_number, style.line_number).width();
        let column_width = shape("0".to_string(), style.text).width();

        let track = Bounds::new(
            point(pane.right() - SCROLLBAR_WIDTH, pane.top()),
            size(SCROLLBAR_WIDTH, pane.size.height),
        );
        let margin = Bounds::new(pane.origin, size(MARGIN_WIDTH, pane.size.height));
        let text_left = margin.right() + gutter_width + GUTTER_PADDING;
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
        let text_area = text;
        let left_of = |column: u64| {
            let columns = (i128::from(column) - i128::from(first.column)) as f32;
            text.left() + px(columns * width - first.offset)
        };

        let whole_lines: Vec<&Pattern> =
            self.rules.lines.iter().map(|rule| &rule.pattern).collect();
        // From the lowest to the highest.
        let matches = self.rules.matches.iter().rev();
        let highlights: Vec<&Highlight> = matches.chain(&self.highlights).collect();
        let selection = self.selection();
        let hits = self.hits.as_ref();
        // The hit that is selected, and whether the pattern is still that of
        // its search.
        let current = hits.zip(self.selecting.as_ref()).and_then(|(hits, found)| {
            let columns = found.anchor.start.column..found.anchor.end.column;
            Some((found.line()?, columns, found.hit? == hits.version))
        });
        let line_height = style.line_height;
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
                let tint = (!whole_lines.is_empty())
                    .then(|| {
                        let source = &self.source;
                        source.first_match(line, &whole_lines, columns.clone())
                    })
                    .flatten()
                    .map(|n| self.rules.lines[n].color);
                let selected = selection.as_ref().and_then(|range| {
                    selected_bounds(range, line, top, line_height, text_area, left_of)
                });
                let highlights = highlighted(
                    self.source.as_ref(),
                    &highlights,
                    hits.map(|hits| {
                        let current = current.as_ref().filter(|(hit, ..)| *hit == line);
                        (hits, current.map(|(_, found, is_match)| (found, *is_match)))
                    }),
                    line,
                    &columns,
                    |columns: &Range<u64>| {
                        let left = left_of(columns.start).max(text_area.left());
                        let right = left_of(columns.end).min(text_area.right());
                        // A row partly above or below the text area is cut
                        // at its edge.
                        let upper = top.max(text_area.top());
                        let lower = (top + line_height).min(text_area.bottom()).max(upper);
                        Bounds::from_corners(point(left, upper), point(right, lower))
                    },
                );
                let strip = self
                    .strips
                    .as_ref()
                    .filter(|strips| strips.lines.contains(line))
                    .map(|_| Bounds::new(point(pane.left(), top), size(STRIP_WIDTH, line_height)));
                let number = self.source.number(line);
                let mark = self
                    .marks
                    .as_ref()
                    .filter(|marks| marks.contains(number))
                    .map(|_| {
                        let left = margin.left() + (MARGIN_WIDTH - MARK_SIZE) / 2.;
                        let upper = top + (line_height - MARK_SIZE) / 2.;
                        Bounds::new(point(left, upper), size(MARK_SIZE, MARK_SIZE))
                    });
                let row = Row {
                    line,
                    top,
                    number: shape(number.saturating_add(1).to_string(), style.line_number),
                    text,
                    tint,
                    selected,
                    highlights,
                    strip,
                    mark,
                };
                top += style.line_height;
                row
            })
            .collect();

        let mark_color = style.text;
        let thumb = self.thumb_on(track);
        // While the whole log fits, every line is on screen.
        let ticks = if thumb.is_some() {
            self.lay_out_ticks(track)
        } else {
            Vec::new()
        };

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
            marks: margin,
            text,
            track,
            thumb,
            ticks,
            column_width,
            bottom_track,
            bottom_thumb,
            strip_color: self.strip_color,
            mark_color,
            selection_is_hit: current.is_some(),
        });
        self.frame = Some(frame.clone());
        self.on_screen = self.corner();
        frame
    }

    /// The thumb at the right for where the log is now.
    fn thumb_on(&self, track: Bounds<Pixels>) -> Option<Bounds<Pixels>> {
        let height = track.size.height.into();
        let thumb = self
            .viewport
            .thumb(self.position, height, MIN_THUMB_HEIGHT.into())?;
        Some(Bounds::new(
            point(track.left(), track.top() + px(thumb.start)),
            size(track.size.width, px(thumb.length)),
        ))
    }

    /// The ticks on the track: marks in its left half, lines that pass in its
    /// right half.
    fn lay_out_ticks(&mut self, track: Bounds<Pixels>) -> Vec<Tick> {
        let middle = track.center().x;
        let mut all = Vec::new();
        for (kind, left, right) in [
            (TickKind::Mark, track.left(), middle),
            (TickKind::Pass, middle, track.right()),
        ] {
            self.place_ticks(kind, track.size.height);
            let placed = match kind {
                TickKind::Mark => &self.mark_ticks,
                TickKind::Pass => &self.pass_ticks,
            };
            all.extend(placed.iter().flat_map(|placed| &placed.ticks).map(|tick| {
                let top = point(left, track.top() + px(tick.start));
                let bottom = point(right, track.top() + px(tick.end));
                Tick {
                    kind,
                    bounds: Bounds::from_corners(top, bottom),
                }
            }));
        }
        all
    }

    /// Computes the ticks of a kind, unless they are still those of the last
    /// frame. Changes of the marks and of the strips take them away.
    fn place_ticks(&mut self, kind: TickKind, height: Pixels) {
        let Some(lines) = self.tick_lines(kind) else {
            return;
        };
        let count = self.viewport.line_count;
        let (placed, shown) = match kind {
            TickKind::Mark => (&self.mark_ticks, self.source.shown()),
            TickKind::Pass => (&self.pass_ticks, None),
        };
        let is_as_before = placed.as_ref().is_some_and(|placed| {
            let same_lines = match (&placed.shown, shown) {
                (Some(before), Some(shown)) => shown.is_same(before),
                (before, shown) => before.is_none() && shown.is_none(),
            };
            placed.count == count && placed.height == height && same_lines
        });
        if is_as_before {
            return;
        }
        let placed = Some(Placed {
            count,
            shown: shown.cloned(),
            height,
            ticks: ticks::ticks(lines, count, height.into()),
        });
        match kind {
            TickKind::Mark => self.mark_ticks = placed,
            TickKind::Pass => self.pass_ticks = placed,
        }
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
    let is_reordered = !glyphs.is_sorted_by_key(|glyph| glyph.0);
    if is_reordered {
        // Right-to-left text. Each character is drawn in its column, so it
        // reads from left to right.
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
            if is_reordered {
                // Such a piece starts where its first character was among
                // those after it, not at 0. That is the glyph of its first
                // byte: an accent can be left of it.
                for piece in &mut pieces {
                    let glyphs = piece.text.runs.iter().flat_map(|run| run.glyphs.iter());
                    if let Some(first) = glyphs.min_by_key(|glyph| glyph.index) {
                        piece.left -= first.position.x;
                    }
                }
            }
            pieces
        }
    }
}

/// The columns of the current hit, and whether the pattern found it.
type CurrentHit<'a> = (&'a Range<u64>, bool);

/// What `highlights` and `hits` color in `columns` of `line`, without
/// overlaps: a later highlight lies over an earlier one, and hits over all of
/// them. With `hits` comes the current hit if it is in this line. If it is of
/// another pattern, only what matches now has its color. `bounds` tells where
/// columns are drawn.
fn highlighted(
    source: &dyn LineSource,
    highlights: &[&Highlight],
    hits: Option<(&Hits, Option<CurrentHit>)>,
    line: u64,
    columns: &Range<u64>,
    bounds: impl Fn(&Range<u64>) -> Bounds<Pixels>,
) -> Vec<Highlighted> {
    if (highlights.is_empty() && hits.is_none()) || columns.is_empty() {
        return Vec::new();
    }
    let (hits, current) = hits.map_or((None, None), |(hits, current)| (Some(hits), current));
    let patterns: Vec<&Pattern> = highlights
        .iter()
        .map(|each| &each.pattern)
        .chain(hits.map(|hits| &hits.pattern))
        .collect();
    // What the colors are counted by: the highlights, the hits, and the
    // current hit.
    let (hit, current_hit) = (highlights.len(), highlights.len() + 1);
    let color_of = |n: usize| match hits {
        Some(hits) if n == hit => hits.color,
        Some(hits) if n == current_hit => hits.current_color,
        _ => highlights[n].color,
    };
    let within = |range: &Range<u64>| {
        let start = range.start.clamp(columns.start, columns.end) - columns.start;
        let end = range.end.clamp(columns.start, columns.end) - columns.start;
        start as usize..end.max(start) as usize
    };
    let Some(matched) = source.matched_each(line, &patterns, columns.clone()) else {
        // The line can no longer be read.
        return Vec::new();
    };
    // The highlight of each column, if any.
    let mut colors: Vec<Option<usize>> = Vec::new();
    for (n, ranges) in matched.into_iter().enumerate() {
        for range in ranges {
            if colors.is_empty() {
                colors = vec![None; (columns.end - columns.start) as usize];
            }
            for color in &mut colors[within(&range)] {
                *color = Some(n);
            }
        }
    }
    if let Some((range, is_match)) = current {
        if colors.is_empty() && is_match {
            colors = vec![None; (columns.end - columns.start) as usize];
        }
        if !colors.is_empty() {
            for color in &mut colors[within(range)] {
                if is_match || *color == Some(hit) {
                    *color = Some(current_hit);
                }
            }
        }
    }
    let mut found: Vec<Highlighted> = Vec::new();
    let mut last: Option<(Range<u64>, usize)> = None;
    let mut push = |(columns, n): (Range<u64>, usize)| {
        found.push(Highlighted {
            bounds: bounds(&columns),
            columns,
            color: color_of(n),
        });
    };
    for (column, color) in (columns.start..).zip(colors) {
        match (&mut last, color) {
            (Some((range, n)), Some(color)) if *n == color && range.end == column => {
                range.end += 1;
            }
            (_, color) => {
                if let Some(run) = last.take() {
                    push(run);
                }
                last = color.map(|n| (column..column + 1, n));
            }
        }
    }
    if let Some(run) = last {
        push(run);
    }
    found
}

/// Where the selection color goes in the row of `line`, whose top edge is at
/// `top`: from the left edge of its first selected character to the right
/// edge of its last one, or to the right edge of the text if the selection
/// goes on in the next line or is of whole lines. Within the text area.
fn selected_bounds(
    range: &Range<TextPosition>,
    line: u64,
    top: Pixels,
    line_height: Pixels,
    text: Bounds<Pixels>,
    left_of: impl Fn(u64) -> Pixels,
) -> Option<Bounds<Pixels>> {
    if !(range.start.line..=range.end.line).contains(&line) {
        return None;
    }
    let first = if line == range.start.line {
        range.start.column
    } else {
        0
    };
    let left = left_of(first).max(text.left());
    let right = if line == range.end.line && range.end.column != u64::MAX {
        left_of(range.end.column).min(text.right())
    } else {
        text.right()
    };
    (left < right).then(|| Bounds::from_corners(point(left, top), point(right, top + line_height)))
}

/// Lets the app do other work, such as drawing a frame, and then goes on.
async fn yield_now() {
    let mut yielded = false;
    future::poll_fn(|cx| {
        if yielded {
            Poll::Ready(())
        } else {
            yielded = true;
            cx.waker().wake_by_ref();
            Poll::Pending
        }
    })
    .await;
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

/// Sent when copying failed.
impl EventEmitter<CopyError> for LogView {}

/// Sent when the left button is pressed on a line, on its text or its
/// number. The line is counted from 0 in the lines the pane shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Pressed {
    pub line: u64,
}

impl EventEmitter<Pressed> for LogView {}

/// Sent when the left button is pressed in the margin, beside a line. The line
/// is counted from 0 in the lines the pane shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MarginPressed {
    pub line: u64,
}

impl EventEmitter<MarginPressed> for LogView {}

/// Sent when it was kept at its end, see [`LogView::keep_at_end`], and was
/// scrolled away from there. It is kept no longer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LeftEnd;

impl EventEmitter<LeftEnd> for LogView {}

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
            .on_action(cx.listener(|this, _: &SelectAll, _, cx| this.select_all(cx)))
            .on_action(cx.listener(|this, _: &Copy, _, cx| this.copy(cx)))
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
    text: Hitbox,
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
            text: window.insert_hitbox(frame.text, HitboxBehavior::Normal),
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
            let mask = Some(ContentMask {
                bounds: frame.bounds,
            });
            window.with_content_mask(mask, |window| {
                for strip in frame.rows.iter().filter_map(|row| row.strip) {
                    window.paint_quad(fill(strip, frame.strip_color));
                }
                for mark in frame.rows.iter().filter_map(|row| row.mark) {
                    window.paint_quad(fill(mark, frame.mark_color).corner_radii(MARK_SIZE / 2.));
                }
            });
            let mask = Some(ContentMask { bounds: frame.text });
            window.with_content_mask(mask, |window| {
                for row in &frame.rows {
                    if let Some(tint) = row.tint {
                        let origin = point(frame.text.left(), row.top);
                        let size = size(frame.text.size.width, style.line_height);
                        window.paint_quad(fill(Bounds::new(origin, size), tint));
                    }
                }
                let paint_selection = |window: &mut Window| {
                    for selected in frame.rows.iter().filter_map(|row| row.selected) {
                        window.paint_quad(fill(selected, style.selection));
                    }
                };
                if frame.selection_is_hit {
                    paint_selection(window);
                }
                for highlighted in frame.rows.iter().flat_map(|row| &row.highlights) {
                    window.paint_quad(fill(highlighted.bounds, highlighted.color));
                }
                if !frame.selection_is_hit {
                    paint_selection(window);
                }
                for row in &frame.rows {
                    for piece in &row.text {
                        paint(&piece.text, piece.left, row.top, window);
                    }
                }
            });
            for tick in &frame.ticks {
                let color = match tick.kind {
                    TickKind::Mark => frame.mark_color,
                    TickKind::Pass => frame.strip_color,
                };
                window.paint_quad(fill(tick.bounds, color));
            }
            // Over the ticks, which show through.
            if let Some(thumb) = frame.thumb {
                let thumb = thumb.inset(px(2.));
                window.paint_quad(fill(thumb, style.thumb).corner_radii(thumb.size.width / 2.));
            }
            if let Some(thumb) = frame.bottom_thumb {
                let thumb = thumb.inset(px(2.));
                window.paint_quad(fill(thumb, style.thumb).corner_radii(thumb.size.height / 2.));
            }
        });
        window.set_cursor_style(CursorStyle::IBeam, &prepainted.text);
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
        let pane = prepainted.pane.clone();
        let scrollbar = prepainted.scrollbar.clone();
        let bottom_scrollbar = prepainted.bottom_scrollbar.clone();
        let frame = prepainted.frame.clone();
        window.on_mouse_event(move |event: &MouseDownEvent, phase, window, cx| {
            if phase != DispatchPhase::Bubble || event.button != MouseButton::Left {
                return;
            }
            let at = event.position;
            // The press goes no further, so the view does not get the keys by
            // itself.
            if scrollbar.is_hovered(window) {
                view.update(cx, |view, cx| {
                    view.focus_handle.focus(window, cx);
                    view.press_scrollbar(at, cx);
                });
                cx.stop_propagation();
            } else if bottom_scrollbar.is_hovered(window) {
                view.update(cx, |view, cx| {
                    view.focus_handle.focus(window, cx);
                    view.press_bottom_scrollbar(at.x, cx);
                });
                cx.stop_propagation();
            } else if !event.first_mouse
                && pane.is_hovered(window)
                && frame.bounds.contains(&at)
                && at.x < frame.text.right()
            {
                // The click that brings the window to the front selects
                // and marks nothing.
                view.update(cx, |view, cx| {
                    if at.x < frame.marks.right() {
                        view.press_margin(at, cx);
                    } else if at.x < frame.text.left() {
                        view.press_number(event, cx);
                    } else {
                        view.press_text(event, cx);
                    }
                });
            }
        });

        // A drag goes on when the pointer leaves the scrollbar or the rows,
        // so these two look at no hitbox.
        let view = self.view.clone();
        window.on_mouse_event(move |event: &MouseMoveEvent, phase, window, cx| {
            if phase == DispatchPhase::Capture {
                view.update(cx, |view, cx| {
                    if event.pressed_button == Some(MouseButton::Left) {
                        view.drag(event.position, window, cx);
                    } else {
                        view.release();
                    }
                });
            }
        });
        let view = self.view.clone();
        window.on_mouse_event(move |event: &MouseUpEvent, phase, _, cx| {
            if phase == DispatchPhase::Capture && event.button == MouseButton::Left {
                view.update(cx, |view, _| view.release());
            }
        });
    }
}
