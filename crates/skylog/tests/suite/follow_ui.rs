//! What the tests of spec M5-3 in the modules `follow_*.rs` share: windows
//! that watch their files, logs that grow, waiting for what is on screen,
//! the end of a pane, and the comparison with a fresh window.
//!
//! The window is the `Ui` of `filter_ui.rs`, in place or split. Lines have
//! the numbers on screen, counted from 1.
//!
//! Files are followed on real threads in real time, while the clock of the
//! tests is simulated. A look at the file may come between two writes, so a
//! test waits for what it expects before it asserts anything else.

use std::{
    collections::BTreeMap,
    fs::{self, File, OpenOptions},
    io::Write as _,
    num::NonZeroUsize,
    os::unix::fs::MetadataExt as _,
    path::{Path, PathBuf},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    thread::{self, JoinHandle},
    time::{Duration, Instant},
};

use gpui_kit::{App, AppContext as _, Entity, TestAppContext, Window};
use skylog::{
    app,
    args::Options,
    log_view::LogView,
    main_view::{MainView, STATUS_FOLLOW, STATUS_LEFT, STATUS_RIGHT},
    status,
};
use skylog_core::file::FollowOptions;
use tempfile::TempDir;

use crate::chip_ui::panes;
use crate::files::{GUARD, temp_dir, write_file};
use crate::filter_ui::{Chip, Kind, Shown, Ui, file, status_text};
use crate::find_ui::Find as _;
use crate::match_ui::{
    ChipRuns, Colors as _, by_chip, number_of, painted, pattern_of, table_bytes,
};
use crate::scan_ui::Mode;
use crate::split_ui::{Pane, Split as _, State};

/// The key of `Follow`.
pub const FOLLOW_KEY: &str = "secondary-shift-f";
/// What the status bar shows while `Follow` is on.
pub const FOLLOWING: &str = "Following";
pub const GONE: &str = "File is gone";
pub const MODES: [Mode; 2] = [Mode::Split, Mode::InPlace];
/// Frames a test watches to see that something stays.
pub const WATCH: usize = 30;
/// How long a test waits where a criterion says that nothing happens.
pub const A_SECOND: Duration = Duration::from_secs(1);

// Windows

/// Sets the app up. Files are not watched.
pub fn init_unwatched(cx: &mut TestAppContext) {
    cx.update(app::init);
    // The executor of the tests refuses a wake from another thread unless
    // parking was allowed once. It is forbidden again at once, so that timers
    // go by the simulated clock as in every other test.
    let executor = cx.executor();
    executor.allow_parking();
    executor.forbid_parking();
}

/// From now on, files are watched: with events and a poll of 10 ms.
pub fn watch(cx: &mut TestAppContext) {
    let options = FollowOptions {
        events: true,
        poll: Some(Duration::from_millis(10)),
        ..FollowOptions::default()
    };
    cx.update(|cx| app::watch_files(options, cx));
}

/// Sets the app up, with files that are looked at only every two seconds: the
/// system tells of nothing, as on a network disk. They are read 4 KiB at a
/// time.
pub fn init_polled(cx: &mut TestAppContext) {
    init_unwatched(cx);
    let options = FollowOptions {
        chunk_size: NonZeroUsize::new(4096).expect("not 0"),
        events: false,
        poll: Some(Duration::from_secs(2)),
    };
    cx.update(|cx| app::watch_files(options, cx));
}

/// Sets the app up, with files watched.
pub fn init(cx: &mut TestAppContext) {
    init_unwatched(cx);
    watch(cx);
}

/// One more window of the app, which is set up, in `mode`.
pub async fn window(mode: Mode, options: Options, cx: &mut TestAppContext) -> Ui {
    let opened = cx.update(|cx| app::open(options, cx));
    let (window, main) = opened.await.expect("the window did not open");
    let mut ui = Ui {
        cx: cx.clone(),
        window,
        main,
    };
    ui.act(|_, _| {});
    if mode == Mode::InPlace {
        ui.press("secondary-alt-s");
    }
    assert_eq!(ui.is_in_place(), mode == Mode::InPlace, "the mode");
    ui
}

/// One more window on the file, indexed and with `chips` on, which have
/// looked at every line. The keys are in the upper pane.
pub async fn window_on(mode: Mode, path: &Path, chips: &[Chip], cx: &mut TestAppContext) -> Ui {
    let mut ui = window(mode, file(path), cx).await;
    wait_until_shown(&mut ui, path, &[]).await;
    ui.wait_for_log_focus().await;
    if !chips.is_empty() {
        for chip in chips {
            ui.add(chip);
        }
        ui.press("escape");
        ui.wait_for_log_focus().await;
        wait_until_shown(&mut ui, path, &on(chips)).await;
        rest(&mut ui).await;
    }
    ui
}

/// Sets the app up, with files watched, and opens a window as [`window_on`].
pub async fn watched(mode: Mode, path: &Path, chips: &[Chip], cx: &mut TestAppContext) -> Ui {
    init(cx);
    window_on(mode, path, chips, cx).await
}

/// `chips`, all on.
pub fn on(chips: &[Chip]) -> Vec<(Chip, bool)> {
    chips.iter().map(|chip| (chip.clone(), true)).collect()
}

/// The pane that shows the lines that pass.
pub fn filtered_pane(mode: Mode) -> Pane {
    match mode {
        Mode::Split => Pane::Lower,
        Mode::InPlace => Pane::Upper,
    }
}

// Files

/// A log that a test appends to, through one handle that stays open.
pub struct Log {
    dir: TempDir,
    pub path: PathBuf,
    handle: File,
}

impl Log {
    pub fn new(name: &str, bytes: &[u8]) -> Self {
        let dir = temp_dir();
        let path = write_file(&dir, name, bytes);
        let handle = OpenOptions::new()
            .append(true)
            .open(&path)
            .expect("open the test file to append");
        Self { dir, path, handle }
    }

    /// `table.log`
    pub fn table() -> Self {
        Self::new("table.log", &table_bytes())
    }

    /// Appends through the handle, wherever the file is by now.
    pub fn append(&mut self, text: &str) {
        self.handle
            .write_all(text.as_bytes())
            .expect("append to the test file");
    }

    /// Another handle to append with, for a thread.
    pub fn handle(&self) -> File {
        self.handle.try_clone().expect("clone the handle")
    }

    /// A path beside the log.
    pub fn beside(&self, name: &str) -> PathBuf {
        self.dir.path().join(name)
    }

    /// Renames another file, with `bytes`, over the path.
    pub fn replace(&self, bytes: &[u8]) {
        let other = write_file(&self.dir, "other.log", bytes);
        fs::rename(other, &self.path).expect("rename the other file over the path");
    }
}

/// A thread that appends. It stops when it is dropped.
pub struct Writer {
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

impl Writer {
    /// Appends what `piece` gives for 0, 1 and so on, with a pause after
    /// each, until that is `None`.
    pub fn start(
        log: &Log,
        pause: Duration,
        mut piece: impl FnMut(u64) -> Option<String> + Send + 'static,
    ) -> Self {
        let mut handle = log.handle();
        let stop = Arc::new(AtomicBool::new(false));
        let stopped = Arc::clone(&stop);
        let thread = thread::spawn(move || {
            let mut pieces = (0..).map_while(&mut piece);
            while !stopped.load(Ordering::Relaxed)
                && let Some(text) = pieces.next()
            {
                handle.write_all(text.as_bytes()).expect("append");
                thread::sleep(pause);
            }
        });
        Self {
            stop,
            thread: Some(thread),
        }
    }

    /// Stops the thread and waits for its end.
    pub fn stop(mut self) {
        self.stop.store(true, Ordering::Relaxed);
        let thread = self.thread.take().expect("stopped once");
        thread.join().expect("the writer failed");
    }
}

impl Drop for Writer {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}

/// How many lines these bytes are: a last one without a line ending counts.
pub fn line_count(bytes: &[u8]) -> u64 {
    bytes.split_inclusive(|&byte| byte == b'\n').count() as u64
}

/// The left text for a file of `bytes` with these chips, each on or not,
/// worked out line by line.
pub fn left_for(bytes: &[u8], chips: &[(Chip, bool)]) -> String {
    let lines = line_count(bytes);
    let patterns = |kind| {
        chips
            .iter()
            .filter(move |(chip, on)| *on && chip.kind == kind)
            .map(|(chip, _)| pattern_of(chip))
            .collect::<Vec<_>>()
    };
    let (includes, excludes) = (patterns(Kind::Include), patterns(Kind::Exclude));
    if includes.is_empty() && excludes.is_empty() {
        return status::lines(lines);
    }
    let passing = bytes
        .split_inclusive(|&byte| byte == b'\n')
        .map(|line| line.strip_suffix(b"\n").unwrap_or(line))
        .filter(|line| {
            (includes.is_empty() || includes.iter().any(|pattern| pattern.is_match(line)))
                && !excludes.iter().any(|pattern| pattern.is_match(line))
        })
        .count();
    status::filtered(passing as u64, lines)
}

/// Whether an entry of `/dev/fd` is a file, and its inode and length.
///
/// Reading an open file fails now and then while other threads open and close
/// files, so one failure tells nothing. An entry that fails each time is no
/// file: the kqueue of a watcher is one.
fn entry_id(entry: &Path) -> Option<(u64, u64)> {
    const TRIES: usize = 20;
    (0..TRIES)
        .find_map(|attempt| {
            if attempt > 0 {
                thread::sleep(Duration::from_millis(1));
            }
            fs::metadata(entry).ok()
        })
        .filter(fs::Metadata::is_file)
        .map(|metadata| (metadata.ino(), metadata.len()))
}

/// How many handles this process has to the file with this inode and length.
/// `None` if `/dev/fd` could not be listed to its end.
pub fn handles(id: (u64, u64)) -> Option<usize> {
    let mut found = 0;
    for entry in fs::read_dir("/dev/fd").expect("list /dev/fd") {
        if entry_id(&entry.ok()?.path()) == Some(id) {
            found += 1;
        }
    }
    Some(found)
}

/// Runs what is due until this process has `count` handles to the file.
pub fn wait_for_handles(cx: &mut TestAppContext, id: (u64, u64), count: usize) {
    let start = Instant::now();
    loop {
        cx.run_until_parked();
        let found = handles(id);
        if found == Some(count) {
            return;
        }
        assert!(
            start.elapsed() < GUARD,
            "{found:?} handles to the file after {GUARD:?}, not {count}"
        );
        thread::sleep(Duration::from_millis(1));
    }
}

// Waiting

/// Waits until the status bar shows the file as it is now, all of it, and
/// the chips on `chips` that are on have looked at every line.
pub async fn wait_until_shown(ui: &mut Ui, path: &Path, chips: &[(Chip, bool)]) {
    let bytes = fs::read(path).expect("read the test file");
    let expected = (left_for(&bytes, chips), status::size(bytes.len() as u64));
    ui.wait_until("the status bar", expected, Ui::status).await;
    ui.wait_until_scanned().await;
}

pub async fn wait_for_right(ui: &mut Ui, right: &str) {
    let right = right.to_string();
    ui.wait(move |window, _| status_text(window, STATUS_RIGHT) == right)
        .await;
}

/// What the window shows: the status bar, the chips, and the state and the
/// rows of each pane.
type Look = (
    (String, String),
    Vec<Shown>,
    Vec<(State, Vec<(u64, u64, String)>)>,
);

pub fn look(ui: &mut Ui) -> Look {
    let of_panes = panes(ui)
        .into_iter()
        .map(|pane| (ui.state(pane), ui.rows_in(pane)))
        .collect();
    (ui.status(), ui.chips(), of_panes)
}

/// Waits until every chip that is on has looked at every line, and the window
/// shows the same for 20 frames in a row.
pub async fn rest(ui: &mut Ui) {
    const REST: usize = 20;
    ui.wait_until_scanned().await;
    let start = Instant::now();
    let mut last = look(ui);
    let mut same = 0;
    while same < REST {
        assert!(start.elapsed() < GUARD, "no rest after {GUARD:?}: {last:?}");
        ui.idle(1).await;
        let now = look(ui);
        if now == last {
            same += 1;
        } else {
            same = 0;
            last = now;
        }
    }
}

/// Draws frames until `ready` holds in one, while the clock of the executor
/// stands still. Everything the app waits for must end.
pub fn draw_until(ui: &mut Ui, what: &str, mut ready: impl FnMut(&mut Window, &mut App) -> bool) {
    let start = Instant::now();
    loop {
        ui.cx.run_until_parked();
        ui.act(|window, cx| {
            window.simulate_next_frame(cx);
        });
        if ui.read(&mut ready) {
            return;
        }
        assert!(start.elapsed() < GUARD, "waited {GUARD:?} for {what}");
        thread::sleep(Duration::from_millis(1));
    }
}

/// The texts of the rows of `pane`, by number.
pub fn texts_in(ui: &mut Ui, pane: Pane) -> BTreeMap<u64, String> {
    ui.rows_in(pane)
        .into_iter()
        .map(|(_, number, text)| (number, text))
        .collect()
}

/// Waits until `ready` holds, in a window that draws only when the app asks
/// for it, as when nobody touches it.
pub fn wait_until_it_draws(
    ui: &mut Ui,
    what: &str,
    mut ready: impl FnMut(&mut Window, &mut App) -> bool,
) {
    let start = Instant::now();
    loop {
        ui.cx.run_until_parked();
        let drawn = ui
            .cx
            .update_window(ui.window, |_, window, cx| {
                window.simulate_next_frame(cx);
                ready(window, cx)
            })
            .expect("the window is open");
        if drawn {
            return;
        }
        assert!(start.elapsed() < GUARD, "waited {GUARD:?} for {what}");
        thread::sleep(Duration::from_millis(1));
    }
}

pub async fn wait_for_text(ui: &mut Ui, pane: Pane, number: u64, text: &str) {
    let what = format!("line {number} of the {pane:?} pane");
    ui.wait_until(&what, Some(text.to_string()), |ui| {
        texts_in(ui, pane).remove(&number)
    })
    .await;
}

// `Follow`

pub fn follows(ui: &mut Ui) -> bool {
    let main = ui.main.clone();
    ui.read(|_, cx| main.read(cx).follows())
}

/// Asserts that `Follow` is on, or off, by all that tells so in the window.
#[track_caller]
pub fn assert_follow(ui: &mut Ui, on: bool, when: &str) {
    assert_eq!(follows(ui), on, "{when}: MainView::follows");
    let text = ui.read(|window, _| status_text(window, STATUS_FOLLOW));
    assert_eq!(text, if on { FOLLOWING } else { "" }, "{when}: the text");
    assert_eq!(ui.has(STATUS_FOLLOW), on, "{when}: the element");
}

/// Switches `Follow` on with its key, if it is off.
#[track_caller]
pub fn follow(ui: &mut Ui) {
    if !follows(ui) {
        ui.press(FOLLOW_KEY);
    }
    assert_follow(ui, true, "switched on");
    assert_at_ends(ui, "switched on");
}

/// Each pane on screen in the last frame drawn that is not at its end, with
/// where it is.
pub fn off_end(main: &Entity<MainView>, cx: &App) -> Vec<String> {
    let main = main.read(cx);
    let off = |name: &str, view: &Entity<LogView>| {
        let view = view.read(cx);
        let (position, end) = (view.position(), view.viewport().end());
        let count = view.viewport().line_count;
        let last = view
            .frame()
            .and_then(|frame| frame.rows.last())
            .map_or(0, |row| row.line + 1);
        let at_end = (position.line, position.offset) == (end.line, end.offset) && last == count;
        (!at_end).then(|| {
            format!(
                "the {name} pane is at {position:?}, not {end:?}, and draws up to line {last} \
                 of {count}"
            )
        })
    };
    let upper = main.log_view().and_then(|view| off("upper", view));
    let lower = main.matches_view().and_then(|view| off("lower", view));
    upper.into_iter().chain(lower).collect()
}

/// Asserts that every pane on screen is at its end.
#[track_caller]
pub fn assert_at_ends(ui: &mut Ui, when: &str) {
    let main = ui.main.clone();
    let off = ui.read(|_, cx| off_end(&main, cx));
    assert!(off.is_empty(), "{when}: {off:?}");
}

/// Asserts for `frames` frames that every pane on screen is at its end.
pub async fn assert_stays_at_ends(ui: &mut Ui, frames: usize, when: &str) {
    for frame in 0..frames {
        assert_at_ends(ui, &format!("{when}, frame {frame}"));
        ui.idle(1).await;
    }
}

// The fresh window

/// A row as far as two windows that show the same have it.
#[derive(Clone, Debug, PartialEq)]
pub struct SeenRow {
    /// Counted from 0 among the lines of the pane.
    pub line: u64,
    pub text: String,
    /// What is colored, and by which chip.
    pub colors: ChipRuns,
    pub strip: bool,
}

/// By number.
pub type SeenRows = BTreeMap<u64, SeenRow>;

pub fn seen_rows(ui: &mut Ui, pane: Pane) -> SeenRows {
    let chips = ui.chip_colors();
    let view = ui.pane(pane);
    ui.read(|_, cx| {
        let view = view.read(cx);
        let mut colors = by_chip(&painted(view), &chips);
        let frame = view.frame().expect("no frame yet");
        frame
            .rows
            .iter()
            .map(|row| {
                let number = number_of(row);
                let seen = SeenRow {
                    line: row.line,
                    text: row
                        .text
                        .iter()
                        .map(|piece| piece.text.text.to_string())
                        .collect(),
                    colors: colors.remove(&number).unwrap_or_default(),
                    strip: row.strip.is_some(),
                };
                (number, seen)
            })
            .collect()
    })
}

/// All that two windows that show the same have in common.
#[derive(Debug)]
struct Whole {
    left: String,
    chips: Vec<Shown>,
    /// The rows of each pane at its first line, in its middle and at its
    /// end.
    panes: Vec<(Pane, [SeenRows; 3])>,
}

impl Whole {
    /// Scrolls the panes.
    fn of(ui: &mut Ui) -> Self {
        let panes = panes(ui)
            .into_iter()
            .map(|pane| {
                let middle = ui.count_in(pane) / 2;
                let end = ui.end_in(pane);
                let rows = [(0, 0.0), (middle, 5.0), end].map(|(line, offset)| {
                    ui.scroll_in(pane, line, offset);
                    seen_rows(ui, pane)
                });
                (pane, rows)
            })
            .collect();
        Self {
            left: ui.left_status(),
            chips: ui.chips(),
            panes,
        }
    }

    /// The first thing that is not as in `fresh`.
    fn difference(&self, fresh: &Self) -> Option<String> {
        if self.left != fresh.left {
            return Some(format!(
                "the left text '{}', not '{}'",
                self.left, fresh.left
            ));
        }
        if self.chips != fresh.chips {
            return Some(format!("the chips {:?}, not {:?}", self.chips, fresh.chips));
        }
        let on_screen = |whole: &Self| {
            whole
                .panes
                .iter()
                .map(|(pane, _)| *pane)
                .collect::<Vec<_>>()
        };
        if on_screen(self) != on_screen(fresh) {
            return Some(format!("the panes {:?}", on_screen(self)));
        }
        let places = ["at its first line", "in its middle", "at its end"];
        self.panes
            .iter()
            .zip(&fresh.panes)
            .find_map(|((pane, rows), (_, fresh))| {
                (0..places.len()).find_map(|at| {
                    let found = rows_differ(&rows[at], &fresh[at])?;
                    Some(format!("the {pane:?} pane {}: {found}", places[at]))
                })
            })
    }
}

/// The first row that is not as in `fresh`. A border that was dragged is at
/// the same place to 1 pixel only, so one row may come or go.
fn rows_differ(rows: &SeenRows, fresh: &SeenRows) -> Option<String> {
    let missing = |from: &SeenRows, other: &SeenRows| {
        from.keys()
            .filter(|number| !other.contains_key(number))
            .count()
    };
    if missing(rows, fresh) > 1 || missing(fresh, rows) > 1 {
        let numbers = |rows: &SeenRows| rows.keys().copied().collect::<Vec<_>>();
        return Some(format!(
            "the lines {:?}, not {:?}",
            numbers(rows),
            numbers(fresh)
        ));
    }
    rows.iter()
        .filter_map(|(number, row)| Some((number, row, fresh.get(number)?)))
        .find(|(_, row, fresh)| row != fresh)
        .map(|(number, row, fresh)| format!("line {number} is {row:?}, not {fresh:?}"))
}

/// Asserts that the window shows the same as a fresh window once it has come
/// to rest. `chips` are its chips, on or off. Nobody writes to the file any
/// longer, and the find bar is closed.
///
/// Switches `Follow` off, and scrolls the panes.
pub async fn assert_as_fresh(ui: &mut Ui, path: &Path, chips: &[(Chip, bool)], when: &str) {
    assert!(!ui.bar_open(), "{when}: the find bar is open");
    let mode = if ui.is_in_place() {
        Mode::InPlace
    } else {
        Mode::Split
    };
    let mut cx = ui.cx.clone();
    let mut fresh = window(mode, file(path), &mut cx).await;
    wait_until_shown(&mut fresh, path, &[]).await;
    for (n, (chip, on)) in chips.iter().enumerate() {
        fresh.add(chip);
        if !on {
            fresh.click_chip(n);
        }
    }
    wait_until_shown(&mut fresh, path, chips).await;
    rest(&mut fresh).await;
    // It would hold the panes at their ends, where they are compared at
    // three places.
    if follows(ui) {
        ui.press(FOLLOW_KEY);
        assert_follow(ui, false, "switched off to compare");
    }
    if fresh.has_lower() && ui.has_lower() {
        let top = f32::from(ui.bounds_of(Pane::Lower).top());
        if (f32::from(fresh.bounds_of(Pane::Lower).top()) - top).abs() > 0.5 {
            fresh.drag_border_to(top);
        }
    }
    let expected = Whole::of(&mut fresh);

    let start = Instant::now();
    while let Some(difference) = Whole::of(ui).difference(&expected) {
        assert!(
            start.elapsed() < GUARD,
            "{when}: not as a fresh window after {GUARD:?}: {difference}"
        );
        ui.idle(5).await;
    }
    rest(ui).await;
    let later = Whole::of(ui).difference(&expected);
    assert_eq!(later, None, "{when}: not as a fresh window at rest");
    fresh.close();
}

/// Left and right text, as drawn in the last frame.
pub fn drawn_status(window: &Window) -> (String, String) {
    (
        status_text(window, STATUS_LEFT),
        status_text(window, STATUS_RIGHT),
    )
}

/// SplitMix64, for repeatable random numbers below `limit`.
pub fn random(state: &mut u64, limit: u64) -> u64 {
    *state = state.wrapping_add(0x9e37_79b9_7f4a_7c15);
    let mut z = *state;
    z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    (z ^ (z >> 31)) % limit
}
