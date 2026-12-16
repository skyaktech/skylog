//! Measures scrolling: moves the view every frame and reports frame times.

use std::{
    fmt,
    time::{Duration, Instant},
};

use gpui_kit::{App, Entity, Pixels, Window, px};

use crate::log_view::LogView;

/// Frame times of one way of scrolling.
#[derive(Clone, Debug, Default)]
pub struct FrameTimes {
    intervals: Vec<Duration>,
    draws: Vec<Duration>,
}

impl FrameTimes {
    /// `interval` is the time since the previous frame, `draw` the CPU time
    /// spent on drawing the log.
    pub fn record(&mut self, interval: Duration, draw: Duration) {
        self.intervals.push(interval);
        self.draws.push(draw);
    }

    pub fn frames(&self) -> usize {
        self.intervals.len()
    }

    pub fn frames_per_second(&self) -> f64 {
        let total: Duration = self.intervals.iter().sum();
        if total.is_zero() {
            0.
        } else {
            self.frames() as f64 / total.as_secs_f64()
        }
    }
}

impl fmt::Display for FrameTimes {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "{:.1} fps over {} frames",
            self.frames_per_second(),
            self.frames()
        )?;
        for (name, times) in [("interval", &self.intervals), ("draw", &self.draws)] {
            let ms = |fraction| percentile(times, fraction).as_secs_f64() * 1e3;
            write!(
                f,
                "; {name} p50 {:.2} p99 {:.2} max {:.2} ms",
                ms(0.5),
                ms(0.99),
                ms(1.)
            )?;
        }
        Ok(())
    }
}

/// The smallest time that at least `fraction` of `times` do not exceed. Zero if
/// there are none.
pub fn percentile(times: &[Duration], fraction: f64) -> Duration {
    let mut sorted = times.to_vec();
    sorted.sort_unstable();
    let rank = (sorted.len() as f64 * fraction).ceil() as usize;
    sorted
        .get(rank.saturating_sub(1))
        .copied()
        .unwrap_or_default()
}

/// Scrolls `view` slowly, then by a full screen per frame, each for half of
/// `duration`. Calls `done` with the results.
pub fn run(
    view: Entity<LogView>,
    duration: Duration,
    window: &mut Window,
    done: impl FnOnce([(&'static str, FrameTimes); 2], &mut App) + 'static,
) {
    let run = Run {
        view,
        half: duration / 2,
        started: Instant::now(),
        last_frame: None,
        slow: FrameTimes::default(),
        fast: FrameTimes::default(),
    };
    window.on_next_frame(move |window, cx| step(run, done, window, cx));
}

struct Run {
    view: Entity<LogView>,
    half: Duration,
    started: Instant,
    last_frame: Option<Instant>,
    slow: FrameTimes,
    fast: FrameTimes,
}

fn step(
    mut run: Run,
    done: impl FnOnce([(&'static str, FrameTimes); 2], &mut App) + 'static,
    window: &mut Window,
    cx: &mut App,
) {
    let now = Instant::now();
    let elapsed = now - run.started;
    let slow = elapsed < run.half;
    if let Some(last_frame) = run.last_frame.replace(now) {
        let times = if slow { &mut run.slow } else { &mut run.fast };
        times.record(now - last_frame, run.view.read(cx).draw_time());
    }
    if elapsed >= run.half * 2 {
        done(
            [
                ("slow, 3.5 px per frame", run.slow),
                ("fast, one screen per frame", run.fast),
            ],
            cx,
        );
        return;
    }
    run.view.update(cx, |view, cx| {
        let distance: Pixels = if slow {
            px(3.5)
        } else {
            px(view.viewport().height)
        };
        view.scroll_by(distance, cx);
    });
    window.on_next_frame(move |window, cx| step(run, done, window, cx));
}
