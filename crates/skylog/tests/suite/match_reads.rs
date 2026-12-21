//! How often a `LogView` reads a line to color it. Spec 23-1, AC-7.

use std::{cell::Cell, rc::Rc};

use gpui_kit::{
    AnyWindowHandle, AppContext as _, Context, Entity, Hsla, IntoElement, ParentElement as _,
    Render, Styled as _, TestAppContext, Window, base::Root, black, div, font, hsla, px, size,
    test::TestWindowExt as _,
};
use skylog::log_view::{Highlight, LogStyle, LogView};
use skylog_core::{
    filter::{Case, Pattern},
    source::LineSource,
};

/// A word for each of eight highlights. Every line has all of them.
const WORDS: [&str; 8] = [
    "one", "two", "three", "four", "five", "six", "seven", "eight",
];

/// A log with only what the trait asks for, which counts the calls of
/// `line`.
struct Counted {
    calls: Rc<Cell<usize>>,
}

impl LineSource for Counted {
    fn line_count(&self) -> u64 {
        1_000
    }

    fn line(&self, index: u64) -> Option<String> {
        self.calls.set(self.calls.get() + 1);
        (index < self.line_count()).then(|| WORDS.join(" "))
    }
}

struct Host {
    view: Entity<LogView>,
}

impl Render for Host {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div().size_full().child(self.view.clone())
    }
}

fn color(n: u8) -> Hsla {
    hsla(f32::from(n) / 8.0, 0.65, 0.5, 0.3)
}

/// Highlights of the first `count` words, texts and regexes, each in a color
/// of its own.
fn highlights(count: usize) -> Vec<Highlight> {
    (0u8..)
        .zip(&WORDS[..count])
        .map(|(n, word)| Highlight {
            pattern: if n % 2 == 0 {
                Pattern::text(word, Case::Insensitive)
            } else {
                Pattern::regex(&format!(r"\b{word}\b"), Case::Sensitive)
            }
            .expect("a valid pattern"),
            color: color(n),
        })
        .collect()
}

/// Draws one frame with highlights of the first `count` words. Gives how
/// many rows it has and how often it called `line`.
fn draw(
    count: usize,
    calls: &Cell<usize>,
    view: &Entity<LogView>,
    window: AnyWindowHandle,
    cx: &mut TestAppContext,
) -> (usize, usize) {
    calls.set(0);
    cx.update_window(window, |_, window, cx| {
        view.update(cx, |view, cx| view.set_highlights(highlights(count), cx));
        window.render_frame(cx);
    })
    .unwrap();
    let calls = calls.get();
    let expected: Vec<Hsla> = (0u8..).take(count).map(color).collect();
    let rows = cx.read(|cx| {
        let frame = view.read(cx).frame().expect("no frame yet");
        for row in &frame.rows {
            let colors: Vec<Hsla> = row.highlights.iter().map(|found| found.color).collect();
            assert_eq!(colors, expected, "the colors of line {}", row.line);
        }
        frame.rows.len()
    });
    (rows, calls)
}

#[gpui_kit::test]
async fn ac7_eight_highlights_read_no_line_more_often_than_one(cx: &mut TestAppContext) {
    cx.update(gpui_kit::init);
    let calls = Rc::new(Cell::new(0));
    let source = Counted {
        calls: calls.clone(),
    };
    let style = LogStyle {
        font: font("Menlo"),
        font_size: px(12.),
        line_height: px(20.),
        background: black(),
        text: black(),
        line_number: black(),
        thumb: black(),
        selection: black(),
    };
    let mut view = None;
    let window = cx.open_window(size(px(600.), px(300.)), |window, cx| {
        let log = cx.new(|cx| LogView::new(Rc::new(source), style, cx));
        view = Some(log.clone());
        let host = cx.new(|_| Host { view: log });
        Root::new(host, window, cx)
    });
    let (window, view) = (window.into(), view.expect("the window has a view"));

    let (rows, with_one) = draw(1, &calls, &view, window, cx);
    assert!(rows > 5, "only {rows} rows");
    assert!(with_one >= rows, "{with_one} calls for {rows} rows");
    let (rows_with_eight, with_eight) = draw(8, &calls, &view, window, cx);
    assert_eq!(rows_with_eight, rows, "rows of the same frame");
    assert!(
        with_eight <= with_one,
        "{with_eight} calls of `line` with eight highlights, {with_one} with one"
    );
}
