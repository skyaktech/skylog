//! Lines drawn in columns, and moving the log sideways. Spec M2-2.
//!
//! In tests gpui draws with a made-up font: every character is 0.6 times the
//! font size wide, and those outside the Basic Multilingual Plane twice that.
//! At the font size of 10 used here a column is 6 pixels wide, and so are `要`
//! and a combining accent, while `😀` is 12.
//!
//! Wheel events keep the signs of gpui: a negative sideways distance shows
//! what is further right.

use std::{borrow::Cow, cell::RefCell, ops::Range, rc::Rc, sync::Arc};

use gpui::{
    DevicePixels, Font, FontId, FontMetrics, FontRun, GlyphId, LineLayout, NoopTextSystem,
    PlatformTextSystem, RenderGlyphParams, Result, ShapedGlyph, Size, TestDispatcher,
    TextRenderingMode,
};
use gpui_kit::{
    AnyWindowHandle, App, AppContext as _, Bounds, Context, Entity, Focusable as _, IntoElement,
    MouseButton, ParentElement as _, Pixels, Point, Render, ScrollDelta, SharedString, Styled as _,
    TestAppContext, TextRun, Window,
    base::Root,
    black, div, font, point, px, size,
    test::{TestEventExt as _, TestWindowExt as _},
};
use skylog::log_view::{self, Frame, LogStyle, LogView};
use skylog_core::{
    columns,
    scroll::{ColumnPosition, ScrollPosition},
    source::{LinePart, LineSource},
};

const FONT_SIZE: f32 = 10.0;
const LINE: f32 = 20.0;
/// Height of the rows: 10 lines.
const HEIGHT: f32 = 200.0;
/// Height of the scrollbar at the bottom.
const BOTTOM: f32 = 12.0;
const WIDTH: f32 = 600.0;
const ABOVE: f32 = 50.0;
const MIN_THUMB: f32 = 24.0;

/// The pane below a 50 px strip that belongs to nobody.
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
            .child(div().flex_1().min_h_0().child(self.view.clone()))
    }
}

struct Pane<'a> {
    cx: &'a mut TestAppContext,
    window: AnyWindowHandle,
    view: Entity<LogView>,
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
        let mut view = None;
        let window = cx.open_window(
            size(px(WIDTH), px(ABOVE + HEIGHT + BOTTOM)),
            |window, cx| {
                let log = cx.new(|cx| LogView::new(Rc::new(source), style, cx));
                log.focus_handle(cx).focus(window, cx);
                view = Some(log.clone());
                let host = cx.new(|_| Host { view: log });
                Root::new(host, window, cx)
            },
        );
        let mut pane = Self {
            cx,
            window: window.into(),
            view: view.unwrap(),
        };
        pane.act(|_, _| {});
        pane
    }

    fn lines(lines: Vec<String>, cx: &'a mut TestAppContext) -> Self {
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

    fn press(&mut self, key: &str) {
        self.act(|window, cx| window.press(key, cx));
    }

    /// A wheel or trackpad event over the text.
    fn wheel(&mut self, x: f32, y: f32) {
        let delta = ScrollDelta::Pixels(point(px(x), px(y)));
        self.act(|window, cx| window.scroll(log_view::ID, delta, cx));
    }

    fn mouse_down(&mut self, at: Point<Pixels>) {
        self.act(|window, cx| window.pointer_down(at, MouseButton::Left, cx));
    }

    fn mouse_move(&mut self, to: Point<Pixels>) {
        self.act(|window, cx| window.pointer_move(to, Some(MouseButton::Left), cx));
    }

    fn mouse_up(&mut self, at: Point<Pixels>) {
        self.act(|window, cx| window.pointer_up(at, MouseButton::Left, cx));
    }

    /// Resizes the pane, the scrollbar at the bottom included.
    fn resize(&mut self, width: f32, height: f32) {
        self.cx
            .simulate_window_resize(self.window, size(px(width), px(ABOVE + height)));
        self.act(|_, _| {});
    }

    fn set_source(&mut self, source: impl LineSource + 'static) {
        let view = self.view.clone();
        let source: Rc<dyn LineSource> = Rc::new(source);
        self.act(|_, cx| view.update(cx, |view, cx| view.set_source(source, cx)));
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

    fn position(&self) -> (u64, f32) {
        self.cx.read(|cx| {
            let position = self.view.read(cx).position();
            (position.line, position.offset)
        })
    }

    fn column(&self) -> ColumnPosition {
        self.cx.read(|cx| self.view.read(cx).column_position())
    }

    fn frame<R>(&self, read: impl FnOnce(&Frame) -> R) -> R {
        self.cx
            .read(|cx| read(self.view.read(cx).frame().expect("no frame yet")))
    }

    /// `W`.
    fn column_width(&self) -> f64 {
        self.frame(|frame| f64::from(f32::from(frame.column_width)))
    }

    fn text_width(&self) -> f64 {
        self.frame(|frame| f64::from(f32::from(frame.text.size.width)))
    }

    /// How far the left edge of the text is from column 0.
    fn pixels(&self, position: ColumnPosition) -> f64 {
        position.column as f64 * self.column_width() + f64::from(position.offset)
    }

    /// The position `pixels` right of column 0.
    fn at(&self, pixels: f64) -> ColumnPosition {
        if pixels <= 0.0 {
            return ColumnPosition::default();
        }
        let width = self.column_width();
        let column = (pixels / width).floor();
        ColumnPosition {
            column: column as u64,
            offset: (pixels - column * width) as f32,
        }
    }

    /// Where a line of `columns` columns ends on the right edge of the text.
    fn end_of(&self, columns: u64) -> ColumnPosition {
        self.at(columns as f64 * self.column_width() - self.text_width())
    }

    #[track_caller]
    fn assert_column(&self, expected: ColumnPosition, when: &str) {
        let got = self.column();
        assert!(
            got.column == expected.column && (got.offset - expected.offset).abs() < 0.01,
            "{when}: at {got:?}, not {expected:?}"
        );
    }

    /// How many columns are at least partly visible.
    fn visible_columns(&self) -> u64 {
        let offset = f64::from(self.column().offset);
        ((offset + self.text_width()) / self.column_width()).ceil() as u64
    }

    /// The text of every row drawn.
    fn texts(&self) -> Vec<String> {
        self.frame(|frame| frame.rows.iter().map(row_text).collect())
    }

    /// Where the character of `column` starts in row `row`, in window
    /// coordinates.
    fn x_of(&self, row: usize, column: u64) -> f32 {
        self.frame(|frame| {
            for piece in &frame.rows[row].text {
                let mut at = piece.column;
                for (index, c) in piece.text.text.char_indices() {
                    let width = width_of(c);
                    if width == 0 {
                        continue;
                    }
                    if at == column {
                        return f32::from(piece.left + piece.text.x_for_index(index));
                    }
                    at += width;
                }
            }
            panic!("column {column} is not drawn in row {row}");
        })
    }

    /// Checks every row against `lines`: it holds exactly the characters that
    /// are at least partly in the visible columns, and every character with a
    /// width starts `c × W` right of column 0.
    #[track_caller]
    fn assert_drawn(&self, lines: &[String]) {
        let position = self.column();
        let visible = self.visible_columns();
        self.frame(|frame| {
            assert!(!frame.rows.is_empty(), "no rows drawn");
            let width = f32::from(frame.column_width);
            for row in &frame.rows {
                let line = row.line;
                let cells = cells(&lines[line as usize]);
                assert_eq!(
                    row_text(row),
                    visible_text(&cells, position.column, visible),
                    "line {line} at {position:?}"
                );
                for piece in &row.text {
                    let mut column = piece.column;
                    for (index, c) in piece.text.text.char_indices() {
                        let char_width = width_of(c);
                        if char_width == 0 {
                            continue;
                        }
                        let cell = cells.iter().find(|cell| cell.0 == column);
                        assert!(
                            cell.is_some_and(|cell| cell.2.starts_with(c)),
                            "line {line} at {position:?}: {c:?} is not in column {column}"
                        );
                        let x = f32::from(piece.left + piece.text.x_for_index(index));
                        let expected = f32::from(frame.text.left())
                            + (column as i64 - position.column as i64) as f32 * width
                            - position.offset;
                        assert!(
                            (x - expected).abs() <= 0.5,
                            "line {line} at {position:?}: {c:?} of column {column} starts at \
                             {x}, not {expected}"
                        );
                        column += char_width;
                    }
                }
            }
        });
    }

    fn bottom_track_width(&self) -> f32 {
        self.frame(|frame| f32::from(frame.bottom_track.size.width))
    }

    /// In the middle of the scrollbar at the bottom, `x` pixels right of its
    /// left end.
    fn on_bottom(&self, x: f32) -> Point<Pixels> {
        self.frame(|frame| {
            let track = frame.bottom_track;
            point(track.left() + px(x), track.center().y)
        })
    }

    /// Left and right end of the thumb at the bottom, from the left end of
    /// its scrollbar.
    fn bottom_thumb(&self) -> Option<(f32, f32)> {
        self.frame(|frame| {
            let track = frame.bottom_track;
            frame.bottom_thumb.map(|thumb| {
                assert!(
                    thumb.top() >= track.top() && thumb.bottom() <= track.bottom(),
                    "the thumb {thumb:?} is outside its scrollbar {track:?}"
                );
                (
                    f32::from(thumb.left() - track.left()),
                    f32::from(thumb.right() - track.left()),
                )
            })
        })
    }

    #[track_caller]
    fn assert_bottom_thumb(&self, left: f32, right: f32, when: &str) {
        let (got_left, got_right) = self.bottom_thumb().expect("no thumb at the bottom");
        assert!(
            (got_left - left).abs() < 0.01 && (got_right - right).abs() < 0.01,
            "{when}: the thumb is at {got_left}..{got_right}, not {left}..{right}"
        );
    }
}

fn row_text(row: &log_view::Row) -> String {
    row.text
        .iter()
        .map(|piece| piece.text.text.to_string())
        .collect()
}

/// Width in columns of the characters these tests use.
fn width_of(c: char) -> u64 {
    match c {
        '\u{301}' => 0,
        '要' | '😀' => 2,
        ' '..='~' => 1,
        _ => panic!("{c:?} is not used in these tests"),
    }
}

/// The drawn characters of a line as column, width and text, by the rules of
/// AC-1, for the characters these tests use: ASCII, tabs, `要`, `😀` and U+0301.
fn cells(line: &str) -> Vec<(u64, u64, String)> {
    let mut cells: Vec<(u64, u64, String)> = Vec::new();
    let mut column = 0;
    for c in line.chars() {
        if c == '\t' {
            for _ in 0..8 - column % 8 {
                cells.push((column, 1, " ".to_string()));
                column += 1;
            }
            continue;
        }
        let width = width_of(c);
        if width == 0 {
            if let Some(last) = cells.last_mut() {
                last.2.push(c);
            }
            continue;
        }
        cells.push((column, width, c.to_string()));
        column += width;
    }
    cells
}

/// The drawn characters that lie at least partly in `count` columns from
/// `first`.
fn visible_text(cells: &[(u64, u64, String)], first: u64, count: u64) -> String {
    cells
        .iter()
        .filter(|(column, width, _)| *column < first + count && column + width > first)
        .map(|cell| cell.2.as_str())
        .collect()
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

/// Lines 0 to 4 of 1,000 columns, 5 to 24 of 20, 25 to 39 of 200.
fn three_lengths() -> Vec<String> {
    (0..40)
        .map(|index| match index {
            0..5 => ascii(1_000, index),
            5..25 => ascii(20, index),
            _ => ascii(200, index),
        })
        .collect()
}

fn mixed_lines() -> Vec<String> {
    vec![
        "a\tb要c😀de\u{301}f\tg".to_string(),
        "\t要\t😀\tx\u{301}y".to_string(),
        "要要要要 😀😀😀 e\u{301}e\u{301} plain\ttext ".repeat(12),
        "plain text only ".repeat(20),
        String::new(),
        "😀a要b\u{301}\tc".repeat(30),
        "x".to_string(),
    ]
}

/// A source with only `line`.
#[derive(Clone)]
struct Lines(Rc<Vec<String>>);

impl Lines {
    fn new(lines: Vec<String>) -> Self {
        Self(Rc::new(lines))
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

/// The calls of `part`: line and columns.
type Calls = Rc<RefCell<Vec<(u64, Range<u64>)>>>;

/// Lines that note every call of `line` and `part`.
#[derive(Clone)]
struct Noted {
    lines: Lines,
    parts: Calls,
    whole: Rc<RefCell<Vec<u64>>>,
}

impl Noted {
    fn new(lines: Vec<String>) -> Self {
        Self {
            lines: Lines::new(lines),
            parts: Rc::default(),
            whole: Rc::default(),
        }
    }
}

impl LineSource for Noted {
    fn line_count(&self) -> u64 {
        self.lines.line_count()
    }

    fn line(&self, index: u64) -> Option<String> {
        self.whole.borrow_mut().push(index);
        self.lines.line(index)
    }

    fn part(&self, index: u64, columns: Range<u64>) -> Option<LinePart> {
        self.parts.borrow_mut().push((index, columns.clone()));
        self.lines.part(index, columns)
    }
}

/// Lines of `columns` columns that are never made as a whole: column `c` is
/// the digit `c % 10`.
struct Wide {
    line_count: u64,
    columns: u64,
}

impl Wide {
    fn new(line_count: u64, columns: u64) -> Self {
        Self {
            line_count,
            columns,
        }
    }
}

impl LineSource for Wide {
    fn line_count(&self) -> u64 {
        self.line_count
    }

    fn line(&self, _: u64) -> Option<String> {
        panic!("a whole line of {} columns was asked for", self.columns);
    }

    fn part(&self, index: u64, columns: Range<u64>) -> Option<LinePart> {
        if index >= self.line_count {
            return None;
        }
        let start = columns.start.min(self.columns);
        let end = columns.end.min(self.columns);
        assert!(
            end.saturating_sub(start) <= 100_000,
            "{columns:?} is far more than a screen"
        );
        if start >= end {
            return Some(LinePart {
                column: columns.start,
                text: String::new(),
                line_columns: self.columns,
            });
        }
        Some(LinePart {
            column: start,
            text: (start..end)
                .map(|column| char::from(b'0' + (column % 10) as u8))
                .collect(),
            line_columns: self.columns,
        })
    }
}

// AC-5

#[gpui_kit::test]
fn ac5_a_column_is_as_wide_as_a_zero(cx: &mut TestAppContext) {
    let mut pane = Pane::lines(mixed_lines(), cx);
    let mut zero = px(0.);
    pane.act(|window, _| {
        let run = TextRun {
            len: 1,
            font: font("Menlo"),
            color: black(),
            ..Default::default()
        };
        zero = window
            .text_system()
            .shape_line(SharedString::from("0"), px(FONT_SIZE), &[run], None)
            .width();
    });
    assert!(zero > px(0.));
    assert_eq!(pane.frame(|frame| frame.column_width), zero);
}

#[gpui_kit::test]
fn ac5_every_character_starts_in_its_column(cx: &mut TestAppContext) {
    let lines = mixed_lines();
    let mut pane = Pane::lines(lines.clone(), cx);
    pane.assert_drawn(&lines);
    for (column, offset) in [(9, 3.0), (37, 0.0), (150, 5.5), (1, 0.25), (2, 0.0)] {
        pane.scroll_to_column(column, offset);
        pane.assert_column(ColumnPosition { column, offset }, "after scroll_to_column");
        pane.assert_drawn(&lines);
    }
    pane.wheel(-7.0, 0.0);
    pane.assert_drawn(&lines);
}

/// The made-up font of the tests, but with the letters of Hebrew, and all that
/// is between U+202E and U+202C, from right to left, as the systems draw them.
/// The two marks themselves are not drawn. A point of a letter takes no room and
/// starts a little left of its letter.
struct RightToLeft(NoopTextSystem);

impl RightToLeft {
    /// The bytes where the characters start, in the order they are on screen.
    fn on_screen(text: &str) -> Vec<usize> {
        let mut is_reversed = false;
        let mut words: Vec<(bool, Vec<usize>)> = Vec::new();
        for (index, c) in text.char_indices() {
            match c {
                '\u{202e}' => is_reversed = true,
                '\u{202c}' => is_reversed = false,
                _ => {
                    let goes_left = is_reversed || ('\u{590}'..='\u{5ff}').contains(&c);
                    match words.last_mut() {
                        Some((same, word)) if *same == goes_left => word.push(index),
                        _ => words.push((goes_left, vec![index])),
                    }
                }
            }
        }
        for (_, word) in words.iter_mut().filter(|(goes_left, _)| *goes_left) {
            word.reverse();
        }
        // A line that starts with Hebrew goes from right to left as a whole.
        if words.first().is_some_and(|(goes_left, _)| *goes_left) {
            words.reverse();
        }
        words.into_iter().flat_map(|(_, word)| word).collect()
    }
}

impl PlatformTextSystem for RightToLeft {
    fn layout_line(&self, text: &str, font_size: Pixels, runs: &[FontRun]) -> LineLayout {
        let mut layout = self.0.layout_line(text, font_size, runs);
        let Some(run) = layout.runs.first_mut() else {
            return layout;
        };
        let mut x = px(0.);
        run.glyphs = Self::on_screen(text)
            .into_iter()
            .map(|index| {
                let glyph = run.glyphs.iter().find(|glyph| glyph.index == index);
                let mut glyph: ShapedGlyph = glyph.expect("a glyph for each character").clone();
                let c = text[index..].chars().next().expect("a character");
                if columns::width(c) == 0 {
                    glyph.position.x = x - px(1.);
                } else {
                    glyph.position.x = x;
                    x += font_size * 0.6;
                }
                glyph
            })
            .collect();
        layout.width = x;
        layout
    }

    fn add_fonts(&self, fonts: Vec<Cow<'static, [u8]>>) -> Result<()> {
        self.0.add_fonts(fonts)
    }

    fn all_font_names(&self) -> Vec<String> {
        self.0.all_font_names()
    }

    fn font_id(&self, font: &Font) -> Result<FontId> {
        self.0.font_id(font)
    }

    fn font_metrics(&self, font: FontId) -> FontMetrics {
        self.0.font_metrics(font)
    }

    fn typographic_bounds(&self, font: FontId, glyph: GlyphId) -> Result<Bounds<f32>> {
        self.0.typographic_bounds(font, glyph)
    }

    fn advance(&self, font: FontId, glyph: GlyphId) -> Result<Size<f32>> {
        self.0.advance(font, glyph)
    }

    fn glyph_for_char(&self, font: FontId, c: char) -> Option<GlyphId> {
        self.0.glyph_for_char(font, c)
    }

    fn glyph_raster_bounds(&self, params: &RenderGlyphParams) -> Result<Bounds<DevicePixels>> {
        self.0.glyph_raster_bounds(params)
    }

    fn rasterize_glyph(
        &self,
        params: &RenderGlyphParams,
        bounds: Bounds<DevicePixels>,
    ) -> Result<(Size<DevicePixels>, Vec<u8>)> {
        self.0.rasterize_glyph(params, bounds)
    }

    fn recommended_rendering_mode(&self, font: FontId, size: Pixels) -> TextRenderingMode {
        self.0.recommended_rendering_mode(font, size)
    }
}

/// The characters of the first row that take room, each with the column its
/// glyph is drawn in, from left to right.
fn drawn_in_columns(line: &str) -> Vec<(char, f32)> {
    let fonts = Arc::new(RightToLeft(NoopTextSystem::new()));
    let mut cx = TestAppContext::build_with_text_system(TestDispatcher::new(0), None, fonts);
    let pane = Pane::lines(vec![line.to_string()], &mut cx);
    let mut drawn = pane.frame(|frame| {
        let mut drawn = Vec::new();
        for piece in &frame.rows[0].text {
            for glyph in piece.text.runs.iter().flat_map(|run| run.glyphs.iter()) {
                let c = piece.text.text[glyph.index..].chars().next();
                let c = c.expect("a glyph is of a character");
                if columns::width(c) > 0 {
                    let x = piece.left + glyph.position.x - frame.text.left();
                    drawn.push((c, x / frame.column_width));
                }
            }
        }
        drawn
    });
    drawn.sort_by(|one, other| one.1.total_cmp(&other.1));
    cx.quit();
    drawn
}

/// Hebrew, and any text after U+202E: no letter lies on another one.
#[test]
fn letters_drawn_from_right_to_left_are_each_in_their_column() {
    for line in [
        "user=\u{5d9}\u{5e9}\u{5e8}\u{5d0}\u{5dc} id=1",
        "\u{5e9}\u{5dc}\u{5d5}\u{5dd}|after",
        "a \u{5e9}\u{5c1}\u{5b8}\u{5dc}\u{5d5}\u{5b9}\u{5dd} b",
        "user \u{202e}abcdef\u{202c} logged in",
    ] {
        let drawn = drawn_in_columns(line);
        let letters: String = drawn.iter().map(|(c, _)| c).collect();
        let expected: String = line.chars().filter(|&c| columns::width(c) > 0).collect();
        assert_eq!(letters, expected, "from left to right in {line:?}");
        for (column, (c, at)) in drawn.iter().enumerate() {
            assert!(
                (at - column as f32).abs() < 0.01,
                "{line:?}: {c:?} is in column {at}, not {column}"
            );
        }
    }
}

// AC-6

#[gpui_kit::test]
fn ac6_a_frame_asks_once_for_each_visible_line_and_never_for_a_whole_line(cx: &mut TestAppContext) {
    let lines: Vec<String> = (0..40)
        .map(|index| match index % 3 {
            0 => ascii(2_000, index),
            1 => "要\t😀e\u{301}x".repeat(100),
            _ => format!("short {index}"),
        })
        .collect();
    let log = Noted::new(lines.clone());
    let (parts, whole) = (log.parts.clone(), log.whole.clone());
    let mut pane = Pane::new(log, cx);
    for (line, offset, column, column_offset) in [
        (0, 0.0, 0, 0.0),
        (7, 5.0, 0, 0.0),
        (7, 5.0, 300, 2.5),
        (20, 0.0, 1_500, 0.0),
        (13, 11.0, 777, 1.0),
    ] {
        pane.scroll_to(line, offset);
        pane.scroll_to_column(column, column_offset);
        let at = format!("line {line}, column {column}");
        pane.assert_column(
            ColumnPosition {
                column,
                offset: column_offset,
            },
            &at,
        );
        parts.take();
        pane.act(|_, _| {});

        let asked = parts.take();
        let mut asked_lines: Vec<u64> = asked.iter().map(|(line, _)| *line).collect();
        asked_lines.sort_unstable();
        let rows: Vec<u64> = pane.frame(|frame| frame.rows.iter().map(|row| row.line).collect());
        assert_eq!(asked_lines, rows, "{at}: lines asked for");
        let visible = pane.visible_columns();
        for (line, columns) in &asked {
            assert!(
                columns.start <= column,
                "{at}: line {line} asked for {columns:?}, which misses column {column}"
            );
            assert!(
                columns.end.saturating_sub(columns.start) <= visible + 512,
                "{at}: line {line} asked for {columns:?} with {visible} columns visible"
            );
        }
        pane.assert_drawn(&lines);
    }
    pane.press("end");
    pane.wheel(-100.0, 0.0);
    pane.press("secondary-right");
    assert_eq!(*whole.borrow(), Vec::<u64>::new(), "whole lines were read");
}

#[gpui_kit::test]
fn ac6_wide_characters_cut_by_either_edge_are_drawn(cx: &mut TestAppContext) {
    let lines = vec!["要".repeat(500), "a要".repeat(300), "😀".repeat(500)];
    let mut pane = Pane::lines(lines.clone(), cx);
    pane.assert_drawn(&lines);
    for (column, offset) in [(11, 0.0), (11, 3.0), (12, 4.0), (101, 1.0), (100, 5.5)] {
        pane.scroll_to_column(column, offset);
        pane.assert_column(ColumnPosition { column, offset }, "after scroll_to_column");
        pane.assert_drawn(&lines);
    }
}

// AC-7

#[gpui_kit::test]
fn ac7_line_numbers_stay_and_the_text_keeps_clear_of_them_and_the_scrollbar(
    cx: &mut TestAppContext,
) {
    let mut pane = Pane::lines(long_lines(200, 1_000), cx);
    let layout = |pane: &Pane| {
        pane.frame(|frame| {
            let numbers: Vec<String> = frame
                .rows
                .iter()
                .map(|row| row.number.text.to_string())
                .collect();
            (frame.bounds, frame.text, frame.track, numbers)
        })
    };
    let before = layout(&pane);
    pane.wheel(-300.0, 0.0);
    assert_ne!(pane.column(), ColumnPosition::default());
    assert_eq!(layout(&pane), before, "after scrolling sideways");
    pane.press("secondary-right");
    assert_eq!(layout(&pane), before, "at the end of the lines");
    pane.frame(|frame| {
        let widest = frame
            .rows
            .iter()
            .map(|row| f32::from(row.number.width()))
            .fold(0.0, f32::max);
        assert!(f32::from(frame.text.left() - frame.bounds.left()) > widest);
        assert_eq!(frame.text.right(), frame.track.left());
        assert_eq!(frame.track.right(), frame.bounds.right());
    });
}

// AC-8

#[gpui_kit::test]
fn ac8_an_event_moves_the_log_along_its_larger_axis_only(cx: &mut TestAppContext) {
    let mut pane = Pane::lines(long_lines(100, 1_000), cx);
    for (x, y, pixels, line) in [
        (-30.0, -10.0, 30.0, (0, 0.0)),
        (-10.0, -30.0, 30.0, (1, 10.0)),
        (-20.0, -20.0, 30.0, (2, 10.0)),
        (12.0, -5.0, 18.0, (2, 10.0)),
        (-7.0, 7.0, 18.0, (2, 3.0)),
        (0.5, -100.0, 18.0, (7, 3.0)),
        (-0.5, 0.25, 18.5, (7, 3.0)),
    ] {
        pane.wheel(x, y);
        let when = format!("after ({x}, {y})");
        assert_eq!(pane.position(), line, "{when}");
        pane.assert_column(pane.at(pixels), &when);
    }
}

#[gpui_kit::test]
fn ac8_the_text_moves_by_exactly_the_distance(cx: &mut TestAppContext) {
    let lines = long_lines(5, 1_000);
    let mut pane = Pane::lines(lines.clone(), cx);
    let mut pixels = 0.0;
    for distance in [13.5, 0.25, 1.0, 100.0, -27.75, 6.0] {
        let before = pane.x_of(0, 40);
        pane.wheel(-distance, 0.0);
        pixels += f64::from(distance);
        let when = format!("after {distance} pixels");
        pane.assert_column(pane.at(pixels), &when);
        let moved = before - pane.x_of(0, 40);
        assert!(
            (moved - distance).abs() < 0.01,
            "{when}: the text moved by {moved}"
        );
        pane.assert_drawn(&lines);
    }
}

#[gpui_kit::test]
fn ac8_single_pixels_at_column_99_999_000(cx: &mut TestAppContext) {
    let mut pane = Pane::new(Wide::new(3, 100_000_000), cx);
    pane.scroll_to_column(99_999_000, 0.0);
    let start = ColumnPosition {
        column: 99_999_000,
        offset: 0.0,
    };
    pane.assert_column(start, "after scroll_to_column");
    let base = pane.pixels(start);
    let x = pane.x_of(1, 99_999_003);
    for step in 1..=13 {
        pane.wheel(-1.0, 0.0);
        let when = format!("after {step} pixels right");
        pane.assert_column(pane.at(base + f64::from(step)), &when);
        let moved = x - pane.x_of(1, 99_999_003);
        assert!(
            (moved - step as f32).abs() < 0.01,
            "{when}: the text moved by {moved}"
        );
    }
    for step in (0..13).rev() {
        pane.wheel(1.0, 0.0);
        pane.assert_column(pane.at(base + f64::from(step)), "on the way back");
    }
    pane.assert_column(start, "back at the start");
}

// AC-9

#[gpui_kit::test]
fn ac9_the_log_does_not_move_left_of_column_0(cx: &mut TestAppContext) {
    let lines = long_lines(5, 1_000);
    let mut pane = Pane::lines(lines.clone(), cx);
    pane.wheel(50.0, 0.0);
    pane.assert_column(ColumnPosition::default(), "from column 0");
    pane.scroll_to_column(1, 2.0);
    pane.wheel(100.0, 0.0);
    pane.assert_column(ColumnPosition::default(), "from column 1");
    pane.assert_drawn(&lines);
}

#[gpui_kit::test]
fn ac9_it_stops_where_the_longest_visible_line_ends(cx: &mut TestAppContext) {
    let lines = vec![ascii(200, 0), ascii(1_000, 1), ascii(50, 2)];
    let mut pane = Pane::lines(lines.clone(), cx);
    let end = pane.end_of(1_000);
    pane.wheel(-1e6, 0.0);
    pane.assert_column(end, "after a long way right");
    pane.wheel(-10.0, 0.0);
    pane.assert_column(end, "after more");

    let right = pane.frame(|frame| f32::from(frame.text.right()));
    let last = pane.x_of(1, 999);
    let width = pane.column_width() as f32;
    assert!(
        (last + width - right).abs() < 0.01,
        "the last column ends at {}, the text at {right}",
        last + width
    );
    pane.assert_drawn(&lines);

    pane.wheel(30.0, 0.0);
    pane.assert_column(pane.at(pane.pixels(end) - 30.0), "30 pixels back");
    pane.wheel(-100.0, 0.0);
    pane.assert_column(end, "from 30 pixels before the end");
}

#[gpui_kit::test]
fn ac9_lines_that_fit_do_not_move(cx: &mut TestAppContext) {
    // 92 columns are 552 pixels, and the text is 556 wide.
    let mut pane = Pane::lines(vec![ascii(50, 0), ascii(92, 1)], cx);
    assert!(92.0 * pane.column_width() <= pane.text_width());
    pane.wheel(-100.0, 0.0);
    pane.assert_column(ColumnPosition::default(), "after scrolling right");
}

#[gpui_kit::test]
fn ac9_after_scrolling_down_from_a_long_line_to_short_ones(cx: &mut TestAppContext) {
    let mut pane = Pane::lines(three_lengths(), cx);
    let end = pane.end_of(1_000);
    pane.wheel(-1e6, 0.0);
    pane.assert_column(end, "at the end of the long lines");

    // Lines 10 to 19 have 20 columns.
    pane.scroll_to(10, 0.0);
    pane.assert_column(end, "after scrolling down");
    pane.wheel(-10.0, 0.0);
    pane.assert_column(end, "it does not move further right");
    pane.wheel(10.0, 0.0);
    let back = pane.at(pane.pixels(end) - 10.0);
    pane.assert_column(back, "10 pixels left");
    pane.wheel(-30.0, 0.0);
    pane.assert_column(back, "it does not move right again");
}

// AC-10

#[gpui_kit::test]
fn ac10_keys_move_sideways_and_keep_the_limits(cx: &mut TestAppContext) {
    let mut pane = Pane::lines(three_lengths(), cx);
    let width = pane.column_width();
    let page = ((pane.text_width() / width).floor() - 1.0).max(1.0) * width;
    let end = pane.pixels(pane.end_of(1_000));
    for (key, pixels) in [
        ("left", 0.0),
        ("alt-left", 0.0),
        ("right", 10.0 * width),
        ("right", 20.0 * width),
        ("left", 10.0 * width),
        ("alt-right", 10.0 * width + page),
        ("alt-left", 10.0 * width),
        ("alt-left", 0.0),
        ("secondary-right", end),
        ("right", end),
        ("alt-right", end),
        ("secondary-right", end),
        ("left", end - 10.0 * width),
        ("secondary-left", 0.0),
        ("secondary-left", 0.0),
    ] {
        pane.press(key);
        pane.assert_column(pane.at(pixels), &format!("after {key}"));
    }

    // From the middle.
    let middle = ColumnPosition {
        column: 500,
        offset: 2.5,
    };
    let from = pane.pixels(middle);
    pane.scroll_to_column(middle.column, middle.offset);
    pane.assert_column(middle, "in the middle");
    for (key, pixels) in [
        ("right", from + 10.0 * width),
        ("left", from),
        ("alt-right", from + page),
        ("alt-left", from),
        ("alt-left", from - page),
    ] {
        pane.press(key);
        pane.assert_column(pane.at(pixels), &format!("from the middle, after {key}"));
    }
    pane.scroll_to_column(middle.column, middle.offset);
    pane.press("secondary-left");
    pane.assert_column(ColumnPosition::default(), "after cmd-left from the middle");

    // Close to both ends.
    let near_end = pane.at(end - 3.0 * width);
    for key in ["right", "alt-right"] {
        pane.scroll_to_column(near_end.column, near_end.offset);
        pane.press(key);
        pane.assert_column(pane.at(end), &format!("after {key} near the end"));
    }
    for key in ["left", "alt-left"] {
        pane.scroll_to_column(3, 1.0);
        pane.press(key);
        pane.assert_column(
            ColumnPosition::default(),
            &format!("after {key} near column 0"),
        );
    }
}

#[gpui_kit::test]
fn ac10_cmd_right_goes_to_the_end_of_the_longest_visible_line(cx: &mut TestAppContext) {
    let mut pane = Pane::lines(three_lengths(), cx);
    pane.press("secondary-right");
    pane.assert_column(pane.end_of(1_000), "with lines of 1,000 columns");
    // Lines 25 to 34 have 200 columns: the log is further right than their end.
    pane.scroll_to(25, 0.0);
    pane.press("secondary-right");
    pane.assert_column(pane.end_of(200), "with lines of 200 columns");
    // Lines 8 to 17 have 20 columns, and fit.
    pane.scroll_to(8, 0.0);
    pane.press("secondary-right");
    pane.assert_column(ColumnPosition::default(), "with lines that fit");
}

#[gpui_kit::test]
fn ac10_left_and_right_are_stopped_beyond_the_end(cx: &mut TestAppContext) {
    let mut pane = Pane::lines(three_lengths(), cx);
    let width = pane.column_width();
    pane.press("secondary-right");
    let end = pane.end_of(1_000);
    // Lines 10 to 19 have 20 columns.
    pane.scroll_to(10, 0.0);
    for key in ["right", "alt-right"] {
        pane.press(key);
        pane.assert_column(end, &format!("after {key}"));
    }
    pane.press("left");
    pane.assert_column(pane.at(pane.pixels(end) - 10.0 * width), "after left");
}

#[gpui_kit::test]
fn ac10_option_moves_at_least_one_column(cx: &mut TestAppContext) {
    let mut pane = Pane::lines(three_lengths(), cx);
    let width = pane.column_width();
    let gutter = pane.frame(|frame| f32::from(frame.text.left() - frame.bounds.left()));
    let scrollbar = pane.frame(|frame| f32::from(frame.track.size.width));
    // Text of 9 pixels is 1 whole column, of 15 pixels 2 whole columns.
    for text_width in [9.0, 15.0] {
        pane.resize(gutter + text_width + scrollbar, HEIGHT + BOTTOM);
        pane.press("secondary-left");
        assert_eq!(pane.text_width(), f64::from(text_width));
        pane.press("alt-right");
        pane.assert_column(pane.at(width), &format!("{text_width} pixels, one step"));
        pane.press("alt-right");
        pane.assert_column(
            pane.at(2.0 * width),
            &format!("{text_width} pixels, two steps"),
        );
        pane.press("alt-left");
        pane.assert_column(pane.at(width), &format!("{text_width} pixels, back"));
    }
}

// AC-11

#[gpui_kit::test]
fn ac11_moving_vertically_does_not_move_sideways(cx: &mut TestAppContext) {
    let mut pane = Pane::lines(three_lengths(), cx);
    let at = ColumnPosition {
        column: 700,
        offset: 2.5,
    };
    pane.scroll_to_column(at.column, at.offset);
    pane.assert_column(at, "after scroll_to_column");
    pane.wheel(0.0, -50.0);
    assert_eq!(pane.position(), (2, 10.0));
    pane.assert_column(at, "after the wheel");
    for key in [
        "down",
        "pagedown",
        "end",
        "up",
        "pageup",
        "home",
        "secondary-down",
        "secondary-up",
    ] {
        pane.press(key);
        pane.assert_column(at, &format!("after {key}"));
    }
    // Lines that are all far shorter: the rows look empty.
    pane.scroll_to(10, 0.0);
    pane.assert_column(at, "after scrolling to short lines");
    assert!(
        pane.texts().iter().all(String::is_empty),
        "rows show {:?}",
        pane.texts()
    );
    pane.scroll_to(30, 5.0);
    pane.assert_column(at, "after scroll_to");
}

#[gpui_kit::test]
fn ac11_more_lines_do_not_move_sideways(cx: &mut TestAppContext) {
    let lines = long_lines(20, 1_000);
    let mut pane = Pane::lines(lines.clone(), cx);
    let at = ColumnPosition {
        column: 300,
        offset: 1.5,
    };
    pane.scroll_to_column(at.column, at.offset);
    let mut more = lines;
    more.extend(long_lines(500, 30));
    pane.set_source(Lines::new(more));
    pane.assert_column(at, "after more lines");
    pane.press("end");
    pane.assert_column(at, "at the end of the new lines");
}

#[gpui_kit::test]
fn ac11_a_window_that_changes_size_does_not_move_sideways(cx: &mut TestAppContext) {
    let mut pane = Pane::lines(three_lengths(), cx);
    pane.wheel(-1e6, 0.0);
    let end = pane.end_of(1_000);
    pane.assert_column(end, "at the end");
    for (width, height) in [
        (WIDTH + 300.0, HEIGHT + BOTTOM),
        (WIDTH - 300.0, HEIGHT + BOTTOM),
        (WIDTH, HEIGHT + BOTTOM + 300.0),
        (WIDTH, 60.0),
        (WIDTH, HEIGHT + BOTTOM),
    ] {
        pane.resize(width, height);
        pane.assert_column(end, &format!("at {width}x{height}"));
    }
}

#[gpui_kit::test]
fn ac11_a_new_log_view_starts_at_column_0(cx: &mut TestAppContext) {
    let pane = Pane::lines(long_lines(3, 1_000), cx);
    pane.assert_column(ColumnPosition::default(), "at the start");
}

// AC-12

#[track_caller]
fn assert_scrollbar_below_rows(pane: &Pane) {
    pane.frame(|frame| {
        assert_eq!(
            frame.bounds,
            Bounds::new(point(px(0.), px(ABOVE)), size(px(WIDTH), px(HEIGHT)))
        );
        assert_eq!(
            frame.bottom_track,
            Bounds::from_corners(
                point(frame.text.left(), px(ABOVE + HEIGHT)),
                point(frame.track.left(), px(ABOVE + HEIGHT + BOTTOM)),
            )
        );
        assert_eq!(frame.text.bottom(), frame.bounds.bottom());
        assert_eq!(frame.track.bottom(), frame.bounds.bottom());
        assert_eq!(frame.track.right(), frame.bounds.right());
        for row in &frame.rows {
            assert!(row.top < frame.bounds.bottom(), "row {} is below", row.line);
        }
    });
}

#[gpui_kit::test]
fn ac12_a_log_that_fits_has_the_scrollbar_at_the_bottom(cx: &mut TestAppContext) {
    let pane = Pane::lines(vec!["short".to_string(); 3], cx);
    assert_scrollbar_below_rows(&pane);
    assert_eq!(pane.texts(), vec!["short"; 3]);
    assert_eq!(pane.bottom_thumb(), None);
}

#[gpui_kit::test]
fn ac12_a_log_that_does_not_fit_has_the_scrollbar_at_the_bottom(cx: &mut TestAppContext) {
    let mut pane = Pane::lines(long_lines(100, 1_000), cx);
    assert_scrollbar_below_rows(&pane);
    assert_eq!(pane.frame(|frame| frame.rows.len()), 10);
    assert!(pane.bottom_thumb().is_some());
    pane.scroll_to(50, 5.0);
    assert_scrollbar_below_rows(&pane);
    assert_eq!(pane.frame(|frame| frame.rows.len()), 11);
    pane.press("end");
    assert_scrollbar_below_rows(&pane);
    pane.frame(|frame| {
        let last = frame.rows.last().unwrap();
        assert_eq!(last.line, 99);
        assert_eq!(last.top + px(LINE), frame.bounds.bottom());
    });
}

// AC-13

#[gpui_kit::test]
fn ac13_no_thumb_while_every_visible_line_fits_at_column_0(cx: &mut TestAppContext) {
    let mut pane = Pane::lines(three_lengths(), cx);
    // Lines 8 to 17 have 20 columns.
    pane.scroll_to(8, 0.0);
    assert_eq!(pane.bottom_thumb(), None);
    pane.mouse_down(pane.on_bottom(100.0));
    pane.mouse_move(pane.on_bottom(300.0));
    pane.mouse_up(pane.on_bottom(300.0));
    pane.assert_column(ColumnPosition::default(), "after a drag on the scrollbar");
    // Line 4 has 1,000.
    pane.scroll_to(4, 0.0);
    assert!(pane.bottom_thumb().is_some(), "no thumb for a long line");
}

#[gpui_kit::test]
fn ac13_a_line_that_does_not_fit_gives_a_thumb(cx: &mut TestAppContext) {
    let mut pane = Pane::lines(long_lines(3, 1_000), cx);
    let track = pane.bottom_track_width();
    let text = pane.text_width() as f32;
    let content = 1_000.0 * pane.column_width() as f32;
    let length = track * text / content;
    assert!(length > MIN_THUMB);
    pane.assert_bottom_thumb(0.0, length, "at column 0");
    pane.wheel(-600.0, 0.0);
    let start = track * 600.0 / content;
    pane.assert_bottom_thumb(start, start + length, "600 pixels right");
    pane.wheel(-1e6, 0.0);
    pane.assert_bottom_thumb(track - length, track, "at the end");
}

#[gpui_kit::test]
fn ac13_a_position_off_column_0_gives_a_thumb(cx: &mut TestAppContext) {
    let mut pane = Pane::lines(three_lengths(), cx);
    pane.wheel(-100.0, 0.0);
    // Lines 8 to 17 have 20 columns: they fit, but the log is 100 pixels right.
    pane.scroll_to(8, 0.0);
    let track = pane.bottom_track_width();
    let text = pane.text_width() as f32;
    let content = 100.0 + text;
    pane.assert_bottom_thumb(
        track * 100.0 / content,
        track,
        "100 pixels right of lines that fit",
    );
}

#[gpui_kit::test]
fn ac13_the_thumb_is_at_least_24_pixels_long(cx: &mut TestAppContext) {
    let mut pane = Pane::new(Wide::new(3, 100_000_000), cx);
    let track = pane.bottom_track_width();
    pane.assert_bottom_thumb(0.0, MIN_THUMB, "at column 0");
    pane.press("secondary-right");
    pane.assert_bottom_thumb(track - MIN_THUMB, track, "at the end");
}

// AC-14

#[gpui_kit::test]
fn ac14_dragging_the_thumb_reaches_both_ends_exactly(cx: &mut TestAppContext) {
    let mut pane = Pane::new(Wide::new(3, 100_000_000), cx);
    let track = pane.bottom_track_width();
    pane.assert_bottom_thumb(0.0, MIN_THUMB, "at the start");

    pane.mouse_down(pane.on_bottom(10.0));
    pane.mouse_move(pane.on_bottom(track - 14.0));
    pane.assert_column(pane.end_of(100_000_000), "at the right end");
    pane.assert_bottom_thumb(track - MIN_THUMB, track, "at the right end");

    pane.mouse_move(pane.on_bottom(10.0));
    pane.assert_column(ColumnPosition::default(), "at the left end");

    pane.mouse_move(pane.on_bottom(track + 100.0));
    pane.assert_column(pane.end_of(100_000_000), "right of the scrollbar");
    pane.mouse_move(pane.on_bottom(-100.0));
    pane.assert_column(ColumnPosition::default(), "left of the scrollbar");
    assert_eq!(pane.position(), (0, 0.0));
}

#[gpui_kit::test]
fn ac14_the_thumb_follows_the_pointer(cx: &mut TestAppContext) {
    let mut pane = Pane::lines(long_lines(3, 1_000), cx);
    pane.mouse_down(pane.on_bottom(10.0));
    for x in [40.0, 210.0, 75.5] {
        pane.mouse_move(pane.on_bottom(x));
        let (left, _) = pane.bottom_thumb().unwrap();
        assert!((left - (x - 10.0)).abs() < 0.01, "thumb at {left} for {x}");
    }
    // Also above the scrollbar, over the rows.
    for x in [150.0, 60.0] {
        let over_rows = point(pane.on_bottom(x).x, px(ABOVE + 50.0));
        pane.mouse_move(over_rows);
        let (left, _) = pane.bottom_thumb().unwrap();
        assert!(
            (left - (x - 10.0)).abs() < 0.01,
            "thumb at {left} for {x} over the rows"
        );
    }
}

#[gpui_kit::test]
fn ac14_a_drag_continues_outside_the_scrollbar_until_released(cx: &mut TestAppContext) {
    let mut pane = Pane::new(Wide::new(3, 100_000_000), cx);
    let track = pane.bottom_track_width();
    pane.mouse_down(pane.on_bottom(10.0));
    let halfway = point(
        pane.on_bottom((track - MIN_THUMB) / 2.0 + 10.0).x,
        px(ABOVE + 100.0),
    );
    pane.mouse_move(halfway);
    let column = pane.column();
    assert!(
        (49_000_000..51_000_000).contains(&column.column),
        "at {column:?}"
    );

    pane.mouse_up(halfway);
    pane.mouse_move(pane.on_bottom(10.0));
    pane.assert_column(column, "after the release");
}

#[gpui_kit::test]
fn ac14_a_release_the_window_never_saw_ends_the_drag(cx: &mut TestAppContext) {
    let mut pane = Pane::new(Wide::new(3, 100_000_000), cx);
    pane.mouse_down(pane.on_bottom(10.0));
    let elsewhere = pane.on_bottom(100.0);
    pane.act(|window, cx| window.pointer_move(elsewhere, None, cx));
    pane.mouse_move(pane.on_bottom(150.0));
    pane.assert_column(ColumnPosition::default(), "after the drag");
}

#[gpui_kit::test]
fn ac14_grabbing_the_thumb_does_not_move_the_log(cx: &mut TestAppContext) {
    let mut pane = Pane::new(Wide::new(3, 100_000_000), cx);
    let at = ColumnPosition {
        column: 12_345_678,
        offset: 4.5,
    };
    pane.scroll_to_column(at.column, at.offset);
    pane.assert_column(at, "after scroll_to_column");
    let (left, _) = pane.bottom_thumb().unwrap();
    pane.mouse_down(pane.on_bottom(left + 5.0));
    pane.mouse_up(pane.on_bottom(left + 5.0));
    pane.assert_column(at, "after a press on the thumb");
}

#[gpui_kit::test]
fn ac14_a_press_next_to_the_thumb_centers_it_there(cx: &mut TestAppContext) {
    let mut pane = Pane::lines(long_lines(3, 1_000), cx);
    let track = pane.bottom_track_width();
    pane.mouse_down(pane.on_bottom(150.0));
    let (left, right) = pane.bottom_thumb().unwrap();
    assert!(
        ((left + right) / 2.0 - 150.0).abs() < 0.01,
        "thumb at {left}..{right}"
    );
    // The same press goes on as a drag.
    pane.mouse_move(pane.on_bottom(track));
    pane.assert_column(pane.end_of(1_000), "after the drag");
}

#[gpui_kit::test]
fn ac14_a_press_on_the_text_or_with_another_button_does_not_drag(cx: &mut TestAppContext) {
    let mut pane = Pane::lines(long_lines(3, 1_000), cx);
    let track = pane.bottom_track_width();
    pane.mouse_down(point(px(300.), px(ABOVE + 30.)));
    pane.mouse_move(pane.on_bottom(track));
    pane.mouse_up(pane.on_bottom(track));
    pane.assert_column(ColumnPosition::default(), "after a press on the text");

    let target = pane.on_bottom(150.0);
    pane.act(|window, cx| window.pointer_down(target, MouseButton::Right, cx));
    pane.mouse_move(pane.on_bottom(track));
    pane.assert_column(
        ColumnPosition::default(),
        "after a press with the right button",
    );
}
