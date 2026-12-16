//! Cost of one scrolled frame of a billion lines: real fonts, real GPU, no
//! window on screen. A frame has 8.3 ms at 120 fps.
//!
//! Run with `cargo bench -p skylog`.

use std::rc::Rc;

use gpui::{BenchAppContext, Pixels, Size, black, font, px, size};
use skylog::log_view::{LogStyle, LogView};
use skylog_core::{scroll::ScrollPosition, source::SyntheticLog};

const BILLION: u64 = 1_000_000_000;

#[derive(Clone, Copy)]
struct Scroll {
    name: &'static str,
    window: Size<Pixels>,
    /// Pixels per frame, or `None` for a whole screen of new lines.
    distance: Option<f32>,
}

impl std::fmt::Display for Scroll {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.name)
    }
}

fn scrolls() -> [Scroll; 4] {
    let normal = size(px(1100.), px(760.));
    let large = size(px(2560.), px(1440.));
    [
        ("normal window, 3.5 px", normal, Some(3.5)),
        ("normal window, full page", normal, None),
        ("2560x1440, 3.5 px", large, Some(3.5)),
        ("2560x1440, full page", large, None),
    ]
    .map(|(name, window, distance)| Scroll {
        name,
        window,
        distance,
    })
}

#[gpui::bench(fps = 120, inputs = scrolls(), group = "scroll")]
fn scroll_frame(scroll: &Scroll, cx: &mut BenchAppContext) {
    cx.update(gpui_kit::init);
    let mut window = cx.add_empty_window();
    window.simulate_resize(scroll.window);
    let view = window.update(|window, cx| {
        let style = LogStyle {
            font: font("Menlo"),
            font_size: px(12.),
            line_height: px(18.),
            background: gpui::white(),
            text: black(),
            line_number: black().opacity(0.5),
            thumb: black().opacity(0.3),
        };
        let log = Rc::new(SyntheticLog::new(BILLION));
        window.replace_root(cx, |_, cx| LogView::new(log, style, cx))
    });
    cx.run_until_idle();

    let distance = scroll.distance;
    cx.bench_renderer(view, move |view, _, cx| {
        if view.position().line > BILLION - 10_000 || view.position().line < BILLION / 2 {
            let line = BILLION / 2;
            view.scroll_to(ScrollPosition { line, offset: 0. }, cx);
        }
        let distance = distance.unwrap_or(view.viewport().height);
        view.scroll_by(px(distance), cx);
    });
}

gpui::bench_group!(benches, scroll_frame);
gpui::bench_main!(benches);
