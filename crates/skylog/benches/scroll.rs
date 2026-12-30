//! Cost of one scrolled frame: real fonts, real GPU, no window on screen. A
//! frame has 8.3 ms at 120 fps. Down a billion lines, and sideways along long
//! lines: generated ones, and a line of 100 MB in a file. And the same with
//! eight highlights that match in every line, also down a file of 2 KB lines,
//! with 16 rules of the highlighters, and with the ticks of marks and of lines
//! that pass on the scrollbar.
//!
//! Run with `cargo bench -p skylog`. The file is what `generate-log --lines 1
//! --line-bytes 100000000` writes. It stays in cargo's target folder, where
//! the benches of `skylog-core` find it too, and is made again if it is
//! missing or has another size.

use std::fs::{self, File};
use std::io::{self, BufWriter, Write as _};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::OnceLock;

use gpui::{BenchAppContext, Hsla, Pixels, Size, black, font, hsla, px, size};
use skylog::log_view::{Highlight, LogStyle, LogView, RuleColors, Strips};
use skylog_core::{
    file::FileLog,
    filter::{Case, Matches, Pattern, Role, combine},
    marks::Marks,
    scroll::{ColumnPosition, ScrollPosition},
    source::{LineSource, SyntheticLog},
};

const BILLION: u64 = 1_000_000_000;
/// The one line of the file, its `\n` included.
const LONG_LINE_BYTES: u64 = 100_000_000;
/// Bytes of each generated line that is scrolled sideways.
const WIDE_LINE_BYTES: usize = 2_000;
/// Pixels per frame sideways.
const SIDEWAYS: f32 = 3.5;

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

/// A font with a fixed width, as the app has it. Linux has no `Menlo`, and
/// gpui would take one without a fixed width in its place.
const FONT: &str = if cfg!(target_os = "linux") {
    "DejaVu Sans Mono"
} else {
    "Menlo"
};

fn style() -> LogStyle {
    LogStyle {
        font: font(FONT),
        font_size: px(12.),
        line_height: px(18.),
        background: gpui::white(),
        text: black(),
        line_number: black().opacity(0.5),
        thumb: black().opacity(0.3),
        selection: black().opacity(0.2),
    }
}

#[gpui::bench(fps = 120, inputs = scrolls(), group = "scroll")]
fn scroll_frame(scroll: &Scroll, cx: &mut BenchAppContext) {
    cx.update(gpui_kit::init);
    let mut window = cx.add_empty_window();
    window.simulate_resize(scroll.window);
    let view = window.update(|window, cx| {
        let log = Rc::new(SyntheticLog::new(BILLION));
        window.replace_root(cx, |_, cx| LogView::new(log, style(), cx))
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

/// The lines of `SyntheticLog`, each repeated to `WIDE_LINE_BYTES` bytes.
struct WideLines(SyntheticLog);

impl LineSource for WideLines {
    fn line_count(&self) -> u64 {
        self.0.line_count()
    }

    fn line(&self, index: u64) -> Option<String> {
        let line = self.0.line(index)?;
        let mut wide = String::with_capacity(WIDE_LINE_BYTES + line.len());
        while wide.len() < WIDE_LINE_BYTES {
            wide.push_str(&line);
            wide.push(' ');
        }
        wide.truncate(WIDE_LINE_BYTES);
        Some(wide)
    }
}

/// The file of one line of 100 MB, written like `generate-log` writes it.
fn long_line_file() -> PathBuf {
    let path = Path::new(env!("CARGO_TARGET_TMPDIR")).join("generate-log-1-line-100MB.log");
    match fs::metadata(&path) {
        Ok(metadata) if metadata.len() == LONG_LINE_BYTES => return path,
        Ok(_) => fs::remove_file(&path).expect("remove the log of the wrong size"),
        Err(error) if error.kind() == io::ErrorKind::NotFound => {}
        Err(error) => panic!("cannot read {}: {error}", path.display()),
    }
    eprintln!("Writing {} (100 MB)...", path.display());
    let text = SyntheticLog::new(1).line(0).expect("line 0 exists");
    let mut out = BufWriter::new(File::create(&path).expect("create the log"));
    let mut left = LONG_LINE_BYTES as usize - 1;
    while left > 0 {
        if left < LONG_LINE_BYTES as usize - 1 {
            out.write_all(b" ").expect("write the log");
            left -= 1;
        }
        let take = left.min(text.len());
        out.write_all(&text.as_bytes()[..take])
            .expect("write the log");
        left -= take;
    }
    out.write_all(b"\n").expect("write the log");
    out.flush().expect("write the log");
    path
}

#[derive(Clone, Copy)]
struct Sideways {
    name: &'static str,
    /// A line of 100 MB in a file, else generated lines.
    file: bool,
}

impl std::fmt::Display for Sideways {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.name)
    }
}

fn sideways() -> [Sideways; 2] {
    [
        Sideways {
            name: "2560x1440, generated lines, 3.5 px",
            file: false,
        },
        Sideways {
            name: "2560x1440, line of 100 MB, 3.5 px",
            file: true,
        },
    ]
}

#[gpui::bench(fps = 120, inputs = sideways(), group = "sideways")]
fn sideways_frame(sideways: &Sideways, cx: &mut BenchAppContext) {
    cx.update(gpui_kit::init);
    let mut window = cx.add_empty_window();
    window.simulate_resize(size(px(2560.), px(1440.)));
    let log: Rc<dyn LineSource> = if sideways.file {
        Rc::new(FileLog::open(long_line_file()).expect("open the log"))
    } else {
        Rc::new(WideLines(SyntheticLog::new(BILLION)))
    };
    let view = window.update(|window, cx| {
        window.replace_root(cx, |_, cx| {
            let mut view = LogView::new(log, style(), cx);
            view.scroll_to(
                ScrollPosition {
                    line: BILLION / 2,
                    offset: 0.,
                },
                cx,
            );
            view
        })
    });
    cx.run_until_idle();

    // From the middle of the line of 100 MB, from the start of the others.
    let start = if sideways.file {
        LONG_LINE_BYTES / 2
    } else {
        0
    };
    cx.bench_renderer(view, move |view, _, cx| {
        let Some(width) = view.frame().map(|frame| f32::from(frame.column_width)) else {
            return;
        };
        let mut next = view.column_position();
        if next.column < start {
            next = ColumnPosition {
                column: start,
                offset: 0.,
            };
        }
        next.offset += SIDEWAYS;
        while next.offset >= width {
            next.offset -= width;
            next.column += 1;
        }
        view.scroll_to_column(next, cx);
        if view.column_position() != next {
            // At the end of the lines: start over.
            view.scroll_to_column(ColumnPosition::default(), cx);
        }
    });
}

/// Eight highlights, each of which matches in every generated line, and
/// many times in the line of 100 MB.
fn highlights() -> Vec<Highlight> {
    let texts = ["http", "server", "request", "took"];
    let regexes = [r"worker-\d+", r"user=\d+", r"\d+ms", r"[0-9a-f]{16}"];
    let patterns = texts
        .iter()
        .map(|text| Pattern::text(text, Case::Sensitive))
        .chain(
            regexes
                .iter()
                .map(|regex| Pattern::regex(regex, Case::Sensitive)),
        );
    patterns
        .enumerate()
        .map(|(n, pattern)| Highlight {
            pattern: pattern.expect("a valid pattern"),
            color: color(n),
        })
        .collect()
}

fn color(n: usize) -> Hsla {
    hsla(n as f32 / 8., 0.65, 0.5, 0.35)
}

/// Lines of the file of wide lines.
const WIDE_FILE_LINES: u64 = 100_000;

/// A file of `WIDE_FILE_LINES` lines of `WIDE_LINE_BYTES` bytes each, those
/// of `WideLines`. Made again if it is missing or has another size.
fn wide_lines_file() -> PathBuf {
    let path = Path::new(env!("CARGO_TARGET_TMPDIR")).join("skylog-bench-wide-lines.log");
    let size = WIDE_FILE_LINES * (WIDE_LINE_BYTES as u64 + 1);
    match fs::metadata(&path) {
        Ok(metadata) if metadata.len() == size => return path,
        Ok(_) => fs::remove_file(&path).expect("remove the log of the wrong size"),
        Err(error) if error.kind() == io::ErrorKind::NotFound => {}
        Err(error) => panic!("cannot read {}: {error}", path.display()),
    }
    eprintln!("Writing {} ({size} bytes)...", path.display());
    let lines = WideLines(SyntheticLog::new(WIDE_FILE_LINES));
    let mut out = BufWriter::new(File::create(&path).expect("create the log"));
    for index in 0..WIDE_FILE_LINES {
        let line = lines.line(index).expect("line exists");
        out.write_all(line.as_bytes()).expect("write the log");
        out.write_all(b"\n").expect("write the log");
    }
    out.flush().expect("write the log");
    path
}

#[derive(Clone, Copy)]
enum Log {
    /// The log of the group `scroll`.
    Generated,
    /// A `FileLog` of lines of `WIDE_LINE_BYTES` bytes, so that finding
    /// where a line starts is not free.
    WideFile,
}

#[derive(Clone, Copy)]
enum Motion {
    /// Pixels per frame down through `Log`, or `None` for a whole screen of
    /// new lines.
    Down(Log, Option<f32>),
    /// Sideways along the line of 100 MB.
    LongLine,
}

#[derive(Clone, Copy)]
struct Colored {
    name: &'static str,
    motion: Motion,
}

impl std::fmt::Display for Colored {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.name)
    }
}

fn colored() -> [Colored; 5] {
    [
        Colored {
            name: "2560x1440, 3.5 px",
            motion: Motion::Down(Log::Generated, Some(3.5)),
        },
        Colored {
            name: "2560x1440, full page",
            motion: Motion::Down(Log::Generated, None),
        },
        Colored {
            name: "2560x1440, file of 2 KB lines, 3.5 px",
            motion: Motion::Down(Log::WideFile, Some(3.5)),
        },
        Colored {
            name: "2560x1440, file of 2 KB lines, full page",
            motion: Motion::Down(Log::WideFile, None),
        },
        Colored {
            name: "2560x1440, line of 100 MB, 3.5 px",
            motion: Motion::LongLine,
        },
    ]
}

#[gpui::bench(fps = 120, inputs = colored(), group = "colored")]
fn colored_frame(colored: &Colored, cx: &mut BenchAppContext) {
    cx.update(gpui_kit::init);
    let mut window = cx.add_empty_window();
    window.simulate_resize(size(px(2560.), px(1440.)));
    let log: Rc<dyn LineSource> = match colored.motion {
        Motion::Down(Log::Generated, _) => Rc::new(SyntheticLog::new(BILLION)),
        Motion::Down(Log::WideFile, _) => {
            Rc::new(FileLog::open(wide_lines_file()).expect("open the log"))
        }
        Motion::LongLine => Rc::new(FileLog::open(long_line_file()).expect("open the log")),
    };
    let lines = log.line_count();
    let view = window.update(|window, cx| {
        window.replace_root(cx, |_, cx| {
            let mut view = LogView::new(log, style(), cx);
            view.set_highlights(highlights(), cx);
            view
        })
    });
    cx.run_until_idle();

    match colored.motion {
        Motion::Down(_, distance) => cx.bench_renderer(view, move |view, _, cx| {
            // From the middle, and back there before the end.
            if view.position().line > lines - lines / 10 || view.position().line < lines / 2 {
                let line = lines / 2;
                view.scroll_to(ScrollPosition { line, offset: 0. }, cx);
            }
            let distance = distance.unwrap_or(view.viewport().height);
            view.scroll_by(px(distance), cx);
        }),
        // Within the part of the line that a scan looks at.
        Motion::LongLine => cx.bench_renderer(view, move |view, _, cx| {
            let Some(width) = view.frame().map(|frame| f32::from(frame.column_width)) else {
                return;
            };
            let start = 1_000_000;
            let mut next = view.column_position();
            if next.column < start || next.column > 3_000_000 {
                next = ColumnPosition {
                    column: start,
                    offset: 0.,
                };
            }
            next.offset += SIDEWAYS;
            while next.offset >= width {
                next.offset -= width;
                next.column += 1;
            }
            view.scroll_to_column(next, cx);
        }),
    }
}

fn rules_scrolls() -> [Scroll; 2] {
    let window = size(px(2560.), px(1440.));
    [
        ("2560x1440, 3.5 px", Some(3.5)),
        ("2560x1440, full page", None),
    ]
    .map(|(name, distance)| Scroll {
        name,
        window,
        distance,
    })
}

/// 16 rules, each of which matches in every generated line, 8 of them with
/// `Whole line`.
fn rules() -> RuleColors {
    RuleColors {
        lines: highlights(),
        matches: highlights(),
    }
}

#[gpui::bench(fps = 120, inputs = rules_scrolls(), group = "rules")]
fn rules_frame(scroll: &Scroll, cx: &mut BenchAppContext) {
    cx.update(gpui_kit::init);
    let mut window = cx.add_empty_window();
    window.simulate_resize(scroll.window);
    let view = window.update(|window, cx| {
        let log = Rc::new(SyntheticLog::new(BILLION));
        window.replace_root(cx, |_, cx| {
            let mut view = LogView::new(log, style(), cx);
            view.set_rules(Rc::new(rules()), cx);
            view
        })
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

#[derive(Clone, Copy)]
struct Minimap {
    name: &'static str,
    /// Pixels per frame, or `None` for a whole screen of new lines.
    distance: Option<f32>,
    /// The lines of the strips are given anew before each frame.
    scans: bool,
}

impl std::fmt::Display for Minimap {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.name)
    }
}

fn minimaps() -> [Minimap; 4] {
    [
        ("2560x1440, 3.5 px", Some(3.5), false),
        ("2560x1440, full page", None, false),
        ("2560x1440, 3.5 px, while a scan runs", Some(3.5), true),
        ("2560x1440, full page, while a scan runs", None, true),
    ]
    .map(|(name, distance, scans)| Minimap {
        name,
        distance,
        scans,
    })
}

/// The marks and the strips of the group `minimap`. The function of a bench
/// runs many times, and these take a while to make.
struct MinimapLines {
    /// Every 1,000th line of the log.
    marks: Marks,
    /// Every 100th line, made twice, so that each counts as another set than
    /// the other.
    strips: [Matches; 2],
}

fn minimap_lines() -> &'static MinimapLines {
    static LINES: OnceLock<MinimapLines> = OnceLock::new();
    let every = |step| Matches::new((0..BILLION).step_by(step), BILLION);
    LINES.get_or_init(|| {
        let mut marks = Marks::default();
        marks.toggle_all(0..BILLION, Some(&every(1_000)));
        let strips = every(100);
        let strips = [(); 2].map(|()| combine(&[(Role::Include, &strips)], BILLION));
        MinimapLines { marks, strips }
    })
}

#[gpui::bench(fps = 120, inputs = minimaps(), group = "minimap")]
fn minimap_frame(minimap: &Minimap, cx: &mut BenchAppContext) {
    cx.update(gpui_kit::init);
    let mut window = cx.add_empty_window();
    window.simulate_resize(size(px(2560.), px(1440.)));
    let strips = |n: usize| Strips {
        lines: minimap_lines().strips[n].clone(),
        color: color(5),
    };
    let view = window.update(|window, cx| {
        let log = Rc::new(SyntheticLog::new(BILLION));
        window.replace_root(cx, |_, cx| {
            let mut view = LogView::new(log, style(), cx);
            view.set_marks(Some(Rc::new(minimap_lines().marks.clone())), cx);
            view.set_strips(Some(strips(0)), cx);
            view
        })
    });
    cx.run_until_idle();

    let Minimap {
        distance, scans, ..
    } = *minimap;
    let mut frame = 0;
    cx.bench_renderer(view, move |view, _, cx| {
        if view.position().line > BILLION - 10_000 || view.position().line < BILLION / 2 {
            let line = BILLION / 2;
            view.scroll_to(ScrollPosition { line, offset: 0. }, cx);
        }
        if scans {
            frame += 1;
            view.set_strips(Some(strips(frame % 2)), cx);
        }
        let distance = distance.unwrap_or(view.viewport().height);
        view.scroll_by(px(distance), cx);
    });
}

gpui::bench_group!(
    benches,
    scroll_frame,
    sideways_frame,
    colored_frame,
    rules_frame,
    minimap_frame
);
gpui::bench_main!(benches);
