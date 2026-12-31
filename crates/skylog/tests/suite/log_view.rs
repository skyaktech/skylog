use std::{
    cell::{Cell, RefCell},
    rc::Rc,
};

use gpui_kit::{
    AnyWindowHandle, App, AppContext as _, Context, Entity, Focusable as _, IntoElement,
    MouseButton, ParentElement as _, Pixels, Point, Render, ScrollDelta, Styled as _,
    TestAppContext, Window,
    base::Root,
    black, div, font, point, px, size,
    test::{TestEventExt as _, TestWindowExt as _},
};
use skylog::log_view::{self, Frame, LogStyle, LogView};
use skylog_core::{
    scroll::ScrollPosition,
    source::{LineSource, SyntheticLog},
};

const BILLION: u64 = 1_000_000_000;
const LINE: f32 = 20.0;
/// Height of the pane: 10.5 lines.
const HEIGHT: f32 = 210.0;
const WIDTH: f32 = 600.0;
const ABOVE: f32 = 50.0;
/// Height of the scrollbar at the bottom, below the rows.
const BOTTOM: f32 = 12.0;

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
            font_size: px(12.),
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

    fn billion(cx: &'a mut TestAppContext) -> Self {
        Self::new(SyntheticLog::new(BILLION), cx)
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

    fn scroll(&mut self, delta: ScrollDelta) {
        self.act(|window, cx| window.scroll(log_view::ID, delta, cx));
    }

    fn scroll_pixels(&mut self, pixels: f32) {
        self.scroll(ScrollDelta::Pixels(point(px(0.), px(pixels))));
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

    fn scroll_to(&mut self, line: u64, offset: f32) {
        let view = self.view.clone();
        self.act(|_, cx| {
            view.update(cx, |view, cx| {
                view.scroll_to(ScrollPosition { line, offset }, cx);
            });
        });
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

    fn frame<R>(&self, read: impl FnOnce(&Frame) -> R) -> R {
        self.cx
            .read(|cx| read(self.view.read(cx).frame().expect("no frame yet")))
    }

    /// Line number, top edge within the pane and text of every row drawn.
    fn rows(&self) -> Vec<(String, f32, String)> {
        self.frame(|frame| {
            frame
                .rows
                .iter()
                .map(|row| {
                    (
                        row.number.text.to_string(),
                        (row.top - frame.bounds.top()).into(),
                        row.text
                            .iter()
                            .map(|piece| piece.text.text.to_string())
                            .collect(),
                    )
                })
                .collect()
        })
    }

    /// The part of a line of ASCII that is visible at column 0.
    fn visible(&self, line: String) -> String {
        let columns = self.frame(|frame| {
            (f32::from(frame.text.size.width) / f32::from(frame.column_width)).ceil() as usize
        });
        line.chars().take(columns).collect()
    }

    /// Center of the scrollbar, `y` pixels below the top of the pane.
    fn on_scrollbar(&self, y: f32) -> Point<Pixels> {
        self.frame(|frame| point(frame.track.center().x, frame.track.top() + px(y)))
    }

    /// Top and bottom of the thumb within the pane.
    fn thumb(&self) -> (f32, f32) {
        self.frame(|frame| {
            let thumb = frame.thumb.expect("no thumb");
            let top = frame.track.top();
            ((thumb.top() - top).into(), (thumb.bottom() - top).into())
        })
    }
}

/// A log whose length changes, and that notes which lines were read.
#[derive(Clone, Default)]
struct LiveLog {
    line_count: Rc<Cell<u64>>,
    reads: Rc<RefCell<Vec<u64>>>,
}

impl LiveLog {
    fn new(line_count: u64) -> Self {
        let log = Self::default();
        log.line_count.set(line_count);
        log
    }
}

impl LineSource for LiveLog {
    fn line_count(&self) -> u64 {
        self.line_count.get()
    }

    fn line(&self, index: u64) -> Option<String> {
        self.reads.borrow_mut().push(index);
        (index < self.line_count.get()).then(|| format!("line {index}"))
    }
}

#[gpui_kit::test]
fn the_first_frame_shows_the_first_lines(cx: &mut TestAppContext) {
    let pane = Pane::billion(cx);
    let log = SyntheticLog::new(BILLION);
    let expected: Vec<_> = (0..11)
        .map(|line| {
            (
                (line + 1).to_string(),
                line as f32 * LINE,
                pane.visible(log.line(line).unwrap()),
            )
        })
        .collect();
    assert_eq!(pane.rows(), expected);
    pane.frame(|frame| {
        assert_eq!(frame.bounds.origin, point(px(0.), px(ABOVE)));
        assert_eq!(frame.bounds.size, size(px(WIDTH), px(HEIGHT)));
    });
}

#[gpui_kit::test]
fn the_last_line_ends_on_the_bottom_edge(cx: &mut TestAppContext) {
    let mut pane = Pane::billion(cx);
    pane.press("end");
    let rows = pane.rows();
    assert_eq!(rows.len(), 11);
    let (number, top, text) = rows.last().unwrap();
    assert_eq!(number, "1000000000");
    assert_eq!(top + LINE, HEIGHT);
    let line = SyntheticLog::new(BILLION).line(BILLION - 1).unwrap();
    assert_eq!(*text, pane.visible(line));
}

#[gpui_kit::test]
fn every_pixel_counts_at_the_far_end(cx: &mut TestAppContext) {
    let mut pane = Pane::billion(cx);
    pane.press("end");
    let end = pane.end();
    for step in 1..=50 {
        pane.scroll_pixels(1.0);
        let hidden = (end.0 - pane.position().0) as f32 * LINE + end.1 - pane.position().1;
        assert_eq!(hidden, step as f32);
    }
    let rows = pane.rows();
    for (above, below) in rows.iter().zip(&rows[1..]) {
        assert_eq!(below.1 - above.1, LINE);
    }
    for _ in 1..=50 {
        pane.scroll_pixels(-1.0);
    }
    assert_eq!(pane.position(), end);
}

#[gpui_kit::test]
fn the_wheel_scrolls_by_pixels_and_by_lines(cx: &mut TestAppContext) {
    let mut pane = Pane::billion(cx);
    pane.scroll_pixels(-45.0);
    assert_eq!(pane.position(), (2, 5.0));
    assert_eq!(pane.rows()[0].1, -5.0);
    pane.scroll(ScrollDelta::Lines(point(0., -3.)));
    assert_eq!(pane.position(), (5, 5.0));
    pane.scroll_pixels(1e9);
    assert_eq!(pane.position(), (0, 0.0));
}

#[gpui_kit::test]
fn sideways_scrolling_does_not_move_lines(cx: &mut TestAppContext) {
    let mut pane = Pane::billion(cx);
    pane.scroll(ScrollDelta::Pixels(point(px(-80.), px(0.))));
    assert_eq!(pane.position(), (0, 0.0));
}

#[gpui_kit::test]
fn the_wheel_outside_the_pane_does_nothing(cx: &mut TestAppContext) {
    let mut pane = Pane::billion(cx);
    pane.act(|window, cx| {
        let position = point(px(100.), px(ABOVE / 2.));
        window.pointer_move(position, None, cx);
        window.dispatch_event(
            gpui_kit::InputEvent::to_platform_input(gpui_kit::ScrollEvent {
                position,
                delta: ScrollDelta::Pixels(point(px(0.), px(-100.))),
                ..Default::default()
            }),
            cx,
        );
    });
    assert_eq!(pane.position(), (0, 0.0));
}

#[gpui_kit::test]
fn keys_move_by_line_page_and_to_both_ends(cx: &mut TestAppContext) {
    let mut pane = Pane::billion(cx);
    let end = pane.end();
    // 10 full lines fit, so a page is 9.
    for (key, position) in [
        ("up", (0, 0.0)),
        ("down", (1, 0.0)),
        ("down", (2, 0.0)),
        ("up", (1, 0.0)),
        ("pagedown", (10, 0.0)),
        ("pageup", (1, 0.0)),
        ("pageup", (0, 0.0)),
        ("end", end),
        ("down", end),
        ("pagedown", end),
        ("home", (0, 0.0)),
        ("secondary-down", end),
        ("secondary-up", (0, 0.0)),
    ] {
        pane.press(key);
        assert_eq!(pane.position(), position, "after {key}");
    }
}

#[gpui_kit::test]
fn keys_need_focus(cx: &mut TestAppContext) {
    let mut pane = Pane::billion(cx);
    pane.act(|window, cx| window.blur(cx));
    pane.press("end");
    assert_eq!(pane.position(), (0, 0.0));
}

#[gpui_kit::test]
fn dragging_the_thumb_reaches_both_ends_exactly(cx: &mut TestAppContext) {
    let mut pane = Pane::billion(cx);
    assert_eq!(pane.thumb(), (0.0, 24.0));

    pane.mouse_down(pane.on_scrollbar(10.0));
    pane.mouse_move(pane.on_scrollbar(HEIGHT - 14.0));
    assert_eq!(pane.position(), pane.end());
    assert_eq!(pane.thumb(), (HEIGHT - 24.0, HEIGHT));

    pane.mouse_move(pane.on_scrollbar(10.0));
    assert_eq!(pane.position(), (0, 0.0));
}

#[gpui_kit::test]
fn the_thumb_follows_the_pointer(cx: &mut TestAppContext) {
    let mut pane = Pane::billion(cx);
    pane.mouse_down(pane.on_scrollbar(10.0));
    for y in [40.0, 110.0, 75.5] {
        pane.mouse_move(pane.on_scrollbar(y));
        let (top, _) = pane.thumb();
        assert!((top - (y - 10.0)).abs() < 0.01, "thumb at {top} for {y}");
    }
}

#[gpui_kit::test]
fn a_drag_continues_outside_the_scrollbar_until_released(cx: &mut TestAppContext) {
    let mut pane = Pane::billion(cx);
    pane.mouse_down(pane.on_scrollbar(10.0));
    pane.mouse_move(point(px(20.), px(ABOVE + 110.)));
    let halfway = pane.position();
    assert!((BILLION / 2 - 50_000_000..BILLION / 2 + 50_000_000).contains(&halfway.0));

    pane.mouse_up(point(px(20.), px(ABOVE + 110.)));
    pane.mouse_move(pane.on_scrollbar(10.0));
    assert_eq!(pane.position(), halfway);
}

#[gpui_kit::test]
fn a_release_the_window_never_saw_ends_the_drag(cx: &mut TestAppContext) {
    let mut pane = Pane::billion(cx);
    pane.mouse_down(pane.on_scrollbar(10.0));
    let elsewhere = pane.on_scrollbar(100.0);
    pane.act(|window, cx| window.pointer_move(elsewhere, None, cx));
    pane.mouse_move(pane.on_scrollbar(150.0));
    assert_eq!(pane.position(), (0, 0.0));
}

#[gpui_kit::test]
fn grabbing_the_thumb_does_not_move_the_log(cx: &mut TestAppContext) {
    let mut pane = Pane::billion(cx);
    pane.scroll_to(123_456_789, 7.0);
    let (top, _) = pane.thumb();
    pane.mouse_down(pane.on_scrollbar(top + 5.0));
    pane.mouse_up(pane.on_scrollbar(top + 5.0));
    assert_eq!(pane.position(), (123_456_789, 7.0));
}

#[gpui_kit::test]
fn a_press_on_the_track_centers_the_thumb_there(cx: &mut TestAppContext) {
    let mut pane = Pane::billion(cx);
    pane.mouse_down(pane.on_scrollbar(150.0));
    let (top, bottom) = pane.thumb();
    assert!(((top + bottom) / 2.0 - 150.0).abs() < 0.01);
    // The same press goes on as a drag.
    pane.mouse_move(pane.on_scrollbar(HEIGHT));
    assert_eq!(pane.position(), pane.end());
}

#[gpui_kit::test]
fn a_press_on_the_text_does_not_scroll(cx: &mut TestAppContext) {
    let mut pane = Pane::billion(cx);
    pane.mouse_down(point(px(300.), px(ABOVE + 150.)));
    pane.mouse_move(pane.on_scrollbar(HEIGHT));
    assert_eq!(pane.position(), (0, 0.0));
}

#[gpui_kit::test]
fn other_buttons_do_not_drag(cx: &mut TestAppContext) {
    let mut pane = Pane::billion(cx);
    let target = pane.on_scrollbar(150.0);
    pane.act(|window, cx| window.pointer_down(target, MouseButton::Right, cx));
    pane.mouse_move(pane.on_scrollbar(HEIGHT));
    assert_eq!(pane.position(), (0, 0.0));
}

#[gpui_kit::test]
fn a_short_log_has_no_thumb_and_does_not_scroll(cx: &mut TestAppContext) {
    let mut pane = Pane::new(SyntheticLog::new(3), cx);
    assert_eq!(pane.rows().len(), 3);
    pane.frame(|frame| assert!(frame.thumb.is_none()));
    pane.mouse_down(pane.on_scrollbar(150.0));
    pane.mouse_move(pane.on_scrollbar(200.0));
    pane.scroll_pixels(-500.0);
    pane.press("end");
    assert_eq!(pane.position(), (0, 0.0));
}

#[gpui_kit::test]
fn an_empty_log_shows_nothing(cx: &mut TestAppContext) {
    let mut pane = Pane::new(SyntheticLog::new(0), cx);
    pane.press("end");
    assert!(pane.rows().is_empty());
    pane.frame(|frame| assert!(frame.thumb.is_none()));
}

#[gpui_kit::test]
fn a_frame_reads_only_the_lines_it_shows(cx: &mut TestAppContext) {
    let log = LiveLog::new(BILLION);
    let reads = log.reads.clone();
    let mut pane = Pane::new(log, cx);
    pane.scroll_to(BILLION / 2, 5.0);
    reads.take();
    pane.act(|_, _| {});
    assert_eq!(
        reads.take(),
        (BILLION / 2..BILLION / 2 + 11).collect::<Vec<_>>()
    );
}

#[gpui_kit::test]
fn the_text_does_not_shift_sideways(cx: &mut TestAppContext) {
    let mut pane = Pane::billion(cx);
    let at_top = pane.frame(|frame| frame.text);
    pane.press("end");
    assert_eq!(pane.frame(|frame| frame.text), at_top);
}

#[gpui_kit::test]
fn text_stays_between_line_numbers_and_scrollbar(cx: &mut TestAppContext) {
    let mut pane = Pane::billion(cx);
    pane.press("end");
    pane.frame(|frame| {
        let widest = frame.rows.last().unwrap().number.width();
        assert!(frame.text.left() > frame.bounds.left() + widest);
        assert_eq!(frame.text.right(), frame.track.left());
        assert_eq!(frame.track.right(), frame.bounds.right());
    });
}

#[gpui_kit::test]
fn a_window_narrower_than_the_line_numbers_still_draws(cx: &mut TestAppContext) {
    let mut pane = Pane::billion(cx);
    pane.cx
        .simulate_window_resize(pane.window, size(px(30.), px(ABOVE + HEIGHT + BOTTOM)));
    pane.act(|_, _| {});
    assert_eq!(pane.frame(|frame| frame.text.size.width), px(0.));
    assert_eq!(pane.rows().len(), 11);
}

#[gpui_kit::test]
fn a_taller_window_stays_at_the_end(cx: &mut TestAppContext) {
    let mut pane = Pane::billion(cx);
    pane.press("end");
    pane.cx
        .simulate_window_resize(pane.window, size(px(WIDTH), px(ABOVE + 400. + BOTTOM)));
    pane.act(|_, _| {});
    assert_eq!(pane.position(), (BILLION - 20, 0.0));
    assert_eq!(pane.rows().last().unwrap().0, "1000000000");
}

#[gpui_kit::test]
fn a_shorter_window_keeps_its_first_line(cx: &mut TestAppContext) {
    let mut pane = Pane::billion(cx);
    pane.scroll_to(500, 3.0);
    pane.cx
        .simulate_window_resize(pane.window, size(px(WIDTH), px(ABOVE + 60. + BOTTOM)));
    pane.act(|_, _| {});
    assert_eq!(pane.position(), (500, 3.0));
    assert_eq!(pane.rows().len(), 4);
}

#[gpui_kit::test]
fn the_view_follows_a_log_that_changes_length(cx: &mut TestAppContext) {
    let log = LiveLog::new(1_000);
    let line_count = log.line_count.clone();
    let mut pane = Pane::new(log, cx);
    pane.press("end");

    line_count.set(2_000);
    pane.act(|_, _| {});
    assert_eq!(pane.position(), (989, 10.0));
    pane.press("end");
    assert_eq!(pane.rows().last().unwrap().0, "2000");

    line_count.set(5);
    pane.act(|_, _| {});
    assert_eq!(pane.position(), (0, 0.0));
    assert_eq!(pane.rows().len(), 5);
}

/// As with `Follow` on. The thumb gets shorter with each line that comes.
#[gpui_kit::test]
fn a_thumb_held_at_the_kept_end_leaves_it_only_when_it_is_dragged_up(cx: &mut TestAppContext) {
    let mut pane = Pane::new(SyntheticLog::new(20), cx);
    let view = pane.view.clone();
    pane.act(|_, cx| view.update(cx, |view, cx| view.keep_at_end(true, cx)));
    let left = Rc::new(Cell::new(false));
    let has_left = left.clone();
    let _subscription = pane
        .cx
        .update(|cx| cx.subscribe(&view, move |_, _: &log_view::LeftEnd, _| has_left.set(true)));
    let (top, bottom) = pane.thumb();
    let held = pane.on_scrollbar((top + bottom) / 2.0);
    pane.mouse_down(held);

    let ways = [
        ("sideways", 1.0, 0.0),
        ("back", 0.0, 0.0),
        ("down", 0.0, 3.0),
    ];
    for (count, (way, x, y)) in (25..).step_by(5).zip(ways) {
        pane.set_source(LiveLog::new(count));
        assert_eq!(pane.position(), pane.end(), "{count} lines");
        pane.mouse_move(held + point(px(x), px(y)));
        assert_eq!(pane.position(), pane.end(), "{count} lines, moved {way}");
        assert!(
            !left.get(),
            "{count} lines, moved {way}: it is kept no longer"
        );
    }
    pane.mouse_move(held - point(px(0.), px(60.)));
    assert_ne!(pane.position(), pane.end(), "dragged up");
    assert!(left.get(), "dragged up: it is still kept");
}

#[gpui_kit::test]
fn a_log_that_shrinks_to_fit_during_a_drag_stays_put(cx: &mut TestAppContext) {
    let log = LiveLog::new(1_000);
    let line_count = log.line_count.clone();
    let mut pane = Pane::new(log, cx);
    pane.mouse_down(pane.on_scrollbar(10.0));
    pane.mouse_move(pane.on_scrollbar(100.0));
    assert_ne!(pane.position(), (0, 0.0));

    line_count.set(5);
    pane.act(|_, _| {});
    pane.mouse_move(pane.on_scrollbar(150.0));
    assert_eq!(pane.position(), (0, 0.0));
    assert_eq!(pane.rows().len(), 5);
}

#[gpui_kit::test]
fn only_real_movement_asks_for_a_new_frame(cx: &mut TestAppContext) {
    let pane = Pane::billion(cx);
    let notified = Rc::new(Cell::new(0));
    let count = notified.clone();
    let view = pane.view.clone();
    pane.cx
        .update(|cx| cx.observe(&view, move |_, _| count.set(count.get() + 1)))
        .detach();
    pane.cx
        .update(|cx| view.update(cx, |view, cx| view.scroll_by(px(-10.), cx)));
    assert_eq!(notified.get(), 0);
    pane.cx
        .update(|cx| view.update(cx, |view, cx| view.scroll_by(px(10.), cx)));
    assert_eq!(notified.get(), 1);
}

impl Pane<'_> {
    fn set_source(&mut self, source: impl LineSource + 'static) {
        let view = self.view.clone();
        let source: Rc<dyn LineSource> = Rc::new(source);
        self.act(|_, cx| view.update(cx, |view, cx| view.set_source(source, cx)));
    }
}

#[gpui_kit::test]
fn ac18_more_lines_keep_a_position_in_the_middle_of_a_line(cx: &mut TestAppContext) {
    let mut pane = Pane::new(SyntheticLog::new(1_000), cx);
    pane.scroll_to(500, 7.0);
    pane.set_source(LiveLog::new(5_000));
    assert_eq!(pane.position(), (500, 7.0));
    let rows = pane.rows();
    assert_eq!(rows[0], ("501".to_string(), -7.0, "line 500".to_string()));
    pane.press("end");
    assert_eq!(pane.rows().last().unwrap().0, "5000");
}

#[gpui_kit::test]
fn ac18_more_lines_keep_the_position_after_end(cx: &mut TestAppContext) {
    let mut pane = Pane::new(SyntheticLog::new(1_000), cx);
    pane.press("end");
    assert_eq!(pane.position(), (989, 10.0));
    pane.set_source(LiveLog::new(5_000));
    assert_eq!(pane.position(), (989, 10.0));
    let rows = pane.rows();
    assert_eq!(rows[0], ("990".to_string(), -10.0, "line 989".to_string()));
    assert_eq!(rows.last().unwrap().2, "line 999");
    pane.press("end");
    assert_eq!(pane.rows().last().unwrap().0, "5000");
}
