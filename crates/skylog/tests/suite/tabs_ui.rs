//! What the tests of spec M7-1 in the modules `tabs_*.rs` share: the bar of
//! tabs, ways to open files in tabs and to switch between them, all that a
//! tab shows, and the comparison with a fresh window.
//!
//! The window is the `Ui` of `filter_ui.rs`. Its methods, and those of the
//! other modules, read the tab in front. Tabs count from 0.

use std::{
    path::{Path, PathBuf},
    time::Instant,
};

use gpui_kit::{
    AppContext as _, Bounds, ElementId, Keystroke, Pixels, Role, TestAppContext, VisualTestContext,
    Window,
    base::test_support::texts,
    test::{TestQueryExt as _, TestWindowExt as _},
};
use skylog::main_view::{TAB, TAB_BAR, TAB_CLOSE};
use tempfile::TempDir;

use crate::chip_ui::panes;
use crate::files::{GUARD, numbered, temp_dir, write_file};
use crate::filter_ui::{Chip, Shown, Ui, file};
use crate::find_ui::Find as _;
use crate::follow_ui::{
    FOLLOW_KEY, SeenRows, assert_follow, follows, init_unwatched, off_end, on, rest, seen_rows,
    wait_until_shown, window, window_on,
};
use crate::marks_ui::Marks as _;
use crate::scan_ui::Mode;
use crate::split_ui::{Pane, Split as _, State};

pub const OPEN_KEY: &str = "secondary-o";
pub const OPEN_HERE_KEY: &str = "secondary-shift-o";
pub const CLOSE_KEY: &str = "secondary-w";
pub const NEXT_KEYS: [&str; 2] = ["secondary-shift-]", "ctrl-tab"];
pub const PREVIOUS_KEYS: [&str; 2] = ["secondary-shift-[", "ctrl-shift-tab"];

/// The items of the menu `File`.
pub const FILE: &str = "File";
pub const OPEN: &str = "Open…";
pub const OPEN_HERE: &str = "Open in This Tab…";
pub const CLOSE: &str = "Close Tab";
/// Those of the menu `Window`.
pub const WINDOW: &str = "Window";
pub const NEXT: &str = "Show Next Tab";
pub const PREVIOUS: &str = "Show Previous Tab";

/// What a file dialog lets one choose.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Choice {
    pub files: bool,
    pub folders: bool,
    pub several: bool,
}

/// Where a pane lies, its state and its rows.
type PaneLook = (Bounds<Pixels>, State, Vec<(u64, u64, String)>);

/// All that a tab has and shows.
#[derive(Clone, Debug, PartialEq)]
pub struct Whole {
    pub in_place: bool,
    pub follows: bool,
    pub status: (String, String),
    pub chips: Vec<Shown>,
    /// The filter field, and its toggles.
    pub field: (String, (bool, bool)),
    /// The text and the toggles of the find bar, if it is shown.
    pub find: Option<(String, (bool, bool))>,
    /// The numbers of the marked lines.
    pub marks: Vec<u64>,
    pub panes: Vec<PaneLook>,
}

/// The name of the file, which is the title of its tab.
pub fn name_of(path: &Path) -> String {
    path.file_name()
        .expect("a file name")
        .to_string_lossy()
        .into_owned()
}

/// How many lines the file of tab `n` of [`tabs`] has.
pub fn lines_of(n: usize) -> u64 {
    1_000 + n as u64
}

/// `count` files `a.log`, `b.log` and so on, each with other lines, and how
/// many as [`lines_of`] tells.
pub fn log_files(count: usize) -> (TempDir, Vec<PathBuf>) {
    let dir = temp_dir();
    let paths = ('a'..='z')
        .take(count)
        .enumerate()
        .map(|(n, letter)| {
            let bytes = numbered(&letter.to_string(), lines_of(n));
            write_file(&dir, &format!("{letter}.log"), &bytes)
        })
        .collect::<Vec<_>>();
    assert_eq!(paths.len(), count);
    (dir, paths)
}

/// Sets the app up, with files not watched, and opens a split window with a
/// tab for each file of [`log_files`]. The last one is in front.
pub async fn tabs(count: usize, cx: &mut TestAppContext) -> (TempDir, Vec<PathBuf>, Ui) {
    init_unwatched(cx);
    window_with_tabs(count, cx).await
}

/// One more window as [`tabs`] opens it, of an app that is set up.
pub async fn window_with_tabs(
    count: usize,
    cx: &mut TestAppContext,
) -> (TempDir, Vec<PathBuf>, Ui) {
    let (dir, paths) = log_files(count);
    let mut ui = window_on(Mode::Split, &paths[0], &[], cx).await;
    ui.open_tabs(&paths[1..]).await;
    (dir, paths, ui)
}

/// What the tests of spec M7-1 do and read.
pub trait Tabs {
    /// Draws no frame.
    fn tab_count(&mut self) -> usize;
    /// Draws no frame.
    fn front_tab(&mut self) -> usize;
    /// Draws no frame.
    fn tab_titles(&mut self) -> Vec<String>;
    /// The title of the window.
    fn title(&mut self) -> String;
    /// Asserts that the window has the tabs `titles` with the tab `front` in
    /// front, by all that tells so in it.
    fn assert_tabs(&mut self, titles: &[&str], front: usize, when: &str);
    async fn wait_for_tabs(&mut self, titles: &[&str], front: usize);

    /// Whether a file dialog is shown.
    fn is_asking(&mut self) -> bool;
    /// Answers the file dialog, or cancels it without paths.
    fn answer(&mut self, paths: &[&Path]) -> Choice;
    /// Presses `key`, and answers the file dialog.
    fn choose_with(&mut self, key: &str, paths: &[&Path]) -> Choice;
    /// Opens files that no tab has with one Cmd-O, in a window with a log, and
    /// waits until the last one is shown and its pane has the keys.
    async fn open_tabs(&mut self, paths: &[PathBuf]);

    /// Brings tab `n` to the front with its number, unless it is there.
    fn go_to_tab(&mut self, n: usize);
    /// As [`Self::go_to_tab`], and then `read` reads the first frame that
    /// shows the tab.
    fn first_frame_of<R>(
        &mut self,
        n: usize,
        read: impl Fn(&mut Window, &mut gpui_kit::App) -> R,
    ) -> R;
    fn click_tab(&mut self, n: usize);
    /// Clicks the button that closes tab `n`.
    fn click_close(&mut self, n: usize);
    fn is_window_open(&mut self) -> bool;

    fn whole(&mut self) -> Whole;
    async fn close_alert(&mut self);
    /// Asserts that the window comes to rest and draws no more frames.
    async fn assert_rests(&mut self, when: &str);
}

impl Tabs for Ui {
    fn tab_count(&mut self) -> usize {
        let main = self.main.clone();
        self.cx.read(|cx| main.read(cx).tab_count())
    }

    fn front_tab(&mut self) -> usize {
        let main = self.main.clone();
        self.cx.read(|cx| main.read(cx).front_tab())
    }

    fn tab_titles(&mut self) -> Vec<String> {
        let main = self.main.clone();
        self.cx.read(|cx| main.read(cx).tab_titles(cx))
    }

    fn title(&mut self) -> String {
        VisualTestContext::from_window(self.window, &self.cx)
            .window_title()
            .expect("the window has a title")
    }

    #[track_caller]
    fn assert_tabs(&mut self, titles: &[&str], front: usize, when: &str) {
        assert_eq!(self.tab_titles(), titles, "{when}: the titles");
        assert_eq!(self.tab_count(), titles.len(), "{when}: tab_count");
        assert_eq!(self.front_tab(), front, "{when}: the tab in front");
        assert_eq!(self.title(), titles[front], "{when}: the window title");
        if titles.len() == 1 {
            assert!(!self.has(TAB_BAR), "{when}: one tab, but a bar");
            let tab = self.read(|window, _| window.try_find((TAB, 0usize)).is_some());
            assert!(!tab, "{when}: one tab, but it is drawn");
            return;
        }
        self.read(|window, _| {
            let mut right = None;
            for (n, title) in titles.iter().enumerate() {
                let tab = window.find((TAB, n)).bounds();
                assert!(
                    right.is_none_or(|right| tab.left() >= right),
                    "{when}: tab {n} is not after the one before"
                );
                right = Some(tab.right());
                let drawn = texts_of_tab(window, n);
                assert!(
                    drawn.iter().any(|text| text == title),
                    "{when}: tab {n} shows {drawn:?}, not {title:?}"
                );
                let close = window.within((TAB, n)).find(TAB_CLOSE);
                assert_eq!(close.role(), Some(Role::Button), "{when}: tab {n}");
                let close = close.bounds();
                assert!(
                    close.left() >= tab.left() && close.right() <= tab.right(),
                    "{when}: the button of tab {n} is at {close:?}, the tab at {tab:?}"
                );
            }
            let next = window.within(TAB_BAR).try_find((TAB, titles.len()));
            assert!(next.is_none(), "{when}: the bar has one more tab");
            assert_eq!(
                selected_tabs(window, titles.len()),
                [front],
                "{when}: the tabs told as selected"
            );
        });
    }

    async fn wait_for_tabs(&mut self, titles: &[&str], front: usize) {
        let expected = (titles.iter().map(ToString::to_string).collect(), front);
        self.wait_until("the tabs and the one in front", expected, |ui| {
            (ui.tab_titles(), ui.front_tab())
        })
        .await;
    }

    fn is_asking(&mut self) -> bool {
        if !self.cx.did_prompt_for_paths() {
            self.cx.run_until_parked();
        }
        self.cx.did_prompt_for_paths()
    }

    #[track_caller]
    fn answer(&mut self, paths: &[&Path]) -> Choice {
        assert!(self.is_asking(), "no file dialog is shown");
        let paths: Vec<PathBuf> = paths.iter().map(|path| path.to_path_buf()).collect();
        let mut choice = None;
        self.cx.simulate_path_prompt_response(|prompt| {
            choice = Some(Choice {
                files: prompt.files,
                folders: prompt.directories,
                several: prompt.multiple,
            });
            (!paths.is_empty()).then_some(paths)
        });
        self.cx.run_until_parked();
        self.act(|_, _| {});
        choice.expect("the dialog was answered")
    }

    #[track_caller]
    fn choose_with(&mut self, key: &str, paths: &[&Path]) -> Choice {
        self.press(key);
        self.answer(paths)
    }

    async fn open_tabs(&mut self, paths: &[PathBuf]) {
        let Some(last) = paths.last() else { return };
        let mut titles = self.tab_titles();
        titles.extend(paths.iter().map(|path| name_of(path)));
        let titles: Vec<&str> = titles.iter().map(String::as_str).collect();
        let chosen: Vec<&Path> = paths.iter().map(PathBuf::as_path).collect();
        self.choose_with(OPEN_KEY, &chosen);
        self.wait_for_tabs(&titles, titles.len() - 1).await;
        wait_until_shown(self, last, &[]).await;
        self.wait_for_log_focus().await;
    }

    #[track_caller]
    fn go_to_tab(&mut self, n: usize) {
        self.press(&format!("secondary-{}", n + 1));
        assert_eq!(self.front_tab(), n, "Cmd-{} brought another tab", n + 1);
    }

    #[track_caller]
    fn first_frame_of<R>(
        &mut self,
        n: usize,
        read: impl Fn(&mut Window, &mut gpui_kit::App) -> R,
    ) -> R {
        assert_ne!(self.front_tab(), n, "the tab is in front already");
        const KEYS: [&str; 3] = ["secondary-1", "secondary-2", "secondary-3"];
        let main = self.main.clone();
        let found = self
            .cx
            .update_window(self.window, |_, window, cx| {
                let key = Keystroke::parse_with_os(KEYS[n], cx.platform_info().os);
                window.dispatch_keystroke(key.expect("a keystroke"), cx);
                window.render_frame(cx);
                (main.read(cx).front_tab() == n).then(|| read(window, cx))
            })
            .expect("the window is open");
        // The tab may come only once the key was handled.
        let found = found.unwrap_or_else(|| self.read(&read));
        assert_eq!(self.front_tab(), n, "Cmd-{} brought another tab", n + 1);
        found
    }

    #[track_caller]
    fn click_tab(&mut self, n: usize) {
        self.act(|window, cx| window.click((TAB, n), cx));
    }

    #[track_caller]
    fn click_close(&mut self, n: usize) {
        self.act(|window, cx| window.within((TAB, n)).click(TAB_CLOSE, cx));
    }

    fn is_window_open(&mut self) -> bool {
        self.cx.run_until_parked();
        self.cx.windows().contains(&self.window)
    }

    fn whole(&mut self) -> Whole {
        let lines = self.count_in(Pane::Upper).max(1_000);
        let marks: Vec<u64> = (1..=lines).filter(|n| self.is_marked(*n)).collect();
        assert_eq!(self.mark_count(), marks.len() as u64, "the number of marks");
        let find = self
            .bar_open()
            .then(|| (self.find_text(), self.find_toggles()));
        Whole {
            in_place: self.is_in_place(),
            follows: follows(self),
            status: self.status(),
            chips: self.chips(),
            field: (self.field(), self.toggles()),
            find,
            marks,
            panes: panes(self)
                .into_iter()
                .map(|pane| (self.bounds_of(pane), self.state(pane), self.rows_in(pane)))
                .collect(),
        }
    }

    async fn close_alert(&mut self) {
        self.press("escape");
        self.wait(|window, _| alerts(window) == 0).await;
    }

    async fn assert_rests(&mut self, when: &str) {
        rest(self).await;
        // Longer than an animation of the bar.
        self.idle(200).await;
        self.assert_draws_no_more(when);
    }
}

/// How many dialogs such as `Cannot open` are shown.
pub fn alerts(window: &Window) -> usize {
    window
        .find_all_by_role(Role::AlertDialog)
        .into_iter()
        .filter(|dialog| dialog.label().is_some())
        .count()
}

/// The texts drawn in tab `n` of the bar.
fn texts_of_tab(window: &Window, n: usize) -> Vec<String> {
    let (bar, tab) = (ElementId::from(TAB_BAR), ElementId::from((TAB, n)));
    texts(window)
        .iter()
        .filter(|text| text.path().contains(&bar) && text.path().contains(&tab))
        .map(|text| text.text().to_string())
        .collect()
}

/// Which of the `count` tabs in the bar are told as selected, by themselves,
/// or by an element in them or around just them.
fn selected_tabs(window: &Window, count: usize) -> Vec<usize> {
    let selected: Vec<Vec<ElementId>> = window
        .elements()
        .iter()
        .filter(|element| element.selected() == Some(true))
        .map(|element| element.path().to_vec())
        .collect();
    (0..count)
        .filter(|&n| {
            let tab = window.find((TAB, n)).path().to_vec();
            selected
                .iter()
                .any(|path| path.starts_with(&tab) || tab.starts_with(path))
        })
        .collect()
}

/// Every pane that is not at its end in the first frame of tab `n`.
#[track_caller]
pub fn off_end_in_first_frame(ui: &mut Ui, n: usize) -> Vec<String> {
    let main = ui.main.clone();
    ui.first_frame_of(n, |_, cx| off_end(&main, cx))
}

/// Runs what is due until nothing is, but not for ever.
#[track_caller]
pub fn park(ui: &mut Ui, when: &str) {
    const TASKS: usize = 200_000;
    for _ in 0..TASKS {
        if !ui.cx.executor().tick() {
            return;
        }
    }
    panic!("{when}: still busy after {TASKS} tasks");
}

/// What a tab and a fresh window on its file have in common. The panes of a
/// window with a bar of tabs are lower.
#[derive(Debug)]
struct Seen {
    left: String,
    chips: Vec<Shown>,
    /// Of each pane: its lines, and its rows at its first line, in its middle
    /// and at its end.
    panes: Vec<(Pane, u64, [SeenRows; 3])>,
}

impl Seen {
    /// Scrolls the panes.
    fn of(ui: &mut Ui) -> Self {
        let panes = panes(ui)
            .into_iter()
            .map(|pane| {
                let count = ui.count_in(pane);
                let end = ui.end_in(pane);
                let rows = [(0, 0.0), (count / 2, 5.0), end].map(|(line, offset)| {
                    ui.scroll_in(pane, line, offset);
                    seen_rows(ui, pane)
                });
                (pane, count, rows)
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
        if (&self.left, &self.chips) != (&fresh.left, &fresh.chips) {
            return Some(format!(
                "'{}' with {:?}, not '{}' with {:?}",
                self.left, self.chips, fresh.left, fresh.chips
            ));
        }
        let counts = |seen: &Self| {
            seen.panes
                .iter()
                .map(|(pane, count, _)| (*pane, *count))
                .collect::<Vec<_>>()
        };
        if counts(self) != counts(fresh) {
            return Some(format!(
                "the panes {:?}, not {:?}",
                counts(self),
                counts(fresh)
            ));
        }
        for ((pane, _, rows), (_, _, fresh)) in self.panes.iter().zip(&fresh.panes) {
            for (at, place) in ["first line", "middle", "end"].into_iter().enumerate() {
                let at_end = at == 2;
                if common_rows(&rows[at], at_end, &fresh[at])
                    != common_rows(&fresh[at], at_end, &rows[at])
                {
                    return Some(format!(
                        "the {pane:?} pane at its {place}: {:?}, not {:?}",
                        rows[at], fresh[at]
                    ));
                }
            }
        }
        None
    }
}

/// The rows of a pane that a pane as high as that of `other` shows too: from
/// the top, or from the bottom.
fn common_rows<'a>(
    rows: &'a SeenRows,
    from_bottom: bool,
    other: &SeenRows,
) -> Vec<(&'a u64, &'a crate::follow_ui::SeenRow)> {
    let common = rows.len().min(other.len());
    let skipped = if from_bottom { rows.len() - common } else { 0 };
    rows.iter().skip(skipped).take(common).collect()
}

/// Asserts that the tab in front shows the same as a fresh window on its file
/// once it has come to rest, with the same chips, which are all on, and in the
/// same mode. The find bar is closed.
///
/// Switches `Follow` off, and scrolls the panes.
pub async fn assert_as_fresh_window(ui: &mut Ui, path: &Path, chips: &[Chip], when: &str) {
    let mut cx = ui.cx.clone();
    assert_as_fresh_window_of(&mut cx, ui, path, &on(chips), when).await;
}

/// As [`assert_as_fresh_window`], with chips that are on or off, and with the
/// fresh window in the app `cx`, which is set up.
pub async fn assert_as_fresh_window_of(
    cx: &mut TestAppContext,
    ui: &mut Ui,
    path: &Path,
    chips: &[(Chip, bool)],
    when: &str,
) {
    assert!(!ui.bar_open(), "{when}: the find bar is open");
    let mode = if ui.is_in_place() {
        Mode::InPlace
    } else {
        Mode::Split
    };
    let mut fresh = window(mode, file(path), cx).await;
    wait_until_shown(&mut fresh, path, &[]).await;
    for (n, (chip, on)) in chips.iter().enumerate() {
        fresh.add(chip);
        if !on {
            fresh.click_chip(n);
        }
    }
    wait_until_shown(&mut fresh, path, chips).await;
    rest(&mut fresh).await;
    let expected = Seen::of(&mut fresh);
    if follows(ui) {
        ui.press(FOLLOW_KEY);
        assert_follow(ui, false, "switched off to compare");
    }

    let start = Instant::now();
    while let Some(difference) = Seen::of(ui).difference(&expected) {
        assert!(
            start.elapsed() < GUARD,
            "{when}: not as a fresh window after {GUARD:?}: {difference}"
        );
        ui.idle(5).await;
    }
    rest(ui).await;
    let later = Seen::of(ui).difference(&expected);
    assert_eq!(later, None, "{when}: not as a fresh window at rest");
    fresh.close();
}
