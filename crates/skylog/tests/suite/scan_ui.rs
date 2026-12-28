//! What the tests of spec M3-4 in the modules `scan_*.rs` share: the bar in
//! a chip, the third item of the menu `Filter`, Cmd-., and scans that are
//! long enough to be stopped.
//!
//! The window is the `Ui` of `filter_ui.rs`, in place or split.
//!
//! The growing scan is a generated log of [`LINES`] lines with the chip
//! [`ALL`], which every line matches: the number of the chip is the number
//! of lines looked at, and its part is that number of [`LINES`]. Its scan
//! takes seconds in a debug build, and less than two when a test runs alone.
//! So a test that stops it part of the way uses [`stop_above`], which stops
//! it in the frame that shows it part of the way, and does not call
//! `Ui::settle` before.

use gpui_kit::{
    Bounds, ElementId, Keystroke, OwnedMenuItem, Pixels, TestAppContext, Window,
    base::test_support::texts, test::TestWindowExt as _,
};
use skylog::{
    args::{Options, Start},
    filter_bar::{CHIP, COUNT, PROGRESS},
    main_view::{STATUS_LEFT, STATUS_RIGHT},
    status,
};
use skylog_core::source::{LineSource, SyntheticLog};

use crate::filter_ui::{Chip, Ui, count_of, generated, grouped, is_final, menu_item, status_text};
use crate::split_ui::{Pane, Split as _, split};

/// Lines of the generated log of the growing scan.
pub const LINES: u64 = 10_000_000;
/// The text of a chip that every generated line matches.
pub const ALL: &str = "server";
pub const STOP: &str = "Stop Filtering";
pub const CONTINUE: &str = "Continue Filtering";
/// The accessible label of a bar.
pub const SCAN_LABEL: &str = "Scan progress";
/// How far a bar may be from what a test computes.
pub const VALUE_TOLERANCE: f64 = 0.01;
/// Frames a test watches after a stop.
pub const WATCH: usize = 30;

/// Split, or in place as in spec M3-2.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    InPlace,
    Split,
}

/// Opens the window in `mode`.
pub async fn open(mode: Mode, options: Options, cx: &mut TestAppContext) -> Ui {
    match mode {
        Mode::InPlace => Ui::start(options, cx).await,
        Mode::Split => split(options, cx).await,
    }
}

/// A window without a log.
pub async fn empty(cx: &mut TestAppContext) -> Ui {
    split(
        Options {
            start: Start::Empty,
            bench: None,
            session: true,
        },
        cx,
    )
    .await
}

/// The generated log of [`LINES`] lines in `mode`, shown, without chips.
pub async fn growing_log(mode: Mode, cx: &mut TestAppContext) -> Ui {
    let mut ui = open(mode, generated(LINES), cx).await;
    ui.wait_for_lines(1).await;
    ui
}

/// The generated log of [`LINES`] lines in `mode`, with the chip [`ALL`]
/// just added.
pub async fn growing(mode: Mode, cx: &mut TestAppContext) -> Ui {
    let mut ui = growing_log(mode, cx).await;
    ui.add_now(&Chip::include(ALL));
    ui
}

/// The generated log of `u64::MAX` lines in `mode`, with the chip `INFO`
/// scanning.
pub async fn endless(mode: Mode, cx: &mut TestAppContext) -> Ui {
    endless_with("INFO", mode, cx).await
}

/// As [`endless`], with a chip for `text`.
pub async fn endless_with(text: &str, mode: Mode, cx: &mut TestAppContext) -> Ui {
    let mut ui = open(mode, generated(u64::MAX), cx).await;
    ui.wait_for_lines(1).await;
    ui.add_now(&Chip::include(text));
    ui.wait_in_scan(|window, _| !count_in(window, 0).is_empty());
    ui
}

/// The value a bar has after `looked_at` lines of the growing scan.
pub fn part_of_growing(looked_at: u64) -> f64 {
    looked_at as f64 * 100.0 / LINES as f64
}

/// `1,234 (stopped)`.
pub fn stopped_text(count: u64) -> String {
    format!("{} (stopped)", grouped(count))
}

pub fn is_stopped(count: &str) -> bool {
    count.ends_with(" (stopped)")
}

pub fn is_scanning(count: &str) -> bool {
    count.ends_with('…')
}

/// The text of `Filtering 42%` for a bar of `value`.
pub fn filtering_for(value: f64) -> String {
    format!("Filtering {}%", value.floor() as u64)
}

/// The texts of the first `count` generated lines, joined as a copy joins
/// them.
pub fn generated_text(count: u64) -> String {
    let log = SyntheticLog::new(LINES);
    (0..count)
        .map(|index| log.line(index).expect("a generated line"))
        .collect::<Vec<_>>()
        .join("\n")
}

#[track_caller]
pub fn assert_near(found: f64, expected: f64, tolerance: f64, what: &str) {
    assert!(
        (found - expected).abs() <= tolerance,
        "{what}: {found}, not {expected} to {tolerance}"
    );
}

/// What a chip shows of a scan, and the panes and the status bar.
#[derive(Clone, Debug, PartialEq)]
pub struct Seen {
    pub count: String,
    pub bar: Option<f64>,
    pub lines: u64,
    pub numbers: Vec<u64>,
    pub status: (String, String),
}

/// What the tests of spec M3-4 read from the window.
pub trait Scans {
    /// The value of the bar of chip `n`, if it has one.
    fn bar(&mut self, n: usize) -> Option<f64>;
    /// How many bars the window has.
    fn bars(&mut self) -> usize;
    fn bar_label(&mut self, n: usize) -> Option<String>;
    fn chip_bounds(&mut self, n: usize) -> Bounds<Pixels>;
    /// The name of the third item of the menu `Filter`, and whether it is
    /// grey.
    fn item(&mut self) -> (String, bool);
    /// The names of the items of the menu `Filter` that run an action.
    fn filter_items(&mut self) -> Vec<String>;
    /// Runs the third item of the menu `Filter`, also while it is grey.
    fn run_item(&mut self);
    /// Presses Cmd-.
    fn stop_key(&mut self);
    fn right(&mut self) -> String;
    /// From one frame: the text of chip `n` after its label, the value of
    /// its bar, and the right text.
    fn at_once(&mut self, n: usize) -> (String, Option<f64>, String);
    /// The text of chip `n` after its label: `1,234 (stopped)`.
    fn count_text(&mut self, n: usize) -> String;
    /// The number on chip `n`.
    fn count(&mut self, n: usize) -> u64;
    /// The lines that pass the chips, in the pane that shows them: how
    /// many, and the numbers of those drawn.
    fn filtered(&mut self) -> (u64, Vec<u64>);
    fn seen(&mut self, n: usize) -> Seen;
    /// Waits until chip `n` scans and has looked at more than `lines`
    /// lines.
    async fn wait_for_count_above(&mut self, n: usize, lines: u64);
    /// Asserts for [`WATCH`] frames that chip `n` and the shown lines stay
    /// as `seen`.
    async fn assert_stays(&mut self, n: usize, seen: &Seen, what: &str);
}

impl Scans for Ui {
    fn bar(&mut self, n: usize) -> Option<f64> {
        self.read(|window, _| {
            let bars = window.within((CHIP, n)).find_all(PROGRESS);
            assert!(bars.len() <= 1, "chip {n} has {} bars", bars.len());
            bars.first().map(|bar| {
                bar.numeric_value()
                    .unwrap_or_else(|| panic!("the bar of chip {n} has no value"))
            })
        })
    }

    fn bars(&mut self) -> usize {
        self.read(|window, _| window.find_all(PROGRESS).len())
    }

    #[track_caller]
    fn bar_label(&mut self, n: usize) -> Option<String> {
        self.read(|window, _| {
            window
                .within((CHIP, n))
                .find(PROGRESS)
                .label()
                .map(str::to_string)
        })
    }

    #[track_caller]
    fn chip_bounds(&mut self, n: usize) -> Bounds<Pixels> {
        self.read(|window, _| window.find((CHIP, n)).bounds())
    }

    fn item(&mut self) -> (String, bool) {
        self.read(|_, cx| {
            let menus = cx.get_menus().expect("the app has menus");
            let filter = menus
                .iter()
                .find(|menu| menu.name.as_ref() == "Filter")
                .expect("no menu Filter");
            filter
                .items
                .iter()
                .filter_map(|item| match item {
                    OwnedMenuItem::Action { name, disabled, .. } => {
                        Some((name.to_string(), *disabled))
                    }
                    _ => None,
                })
                .nth(2)
                .expect("the menu Filter has no third item")
        })
    }

    fn filter_items(&mut self) -> Vec<String> {
        self.read(|_, cx| crate::split_ui::menu_items("Filter", cx))
    }

    fn run_item(&mut self) {
        let (name, _) = self.item();
        let action = self.cx.update(|cx| menu_item("Filter", &name, cx));
        self.act(|window, cx| window.dispatch_action(action, cx));
    }

    fn stop_key(&mut self) {
        self.press("secondary-.");
    }

    fn right(&mut self) -> String {
        self.read(|window, _| status_text(window, STATUS_RIGHT))
    }

    fn at_once(&mut self, n: usize) -> (String, Option<f64>, String) {
        self.read(|window, _| {
            let count = count_in(window, n);
            let bar = window
                .within((CHIP, n))
                .find_all(PROGRESS)
                .first()
                .and_then(|bar| bar.numeric_value());
            (count, bar, status_text(window, STATUS_RIGHT))
        })
    }

    #[track_caller]
    fn count_text(&mut self, n: usize) -> String {
        self.chip(n).count
    }

    #[track_caller]
    fn count(&mut self, n: usize) -> u64 {
        count_of(&self.count_text(n))
    }

    fn filtered(&mut self) -> (u64, Vec<u64>) {
        if self.is_in_place() {
            self.shown()
        } else {
            (self.count_in(Pane::Lower), self.numbers_in(Pane::Lower))
        }
    }

    fn seen(&mut self, n: usize) -> Seen {
        let count = self.count_text(n);
        let bar = self.bar(n);
        let (lines, numbers) = self.filtered();
        let status = self.status();
        Seen {
            count,
            bar,
            lines,
            numbers,
            status,
        }
    }

    async fn wait_for_count_above(&mut self, n: usize, lines: u64) {
        self.wait_for_chip(n, |count| {
            assert!(
                !is_final(count),
                "chip {n} shows {count:?} before it looked at {lines} lines"
            );
            is_scanning(count) && count_of(count) > lines
        })
        .await;
    }

    async fn assert_stays(&mut self, n: usize, seen: &Seen, what: &str) {
        for frame in 0..WATCH {
            self.idle(1).await;
            let now = self.seen(n);
            assert_eq!(now, *seen, "{what}: frame {frame} after the stop");
        }
    }
}

/// Stops the scan of chip `n`, which every line of the growing log matches,
/// with Cmd-. once it has looked at more than `lines` lines and the panes show
/// what the chips found first. Returns its number.
///
/// Cmd-. comes in the frame that showed the chip part of the way, before the
/// app takes more from the scan. So the chip is stopped there, however fast
/// the scan is.
pub fn stop_above(ui: &mut Ui, n: usize, lines: u64) -> u64 {
    let unfiltered = status::filtered(LINES, LINES);
    ui.wait_in_scan(|window, _| status_text(window, STATUS_LEFT) != unfiltered);
    let os = ui.read(|_, cx| cx.platform_info().os);
    let key = Keystroke::parse_with_os("secondary-.", os).expect("a keystroke");
    ui.wait_in_frames(|window, cx| {
        let count = count_in(window, n);
        assert!(
            is_scanning(&count) && count_of(&count) < LINES,
            "chip {n} shows {count:?} before it was stopped after {lines} lines"
        );
        let ready = count_of(&count) > lines;
        if ready {
            window.dispatch_keystroke(key.clone(), cx);
        }
        ready
    });
    let count = ui.count_text(n);
    assert!(is_stopped(&count), "chip {n} is not stopped: {count:?}");
    count_of(&count)
}

/// Stops the growing scan with Cmd-. as soon as its chip has found a line,
/// and asserts that it stopped part of the way.
pub fn stop_growing(ui: &mut Ui) -> u64 {
    let found = stop_above(ui, 0, 0);
    assert!(
        found > 0 && found < LINES,
        "stopped at {found} of {LINES} lines: the scan has to be stopped part of the way"
    );
    found
}

/// The text of chip `n` after its label, as drawn in the last frame.
pub fn count_in(window: &Window, n: usize) -> String {
    let chip = ElementId::from((CHIP, n));
    let count_id = ElementId::from(COUNT);
    texts(window)
        .iter()
        .filter(|text| text.path().contains(&chip) && text.path().contains(&count_id))
        .map(|text| text.text().to_string())
        .collect()
}

/// The size of a file as the status bar tells it.
pub fn size_of(path: &std::path::Path) -> String {
    status::size(std::fs::metadata(path).unwrap().len())
}
