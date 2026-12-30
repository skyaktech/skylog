//! What the tests of spec M7-2 in the modules `session_*.rs` share: an app
//! that keeps its session in a file, what that file has, and a start from it.
//!
//! The window is the `Ui` of `filter_ui.rs`. Its methods read the tab in
//! front. Tabs count from 0, and lines have the numbers on screen, counted
//! from 1.
//!
//! A start is a new app. The window of the app before is closed first, as the
//! two would write the same file.

use std::{
    fs,
    os::unix::fs::MetadataExt as _,
    path::{Path, PathBuf},
    process::Command,
    time::Duration,
};

use gpui_kit::{TestAppContext, px, size};
use skylog::{app, args::Options, main_view::TAB_BAR};
use skylog_core::session::{
    ChipSession, Session, TabSession, WindowPlace, from_json, stamp, to_json,
};
use tempfile::TempDir;

use crate::files::{temp_dir, write_file};
use crate::filter_ui::{Chip, Kind, Ui, file};
use crate::follow_ui::{init_unwatched, on, rest, wait_until_shown, watch};
use crate::split_ui::{Pane, Split as _};
use crate::tabs_ui::{Tabs as _, name_of};

/// Frames a save, or a tab that comes back, may take. The app may wait a
/// while before it writes, by the clock of the tests.
const PATIENCE: usize = 3_000;
/// By the clock of the tests: time in which anything that is still to be
/// written would be.
const LONG: Duration = Duration::from_secs(5);
/// Frames before and after that.
const FRAMES: usize = 40;

/// A folder with a place for the session, apart from the logs.
pub struct Kept {
    pub dir: TempDir,
    pub path: PathBuf,
}

impl Kept {
    /// No file yet.
    pub fn new() -> Self {
        let dir = temp_dir();
        let path = dir.path().join("session.json");
        Self { dir, path }
    }

    /// With this session in the file.
    pub fn with(session: &Session) -> Self {
        let kept = Self::new();
        fs::write(&kept.path, to_json(session)).expect("write the session");
        kept
    }

    /// The names of what is in the folder.
    pub fn names(&self) -> Vec<String> {
        names_in(self.dir.path())
    }

    /// The session in the file.
    #[track_caller]
    pub fn read(&self) -> Session {
        let text = fs::read_to_string(&self.path).expect("read the session");
        from_json(&text).unwrap_or_else(|error| panic!("{error}, for {text}"))
    }

    /// What tells whether the file was written since.
    #[track_caller]
    pub fn written(&self) -> Written {
        let metadata = fs::metadata(&self.path).expect("stat the session");
        Written {
            inode: metadata.ino(),
            changed: (metadata.mtime(), metadata.mtime_nsec()),
            text: fs::read(&self.path).expect("read the session"),
        }
    }
}

/// The names of what is in a folder.
pub fn names_in(folder: &Path) -> Vec<String> {
    let mut names: Vec<String> = fs::read_dir(folder)
        .expect("list the folder")
        .map(|entry| entry.unwrap().file_name().into_string().unwrap())
        .collect();
    names.sort();
    names
}

/// See [`Kept::written`].
#[derive(Clone, Debug, PartialEq)]
pub struct Written {
    inode: u64,
    changed: (i64, i64),
    text: Vec<u8>,
}

/// The number of a process that has ended.
pub fn ended_process() -> u32 {
    let mut child = Command::new("true").spawn().expect("start a process");
    child.wait().expect("wait for the process");
    child.id()
}

// Sessions

/// A tab without anything but its file, as that is now.
#[track_caller]
pub fn tab(path: &Path) -> TabSession {
    TabSession {
        path: path.to_str().expect("a path in UTF-8").to_string(),
        stamp: stamp(path).expect("a stamp of the test file"),
        chips: vec![],
        in_place: false,
        follow: false,
        marks: vec![],
        top: 1,
        lower_top: None,
    }
}

/// `chip` in the session, on, with the color `color`.
pub fn chip(chip: &Chip, color: usize) -> ChipSession {
    ChipSession {
        text: chip.text.clone(),
        exclude: chip.kind == Kind::Exclude,
        regex: chip.regex,
        match_case: chip.case,
        on: true,
        color,
    }
}

/// `chip`, switched off.
pub fn off(chip: ChipSession) -> ChipSession {
    ChipSession { on: false, ..chip }
}

/// A session without a place of the window.
pub fn session(front: usize, tabs: Vec<TabSession>) -> Session {
    Session {
        window: None,
        front,
        tabs,
    }
}

/// `session` with ranges of marks that touch made one.
pub fn normal(mut session: Session) -> Session {
    for tab in &mut session.tabs {
        tab.marks.sort_unstable();
        let mut marks: Vec<(u64, u64)> = Vec::new();
        for &(first, last) in &tab.marks {
            match marks.last_mut() {
                Some(range) if first <= range.1.saturating_add(1) => range.1 = range.1.max(last),
                _ => marks.push((first, last)),
            }
        }
        tab.marks = marks;
    }
    session
}

// Apps

/// The app keeps its session at `path` from now on.
pub fn keep(path: &Path, cx: &TestAppContext) {
    let path = path.to_owned();
    cx.update(|cx| app::keep_session(path, cx));
}

/// Sets the app up, with files not watched and its session at `path`.
pub fn init_kept(path: &Path, cx: &mut TestAppContext) {
    init_unwatched(cx);
    keep(path, cx);
}

/// A window of an app that is set up, right after it opened.
pub async fn open(options: Options, cx: &mut TestAppContext) -> Ui {
    let opened = cx.update(|cx| app::open(options, cx));
    let (window, main) = opened.await.expect("the window did not open");
    let mut ui = Ui {
        cx: cx.clone(),
        window,
        main,
    };
    ui.act(|_, _| {});
    ui
}

/// A start: a new app with its session at `path`, and its first window.
pub async fn start(path: &Path, cx: &TestAppContext) -> Ui {
    start_with(path, Options::default(), cx).await
}

/// As [`start`], with these options.
pub async fn start_with(path: &Path, options: Options, cx: &TestAppContext) -> Ui {
    let mut later = cx.new_app();
    init_kept(path, &mut later);
    open(options, &mut later).await
}

/// As [`start`], with files watched.
pub async fn start_watched(path: &Path, cx: &TestAppContext) -> Ui {
    let mut later = cx.new_app();
    init_unwatched(&mut later);
    watch(&mut later);
    keep(path, &later);
    open(Options::default(), &mut later).await
}

/// Sets the app up with its session at `path`, and opens a window with a tab
/// for each of `paths`. The last one is in front.
pub async fn first_app(path: &Path, paths: &[PathBuf], cx: &mut TestAppContext) -> Ui {
    init_kept(path, cx);
    let mut ui = open(file(&paths[0]), cx).await;
    wait_until_shown(&mut ui, &paths[0], &[]).await;
    ui.wait_for_log_focus().await;
    ui.open_tabs(&paths[1..]).await;
    ui
}

/// A file of 1,000 lines beside the others, `hit 0`, `miss 1` and so on to
/// `miss 999`: line 1 and every tenth after it have `hit`.
pub fn tenths(dir: &TempDir, name: &str) -> PathBuf {
    write_file(dir, name, tenth_lines(0..1_000).as_bytes())
}

/// The lines of [`tenths`] at these places, counted from 0.
pub fn tenth_lines(lines: std::ops::Range<u64>) -> String {
    lines
        .map(|n| {
            let word = if n.is_multiple_of(10) { "hit" } else { "miss" };
            format!("{word} {n}\n")
        })
        .collect()
}

/// The titles of tabs on these files.
pub fn titles(paths: &[PathBuf]) -> Vec<String> {
    paths.iter().map(|path| name_of(path)).collect()
}

/// What the tests of spec M7-2 do and read.
pub trait Sessions {
    /// Where the window is and how large.
    fn place(&mut self) -> WindowPlace;
    fn resize(&mut self, width: f32, height: f32);
    /// The numbers of the first rows of the upper and of the lower pane.
    fn tops(&mut self) -> (u64, Option<u64>);
    /// Waits until the tabs are those with files at `paths`, with `front` in
    /// front, by all that tells so, and all of its file is shown with
    /// `chips`, at rest.
    async fn wait_until_back(
        &mut self,
        paths: &[PathBuf],
        front: usize,
        chips: &[(Chip, bool)],
        when: &str,
    );
    /// Brings tab `n` to the front, and waits until all of its file at `path`
    /// is shown with `chips`, at rest.
    async fn show(&mut self, n: usize, path: &Path, chips: &[(Chip, bool)]);
    /// Lets everything happen that is due, by the clock of the tests too.
    async fn long_rest(&mut self);
    /// Asserts that the file gets this session, and keeps it.
    async fn assert_saved(&mut self, kept: &Kept, expected: &Session, when: &str);
    /// As [`Self::assert_saved`], for what `observe` tells of the session.
    async fn assert_saves<T: PartialEq + std::fmt::Debug>(
        &mut self,
        kept: &Kept,
        expected: T,
        observe: impl Fn(Session) -> T,
        when: &str,
    );
    /// Asserts that the file is not written for a while.
    async fn assert_untouched(&mut self, kept: &Kept, before: &Written, when: &str);
    /// Asserts that `pane` has the line numbered `number` as its first row, at
    /// its top edge.
    fn assert_top(&mut self, pane: Pane, number: u64, when: &str);
    /// Asserts that no dialog comes for a while.
    async fn assert_no_dialog(&mut self, when: &str);
}

impl Sessions for Ui {
    fn place(&mut self) -> WindowPlace {
        let bounds = self.read(|window, _| window.bounds());
        WindowPlace {
            x: bounds.origin.x.into(),
            y: bounds.origin.y.into(),
            width: bounds.size.width.into(),
            height: bounds.size.height.into(),
        }
    }

    fn resize(&mut self, width: f32, height: f32) {
        self.cx
            .simulate_window_resize(self.window, size(px(width), px(height)));
        self.settle();
    }

    #[track_caller]
    fn tops(&mut self) -> (u64, Option<u64>) {
        let upper = self.numbers_in(Pane::Upper)[0];
        let lower = self.has_lower().then(|| self.numbers_in(Pane::Lower)[0]);
        (upper, lower)
    }

    async fn wait_until_back(
        &mut self,
        paths: &[PathBuf],
        front: usize,
        chips: &[(Chip, bool)],
        when: &str,
    ) {
        let titles = titles(paths);
        let titles: Vec<&str> = titles.iter().map(String::as_str).collect();
        self.wait_for_tabs(&titles, front).await;
        wait_until_shown(self, &paths[front], chips).await;
        rest(self).await;
        self.assert_tabs(&titles, front, when);
    }

    async fn show(&mut self, n: usize, path: &Path, chips: &[(Chip, bool)]) {
        if self.front_tab() != n {
            self.go_to_tab(n);
        }
        wait_until_shown(self, path, chips).await;
        rest(self).await;
    }

    async fn long_rest(&mut self) {
        self.idle(FRAMES).await;
        self.cx.executor().advance_clock(LONG);
        self.cx.run_until_parked();
        self.idle(FRAMES).await;
        self.settle();
    }

    async fn assert_saved(&mut self, kept: &Kept, expected: &Session, when: &str) {
        self.assert_saves(kept, normal(expected.clone()), normal, when)
            .await;
    }

    async fn assert_saves<T: PartialEq + std::fmt::Debug>(
        &mut self,
        kept: &Kept,
        expected: T,
        observe: impl Fn(Session) -> T,
        when: &str,
    ) {
        let read = || {
            let text = fs::read_to_string(&kept.path).ok()?;
            let session = from_json(&text);
            // It is renamed over the one before, so it is never half written.
            Some(observe(session.unwrap_or_else(|error| {
                panic!("{when}: {error}, for {text}")
            })))
        };
        // Until the save comes, there may be what is no session.
        let is_saved = || {
            let text = fs::read_to_string(&kept.path).ok();
            let session = text.and_then(|text| from_json(&text).ok());
            session.is_some_and(|session| observe(session) == expected)
        };
        self.settle();
        for _ in 0..PATIENCE {
            if is_saved() {
                break;
            }
            self.idle(1).await;
        }
        let expected = Some(expected);
        assert_eq!(read(), expected, "{when}: the session in the file");
        self.long_rest().await;
        assert_eq!(read(), expected, "{when}: the session in the file, later");
    }

    async fn assert_untouched(&mut self, kept: &Kept, before: &Written, when: &str) {
        self.long_rest().await;
        let now = kept.written();
        let text = |written: &Written| String::from_utf8_lossy(&written.text).into_owned();
        assert_eq!(text(&now), text(before), "{when}: the text of the file");
        assert_eq!(&now, before, "{when}: the file was written");
    }

    #[track_caller]
    fn assert_top(&mut self, pane: Pane, number: u64, when: &str) {
        let first = self.numbers_in(pane).first().copied();
        assert_eq!(first, Some(number), "{when}: the first row of {pane:?}");
        let (_, offset) = self.position_in(pane);
        assert_eq!(offset, 0.0, "{when}: how far {pane:?} hides its first row");
    }

    async fn assert_no_dialog(&mut self, when: &str) {
        for frame in 0..FRAMES {
            assert_eq!(self.alert(), None, "{when}: a dialog in frame {frame}");
            self.idle(1).await;
        }
        self.long_rest().await;
        assert_eq!(self.alert(), None, "{when}: a dialog, later");
    }
}

/// Closes the window of an app, and lets what it still writes be written.
pub fn end(ui: Ui) {
    let cx = ui.cx.clone();
    ui.close();
    cx.executor().advance_clock(LONG);
    cx.run_until_parked();
}

/// Quits the app as one whose time to quit is up at once: gpui waits a moment
/// for what the app still does in the background, and a busy disk takes longer.
pub fn end_at_once(cx: &TestAppContext) {
    cx.executor().set_block_on_ticks(0..=0);
    cx.quit();
}

/// Asserts that the window has one tab, which is empty, for a while.
pub async fn assert_stays_empty(ui: &mut Ui, when: &str) {
    ui.long_rest().await;
    assert_eq!(ui.tab_titles(), ["Skylog"], "{when}: the tabs");
    assert!(ui.log().is_none(), "{when}: a log is shown");
    assert!(!ui.has(TAB_BAR), "{when}: a bar of tabs is shown");
}

/// `chips`, all on: as the window shows them, and as the session has them if
/// they were added in this order.
pub fn both(chips: &[Chip]) -> (Vec<(Chip, bool)>, Vec<ChipSession>) {
    let kept = chips.iter().enumerate();
    (on(chips), kept.map(|(n, one)| chip(one, n)).collect())
}
