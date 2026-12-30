//! A window of the app with the filter bar of spec M3-2, for the tests in
//! `filter_bar.rs` and `filter_lines.rs`.
//!
//! Files are indexed and scanned on real threads while the clock of the
//! tests is simulated. Every wait polls for up to 600 seconds of test time
//! and sleeps 1 ms of real time on each try.
//!
//! The endless scan is a generated log of `u64::MAX` lines: a scan of it
//! never ends. A test that starts one removes its chips or closes the window
//! at its end.
//!
//! While a scan runs, something is due again and again: [`Ui::settle`] may
//! run until the scan has ended, and never comes back from an endless one.
//! The methods with `_now` in their name do the same without it.

use std::{
    fmt::Debug,
    fs::{self, OpenOptions},
    ops::Range,
    path::{Path, PathBuf},
    thread,
    time::Duration,
};

use gpui_kit::{
    Action, AnyWindowHandle, App, AppContext as _, ClipboardItem, ElementId, Entity,
    Focusable as _, Hsla, InputEvent as _, Modifiers, MouseButton, MouseDownEvent, MouseUpEvent,
    OwnedMenuItem, Pixels, Point, Role, TestAppContext, Window,
    base::test_support::texts,
    component::{Theme, ThemeMode},
    point, px,
    test::{TestAppContextExt as _, TestEventExt as _, TestQueryExt as _, TestWindowExt as _},
};
use skylog::{
    app,
    args::{Options, Start},
    filter_bar::{BAR, CHIP, COUNT, EXCLUDE, FIELD, INCLUDE, MATCH_CASE, REGEX, REMOVE, SWITCH},
    log_view::{self, LogView},
    main_view::{MainView, STATUS_LEFT, STATUS_RIGHT},
    status,
};
use skylog_core::{
    scroll::{ColumnPosition, ScrollPosition},
    selection::TextPosition,
};
use tempfile::TempDir;

use crate::files::{temp_dir, write_file};

/// How long a wait may take, in test time.
pub const LIMIT: Duration = Duration::from_secs(600);
/// Frames that [`Ui::wait_in_scan`] and [`Ui::wait_in_frames`] draw at most,
/// as many as [`Ui::wait`].
const FRAMES: usize = 60_000;
/// Frames the log may take to show what the chips found, once they have
/// looked at every line.
const CATCH_UP: usize = 500;
/// What the clipboard holds before Cmd-C.
const SENTINEL: &str = "on the clipboard before";
pub const NO_MATCH: &str = "No matching lines";
/// Between line numbers and text, as in `log_view.rs`.
const GUTTER_PADDING: f32 = 10.0;

/// The file of the table of AC-10.
pub const TABLE: [&str; 6] = [
    "INFO start",
    "ERROR disk a.b",
    "DEBUG axb",
    "WARN slow ERROR",
    "INFO error disk",
    "DEBUG idle",
];

pub fn file(path: &Path) -> Options {
    Options {
        start: Start::File(path.to_owned()),
        bench: None,
        session: true,
    }
}

pub fn generated(lines: u64) -> Options {
    Options {
        start: Start::Generated { lines },
        bench: None,
        session: true,
    }
}

/// `lines` joined, each with `\n`.
pub fn lines_file(dir: &TempDir, name: &str, lines: &[&str]) -> PathBuf {
    let bytes: String = lines.iter().map(|line| format!("{line}\n")).collect();
    write_file(dir, name, bytes.as_bytes())
}

/// Line `index` of a file of [`keep_drop`]: every third line from the first
/// is kept by the chip `keep`.
pub fn keep_drop_line(index: u64) -> String {
    if index.is_multiple_of(3) {
        format!("keep {index}")
    } else {
        format!("drop {index}")
    }
}

/// `count` lines of [`keep_drop_line`].
pub fn keep_drop(count: u64) -> Vec<u8> {
    let mut bytes = Vec::new();
    for index in 0..count {
        bytes.extend_from_slice(keep_drop_line(index).as_bytes());
        bytes.push(b'\n');
    }
    bytes
}

/// Cuts the file to `len` bytes through a handle of its own.
pub fn cut(path: &Path, len: u64) {
    OpenOptions::new()
        .write(true)
        .open(path)
        .expect("open the test file to cut it")
        .set_len(len)
        .expect("cut the test file");
}

/// A number with a comma every three digits.
pub fn grouped(number: u64) -> String {
    let digits = number.to_string();
    let mut text = String::new();
    for (index, digit) in digits.chars().enumerate() {
        if index > 0 && (digits.len() - index).is_multiple_of(3) {
            text.push(',');
        }
        text.push(digit);
    }
    text
}

/// The number at the start of the text of a chip: `1,234…` is 1234.
#[track_caller]
pub fn count_of(text: &str) -> u64 {
    let digits: String = text
        .chars()
        .take_while(|char| char.is_ascii_digit() || *char == ',')
        .filter(char::is_ascii_digit)
        .collect();
    digits
        .parse()
        .unwrap_or_else(|_| panic!("no number in the chip text {text:?}"))
}

/// Whether the number of a chip is final.
pub fn is_final(count: &str) -> bool {
    !count.is_empty() && !count.ends_with('…')
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Include,
    Exclude,
}

/// The ways to add a chip, or to change one.
#[derive(Clone, Copy, Debug)]
pub enum Way {
    Enter,
    ShiftEnter,
    IncludeButton,
    ExcludeButton,
}

impl Way {
    pub const ALL: [Self; 4] = [
        Self::Enter,
        Self::IncludeButton,
        Self::ShiftEnter,
        Self::ExcludeButton,
    ];

    pub fn kind(self) -> Kind {
        match self {
            Self::Enter | Self::IncludeButton => Kind::Include,
            Self::ShiftEnter | Self::ExcludeButton => Kind::Exclude,
        }
    }
}

/// What a chip is made of.
#[derive(Clone, Debug)]
pub struct Chip {
    pub text: String,
    pub kind: Kind,
    pub regex: bool,
    pub case: bool,
}

impl Chip {
    pub fn include(text: &str) -> Self {
        Self {
            text: text.to_string(),
            kind: Kind::Include,
            regex: false,
            case: false,
        }
    }

    pub fn exclude(text: &str) -> Self {
        Self {
            kind: Kind::Exclude,
            ..Self::include(text)
        }
    }

    pub fn regex(self) -> Self {
        Self {
            regex: true,
            ..self
        }
    }

    pub fn case(self) -> Self {
        Self { case: true, ..self }
    }

    /// The accessible label of AC-20.
    pub fn label(&self) -> String {
        let kind = match self.kind {
            Kind::Include => "Include",
            Kind::Exclude => "Exclude",
        };
        let regex = if self.regex { " regex" } else { "" };
        let case = if self.case { ", match case" } else { "" };
        format!("{kind}{regex} {}{case}", self.text)
    }

    fn way(&self) -> Way {
        match self.kind {
            Kind::Include => Way::Enter,
            Kind::Exclude => Way::ShiftEnter,
        }
    }
}

/// A chip as the window shows it.
#[derive(Clone, Debug, PartialEq)]
pub struct Shown {
    pub label: String,
    pub on: bool,
    /// The number on it, with what follows it.
    pub count: String,
}

/// A row of the log: line counted from 0 among the shown lines, the number
/// it shows, and its text.
pub type Row = (u64, u64, String);

/// One window of the app.
pub struct Ui {
    pub cx: TestAppContext,
    pub window: AnyWindowHandle,
    pub main: Entity<MainView>,
}

impl Ui {
    /// Sets the app up, opens its window, and switches it to in place: the
    /// one filtered pane of spec M3-2.
    pub async fn start(options: Options, cx: &mut TestAppContext) -> Self {
        cx.update(app::init);
        let opened = cx.update(|cx| app::open(options, cx));
        let (window, main) = opened.await.expect("the window did not open");
        let mut ui = Self {
            cx: cx.clone(),
            window,
            main,
        };
        ui.act(|_, _| {});
        ui.press("secondary-alt-s");
        let main = ui.main.clone();
        assert!(
            ui.read(|_, cx| main.read(cx).is_in_place()),
            "Cmd-Option-S did not switch to in place"
        );
        ui
    }

    /// The file of the table of AC-10, indexed.
    pub async fn table(cx: &mut TestAppContext) -> (TempDir, Self) {
        let dir = temp_dir();
        let path = lines_file(&dir, "table.log", &TABLE);
        let mut ui = Self::start(file(&path), cx).await;
        ui.wait_until_indexed("6 lines", &path).await;
        (dir, ui)
    }

    /// A file of `lines` lines of [`keep_drop_line`], indexed.
    pub async fn keep_drop(lines: u64, cx: &mut TestAppContext) -> (TempDir, PathBuf, Self) {
        let dir = temp_dir();
        let path = write_file(&dir, "keep.log", &keep_drop(lines));
        let mut ui = Self::start(file(&path), cx).await;
        ui.wait_until_indexed(&status::lines(lines), &path).await;
        (dir, path, ui)
    }

    /// Does something in the window, then draws a frame.
    pub fn act<R>(&mut self, act: impl FnOnce(&mut Window, &mut App) -> R) -> R {
        self.cx
            .update_window(self.window, |_, window, cx| {
                let result = act(window, cx);
                window.render_frame(cx);
                result
            })
            .expect("the window is open")
    }

    /// Draws a frame, then reads from it.
    pub fn read<R>(&mut self, read: impl FnOnce(&mut Window, &mut App) -> R) -> R {
        self.cx
            .update_window(self.window, |_, window, cx| {
                window.render_frame(cx);
                read(window, cx)
            })
            .expect("the window is open")
    }

    pub fn press(&mut self, key: &str) {
        self.act(|window, cx| window.press(key, cx));
    }

    /// Types into what has the keys, without a click.
    pub fn type_text(&mut self, text: &str) {
        self.act(|window, cx| window.input(text, cx));
    }

    /// Runs what is due until nothing is, and draws two frames. During a scan
    /// that may take until its end.
    pub fn settle(&mut self) {
        self.cx.run_until_parked();
        self.act(|_, _| {});
        self.act(|_, _| {});
    }

    /// Polls `ready` after each frame until it holds.
    pub async fn wait(&mut self, mut ready: impl FnMut(&mut Window, &mut App) -> bool) {
        let mut cx = self.cx.clone();
        cx.wait_for(self.window, LIMIT, move |window, cx| {
            window.simulate_next_frame(cx);
            let ready = ready(window, cx);
            if !ready {
                thread::sleep(Duration::from_millis(1));
            }
            ready
        })
        .await;
    }

    /// As [`Self::wait`], but the app runs only one task between two frames.
    /// So a scan that keeps the app busy cannot go on, unseen, to its end, or
    /// for ever if it has none.
    pub fn wait_in_scan(&mut self, mut ready: impl FnMut(&mut Window, &mut App) -> bool) {
        self.draw_until(|ui| {
            let is_ready = ui.read(&mut ready);
            if !is_ready {
                ui.cx.executor().tick();
            }
            is_ready
        });
    }

    /// Draws frames until `ready` holds in one, and runs no task of the app
    /// between two of them. Each frame takes what the scans found, but the
    /// lines shown stay: to combine millions of lines takes a debug build
    /// longer than the rest of the scan.
    pub fn wait_in_frames(&mut self, mut ready: impl FnMut(&mut Window, &mut App) -> bool) {
        self.draw_until(|ui| ui.read(&mut ready));
    }

    fn draw_until(&mut self, mut ready: impl FnMut(&mut Self) -> bool) {
        for _ in 0..FRAMES {
            if ready(self) {
                return;
            }
            thread::sleep(Duration::from_millis(1));
        }
        panic!("what the test waits for did not come in {FRAMES} frames");
    }

    /// Lets the app run for `frames` frames.
    pub async fn idle(&mut self, frames: usize) {
        let mut count = 0;
        self.wait(move |_, _| {
            count += 1;
            count > frames
        })
        .await;
    }

    /// Waits until `observe` gives `expected`, after the chips that are on
    /// have looked at every line. Fails with both if it does not come.
    pub async fn wait_for<T: PartialEq + Debug>(
        &mut self,
        what: &str,
        expected: T,
        mut observe: impl FnMut(&mut Self) -> T,
    ) {
        self.wait_until_scanned().await;
        for _ in 0..CATCH_UP {
            if observe(self) == expected {
                return;
            }
            self.idle(1).await;
        }
        assert_eq!(observe(self), expected, "{what}");
    }

    pub async fn wait_for_status(&mut self, left: &str) {
        let left = left.to_string();
        self.wait(move |window, _| status_text(window, STATUS_LEFT) == left)
            .await;
    }

    /// Waits until the file is indexed to its end and shows `lines`.
    pub async fn wait_until_indexed(&mut self, lines: &str, path: &Path) {
        let left = lines.to_string();
        let right = status::size(fs::metadata(path).unwrap().len());
        self.wait(move |window, _| {
            status_text(window, STATUS_LEFT) == left && status_text(window, STATUS_RIGHT) == right
        })
        .await;
    }

    /// Waits until a log is on screen with at least `lines` lines.
    pub async fn wait_for_lines(&mut self, lines: u64) {
        let main = self.main.clone();
        self.wait(move |_, cx| {
            main.read(cx)
                .log_view()
                .is_some_and(|log| log.read(cx).viewport().line_count >= lines)
        })
        .await;
    }

    /// Waits until the keyboard goes to the log.
    pub async fn wait_for_log_focus(&mut self) {
        let main = self.main.clone();
        self.wait(move |window, cx| {
            main.read(cx)
                .log_view()
                .is_some_and(|log| log.read(cx).focus_handle(cx).is_focused(window))
        })
        .await;
    }

    pub fn log(&mut self) -> Option<Entity<LogView>> {
        let main = self.main.clone();
        self.cx.read(|cx| main.read(cx).log_view().cloned())
    }

    pub fn view(&mut self) -> Entity<LogView> {
        self.log().expect("a log is open")
    }

    pub fn status(&mut self) -> (String, String) {
        self.read(|window, _| {
            (
                status_text(window, STATUS_LEFT),
                status_text(window, STATUS_RIGHT),
            )
        })
    }

    pub fn left_status(&mut self) -> String {
        self.status().0
    }

    pub fn shows(&mut self, text: &str) -> bool {
        self.read(|window, _| shows(window, text))
    }

    pub fn has(&mut self, id: &'static str) -> bool {
        self.read(|window, _| window.try_find(id).is_some())
    }

    // The bar

    /// The text in the filter field.
    #[track_caller]
    pub fn field(&mut self) -> String {
        self.read(|window, _| window.find(FIELD).value().unwrap_or_default().to_string())
    }

    pub fn field_focused(&mut self) -> bool {
        self.read(|window, _| {
            window
                .try_find(FIELD)
                .is_some_and(|field| field.focused() == Some(true))
        })
    }

    /// `Regex` and `Match case`.
    #[track_caller]
    pub fn toggles(&mut self) -> (bool, bool) {
        self.read(|window, _| {
            let checked = |id| window.find(id).checked() == Some(true);
            (checked(REGEX), checked(MATCH_CASE))
        })
    }

    pub fn click(&mut self, id: &'static str) {
        self.act(|window, cx| window.click(id, cx));
    }

    /// Clicks the toggles that are not as asked.
    pub fn set_toggles(&mut self, regex: bool, case: bool) {
        let (now_regex, now_case) = self.toggles();
        if now_regex != regex {
            self.click(REGEX);
        }
        if now_case != case {
            self.click(MATCH_CASE);
        }
        assert_eq!(self.toggles(), (regex, case), "the toggles did not switch");
    }

    /// Gives the keys to the field with Cmd-Option-F.
    #[track_caller]
    pub fn focus_field(&mut self) {
        self.press("secondary-alt-f");
        assert!(self.field_focused(), "Cmd-Option-F did not focus the field");
    }

    /// Empties the field, which has the keys.
    pub fn clear(&mut self) {
        if !self.field().is_empty() {
            self.press("secondary-a");
            self.press("backspace");
        }
        assert_eq!(self.field(), "", "the field was not emptied");
    }

    pub fn submit(&mut self, way: Way) {
        self.submit_now(way);
        self.settle();
    }

    /// [`Self::submit`] without [`Self::settle`].
    pub fn submit_now(&mut self, way: Way) {
        match way {
            Way::Enter => self.press("enter"),
            Way::ShiftEnter => self.press("shift-enter"),
            Way::IncludeButton => self.click(INCLUDE),
            Way::ExcludeButton => self.click(EXCLUDE),
        }
    }

    /// Sets the toggles, puts the text of `chip` in the field, and submits
    /// it in `way`.
    pub fn enter(&mut self, text: &str, regex: bool, case: bool, way: Way) {
        self.enter_now(text, regex, case, way);
        self.settle();
    }

    /// [`Self::enter`] without [`Self::settle`].
    pub fn enter_now(&mut self, text: &str, regex: bool, case: bool, way: Way) {
        self.set_toggles(regex, case);
        if !self.field_focused() {
            self.focus_field();
        }
        self.clear();
        self.type_text(text);
        assert_eq!(self.field(), text, "typed into the field");
        self.submit_now(way);
    }

    /// Adds `chip` with Enter or Shift-Enter.
    pub fn add(&mut self, chip: &Chip) {
        self.add_in(chip, chip.way());
    }

    /// [`Self::add`] without [`Self::settle`].
    pub fn add_now(&mut self, chip: &Chip) {
        self.enter_now(&chip.text, chip.regex, chip.case, chip.way());
    }

    /// Adds `chip` in `way`, whose kind wins over that of the chip.
    pub fn add_in(&mut self, chip: &Chip, way: Way) {
        self.enter(&chip.text, chip.regex, chip.case, way);
    }

    /// The message about an invalid regex, if one is shown.
    pub fn message(&mut self) -> Option<String> {
        self.read(|window, _| {
            texts(window)
                .iter()
                .find(|text| text.visible() && text.text().starts_with("Invalid regex"))
                .map(|text| text.text().to_string())
        })
    }

    // Chips

    pub fn chip_count(&mut self) -> usize {
        self.read(|window, _| chip_count(window))
    }

    pub fn chips(&mut self) -> Vec<Shown> {
        self.read(|window, _| {
            (0..chip_count(window))
                .map(|n| shown_chip(window, n))
                .collect()
        })
    }

    pub fn labels(&mut self) -> Vec<String> {
        self.chips().into_iter().map(|chip| chip.label).collect()
    }

    #[track_caller]
    pub fn chip(&mut self, n: usize) -> Shown {
        let chips = self.chips();
        chips
            .get(n)
            .cloned()
            .unwrap_or_else(|| panic!("no chip {n} among {chips:?}"))
    }

    /// Clicks what switches chip `n`.
    pub fn click_chip(&mut self, n: usize) {
        self.click_chip_now(n);
        self.settle();
    }

    /// [`Self::click_chip`] without [`Self::settle`].
    pub fn click_chip_now(&mut self, n: usize) {
        self.act(|window, cx| window.within((CHIP, n)).click(SWITCH, cx));
    }

    pub fn double_click_chip(&mut self, n: usize) {
        self.double_click_chip_now(n);
        self.settle();
    }

    /// [`Self::double_click_chip`] without [`Self::settle`].
    pub fn double_click_chip_now(&mut self, n: usize) {
        self.act(|window, cx| window.within((CHIP, n)).double_click(SWITCH, cx));
    }

    pub fn remove_chip(&mut self, n: usize) {
        self.remove_chip_now(n);
        self.settle();
    }

    /// [`Self::remove_chip`] without [`Self::settle`]. Presses and releases in
    /// one frame: while the chip scans, its number may get wider in the next
    /// one and move the × from under the click.
    pub fn remove_chip_now(&mut self, n: usize) {
        let modifiers = Modifiers::default();
        self.act(|window, cx| {
            window.render_frame(cx);
            let position = window.within((CHIP, n)).find(REMOVE).bounds().center();
            let down = MouseDownEvent {
                button: MouseButton::Left,
                position,
                modifiers,
                click_count: 1,
                first_mouse: false,
            };
            let up = MouseUpEvent {
                button: MouseButton::Left,
                position,
                modifiers,
                click_count: 1,
            };
            window.dispatch_event(down.to_platform_input(), cx);
            window.dispatch_event(up.to_platform_input(), cx);
        });
    }

    pub fn remove_all(&mut self) {
        while self.chip_count() > 0 {
            let before = self.chip_count();
            self.remove_chip(0);
            assert_eq!(self.chip_count(), before - 1, "a chip was not removed");
        }
    }

    pub fn chip_color(&mut self, n: usize) -> Option<Hsla> {
        let main = self.main.clone();
        self.read(|_, cx| main.read(cx).chip_color(n, cx))
    }

    /// Waits until every chip that is on has looked at every line.
    pub async fn wait_until_scanned(&mut self) {
        self.wait(|window, _| {
            (0..chip_count(window))
                .map(|n| shown_chip(window, n))
                .filter(|chip| chip.on)
                .all(|chip| is_final(&chip.count))
        })
        .await;
    }

    /// Waits until chip `n` shows a number that `ready` accepts.
    pub async fn wait_for_chip(&mut self, n: usize, mut ready: impl FnMut(&str) -> bool) {
        self.wait(move |window, _| n < chip_count(window) && ready(&shown_chip(window, n).count))
            .await;
    }

    // The log

    /// The rows drawn.
    pub fn rows(&mut self) -> Vec<Row> {
        let main = self.main.clone();
        self.read(|_, cx| rows(&main, cx))
    }

    /// How many lines are shown, and the numbers of those drawn.
    pub fn shown(&mut self) -> (u64, Vec<u64>) {
        let rows = self.rows();
        let view = self.view();
        let count = self.cx.read(|cx| view.read(cx).viewport().line_count);
        (count, rows.into_iter().map(|row| row.1).collect())
    }

    /// Waits until the shown lines are those numbered `expected`, all of
    /// them drawn.
    pub async fn wait_for_shown(&mut self, expected: &[u64]) {
        let expected = (expected.len() as u64, expected.to_vec());
        self.wait_for("the shown lines", expected, Self::shown)
            .await;
    }

    /// Waits until `lines` lines are shown.
    pub async fn wait_for_line_count(&mut self, lines: u64) {
        self.wait_for("the number of shown lines", lines, |ui| ui.line_count())
            .await;
    }

    pub fn line_count(&mut self) -> u64 {
        let view = self.view();
        self.read(|_, cx| view.read(cx).viewport().line_count)
    }

    pub fn position(&mut self) -> (u64, f32) {
        let view = self.view();
        self.read(|_, cx| {
            let position = view.read(cx).position();
            (position.line, position.offset)
        })
    }

    /// The position at the end of the log.
    pub fn end(&mut self) -> (u64, f32) {
        let view = self.view();
        self.read(|_, cx| {
            let end = view.read(cx).viewport().end();
            (end.line, end.offset)
        })
    }

    pub fn scroll_to(&mut self, line: u64, offset: f32) {
        let view = self.view();
        self.act(|_, cx| {
            view.update(cx, |view, cx| {
                view.scroll_to(ScrollPosition { line, offset }, cx)
            })
        });
    }

    pub fn column(&mut self) -> ColumnPosition {
        let view = self.view();
        self.read(|_, cx| view.read(cx).column_position())
    }

    pub fn text_left(&mut self) -> f32 {
        let view = self.view();
        self.read(|_, cx| f32::from(view.read(cx).frame().expect("no frame yet").text.left()))
    }

    pub fn selection(&mut self) -> Option<Range<TextPosition>> {
        let view = self.view();
        self.read(|_, cx| view.read(cx).selection())
    }

    /// How far below the top of the log the row numbered `number` is drawn.
    pub fn height_of(&mut self, number: u64) -> Option<f32> {
        let view = self.view();
        self.read(|_, cx| {
            let frame = view.read(cx).frame()?;
            frame
                .rows
                .iter()
                .find(|row| row_number(row) == number)
                .map(|row| f32::from(row.top - frame.bounds.top()))
        })
    }

    /// Asserts that the row numbered `number` is `height` px below the top
    /// of the log, to 1 px.
    #[track_caller]
    pub fn assert_height(&mut self, number: u64, height: f32, when: &str) {
        let found = self.height_of(number);
        let position = self.position();
        let found =
            found.unwrap_or_else(|| panic!("{when}: line {number} is not drawn, at {position:?}"));
        assert!(
            (found - height).abs() <= 1.0,
            "{when}: line {number} is {found} px below the top of the log, not {height}"
        );
    }

    /// The middle of the number of the row numbered `number`.
    #[track_caller]
    pub fn on_number(&mut self, number: u64) -> Point<Pixels> {
        let view = self.view();
        self.read(|_, cx| {
            let view = view.read(cx);
            let frame = view.frame().expect("no frame yet");
            let row = frame
                .rows
                .iter()
                .find(|row| row_number(row) == number)
                .unwrap_or_else(|| panic!("line {number} is not drawn"));
            let y = row.top + px(view.viewport().line_height / 2.0);
            let right = frame.text.left() - px(GUTTER_PADDING);
            point(right - row.number.width() / 2., y)
        })
    }

    /// The middle of column `column` of the row numbered `number`, with the
    /// log at column 0.
    #[track_caller]
    pub fn on_text(&mut self, number: u64, column: u64) -> Point<Pixels> {
        let view = self.view();
        self.read(|_, cx| {
            let view = view.read(cx);
            let frame = view.frame().expect("no frame yet");
            let row = frame
                .rows
                .iter()
                .find(|row| row_number(row) == number)
                .unwrap_or_else(|| panic!("line {number} is not drawn"));
            let y = row.top + px(view.viewport().line_height / 2.0);
            let x = frame.text.left() + frame.column_width * (column as f32 + 0.5);
            point(x, y)
        })
    }

    /// `count` clicks at `at`, with `modifiers`.
    pub fn click_at(&mut self, at: Point<Pixels>, count: usize, modifiers: Modifiers) {
        self.act(|window, cx| window.change_modifiers(modifiers, cx));
        for press in 1..=count {
            self.act(|window, cx| {
                window.dispatch_event(
                    MouseDownEvent {
                        button: MouseButton::Left,
                        position: at,
                        modifiers,
                        click_count: press,
                        first_mouse: false,
                    }
                    .to_platform_input(),
                    cx,
                );
            });
            self.act(|window, cx| {
                window.dispatch_event(
                    MouseUpEvent {
                        button: MouseButton::Left,
                        position: at,
                        modifiers,
                        click_count: press,
                    }
                    .to_platform_input(),
                    cx,
                );
            });
        }
        self.act(|window, cx| window.change_modifiers(Modifiers::default(), cx));
    }

    /// Selects the line numbered `number` with a click on its number.
    pub fn click_number(&mut self, number: u64) {
        let at = self.on_number(number);
        self.click_at(at, 1, Modifiers::default());
    }

    /// Selects the word at `column` of the line numbered `number`.
    pub fn double_click_word(&mut self, number: u64, column: u64) {
        let at = self.on_text(number, column);
        self.click_at(at, 2, Modifiers::default());
    }

    /// Selects from the last click to the line numbered `number`.
    pub fn shift_click_number(&mut self, number: u64) {
        let at = self.on_number(number);
        let shift = Modifiers {
            shift: true,
            ..Modifiers::default()
        };
        self.click_at(at, 1, shift);
    }

    /// Presses Cmd-C and returns what it put on the clipboard.
    pub async fn copy(&mut self) -> String {
        self.cx
            .write_to_clipboard(ClipboardItem::new_string(SENTINEL.to_string()));
        self.press("secondary-c");
        self.wait(|_, cx| {
            cx.read_from_clipboard()
                .and_then(|item| item.text())
                .as_deref()
                != Some(SENTINEL)
        })
        .await;
        self.cx
            .read_from_clipboard()
            .and_then(|item| item.text())
            .expect("text on the clipboard")
    }

    pub fn set_clipboard(&mut self, text: &str) {
        self.cx
            .write_to_clipboard(ClipboardItem::new_string(text.to_string()));
    }

    // Elsewhere

    /// Shows the file dialog with Cmd-Shift-O and answers it with `path`.
    pub fn choose(&mut self, path: &Path) {
        self.press("secondary-shift-o");
        if !self.cx.did_prompt_for_paths() {
            self.cx.run_until_parked();
        }
        assert!(self.cx.did_prompt_for_paths(), "no file dialog was shown");
        let path = path.to_path_buf();
        self.cx
            .simulate_path_prompt_response(move |_| Some(vec![path]));
        self.cx.run_until_parked();
        self.act(|_, _| {});
    }

    pub fn alert(&mut self) -> Option<(String, String)> {
        self.read(|window, _| {
            window
                .find_all_by_role(Role::AlertDialog)
                .into_iter()
                .find(|dialog| dialog.label().is_some())
                .map(|dialog| {
                    (
                        dialog.label().unwrap_or_default().to_string(),
                        dialog.description().unwrap_or_default().to_string(),
                    )
                })
        })
    }

    pub async fn wait_for_alert(&mut self) -> (String, String) {
        self.wait(|window, _| {
            window
                .find_all_by_role(Role::AlertDialog)
                .into_iter()
                .any(|dialog| dialog.label().is_some())
        })
        .await;
        self.alert().unwrap()
    }

    /// Runs the item `item` of the menu `menu`.
    pub fn menu(&mut self, menu: &str, item: &str) {
        let action = self.cx.update(|cx| menu_item(menu, item, cx));
        self.act(|window, cx| window.dispatch_action(action, cx));
        self.settle();
    }

    pub fn set_theme(&mut self, mode: ThemeMode) {
        self.cx.update(|cx| Theme::change(mode, None, cx));
        self.settle();
    }

    /// Closes the window, which stops indexing and scans.
    pub fn close(self) {
        let Self {
            mut cx,
            window,
            main,
        } = self;
        drop(main);
        cx.update_window(window, |_, window, _| window.remove_window())
            .unwrap();
        cx.run_until_parked();
    }
}

/// The texts drawn inside the element `id`, joined.
pub fn status_text(window: &Window, id: &'static str) -> String {
    let id = ElementId::from(id);
    texts(window)
        .iter()
        .filter(|text| text.path().contains(&id))
        .map(|text| text.text())
        .collect()
}

pub fn shows(window: &Window, text: &str) -> bool {
    texts(window)
        .iter()
        .any(|drawn| drawn.text() == text && drawn.visible())
}

fn chip_count(window: &Window) -> usize {
    (0usize..)
        .take_while(|&n| window.try_find((CHIP, n)).is_some())
        .count()
}

fn shown_chip(window: &mut Window, n: usize) -> Shown {
    let chip = ElementId::from((CHIP, n));
    let count_id = ElementId::from(COUNT);
    let count = texts(window)
        .iter()
        .filter(|text| text.path().contains(&chip) && text.path().contains(&count_id))
        .map(|text| text.text().to_string())
        .collect();
    let switch = window.within((CHIP, n)).find(SWITCH);
    Shown {
        label: switch.label().unwrap_or_default().to_string(),
        on: switch.checked() == Some(true),
        count,
    }
}

fn row_number(row: &log_view::Row) -> u64 {
    let text = row.number.text.trim();
    text.parse()
        .unwrap_or_else(|_| panic!("the row number {text:?} is not a number"))
}

fn rows(main: &Entity<MainView>, cx: &App) -> Vec<Row> {
    let Some(log) = main.read(cx).log_view() else {
        return Vec::new();
    };
    log.read(cx)
        .frame()
        .map(|frame| {
            frame
                .rows
                .iter()
                .map(|row| {
                    (
                        row.line,
                        row_number(row),
                        row.text
                            .iter()
                            .map(|piece| piece.text.text.to_string())
                            .collect(),
                    )
                })
                .collect()
        })
        .unwrap_or_default()
}

/// The action of the item `item` in the menu `menu`.
pub fn menu_item(menu: &str, item: &str, cx: &mut App) -> Box<dyn Action> {
    let menus = cx.get_menus().expect("the app has menus");
    let found = menus
        .iter()
        .find(|found| found.name.as_ref() == menu)
        .unwrap_or_else(|| panic!("no menu {menu}"));
    found
        .items
        .iter()
        .find_map(|found| match found {
            OwnedMenuItem::Action { name, action, .. } if name == item => {
                Some(action.boxed_clone())
            }
            _ => None,
        })
        .unwrap_or_else(|| panic!("no item {item} in the menu {menu}"))
}

/// The names of the menus, in order.
pub fn menu_names(cx: &mut App) -> Vec<String> {
    cx.get_menus()
        .expect("the app has menus")
        .iter()
        .map(|menu| menu.name.to_string())
        .collect()
}

/// The text field with the label `label`.
pub fn text_field(window: &Window, label: &str) -> Option<(String, bool)> {
    window
        .find_all_by_role(Role::TextInput)
        .into_iter()
        .find(|field| field.label() == Some(label))
        .map(|field| {
            (
                field.value().unwrap_or_default().to_string(),
                field.focused() == Some(true),
            )
        })
}

/// The bounds of the log pane and of the bar.
pub fn bar_and_log(window: &Window) -> (gpui_kit::Bounds<Pixels>, gpui_kit::Bounds<Pixels>) {
    (
        window.find(BAR).bounds(),
        window.find(log_view::ID).bounds(),
    )
}
