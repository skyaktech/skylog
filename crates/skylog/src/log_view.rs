//! The log pane: draws the visible lines, scrolls with wheel, keys and
//! scrollbar. Uses gpui only, no component library, and knows nothing about
//! where lines come from.

use std::{
    rc::Rc,
    time::{Duration, Instant},
};

use gpui_kit::{
    App, Bounds, ContentMask, Context, DispatchPhase, Element, ElementId, Entity, FocusHandle,
    Focusable, Font, GlobalElementId, Hitbox, HitboxBehavior, Hsla, InspectorElementId,
    IntoElement, KeyBinding, LayoutId, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent,
    Pixels, Render, ScrollEvent, ShapedLine, SharedString, Style, TestSupportExt as _, TextAlign,
    TextRun, Window, actions, div, fill, point, prelude::*, px, relative, size,
};
use skylog_core::{
    scroll::{ScrollPosition, Viewport},
    source::LineSource,
};

actions!(
    log_view,
    [LineUp, LineDown, PageUp, PageDown, GoToStart, GoToEnd]
);

/// The element id of the pane.
pub const ID: &str = "log-view";
const KEY_CONTEXT: &str = "LogView";

const GUTTER_PADDING: Pixels = px(10.);
const SCROLLBAR_WIDTH: Pixels = px(12.);
const MIN_THUMB_HEIGHT: Pixels = px(24.);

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
    focus_handle: FocusHandle,
    /// While the thumb is dragged: how far below its top edge it was grabbed.
    grabbed_at: Option<Pixels>,
    frame: Option<Rc<Frame>>,
    draw_time: Duration,
}

/// What one frame shows. Painting and mouse handling both read it, so a click
/// always lands on what is on screen.
pub struct Frame {
    pub bounds: Bounds<Pixels>,
    pub rows: Vec<Row>,
    /// Where log text may appear: between line numbers and scrollbar.
    pub text: Bounds<Pixels>,
    pub track: Bounds<Pixels>,
    /// `None` when the whole log fits.
    pub thumb: Option<Bounds<Pixels>>,
}

pub struct Row {
    /// Counted from 0. On screen it is one more.
    pub line: u64,
    /// Top edge in window coordinates. Above the pane for a partly hidden line.
    pub top: Pixels,
    pub number: ShapedLine,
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
            focus_handle: cx.focus_handle(),
            grabbed_at: None,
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

    /// Grabs the thumb. A press next to it first centers it on the pointer.
    fn press_scrollbar(&mut self, y: Pixels, cx: &mut Context<Self>) {
        let Some(thumb) = self.frame.as_ref().and_then(|frame| frame.thumb) else {
            return;
        };
        let on_thumb = (thumb.top()..thumb.bottom()).contains(&y);
        self.grabbed_at = Some(if on_thumb {
            y - thumb.top()
        } else {
            thumb.size.height / 2.
        });
        self.drag_scrollbar(y, cx);
    }

    fn drag_scrollbar(&mut self, y: Pixels, cx: &mut Context<Self>) {
        let (Some(grabbed_at), Some(frame)) = (self.grabbed_at, self.frame.clone()) else {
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
        self.grabbed_at = None;
    }

    /// Fits the scroll position to `bounds` and shapes the visible lines.
    fn lay_out(&mut self, bounds: Bounds<Pixels>, window: &mut Window) -> Rc<Frame> {
        self.viewport.line_count = self.source.line_count();
        self.viewport.height = bounds.size.height.into();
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

        let mut top = bounds.top() - px(self.position.offset);
        let visible = self.viewport.visible_lines(self.position);
        let rows = visible
            .map(|line| {
                let row = Row {
                    line,
                    top,
                    number: shape((line + 1).to_string(), style.line_number),
                    text: shape(self.source.line(line).unwrap_or_default(), style.text),
                };
                top += style.line_height;
                row
            })
            .collect();

        let track = Bounds::new(
            point(bounds.right() - SCROLLBAR_WIDTH, bounds.top()),
            size(SCROLLBAR_WIDTH, bounds.size.height),
        );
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
        let text_left = bounds.left() + gutter_width + GUTTER_PADDING * 2.;
        let frame = Rc::new(Frame {
            bounds,
            rows,
            text: Bounds::from_corners(
                point(text_left, bounds.top()),
                point(track.left().max(text_left), bounds.bottom()),
            ),
            track,
            thumb,
        });
        self.frame = Some(frame.clone());
        frame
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
            let numbers_right = frame.text.left() - GUTTER_PADDING;
            for row in &frame.rows {
                let left = numbers_right - row.number.width();
                paint(&row.number, left, row.top, window);
            }
            let mask = Some(ContentMask { bounds: frame.text });
            window.with_content_mask(mask, |window| {
                for row in &frame.rows {
                    paint(&row.text, frame.text.left(), row.top, window);
                }
            });
            if let Some(thumb) = frame.thumb {
                let thumb = thumb.inset(px(2.));
                window.paint_quad(fill(thumb, style.thumb).corner_radii(thumb.size.width / 2.));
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
                    let delta = event.delta.pixel_delta(view.style.line_height);
                    view.scroll_by(-delta.y, cx);
                });
                cx.stop_propagation();
            }
        });

        let view = self.view.clone();
        let scrollbar = prepainted.scrollbar.clone();
        window.on_mouse_event(move |event: &MouseDownEvent, phase, window, cx| {
            if phase == DispatchPhase::Bubble
                && event.button == MouseButton::Left
                && scrollbar.is_hovered(window)
            {
                view.update(cx, |view, cx| view.press_scrollbar(event.position.y, cx));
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
                        view.drag_scrollbar(event.position.y, cx);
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
