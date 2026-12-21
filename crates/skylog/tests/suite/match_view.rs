//! Colors in a `LogView` of its own, without chips: where they are drawn,
//! sideways, in long lines, with tabs and where they overlap. Spec M3-5,
//! AC-10, AC-15 and AC-17.

use std::{fs, ops::Range, rc::Rc};

use gpui_kit::{
    AnyWindowHandle, AppContext as _, Bounds, Context, Entity, Focusable as _, Hsla, IntoElement,
    ParentElement as _, Pixels, Render, Styled as _, TestAppContext, Window, base::Root, black,
    div, font, hsla, px, size, test::TestWindowExt as _,
};
use skylog::log_view::{self, Highlight, LogStyle, LogView};
use skylog_core::{
    file::FileLog,
    filter::{Case, Pattern},
    scroll::ColumnPosition,
    source::LineSource,
};

use crate::files::{temp_dir, write_file};
use crate::match_ui::{ChipRun, ChipRuns, by_chip, left_of, painted, visible_columns};
use crate::split_ui::lies_within;

const LINE: f32 = 20.0;
const WIDTH: f32 = 600.0;
const HEIGHT: f32 = 300.0;

fn red() -> Hsla {
    hsla(0.0, 0.65, 0.5, 0.3)
}

fn blue() -> Hsla {
    hsla(210.0 / 360.0, 0.65, 0.5, 0.3)
}

/// A log of the lines of a test.
struct Lines(Vec<String>);

impl LineSource for Lines {
    fn line_count(&self) -> u64 {
        self.0.len() as u64
    }

    fn line(&self, index: u64) -> Option<String> {
        self.0.get(usize::try_from(index).ok()?).cloned()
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

/// A window with nothing but a `LogView`.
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
        let window = cx.open_window(size(px(WIDTH), px(HEIGHT)), |window, cx| {
            let log = cx.new(|cx| LogView::new(Rc::new(source), style, cx));
            log.focus_handle(cx).focus(window, cx);
            view = Some(log.clone());
            let host = cx.new(|_| Host { view: log });
            Root::new(host, window, cx)
        });
        let mut pane = Self {
            cx,
            window: window.into(),
            view: view.unwrap(),
        };
        pane.draw();
        pane
    }

    fn draw(&mut self) {
        self.cx
            .update_window(self.window, |_, window, cx| window.render_frame(cx))
            .unwrap();
    }

    fn update(&mut self, update: impl FnOnce(&mut LogView, &mut Context<LogView>)) {
        let view = self.view.clone();
        self.cx.update(|cx| view.update(cx, update));
        self.draw();
    }

    fn highlight(&mut self, highlights: Vec<Highlight>) {
        self.update(|view, cx| view.set_highlights(highlights, cx));
    }

    fn scroll_to_column(&mut self, column: u64, offset: f32) {
        self.update(|view, cx| view.scroll_to_column(ColumnPosition { column, offset }, cx));
        let position = self.read(|view| view.column_position());
        assert_eq!(
            (position.column, position.offset),
            (column, offset),
            "the log did not scroll sideways"
        );
    }

    fn read<R>(&self, read: impl FnOnce(&LogView) -> R) -> R {
        self.cx.read(|cx| read(self.view.read(cx)))
    }

    fn column_width(&self) -> f32 {
        self.read(|view| f32::from(view.frame().expect("no frame yet").column_width))
    }

    /// The rows with any color, by highlight, in the columns on screen.
    fn colored(&self, colors: &[Hsla]) -> Vec<(u64, ChipRuns)> {
        self.read(|view| by_chip(&painted(view), colors).into_iter().collect())
    }

    fn visible(&self) -> Range<u64> {
        self.read(visible_columns)
    }

    /// Checks the bounds of every `Highlighted` of the last frame against
    /// its columns, and gives how many there are.
    fn assert_bounds(&self) -> usize {
        self.read(|view| {
            let frame = view.frame().expect("no frame yet");
            let mut count = 0;
            // Rows partly outside the text area are as high as the row,
            // or inside the text area: not both.
            for row in whole_rows(frame) {
                for highlighted in &row.highlights {
                    count += 1;
                    let columns = &highlighted.columns;
                    let left = left_of(view, columns.start).max(frame.text.left());
                    let right = left_of(view, columns.end).min(frame.text.right());
                    let expected = Bounds::from_corners(
                        gpui_kit::point(left, row.top),
                        gpui_kit::point(right, row.top + px(LINE)),
                    );
                    assert_near(highlighted.bounds, expected, &format!("{columns:?}"));
                    assert!(
                        lies_within(highlighted.bounds, frame.text),
                        "{columns:?}: {:?} is outside the text area {:?}",
                        highlighted.bounds,
                        frame.text
                    );
                }
            }
            count
        })
    }
}

/// The rows that lie wholly in the text area.
fn whole_rows(frame: &log_view::Frame) -> impl Iterator<Item = &log_view::Row> {
    frame
        .rows
        .iter()
        .filter(|row| row.top >= frame.text.top() && row.top + px(LINE) <= frame.text.bottom())
}

#[track_caller]
fn assert_near(found: Bounds<Pixels>, expected: Bounds<Pixels>, what: &str) {
    let near = |a: Pixels, b: Pixels| (f32::from(a) - f32::from(b)).abs() <= 1.0;
    assert!(
        near(found.left(), expected.left())
            && near(found.right(), expected.right())
            && near(found.top(), expected.top())
            && near(found.bottom(), expected.bottom()),
        "{what}: the bounds {found:?}, not {expected:?}"
    );
}

fn text(what: &str) -> Pattern {
    Pattern::text(what, Case::Sensitive).expect("a valid text")
}

fn regex(what: &str) -> Pattern {
    Pattern::regex(what, Case::Sensitive).expect("a valid regex")
}

/// 20 lines: `abc needle ` and 300 `x`.
fn needles() -> Lines {
    Lines(
        (0..20)
            .map(|_| format!("abc needle {}", "x".repeat(300)))
            .collect(),
    )
}

/// The rows 1 to 20 with `runs`, which are on screen.
fn all_rows(pane: &Pane, runs: &[ChipRun]) -> Vec<(u64, ChipRuns)> {
    let numbers: Vec<u64> = pane.read(|view| {
        view.frame()
            .expect("no frame yet")
            .rows
            .iter()
            .map(crate::match_ui::number_of)
            .collect()
    });
    assert!(numbers.len() > 5, "only {} rows", numbers.len());
    numbers
        .into_iter()
        .map(|number| (number, runs.to_vec()))
        .collect()
}

// AC-15

#[gpui_kit::test]
async fn ac15_bounds_at_column_0(cx: &mut TestAppContext) {
    let mut pane = Pane::new(needles(), cx);
    pane.highlight(vec![Highlight {
        pattern: text("needle"),
        color: red(),
    }]);
    assert_eq!(pane.colored(&[red()]), all_rows(&pane, &[(4..10, 0)]));
    assert!(pane.assert_bounds() > 5, "no Highlighted");
    let width = pane.column_width();
    pane.read(|view| {
        let frame = view.frame().unwrap();
        for row in whole_rows(frame) {
            let bounds = row.highlights[0].bounds;
            let left = frame.text.left() + px(4.0 * width);
            let expected = Bounds::from_corners(
                gpui_kit::point(left, row.top),
                gpui_kit::point(left + px(6.0 * width), row.top + px(LINE)),
            );
            assert_near(bounds, expected, "needle at column 4");
        }
    });
}

#[gpui_kit::test]
async fn ac15_scrolled_sideways_by_3_columns(cx: &mut TestAppContext) {
    let mut pane = Pane::new(needles(), cx);
    pane.highlight(vec![Highlight {
        pattern: text("needle"),
        color: red(),
    }]);
    pane.scroll_to_column(3, 0.0);
    assert_eq!(pane.colored(&[red()]), all_rows(&pane, &[(4..10, 0)]));
    assert!(pane.assert_bounds() > 5, "no Highlighted");
    let width = pane.column_width();
    pane.read(|view| {
        let frame = view.frame().unwrap();
        for row in whole_rows(frame) {
            let bounds = row.highlights[0].bounds;
            let left = frame.text.left() + px(width);
            assert_near(
                bounds,
                Bounds::from_corners(
                    gpui_kit::point(left, row.top),
                    gpui_kit::point(left + px(6.0 * width), row.top + px(LINE)),
                ),
                "needle one column from the left edge",
            );
        }
    });
}

#[gpui_kit::test]
async fn ac15_scrolled_sideways_by_half_a_column(cx: &mut TestAppContext) {
    let mut pane = Pane::new(needles(), cx);
    pane.highlight(vec![Highlight {
        pattern: text("needle"),
        color: red(),
    }]);
    let width = pane.column_width();
    pane.scroll_to_column(3, width / 2.0);
    assert_eq!(pane.colored(&[red()]), all_rows(&pane, &[(4..10, 0)]));
    assert!(pane.assert_bounds() > 5, "no Highlighted");
    pane.read(|view| {
        let frame = view.frame().unwrap();
        for row in whole_rows(frame) {
            let bounds = row.highlights[0].bounds;
            let left = frame.text.left() + px(width / 2.0);
            assert_near(
                bounds,
                Bounds::from_corners(
                    gpui_kit::point(left, row.top),
                    gpui_kit::point(left + px(6.0 * width), row.top + px(LINE)),
                ),
                "needle half a column from the left edge",
            );
        }
    });
}

#[gpui_kit::test]
async fn ac15_a_match_cut_by_the_left_edge(cx: &mut TestAppContext) {
    let mut pane = Pane::new(needles(), cx);
    pane.highlight(vec![Highlight {
        pattern: text("needle"),
        color: red(),
    }]);
    pane.scroll_to_column(6, 0.0);
    assert_eq!(pane.visible().start, 6);
    assert_eq!(pane.colored(&[red()]), all_rows(&pane, &[(6..10, 0)]));
    assert!(pane.assert_bounds() > 5, "no Highlighted");
    let width = pane.column_width();
    pane.read(|view| {
        let frame = view.frame().unwrap();
        for row in whole_rows(frame) {
            let bounds = row.highlights[0].bounds;
            let left = frame.text.left();
            assert_near(
                bounds,
                Bounds::from_corners(
                    gpui_kit::point(left, row.top),
                    gpui_kit::point(left + px(4.0 * width), row.top + px(LINE)),
                ),
                "the visible part of needle",
            );
        }
    });
    // Half a column further: column 6 is partly visible, and colored there.
    pane.scroll_to_column(6, width / 2.0);
    assert_eq!(pane.colored(&[red()]), all_rows(&pane, &[(6..10, 0)]));
    assert!(pane.assert_bounds() > 5, "no Highlighted");
}

#[gpui_kit::test]
async fn ac15_a_match_cut_by_the_right_edge(cx: &mut TestAppContext) {
    let line = format!("{}needle{}", "x".repeat(200), "x".repeat(200));
    let mut pane = Pane::new(Lines(vec![line; 20]), cx);
    pane.highlight(vec![Highlight {
        pattern: text("needle"),
        color: red(),
    }]);
    // The right edge of the text falls within needle.
    let visible = pane.visible();
    let start = 200 + 3 - (visible.end - visible.start);
    pane.scroll_to_column(start, 0.0);
    let visible = pane.visible();
    assert!(
        visible.contains(&200) && !visible.contains(&205),
        "needle is not cut by the right edge: {visible:?}"
    );
    assert_eq!(
        pane.colored(&[red()]),
        all_rows(&pane, &[(200..visible.end, 0)])
    );
    assert!(pane.assert_bounds() > 5, "no Highlighted");
}

// Tabs, wide characters, overlaps

#[gpui_kit::test]
async fn ac15_a_tab_in_a_match(cx: &mut TestAppContext) {
    let mut pane = Pane::new(Lines(vec!["ab\tneedle x".to_string(); 20]), cx);
    pane.highlight(vec![Highlight {
        pattern: text("b\tn"),
        color: red(),
    }]);
    // The tab at column 2 takes columns 2 to 7.
    assert_eq!(pane.colored(&[red()]), all_rows(&pane, &[(1..9, 0)]));
    assert!(pane.assert_bounds() > 5, "no Highlighted");
}

#[gpui_kit::test]
async fn ac15_wide_characters(cx: &mut TestAppContext) {
    let mut pane = Pane::new(Lines(vec!["x日本y".to_string(); 20]), cx);
    pane.highlight(vec![Highlight {
        pattern: text("本"),
        color: red(),
    }]);
    assert_eq!(pane.colored(&[red()]), all_rows(&pane, &[(3..5, 0)]));
    assert!(pane.assert_bounds() > 5, "no Highlighted");
}

#[gpui_kit::test]
async fn ac10_the_later_highlight_lies_over_the_earlier(cx: &mut TestAppContext) {
    let mut pane = Pane::new(needles(), cx);
    pane.highlight(vec![
        Highlight {
            pattern: text("needle"),
            color: red(),
        },
        Highlight {
            pattern: text("edl"),
            color: blue(),
        },
    ]);
    assert_eq!(
        pane.colored(&[red(), blue()]),
        all_rows(&pane, &[(4..6, 0), (6..9, 1), (9..10, 0)])
    );
    assert!(pane.assert_bounds() > 10, "no Highlighted");

    pane.highlight(vec![
        Highlight {
            pattern: text("edl"),
            color: blue(),
        },
        Highlight {
            pattern: text("needle"),
            color: red(),
        },
    ]);
    assert_eq!(
        pane.colored(&[red(), blue()]),
        all_rows(&pane, &[(4..10, 0)]),
        "the other order"
    );

    pane.highlight(vec![]);
    assert_eq!(pane.colored(&[red(), blue()]), [], "without highlights");
}

#[gpui_kit::test]
async fn ac14_highlights_change_nothing_else_in_a_row(cx: &mut TestAppContext) {
    let mut pane = Pane::new(needles(), cx);
    let rows = |pane: &Pane| {
        pane.read(|view| {
            let frame = view.frame().unwrap();
            (
                frame.text,
                frame
                    .rows
                    .iter()
                    .map(|row| {
                        (
                            row.number.text.to_string(),
                            row.top,
                            row.text
                                .iter()
                                .map(|piece| {
                                    (piece.column, piece.left, piece.text.text.to_string())
                                })
                                .collect::<Vec<_>>(),
                        )
                    })
                    .collect::<Vec<_>>(),
            )
        })
    };
    let before = rows(&pane);
    pane.highlight(vec![
        Highlight {
            pattern: text("needle"),
            color: red(),
        },
        Highlight {
            pattern: regex("x+"),
            color: blue(),
        },
    ]);
    assert!(pane.assert_bounds() > 5, "no Highlighted");
    assert_eq!(rows(&pane), before);
}

// AC-17

#[gpui_kit::test]
async fn ac17_a_line_of_two_million_columns_in_a_pane_of_its_own(cx: &mut TestAppContext) {
    let mut bytes = vec![b'x'; 2_000_000];
    bytes[..6].copy_from_slice(b"start ");
    bytes[1_000_020..1_000_026].copy_from_slice(b"needle");
    bytes.push(b'\n');
    let dir = temp_dir();
    let path = write_file(&dir, "long.log", &bytes);
    assert_eq!(fs::metadata(&path).unwrap().len(), 2_000_001);
    let log = FileLog::open(&path).expect("open the long line");
    let mut pane = Pane::new(log, cx);
    pane.highlight(vec![
        Highlight {
            pattern: text("needle"),
            color: red(),
        },
        Highlight {
            pattern: regex("^start x+"),
            color: blue(),
        },
    ]);
    let visible = pane.visible();
    assert_eq!(
        pane.colored(&[red(), blue()]),
        [(1, vec![(visible, 1)])],
        "at column 0"
    );
    pane.scroll_to_column(1_000_000, 0.0);
    assert_eq!(
        pane.colored(&[red(), blue()]),
        [(1, vec![(1_000_020..1_000_026, 0)])],
        "at column 1,000,000"
    );
    assert_eq!(pane.assert_bounds(), 1);
}
