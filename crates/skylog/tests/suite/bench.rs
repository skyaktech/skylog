use std::{cell::RefCell, rc::Rc, time::Duration};

use gpui_kit::{AppContext as _, TestAppContext, test::TestWindowExt as _};
use skylog::{
    app,
    args::{Options, Start},
    bench::{self, FrameTimes, percentile},
};

fn ms(values: impl IntoIterator<Item = u64>) -> Vec<Duration> {
    values.into_iter().map(Duration::from_millis).collect()
}

#[test]
fn percentiles_of_unsorted_times() {
    let times = ms((1..=100).rev());
    for (fraction, expected) in [(0.0, 1), (0.5, 50), (0.99, 99), (1.0, 100)] {
        assert_eq!(
            percentile(&times, fraction),
            Duration::from_millis(expected)
        );
    }
}

#[test]
fn one_slow_frame_in_ten_is_not_hidden() {
    let times = ms([8, 8, 8, 8, 40, 8, 8, 8, 8, 8]);
    assert_eq!(percentile(&times, 0.99), Duration::from_millis(40));
}

#[test]
fn no_frames_means_zero_not_a_crash() {
    assert_eq!(percentile(&[], 0.5), Duration::ZERO);
    let times = FrameTimes::default();
    assert_eq!(times.frames_per_second(), 0.0);
    assert!(times.to_string().starts_with("0.0 fps over 0 frames"));
}

#[test]
fn the_report_shows_rate_and_spread() {
    let mut times = FrameTimes::default();
    for interval in ms([10, 10, 10, 20]) {
        times.record(interval, Duration::from_micros(1500));
    }
    assert_eq!(times.frames(), 4);
    assert_eq!(times.frames_per_second(), 80.0);
    assert_eq!(
        times.to_string(),
        "80.0 fps over 4 frames; interval p50 10.00 p99 20.00 max 20.00 ms; \
         draw p50 1.50 p99 1.50 max 1.50 ms"
    );
}

#[gpui_kit::test]
fn a_run_scrolls_every_frame_and_ends(cx: &mut TestAppContext) {
    cx.update(app::init);
    let options = Options {
        start: Start::Generated {
            lines: 1_000_000_000,
        },
        bench: None,
        session: true,
    };
    let opened = cx.update(|cx| app::open(options, cx));
    let (window, main) = cx.foreground_executor().block_test(opened).unwrap();
    cx.run_until_parked();
    let view = cx
        .read(|cx| main.read(cx).log_view().cloned())
        .expect("a generated log has a log view");
    let results = Rc::new(RefCell::new(None));

    let frames = cx
        .update_window(window, |_, window, cx| {
            window.render_frame(cx);
            let done = results.clone();
            bench::run(
                view.clone(),
                Duration::from_millis(60),
                window,
                move |results, _| *done.borrow_mut() = Some(results),
            );
            let mut frames = 0;
            let mut line = 0;
            while window.simulate_next_frame(cx) > 0 {
                window.render_frame(cx);
                if results.borrow().is_none() {
                    frames += 1;
                    let position = view.read(cx).position();
                    assert!(position.line > line || position.offset > 0.0);
                    line = position.line;
                }
            }
            frames
        })
        .unwrap();

    let [slow, fast] = results.take().expect("the bench did not finish");
    assert!(slow.0.starts_with("slow") && fast.0.starts_with("fast"));
    // The first frame has none before it to measure from, the last one only ends the run.
    assert_eq!(slow.1.frames() + fast.1.frames(), frames);
}
