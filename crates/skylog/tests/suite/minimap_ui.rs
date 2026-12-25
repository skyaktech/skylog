//! What the tests of spec M6-3 in the modules `minimap_*.rs` share: the ticks
//! on the scrollbar at the right of a pane, where they have to be, and presses
//! on that scrollbar.
//!
//! The window is the `Ui` of `filter_ui.rs`, in place or split. The lines a
//! tick stands for are counted from 0 among those of the pane, and given as
//! ranges. Lines that are marked have the numbers on screen, from 1.

use std::ops::Range;

use gpui_kit::{
    App, Entity, MouseButton, Pixels, Point, TestAppContext, point, px, test::TestEventExt as _,
};
use skylog::{
    log_view::{LogView, Tick, TickKind},
    main_view::MainView,
};
use skylog_core::source::LineSource;
use tempfile::TempDir;

use crate::filter_ui::{Chip, Ui, generated};
use crate::split_ui::{Pane, Split as _, split, split_file};

/// The least height of the part of the track for a line.
pub const LEAST: f64 = 2.0;
/// How far the top and the bottom of a tick may be from where they belong.
const OFF: f64 = 1.0;
/// For computing in `f32`.
pub const ROUNDING: f64 = 0.05;
/// How far from a tick a press still goes to a line of it: 3 pixels, less
/// what rounding may take.
pub const NEAR: f32 = 2.95;

/// The line numbered `number` of a pane that shows the whole log.
pub fn line(number: u64) -> Range<u64> {
    number - 1..number
}

/// These lines, as one range among others.
pub fn span(lines: Range<u64>) -> Range<u64> {
    lines
}

/// Lines in order, as ranges.
pub fn runs(lines: impl IntoIterator<Item = u64>) -> Vec<Range<u64>> {
    let mut runs: Vec<Range<u64>> = Vec::new();
    for line in lines {
        match runs.last_mut() {
            Some(last) if last.end == line => last.end += 1,
            _ => runs.push(line..line + 1),
        }
    }
    runs
}

// Windows

/// The generated log of `lines` lines, split, without chips. The keys are in
/// the pane.
pub async fn log_of(lines: u64, cx: &mut TestAppContext) -> Ui {
    let mut ui = split(generated(lines), cx).await;
    ui.wait_for_lines(lines).await;
    ui.wait_for_log_focus().await;
    ui
}

/// `count` lines, of which the chip `keep` shows those that `passes` tells.
pub fn lines_where(count: u64, passes: impl Fn(u64) -> bool) -> Vec<u8> {
    (0..count)
        .flat_map(|index| {
            let word = if passes(index) { "keep" } else { "drop" };
            format!("{word} {index}\n").into_bytes()
        })
        .collect()
}

/// A split window on [`lines_where`] with the chip `keep` on, its scan ended,
/// and the keys in the upper pane.
pub async fn kept_where(
    count: u64,
    passes: impl Fn(u64) -> bool,
    cx: &mut TestAppContext,
) -> (TempDir, Ui) {
    let passing = (0..count).filter(|&index| passes(index)).count() as u64;
    let (dir, mut ui) = split_file("map.log", &lines_where(count, passes), count, cx).await;
    ui.add(&Chip::include("keep"));
    ui.press("escape");
    ui.wait_for_log_focus().await;
    ui.wait_for_lower_count(passing).await;
    (dir, ui)
}

// Places on the track

/// The part of a track `height` pixels high that a tick covers for `line` of
/// `count` lines: from and to, below the top of the track.
fn part_of(line: u64, count: u64, height: f64) -> (f64, f64) {
    let place = |line: f64| line / count as f64 * height;
    let (top, bottom) = (place(line as f64), place(line as f64 + 1.0));
    if bottom - top >= LEAST {
        return (top, bottom);
    }
    let top = (place(line as f64 + 0.5) - LEAST / 2.0).clamp(0.0, height - LEAST);
    (top, top + LEAST)
}

/// What ticks cover that stand for `lines`, which are in order: parts that
/// overlap are one.
fn parts(lines: &[Range<u64>], count: u64, height: f64) -> Vec<(f64, f64)> {
    let mut parts: Vec<(f64, f64)> = Vec::new();
    for run in lines {
        let (top, _) = part_of(run.start, count, height);
        let (_, bottom) = part_of(run.end - 1, count, height);
        match parts.last_mut() {
            // Parts that only just touch may be one tick or two: rounding
            // decides.
            Some(last) if top <= last.1 - ROUNDING => last.1 = last.1.max(bottom),
            _ => parts.push((top, bottom)),
        }
    }
    parts
}

/// The ticks of a kind in the last frame of the view.
pub fn ticks_of(view: &LogView, kind: TickKind) -> Vec<Tick> {
    let frame = view.frame().expect("no frame yet");
    let ticks = frame.ticks.iter();
    ticks.filter(|tick| tick.kind == kind).cloned().collect()
}

/// Whether the ticks of `kind` in the last frame of the view stand for
/// `lines`, and are as every tick of the kind has to be: in its half of the
/// track, from top to bottom, without overlaps, and not more than the track is
/// high.
pub fn check(view: &LogView, kind: TickKind, lines: &[Range<u64>]) -> Result<(), String> {
    let frame = view.frame().expect("no frame yet");
    let count = view.viewport().line_count;
    if frame.thumb.is_none() {
        return Err(format!("the pane of {count} lines has no thumb"));
    }
    let track = frame.track;
    let height = f64::from(f32::from(track.size.height));
    let ticks = ticks_of(view, kind);
    let (left, right) = match kind {
        TickKind::Mark => (track.left(), track.center().x),
        TickKind::Pass => (track.center().x, track.right()),
    };
    let near = |a: Pixels, b: Pixels| f32::from(a - b).abs() <= 0.5;
    for tick in &ticks {
        let at = tick.bounds;
        if !near(at.left(), left) || !near(at.right(), right) {
            return Err(format!("{at:?} is not from {left:?} to {right:?}"));
        }
    }
    let found: Vec<(f64, f64)> = ticks
        .iter()
        .map(|tick| {
            let below = |y: Pixels| f64::from(f32::from(y - track.top()));
            (below(tick.bounds.top()), below(tick.bounds.bottom()))
        })
        .collect();
    let expected = parts(lines, count, height);
    let fail = |what: &str| {
        Err(format!(
            "{what}: {kind:?} ticks at {found:?}, where {expected:?} belong, on a track \
             {height} high for {count} lines"
        ))
    };
    if found.len() as f64 > height {
        return fail("more ticks than the track is high");
    }
    if found.windows(2).any(|two| two[1].0 < two[0].1 - 0.01) {
        return fail("ticks overlap or are not from top to bottom");
    }
    for &(top, bottom) in &found {
        if top < -0.01 || bottom > height + 0.01 {
            return fail("a tick outside of the track");
        }
        if bottom - top < LEAST - OFF {
            return fail("a tick that is too low");
        }
        // Nothing else is covered.
        let mut at = top;
        for (from, to) in &expected {
            if from - OFF - ROUNDING <= at {
                at = at.max(to + OFF + ROUNDING);
            }
        }
        if at < bottom {
            return fail("a tick where none belongs");
        }
    }
    for (from, to) in &expected {
        let covers = |&(top, bottom): &(f64, f64)| {
            top <= from + OFF + ROUNDING && bottom >= to - OFF - ROUNDING
        };
        if !found.iter().any(covers) {
            return fail("a part of the track without its one tick");
        }
    }
    Ok(())
}

/// The lines of the log that the view shows, counted from 0.
fn shown_lines(view: &LogView) -> Vec<Range<u64>> {
    let source = view.source();
    let count = view.viewport().line_count;
    if count == 0 {
        return Vec::new();
    }
    if source.number(count - 1) == count - 1 {
        return vec![span(0..count)];
    }
    runs((0..count).map(|line| source.number(line)))
}

/// Where the lines of the log numbered `marks`, in order, are among those of
/// the view. Those it does not show are left out.
fn among(view: &LogView, marks: &[u64]) -> Vec<Range<u64>> {
    let source = view.source();
    let count = view.viewport().line_count;
    let found = marks.iter().filter_map(|number| {
        let (mut low, mut high) = (0, count);
        while low < high {
            let middle = low + (high - low) / 2;
            if source.number(middle) < number - 1 {
                low = middle + 1;
            } else {
                high = middle;
            }
        }
        (low < count && source.number(low) == number - 1).then_some(low)
    });
    runs(found)
}

/// Asserts for the last frame that each pane on screen has the ticks it has to
/// have when exactly the lines numbered `marks` are marked: those for the marks
/// among its lines, and in the upper one of a split window those for the lines
/// of the lower one. Gives these lines, or `None` without a lower pane.
#[track_caller]
pub fn assert_step(
    main: &Entity<MainView>,
    marks: &[u64],
    when: &str,
    cx: &App,
) -> Option<Vec<Range<u64>>> {
    let main = main.read(cx);
    let upper = main.log_view().expect("a log is open").read(cx);
    let lower = main.matches_view().map(|view| view.read(cx));
    let passing = lower.map(shown_lines);
    let panes = [(Pane::Upper, Some(upper)), (Pane::Lower, lower)];
    for (pane, view) in panes {
        let Some(view) = view else { continue };
        let frame = view.frame().expect("no frame yet");
        if frame.thumb.is_none() {
            assert_eq!(frame.ticks, [], "{when}: no thumb in the {pane:?} pane");
            continue;
        }
        let marked = among(view, marks);
        let passing = match pane {
            Pane::Upper => passing.as_deref().unwrap_or_default(),
            Pane::Lower => &[],
        };
        for (kind, lines) in [(TickKind::Mark, &marked[..]), (TickKind::Pass, passing)] {
            if let Err(wrong) = check(view, kind, lines) {
                panic!("{when}: in the {pane:?} pane, {wrong}");
            }
        }
    }
    passing
}

/// Asserts that two places of a pane are the same, to a hundredth of a pixel
/// of its track.
#[track_caller]
pub fn assert_same_place(
    ui: &mut Ui,
    pane: Pane,
    found: (u64, f32),
    expected: (u64, f32),
    when: &str,
) {
    let view = ui.pane(pane);
    let (count, line_height, height) = ui.read(|_, cx| {
        let view = view.read(cx);
        let track = view.frame().expect("no frame yet").track;
        let viewport = view.viewport();
        let height = f64::from(f32::from(track.size.height));
        (viewport.line_count, viewport.line_height, height)
    });
    let lines = |(line, offset): (u64, f32)| line as f64 + f64::from(offset / line_height);
    let off = (lines(found) - lines(expected)).abs() * height / count as f64;
    assert!(
        off <= 0.01,
        "{when}: the {pane:?} pane is at {found:?}, not at {expected:?}"
    );
}

/// What the tests of spec M6-3 do and read.
pub trait Minimap {
    /// The ticks of a kind, in a new frame.
    fn ticks(&mut self, pane: Pane, kind: TickKind) -> Vec<Tick>;
    /// The only tick of a kind.
    fn tick(&mut self, pane: Pane, kind: TickKind) -> Tick;
    fn track(&mut self, pane: Pane) -> gpui_kit::Bounds<Pixels>;
    fn thumb(&mut self, pane: Pane) -> gpui_kit::Bounds<Pixels>;
    /// Asserts that the ticks of a kind stand for these lines of the pane.
    fn assert_ticks(&mut self, pane: Pane, kind: TickKind, lines: &[Range<u64>], when: &str);
    /// [`assert_step`] for the last frame that was drawn, without a new one.
    fn assert_step_drawn(&mut self, marks: &[u64], when: &str) -> Option<Vec<Range<u64>>>;
    /// Draws frames, each as [`assert_step`] says, until the lines of the
    /// lower pane are `passing`.
    async fn wait_in_step(&mut self, marks: &[u64], passing: Option<&[Range<u64>]>, when: &str);
    /// The middle of the half of the track for `kind`, as far down as the
    /// middle of `line`, counted from 0.
    fn place_of(&mut self, pane: Pane, kind: TickKind, line: u64) -> Point<Pixels>;
    /// Presses the left button and holds it.
    fn hold(&mut self, at: Point<Pixels>);
    fn move_held(&mut self, at: Point<Pixels>);
    fn let_go(&mut self, at: Point<Pixels>);
    /// Presses the left button and lets it go.
    fn press_at(&mut self, at: Point<Pixels>);
    /// Where a press on the track at `at`, next to the thumb and not at a
    /// tick, puts the pane: the thumb is centered on the pointer.
    fn after_track_press(&mut self, pane: Pane, at: Point<Pixels>) -> (u64, f32);
}

impl Minimap for Ui {
    fn ticks(&mut self, pane: Pane, kind: TickKind) -> Vec<Tick> {
        let view = self.pane(pane);
        self.read(|_, cx| ticks_of(view.read(cx), kind))
    }

    #[track_caller]
    fn tick(&mut self, pane: Pane, kind: TickKind) -> Tick {
        let ticks = self.ticks(pane, kind);
        assert_eq!(ticks.len(), 1, "one {kind:?} tick: {ticks:?}");
        ticks[0].clone()
    }

    fn track(&mut self, pane: Pane) -> gpui_kit::Bounds<Pixels> {
        let view = self.pane(pane);
        self.read(|_, cx| view.read(cx).frame().expect("no frame yet").track)
    }

    #[track_caller]
    fn thumb(&mut self, pane: Pane) -> gpui_kit::Bounds<Pixels> {
        let view = self.pane(pane);
        let thumb = self.read(|_, cx| view.read(cx).frame().expect("no frame yet").thumb);
        thumb.unwrap_or_else(|| panic!("the {pane:?} pane has no thumb"))
    }

    #[track_caller]
    fn assert_ticks(&mut self, pane: Pane, kind: TickKind, lines: &[Range<u64>], when: &str) {
        let view = self.pane(pane);
        if let Err(wrong) = self.read(|_, cx| check(view.read(cx), kind, lines)) {
            panic!("{when}: in the {pane:?} pane, {wrong}");
        }
    }

    #[track_caller]
    fn assert_step_drawn(&mut self, marks: &[u64], when: &str) -> Option<Vec<Range<u64>>> {
        let main = self.main.clone();
        self.cx.read(|cx| assert_step(&main, marks, when, cx))
    }

    async fn wait_in_step(&mut self, marks: &[u64], passing: Option<&[Range<u64>]>, when: &str) {
        /// A guard against a hang.
        const FRAMES: usize = 20_000;
        let main = self.main.clone();
        let mut last = None;
        for _ in 0..FRAMES {
            last = self.read(|_, cx| assert_step(&main, marks, when, cx));
            if last.as_deref() == passing {
                return;
            }
            self.idle(1).await;
            self.assert_step_drawn(marks, when);
        }
        panic!("{when}: the lower pane shows {last:?}, not {passing:?}");
    }

    fn place_of(&mut self, pane: Pane, kind: TickKind, line: u64) -> Point<Pixels> {
        let count = self.count_in(pane);
        let track = self.track(pane);
        let quarter = match kind {
            TickKind::Mark => 0.25,
            TickKind::Pass => 0.75,
        };
        let height = f64::from(f32::from(track.size.height));
        let below = (line as f64 + 0.5) / count as f64 * height;
        point(
            track.left() + track.size.width * quarter,
            track.top() + px(below as f32),
        )
    }

    fn hold(&mut self, at: Point<Pixels>) {
        self.act(|window, cx| window.pointer_move(at, None, cx));
        self.act(|window, cx| window.pointer_down(at, MouseButton::Left, cx));
    }

    fn move_held(&mut self, at: Point<Pixels>) {
        self.act(|window, cx| window.pointer_move(at, Some(MouseButton::Left), cx));
    }

    fn let_go(&mut self, at: Point<Pixels>) {
        self.act(|window, cx| window.pointer_up(at, MouseButton::Left, cx));
    }

    fn press_at(&mut self, at: Point<Pixels>) {
        self.hold(at);
        self.let_go(at);
    }

    #[track_caller]
    fn after_track_press(&mut self, pane: Pane, at: Point<Pixels>) -> (u64, f32) {
        let (track, thumb) = (self.track(pane), self.thumb(pane));
        assert!(track.contains(&at), "{at:?} is not on the track {track:?}");
        assert!(!thumb.contains(&at), "{at:?} is on the thumb {thumb:?}");
        let view = self.pane(pane);
        self.read(|_, cx| {
            let place = view.read(cx).viewport().position_for_thumb(
                (at.y - thumb.size.height / 2. - track.top()).into(),
                thumb.size.height.into(),
                track.size.height.into(),
            );
            (place.line, place.offset)
        })
    }
}
