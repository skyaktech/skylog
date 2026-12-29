//! What the tests of spec M7-3 in the modules `outside_*.rs` share: starts
//! with several files, files that are dragged over the window and dropped,
//! and the dialogs that tell of files that cannot be opened.
//!
//! The window is the `Ui` of `filter_ui.rs`. Its methods read the tab in
//! front. Tabs count from 0.
//!
//! `Ui::act` and `Ui::read` draw frames, but run no task of the app. So files
//! asked for in two of them, with nothing awaited between, are asked for
//! while the first ones are still being opened.

use std::{
    fs,
    path::{Path, PathBuf},
};

use gpui_kit::{
    App, Bounds, ExternalPaths, FileDropEvent, InputEvent as _, Keystroke, Pixels, Point, Role,
    TestAppContext, Window,
    test::{TestQueryExt as _, TestWindowExt as _},
};
use skylog::{
    args::{Options, Start},
    main_view::{DROP_ZONE, STATUS_LEFT},
};
use tempfile::TempDir;

use crate::files::write_file;
use crate::filter_ui::Ui;
use crate::find_ui::Find as _;
use crate::follow_ui::{follows, init_unwatched};
use crate::marks_ui::Marks as _;
use crate::session_ui::{Sessions as _, open};
use crate::split_ui::Split as _;
use crate::tabs_ui::{Tabs as _, alerts};

/// The text of the zone.
pub const DROP_TEXT: &str = "Drop to open in new tabs";
/// Why a file cannot be opened.
pub const MISSING: &str = "The file does not exist.";
pub const FOLDER: &str = "It is not a regular file.";
/// Frames in which one more tab, or a dialog, would come.
pub const LATER: usize = 60;

/// A start with several files, in a window that would keep its session.
pub fn files<P: AsRef<Path>>(paths: &[P]) -> Options {
    let paths = paths.iter().map(|path| path.as_ref().to_owned()).collect();
    Options {
        start: Start::Files(paths),
        bench: None,
        session: true,
    }
}

/// Sets the app up without a session, and opens a window with these files.
pub async fn start_files<P: AsRef<Path>>(paths: &[P], cx: &mut TestAppContext) -> Ui {
    init_unwatched(cx);
    open(files(paths), cx).await
}

/// A path at which there is nothing.
pub fn missing(dir: &TempDir, name: &str) -> PathBuf {
    dir.path().join(name)
}

/// A folder, which cannot be opened.
pub fn folder(dir: &TempDir, name: &str) -> PathBuf {
    let path = dir.path().join(name);
    fs::create_dir(&path).expect("make a folder");
    path
}

/// A file of one line.
pub fn one_line(dir: &TempDir) -> PathBuf {
    write_file(dir, "one.log", b"the only line\n")
}

/// Sends an event of a drag to the window, without a frame.
fn send(event: FileDropEvent, window: &mut Window, cx: &mut App) {
    window.dispatch_event(event.to_platform_input(), cx);
}

/// The files enter the window at `at`, without a frame.
pub fn enter(paths: &[&Path], at: Point<Pixels>, window: &mut Window, cx: &mut App) {
    let paths = external(paths);
    let position = at;
    send(FileDropEvent::Entered { position, paths }, window, cx);
}

/// The files are dropped at `at`, without a frame.
pub fn submit(at: Point<Pixels>, window: &mut Window, cx: &mut App) {
    send(FileDropEvent::Submit { position: at }, window, cx);
}

fn external(paths: &[&Path]) -> ExternalPaths {
    ExternalPaths(paths.iter().map(|path| path.to_path_buf()).collect())
}

/// Asks for a file, without a frame.
pub fn open_in_tab(ui: &Ui, path: &Path) -> impl FnOnce(&mut Window, &mut App) + use<> {
    let (main, path) = (ui.main.clone(), path.to_path_buf());
    move |window, cx| main.update(cx, |main, cx| main.open_in_tab(path, window, cx))
}

/// Presses a key, without a frame.
pub fn key(key: &'static str, window: &mut Window, cx: &mut App) {
    let key = Keystroke::parse_with_os(key, cx.platform_info().os);
    window.dispatch_keystroke(key.expect("a keystroke"), cx);
}

/// What the tests of spec M7-3 do and read.
pub trait Outside {
    fn middle(&mut self) -> Point<Pixels>;
    /// The middle of the element `id`.
    fn middle_of(&mut self, id: &'static str) -> Point<Pixels>;
    /// A place in the middle of the status bar.
    fn on_status_bar(&mut self) -> Point<Pixels>;
    /// The files enter the window and are dragged to `at`, with a frame after
    /// each event.
    fn drag_files(&mut self, paths: &[&Path], at: Point<Pixels>);
    /// The files that are dragged are dropped at `at`. Then a frame.
    fn let_go(&mut self, at: Point<Pixels>);
    /// The files that are dragged leave the window. Then a frame.
    fn leave(&mut self);
    /// Drags the files to `at` and drops them there.
    fn drop_at(&mut self, paths: &[&Path], at: Point<Pixels>);
    /// Drops the files in the middle of the window.
    fn drop_files(&mut self, paths: &[&Path]);
    /// The bounds of the zone, if it is shown.
    fn zone(&mut self) -> Option<Bounds<Pixels>>;

    /// Waits until the window has these tabs, and asserts that it keeps them.
    async fn assert_gets_tabs(&mut self, titles: &[&str], front: usize, when: &str);
    /// Asserts that the tab in front is as a new one.
    fn assert_clean(&mut self, when: &str);
    /// Waits for the only dialog, closes it, and asserts that no other one
    /// comes. Gives its title and its text.
    async fn only_dialog(&mut self, when: &str) -> (String, String);
}

impl Outside for Ui {
    fn middle(&mut self) -> Point<Pixels> {
        self.read(|window, _| Bounds::new(Point::default(), window.viewport_size()).center())
    }

    #[track_caller]
    fn middle_of(&mut self, id: &'static str) -> Point<Pixels> {
        self.read(|window, _| window.find(id).bounds().center())
    }

    #[track_caller]
    fn on_status_bar(&mut self) -> Point<Pixels> {
        let y = self.middle_of(STATUS_LEFT).y;
        Point { y, ..self.middle() }
    }

    fn drag_files(&mut self, paths: &[&Path], at: Point<Pixels>) {
        // Files come in at an edge.
        let edge = Point::default();
        self.act(|window, cx| enter(paths, edge, window, cx));
        self.act(|window, cx| send(FileDropEvent::Pending { position: at }, window, cx));
    }

    fn let_go(&mut self, at: Point<Pixels>) {
        self.act(|window, cx| submit(at, window, cx));
    }

    fn leave(&mut self) {
        self.act(|window, cx| send(FileDropEvent::Exited, window, cx));
    }

    fn drop_at(&mut self, paths: &[&Path], at: Point<Pixels>) {
        self.drag_files(paths, at);
        self.let_go(at);
    }

    fn drop_files(&mut self, paths: &[&Path]) {
        let at = self.middle();
        self.drop_at(paths, at);
    }

    fn zone(&mut self) -> Option<Bounds<Pixels>> {
        self.read(|window, _| window.try_find(DROP_ZONE).map(|zone| zone.bounds()))
    }

    async fn assert_gets_tabs(&mut self, titles: &[&str], front: usize, when: &str) {
        self.wait_for_tabs(titles, front).await;
        self.idle(LATER).await;
        self.assert_tabs(titles, front, when);
    }

    #[track_caller]
    fn assert_clean(&mut self, when: &str) {
        assert!(self.log().is_some(), "{when}: no log");
        assert_eq!(self.labels(), [""; 0], "{when}: the chips");
        assert_eq!(self.field(), "", "{when}: the filter field");
        assert_eq!(self.toggles(), (false, false), "{when}: the toggles");
        assert!(!self.bar_open(), "{when}: the find bar is open");
        assert!(!self.is_in_place(), "{when}: the mode");
        assert!(!follows(self), "{when}: `Follow`");
        assert_eq!(self.mark_count(), 0, "{when}: the marks");
        assert_eq!(self.position(), (0, 0.0), "{when}: the place");
    }

    async fn only_dialog(&mut self, when: &str) -> (String, String) {
        let alert = self.wait_for_alert().await;
        self.idle(LATER).await;
        assert_eq!(self.read(|window, _| alerts(window)), 1, "{when}: dialogs");
        assert_eq!(self.alert(), Some(alert.clone()), "{when}: later");
        self.close_alert().await;
        self.assert_no_dialog(when).await;
        alert
    }
}

/// Asserts that `text` has one line for each of the files, with its path and
/// why.
#[track_caller]
pub fn assert_lines(text: &str, files: &[(&Path, &str)]) {
    let lines: Vec<&str> = text.lines().collect();
    assert_eq!(lines.len(), files.len(), "the lines of {text:?}");
    for (path, reason) in files {
        let path = path.to_str().expect("UTF-8");
        let of_path: Vec<_> = lines.iter().filter(|line| line.contains(path)).collect();
        assert_eq!(of_path.len(), 1, "the lines with {path} in {text:?}");
        assert!(of_path[0].contains(reason), "{reason} for {path}: {text}");
    }
}

/// The paths, borrowed.
pub fn refs(paths: &[PathBuf]) -> Vec<&Path> {
    paths.iter().map(PathBuf::as_path).collect()
}

/// Whether a dialog that has a label is shown, such as `Go to Line`.
pub fn dialogs(window: &Window) -> usize {
    [Role::Dialog, Role::AlertDialog]
        .into_iter()
        .flat_map(|role| window.find_all_by_role(role))
        .filter(|dialog| dialog.label().is_some())
        .count()
}
