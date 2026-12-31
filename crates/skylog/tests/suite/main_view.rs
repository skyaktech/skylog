//! The window of the app: no file, a generated log, files opened from the
//! command line or the file dialog, the status bar and the error dialog.
//! Spec M2-1, and the parts of spec M2-2 that need the whole app.
//!
//! Files are indexed on real threads while the clock of the tests is
//! simulated. Every wait polls for up to 600 seconds of test time and sleeps
//! 1 ms of real time on each try.

use std::{
    fmt::Write as _,
    fs,
    path::{Path, PathBuf},
    thread,
    time::{Duration, Instant},
};

use gpui_kit::{
    Action, AnyWindowHandle, App, AppContext as _, ElementId, Entity, Focusable as _, MouseButton,
    OwnedMenuItem, Role, TestAppContext, VisualTestContext, Window,
    base::test_support::texts,
    point,
    test::{TestAppContextExt as _, TestEventExt as _, TestQueryExt as _, TestWindowExt as _},
};
use skylog::{
    app,
    args::{Options, Start},
    log_view::LogView,
    main_view::{MainView, OPEN_BUTTON, STATUS_LEFT, STATUS_RIGHT},
    status,
};
use skylog_core::scroll::ColumnPosition;

use crate::files::{
    GUARD, file_id, huge_file, huge_line, is_open, numbered, surely_open, temp_dir, write_file,
};

/// How long a wait may take, in test time.
const LIMIT: Duration = Duration::from_secs(600);

const NO_FILE: &str = "No file open";

fn file(path: &Path) -> Options {
    Options {
        start: Start::File(path.to_owned()),
        bench: None,
        session: true,
    }
}

fn generated(lines: u64) -> Options {
    Options {
        start: Start::Generated { lines },
        bench: None,
        session: true,
    }
}

/// The ways to ask for the file dialog. Since spec M7-1, Cmd-Shift-O opens
/// one file in place of the log. The button and the item `Open…` ask for
/// files.
#[derive(Clone, Copy, Debug)]
enum Ask {
    Keys,
    Button,
    Menu,
}

/// The ways to close the error dialog.
#[derive(Clone, Copy, Debug)]
enum Close {
    Ok,
    Enter,
    Escape,
}

/// One window of the app.
struct Ui {
    cx: TestAppContext,
    window: AnyWindowHandle,
    main: Entity<MainView>,
}

impl Ui {
    /// Sets the app up and opens its window.
    async fn start(options: Options, cx: &mut TestAppContext) -> Self {
        cx.update(app::init);
        Self::open(options, cx).await
    }

    /// Opens another window of an app that was set up already.
    async fn open(options: Options, cx: &mut TestAppContext) -> Self {
        let opened = cx.update(|cx| app::open(options, cx));
        let (window, main) = opened.await.expect("the window did not open");
        let mut ui = Self {
            cx: cx.clone(),
            window,
            main,
        };
        ui.act(|_, _| {});
        ui
    }

    /// Does something in the window, then draws a frame.
    fn act<R>(&mut self, act: impl FnOnce(&mut Window, &mut App) -> R) -> R {
        self.cx
            .update_window(self.window, |_, window, cx| {
                let result = act(window, cx);
                window.render_frame(cx);
                result
            })
            .expect("the window is open")
    }

    /// Draws a frame, then reads from it.
    fn read<R>(&mut self, read: impl FnOnce(&mut Window, &mut App) -> R) -> R {
        self.cx
            .update_window(self.window, |_, window, cx| {
                window.render_frame(cx);
                read(window, cx)
            })
            .expect("the window is open")
    }

    fn press(&mut self, key: &str) {
        self.act(|window, cx| window.press(key, cx));
    }

    fn ask(&mut self, way: Ask) {
        match way {
            Ask::Keys => self.press("secondary-shift-o"),
            Ask::Button => self.act(|window, cx| window.click(OPEN_BUTTON, cx)),
            Ask::Menu => {
                let action = self.cx.update(open_menu_item);
                self.act(|window, cx| window.dispatch_action(action, cx));
            }
        }
    }

    fn dialog_pending(&mut self) -> bool {
        if !self.cx.did_prompt_for_paths() {
            self.cx.run_until_parked();
        }
        self.cx.did_prompt_for_paths()
    }

    /// Answers the file dialog with `path`, or cancels it. Returns whether it
    /// takes files, folders, and more than one path.
    fn answer(&mut self, path: Option<&Path>) -> (bool, bool, bool) {
        assert!(self.dialog_pending(), "no file dialog was shown");
        let path = path.map(Path::to_path_buf);
        let mut options = None;
        self.cx.simulate_path_prompt_response(|prompt| {
            options = Some((prompt.files, prompt.directories, prompt.multiple));
            path.map(|path| vec![path])
        });
        self.cx.run_until_parked();
        self.act(|_, _| {});
        options.expect("the dialog was answered")
    }

    /// Chooses a file with Cmd-Shift-O and the file dialog.
    fn choose(&mut self, path: &Path) {
        self.ask(Ask::Keys);
        self.answer(Some(path));
    }

    /// Polls `ready` after each frame until it holds.
    async fn wait(&mut self, mut ready: impl FnMut(&mut Window, &mut App) -> bool) {
        let mut cx = self.cx.clone();
        cx.wait_for(self.window, LIMIT, move |window, cx| {
            let ready = ready(window, cx);
            if !ready {
                thread::sleep(Duration::from_millis(1));
            }
            ready
        })
        .await;
    }

    async fn wait_for_status(&mut self, left: &str) {
        let left = left.to_string();
        self.wait(move |window, _| status_text(window, STATUS_LEFT) == left)
            .await;
    }

    /// Waits until the file is indexed to its end and shows `lines`.
    async fn wait_until_indexed(&mut self, lines: &str, path: &Path) {
        let left = lines.to_string();
        let right = status::size(fs::metadata(path).unwrap().len());
        self.wait(move |window, _| {
            status_text(window, STATUS_LEFT) == left && status_text(window, STATUS_RIGHT) == right
        })
        .await;
    }

    async fn wait_for_alert(&mut self) -> (String, String) {
        self.wait(|window, _| alert(window).is_some()).await;
        self.read(|window, _| alert(window)).unwrap()
    }

    fn close_alert(&mut self, way: Close) {
        match way {
            Close::Ok => self.act(|window, cx| window.within("dialog").click("ok", cx)),
            Close::Enter => self.press("enter"),
            Close::Escape => self.press("escape"),
        }
    }

    async fn wait_until_alert_is_gone(&mut self) {
        self.wait(|window, _| alert(window).is_none()).await;
    }

    /// Waits until the keyboard goes to the log.
    async fn wait_for_log_focus(&mut self) {
        let main = self.main.clone();
        self.wait(move |window, cx| {
            main.read(cx)
                .log_view()
                .is_some_and(|log| log.read(cx).focus_handle(cx).is_focused(window))
        })
        .await;
    }

    fn title(&mut self) -> Option<String> {
        VisualTestContext::from_window(self.window, &self.cx).window_title()
    }

    fn status(&mut self) -> (String, String) {
        self.read(|window, _| {
            (
                status_text(window, STATUS_LEFT),
                status_text(window, STATUS_RIGHT),
            )
        })
    }

    fn shows(&mut self, text: &str) -> bool {
        self.read(|window, _| shows(window, text))
    }

    fn alert(&mut self) -> Option<(String, String)> {
        self.read(|window, _| alert(window))
    }

    fn log(&mut self) -> Option<Entity<LogView>> {
        let main = self.main.clone();
        self.cx.read(|cx| main.read(cx).log_view().cloned())
    }

    fn position(&mut self) -> (u64, f32) {
        let log = self.log().expect("a log is open");
        self.read(|_, cx| {
            let position = log.read(cx).position();
            (position.line, position.offset)
        })
    }

    /// Where the log is sideways, and how many columns are at least partly
    /// visible.
    fn columns(&mut self) -> (ColumnPosition, usize) {
        let log = self.log().expect("a log is open");
        self.read(|_, cx| {
            let view = log.read(cx);
            let position = view.column_position();
            let frame = view.frame().expect("no frame yet");
            let visible = (position.offset + f32::from(frame.text.size.width))
                / f32::from(frame.column_width);
            (position, visible.ceil() as usize)
        })
    }

    /// Line, line number and text of every row drawn.
    fn rows(&mut self) -> Vec<(u64, String, String)> {
        let main = self.main.clone();
        self.read(|_, cx| rows(&main, cx))
    }

    /// Everything that must not change when opening a file fails or is
    /// cancelled.
    fn state(&mut self) -> State {
        State {
            title: self.title(),
            status: self.status(),
            log: self.log().map(|log| log.entity_id()),
            position: self.log().map(|_| self.position()),
            no_file: self.shows(NO_FILE),
        }
    }

    /// Closes the window, which stops indexing.
    fn close(self) {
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

#[derive(Debug, PartialEq)]
struct State {
    title: Option<String>,
    status: (String, String),
    log: Option<gpui_kit::EntityId>,
    position: Option<(u64, f32)>,
    no_file: bool,
}

/// The texts drawn inside the element `id`, joined.
fn status_text(window: &Window, id: &'static str) -> String {
    let id = ElementId::from(id);
    texts(window)
        .iter()
        .filter(|text| text.path().contains(&id))
        .map(|text| text.text())
        .collect()
}

fn shows(window: &Window, text: &str) -> bool {
    texts(window)
        .iter()
        .any(|drawn| drawn.text() == text && drawn.visible())
}

/// Title and text of the error dialog.
fn alert(window: &Window) -> Option<(String, String)> {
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
}

fn rows(main: &Entity<MainView>, cx: &App) -> Vec<(u64, String, String)> {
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
                        row.number.text.to_string(),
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

/// The action of the item `Open…` in the menu `File`.
fn open_menu_item(cx: &mut App) -> Box<dyn Action> {
    let menus = cx.get_menus().expect("the app has menus");
    let file = menus
        .iter()
        .find(|menu| menu.name.as_ref() == "File")
        .expect("no menu File");
    file.items
        .iter()
        .find_map(|item| match item {
            OwnedMenuItem::Action { name, action, .. } if name == "Open…" => {
                Some(action.boxed_clone())
            }
            _ => None,
        })
        .expect("no item Open… in the menu File")
}

/// Asserts that the rows drawn are lines of `prefix` from line `first` on.
fn assert_rows(rows: &[(u64, String, String)], first: u64, prefix: &str) {
    assert!(!rows.is_empty(), "no rows drawn");
    for (index, (line, number, text)) in rows.iter().enumerate() {
        let expected = first + index as u64;
        assert_eq!(*line, expected, "row {index}");
        assert_eq!(*number, (expected + 1).to_string(), "row {index}");
        assert_eq!(*text, format!("{prefix} {expected}"), "row {index}");
    }
}

/// Polls `/dev/fd` until the file is closed. Fails after the guard.
async fn wait_until_closed(ui: &mut Ui, id: (u64, u64)) {
    let start = Instant::now();
    ui.wait(move |_, _| {
        assert!(
            start.elapsed() < GUARD,
            "the file was still open after {GUARD:?}"
        );
        is_open(id) == Some(false)
    })
    .await;
}

// The window at the start

#[gpui_kit::test]
async fn ac4_without_a_file_the_window_offers_to_open_one(cx: &mut TestAppContext) {
    let mut ui = Ui::start(Options::default(), cx).await;
    assert_eq!(ui.title().as_deref(), Some("Skylog"));
    assert!(ui.shows(NO_FILE), "'{NO_FILE}' is not shown");
    let button = ui.read(|window, _| window.find(OPEN_BUTTON));
    assert_eq!(button.label(), Some("Open…"));
    assert!(ui.log().is_none(), "a log is open");
    assert_eq!(ui.status(), (String::new(), String::new()));
}

#[gpui_kit::test]
async fn ac5_a_file_as_argument_is_shown(cx: &mut TestAppContext) {
    let dir = temp_dir();
    let path = write_file(&dir, "server.log", &numbered("line", 120));
    let mut ui = Ui::start(file(&path), cx).await;
    ui.wait_until_indexed("120 lines", &path).await;
    assert_eq!(ui.title().as_deref(), Some("server.log"));
    assert_eq!(ui.position(), (0, 0.0));
    assert_rows(&ui.rows(), 0, "line");
    assert!(!ui.shows(NO_FILE));
    assert_eq!(ui.alert(), None);
}

#[gpui_kit::test]
async fn ac5_a_missing_file_as_argument_is_explained(cx: &mut TestAppContext) {
    let dir = temp_dir();
    let path = dir.path().join("missing.log");
    let mut ui = Ui::start(file(&path), cx).await;
    let (title, reason) = ui.wait_for_alert().await;
    assert_eq!(title, "Cannot open missing.log");
    assert_eq!(reason, "The file does not exist.");
    assert_eq!(ui.title().as_deref(), Some("Skylog"));
    assert!(ui.shows(NO_FILE), "'{NO_FILE}' is not shown");
    assert!(ui.log().is_none(), "a log is open");
    assert_eq!(ui.status(), (String::new(), String::new()));
}

#[gpui_kit::test]
async fn ac6_a_generated_log_looks_as_today(cx: &mut TestAppContext) {
    let mut ui = Ui::start(generated(7), cx).await;
    ui.wait_for_status("7 lines").await;
    assert_eq!(ui.title().as_deref(), Some("Skylog: 7 generated lines"));
    assert_eq!(ui.status(), ("7 lines".to_string(), String::new()));
    assert_eq!(ui.rows().len(), 7);
    assert!(!ui.shows(NO_FILE));
}

// Opening a file

#[gpui_kit::test]
async fn ac7_each_way_shows_the_file_dialog_without_a_log(cx: &mut TestAppContext) {
    let mut ui = Ui::start(Options::default(), cx).await;
    for (way, many) in [(Ask::Keys, false), (Ask::Button, true), (Ask::Menu, true)] {
        ui.ask(way);
        assert!(ui.dialog_pending(), "{way:?} showed no file dialog");
        let (files, folders, several) = ui.answer(None);
        assert!(files, "{way:?}: the dialog takes no files");
        assert!(!folders, "{way:?}: the dialog takes folders");
        assert_eq!(several, many, "{way:?}: more than one file");
    }
}

#[gpui_kit::test]
async fn ac7_keys_and_menu_show_the_file_dialog_with_a_log(cx: &mut TestAppContext) {
    let mut ui = Ui::start(generated(1_000), cx).await;
    ui.wait_for_status("1,000 lines").await;
    for (way, many) in [(Ask::Keys, false), (Ask::Menu, true)] {
        ui.ask(way);
        assert!(ui.dialog_pending(), "{way:?} showed no file dialog");
        let (files, folders, several) = ui.answer(None);
        assert!(files && !folders, "{way:?}: wrong options");
        assert_eq!(several, many, "{way:?}: more than one file");
    }
}

#[gpui_kit::test]
async fn ac7_the_menu_file_has_the_item_open(cx: &mut TestAppContext) {
    let _ui = Ui::start(Options::default(), cx).await;
    let action = cx.update(open_menu_item);
    assert!(action.partial_eq(&app::Open), "the item does not run Open");
}

#[gpui_kit::test]
async fn ac8_only_one_file_dialog_at_a_time(cx: &mut TestAppContext) {
    let mut ui = Ui::start(Options::default(), cx).await;
    ui.ask(Ask::Keys);
    assert!(ui.dialog_pending(), "no file dialog");
    ui.ask(Ask::Button);
    ui.ask(Ask::Menu);
    ui.ask(Ask::Keys);
    ui.answer(None);
    assert!(!ui.dialog_pending(), "a second file dialog was shown");

    ui.ask(Ask::Keys);
    assert!(
        ui.dialog_pending(),
        "no file dialog after the first was closed"
    );
    ui.answer(None);
    assert!(!ui.dialog_pending());
}

#[gpui_kit::test]
async fn ac9_cancelling_without_a_log_changes_nothing(cx: &mut TestAppContext) {
    let mut ui = Ui::start(Options::default(), cx).await;
    let before = ui.state();
    ui.ask(Ask::Keys);
    ui.answer(None);
    assert_eq!(ui.state(), before);
    assert!(ui.log().is_none());
    assert_eq!(ui.alert(), None);
}

#[gpui_kit::test]
async fn ac9_cancelling_with_a_log_changes_nothing(cx: &mut TestAppContext) {
    let mut ui = Ui::start(generated(1_000), cx).await;
    ui.wait_for_status("1,000 lines").await;
    ui.press("pagedown");
    ui.press("down");
    let before = ui.state();
    assert_ne!(before.position, Some((0, 0.0)));
    ui.ask(Ask::Keys);
    ui.answer(None);
    assert_eq!(ui.state(), before);
    assert_eq!(ui.alert(), None);
}

#[gpui_kit::test]
async fn ac10_a_chosen_file_is_shown_from_its_first_line(cx: &mut TestAppContext) {
    let dir = temp_dir();
    let path = write_file(&dir, "server.log", &numbered("line", 300));
    let mut ui = Ui::start(Options::default(), cx).await;
    ui.choose(&path);
    ui.wait_until_indexed("300 lines", &path).await;
    assert_eq!(ui.title().as_deref(), Some("server.log"));
    assert_eq!(ui.position(), (0, 0.0));
    let rows = ui.rows();
    assert!(rows.len() > 10, "only {} rows drawn", rows.len());
    assert_rows(&rows, 0, "line");
    assert!(!ui.shows(NO_FILE));

    // No click: the keys go to the log.
    ui.press("down");
    assert_eq!(ui.position(), (1, 0.0));
    assert_rows(&ui.rows(), 1, "line");
}

#[gpui_kit::test]
async fn ac11_a_chosen_file_replaces_the_open_one_which_is_closed_soon(cx: &mut TestAppContext) {
    let huge = huge_file();
    let id = file_id(&huge.path);
    let dir = temp_dir();
    let small = write_file(&dir, "small.log", &numbered("small", 50));

    let mut ui = Ui::start(file(&huge.path), cx).await;
    ui.wait_for_status("601 lines").await;
    ui.press("pagedown");
    ui.press("down");
    let (line, _) = ui.position();
    assert!((1..200).contains(&line), "at line {line}");
    assert!(
        surely_open(id),
        "the huge file is not open while it is indexed"
    );

    ui.choose(&small);
    ui.wait_until_indexed("50 lines", &small).await;
    assert_eq!(ui.title().as_deref(), Some("small.log"));
    assert_eq!(ui.position(), (0, 0.0));
    assert_rows(&ui.rows(), 0, "small");

    wait_until_closed(&mut ui, id).await;
    ui.close();
}

/// Each iteration of the test has another seed, so the background work of
/// the app runs in another order.
#[gpui_kit::test(iterations = 10)]
async fn ac12_the_file_asked_for_last_is_shown_and_stays(cx: &mut TestAppContext) {
    let dir = temp_dir();
    let first = write_file(&dir, "first.log", &numbered("first", 300_000));
    let second = write_file(&dir, "second.log", &numbered("second", 300));
    cx.update(app::init);
    for round in 0..4 {
        let mut ui = Ui::open(file(&first), cx).await;
        if round % 2 == 1 {
            ui.cx.run_until_parked();
        }
        ui.choose(&second);
        ui.wait_until_indexed("300 lines", &second).await;

        // Give the first file every chance to come back.
        let mut frames = 0;
        ui.wait(move |_, _| {
            frames += 1;
            frames > 100
        })
        .await;
        assert_eq!(ui.title().as_deref(), Some("second.log"), "round {round}");
        let size = status::size(fs::metadata(&second).unwrap().len());
        assert_eq!(
            ui.status(),
            ("300 lines".to_string(), size),
            "round {round}"
        );
        assert_rows(&ui.rows(), 0, "second");
        ui.close();
    }
}

#[gpui_kit::test]
async fn ac13_an_empty_file_is_a_log_without_lines(cx: &mut TestAppContext) {
    let dir = temp_dir();
    let path = write_file(&dir, "empty.log", b"");
    let mut ui = Ui::start(Options::default(), cx).await;
    ui.choose(&path);
    ui.wait_until_indexed("0 lines", &path).await;
    assert_eq!(ui.status(), ("0 lines".to_string(), "0 bytes".to_string()));
    assert_eq!(ui.title().as_deref(), Some("empty.log"));
    assert!(!ui.shows(NO_FILE), "'{NO_FILE}' is shown");
    assert!(ui.log().is_some(), "no log is open");
    assert!(ui.rows().is_empty());
    assert_eq!(ui.alert(), None);
}

// The status bar

#[gpui_kit::test]
async fn ac14_ac15_the_status_bar_counts_lines_and_tells_the_size(cx: &mut TestAppContext) {
    let dir = temp_dir();
    let lines: Vec<u8> = (0..1_000)
        .flat_map(|index| format!("{index:011}\n").into_bytes())
        .collect();
    assert_eq!(lines.len(), 12_000);
    let path = write_file(&dir, "count.log", &lines);
    let mut ui = Ui::start(file(&path), cx).await;
    ui.wait(|window, _| {
        let right = status_text(window, STATUS_RIGHT);
        !status_text(window, STATUS_LEFT).is_empty()
            && !right.is_empty()
            && !right.starts_with("Indexing")
    })
    .await;
    assert_eq!(
        ui.status(),
        ("1,000 lines".to_string(), "12.00 KB".to_string())
    );
}

#[gpui_kit::test]
async fn ac16_ac17_lines_are_shown_and_scrolled_while_indexing_runs(cx: &mut TestAppContext) {
    let huge = huge_file();
    let mut ui = Ui::start(file(&huge.path), cx).await;
    ui.wait_for_status("601 lines").await;

    let (_, right) = ui.status();
    let percent = right
        .strip_prefix("Indexing ")
        .and_then(|rest| rest.strip_suffix('%'))
        .and_then(|number| number.parse::<u8>().ok());
    assert!(
        percent.is_some_and(|percent| percent < 100),
        "right text '{right}' while indexing"
    );
    assert_eq!(ui.title().as_deref(), Some("huge.log"));
    let rows = ui.rows();
    assert!(rows.len() > 10, "only {} rows drawn", rows.len());
    assert_rows(&rows, 0, "first");

    ui.press("pagedown");
    ui.press("down");
    let (line, _) = ui.position();
    assert!((1..200).contains(&line), "at line {line}");
    let rows = ui.rows();
    assert_eq!(rows[0].0, line);
    for (line, _, text) in &rows {
        assert_eq!(*text, huge_line(*line));
    }
    let (left, right) = ui.status();
    assert_eq!(left, "601 lines");
    assert!(right.starts_with("Indexing"), "right text '{right}'");
    ui.close();
}

// Errors

/// Opens `path` with Cmd-Shift-O in a window without a file and checks the error.
async fn assert_cannot_open(path: &Path, reason: &str, cx: &mut TestAppContext) {
    let mut ui = Ui::start(Options::default(), cx).await;
    ui.choose(path);
    let (title, text) = ui.wait_for_alert().await;
    let name = path.file_name().unwrap().to_string_lossy();
    assert_eq!(title, format!("Cannot open {name}"));
    assert_eq!(text, reason);
}

#[gpui_kit::test]
async fn ac19_a_missing_file(cx: &mut TestAppContext) {
    let dir = temp_dir();
    let path = dir.path().join("server.log");
    assert_cannot_open(&path, "The file does not exist.", cx).await;
}

#[gpui_kit::test]
async fn ac19_a_file_without_permission_to_read_it(cx: &mut TestAppContext) {
    use std::os::unix::fs::PermissionsExt;

    let dir = temp_dir();
    let path = write_file(&dir, "secret.log", b"a\nb\n");
    fs::set_permissions(&path, fs::Permissions::from_mode(0o000)).unwrap();
    assert_cannot_open(&path, "You do not have permission to read it.", cx).await;
    fs::set_permissions(&path, fs::Permissions::from_mode(0o644)).unwrap();
}

#[gpui_kit::test]
async fn ac19_a_folder(cx: &mut TestAppContext) {
    let dir = temp_dir();
    let path = dir.path().join("logs");
    fs::create_dir(&path).unwrap();
    assert_cannot_open(&path, "It is not a regular file.", cx).await;
}

#[gpui_kit::test]
async fn ac19_a_named_pipe(cx: &mut TestAppContext) {
    let dir = temp_dir();
    let path: PathBuf = dir.path().join("pipe.log");
    let status = std::process::Command::new("mkfifo")
        .arg(&path)
        .status()
        .expect("run mkfifo");
    assert!(status.success(), "mkfifo failed");
    assert_cannot_open(&path, "It is not a regular file.", cx).await;
}

#[gpui_kit::test]
async fn ac19_utf16(cx: &mut TestAppContext) {
    let dir = temp_dir();
    let path = write_file(&dir, "utf16.log", b"\xFF\xFEa\x00\n\x00");
    assert_cannot_open(&path, "It is UTF-16, which Skylog cannot read yet.", cx).await;
}

/// Linux gives 0 as the length of the files in `/proc`. macOS has no such file.
#[cfg(target_os = "linux")]
#[gpui_kit::test]
async fn a_file_with_a_text_whose_length_is_given_as_0(cx: &mut TestAppContext) {
    let reason = "The system says that it is empty, but it is not, so Skylog cannot read it.";
    assert_cannot_open(Path::new("/proc/cpuinfo"), reason, cx).await;
}

async fn check_closing(way: Close, cx: &mut TestAppContext) {
    let dir = temp_dir();
    let missing = dir.path().join("missing.log");
    let mut ui = Ui::start(generated(1_000), cx).await;
    ui.wait_for_status("1,000 lines").await;
    ui.choose(&missing);
    ui.wait_for_alert().await;
    ui.close_alert(way);
    ui.wait_until_alert_is_gone().await;
    ui.wait_for_log_focus().await;
    ui.press("down");
    assert_eq!(ui.position(), (1, 0.0), "after closing with {way:?}");
}

#[gpui_kit::test]
async fn ac20_ok_closes_the_error_and_the_keys_work(cx: &mut TestAppContext) {
    check_closing(Close::Ok, cx).await;
}

#[gpui_kit::test]
async fn ac20_enter_closes_the_error_and_the_keys_work(cx: &mut TestAppContext) {
    check_closing(Close::Enter, cx).await;
}

#[gpui_kit::test]
async fn ac20_escape_closes_the_error_and_the_keys_work(cx: &mut TestAppContext) {
    check_closing(Close::Escape, cx).await;
}

#[gpui_kit::test]
async fn ac21_a_failure_leaves_the_open_log_as_it_was(cx: &mut TestAppContext) {
    let dir = temp_dir();
    let missing = dir.path().join("missing.log");
    let mut ui = Ui::start(generated(1_000), cx).await;
    ui.wait_for_status("1,000 lines").await;
    ui.press("pagedown");
    ui.press("down");
    let before = ui.state();
    assert_ne!(before.position, Some((0, 0.0)));

    ui.choose(&missing);
    ui.wait_for_alert().await;
    assert_eq!(ui.state(), before, "while the error is shown");
    ui.close_alert(Close::Escape);
    ui.wait_until_alert_is_gone().await;
    assert_eq!(ui.state(), before, "after the error was closed");
}

#[gpui_kit::test]
async fn ac21_a_failure_leaves_the_window_without_a_file(cx: &mut TestAppContext) {
    let dir = temp_dir();
    let missing = dir.path().join("missing.log");
    let mut ui = Ui::start(Options::default(), cx).await;
    let before = ui.state();
    assert!(before.no_file);

    ui.choose(&missing);
    ui.wait_for_alert().await;
    assert_eq!(ui.state(), before, "while the error is shown");
    ui.close_alert(Close::Escape);
    ui.wait_until_alert_is_gone().await;
    assert_eq!(ui.state(), before, "after the error was closed");
    assert_eq!(ui.title().as_deref(), Some("Skylog"));
    assert!(ui.log().is_none());
}

// Spec M2-2

#[gpui_kit::test]
async fn ac11_a_newly_opened_file_starts_at_column_0(cx: &mut TestAppContext) {
    let dir = temp_dir();
    let wide = |count: usize| -> Vec<u8> {
        (0..count)
            .flat_map(|index| format!("{index} {}\n", "x".repeat(500)).into_bytes())
            .collect()
    };
    let first = write_file(&dir, "first.log", &wide(50));
    let second = write_file(&dir, "second.log", &wide(60));
    let mut ui = Ui::start(file(&first), cx).await;
    ui.wait_until_indexed("50 lines", &first).await;
    ui.press("secondary-right");
    assert_ne!(ui.columns().0, ColumnPosition::default());

    ui.choose(&second);
    ui.wait_until_indexed("60 lines", &second).await;
    assert_eq!(ui.title().as_deref(), Some("second.log"));
    assert_eq!(ui.columns().0, ColumnPosition::default());
}

/// A line of more than 10 MiB: `000000000:000000001:…`, then `|END`.
fn ten_mib_line() -> String {
    let mut line = String::with_capacity(10 * 1024 * 1024 + 16);
    let mut index = 0;
    while line.len() < 10 * 1024 * 1024 {
        write!(line, "{index:09}:").unwrap();
        index += 1;
    }
    line.push_str("|END");
    line
}

/// Asserts that a row shows `line` from column `start`, as many columns as
/// are visible. One more or less is allowed for where the last one is cut.
#[track_caller]
fn assert_shows_from(text: &str, line: &str, start: usize, visible: usize) {
    assert!(
        line[start..].starts_with(text),
        "the row does not show the line from column {start}: {text:?}"
    );
    let shown = text.len();
    assert!(
        shown == line.len() - start || shown.abs_diff(visible) <= 1,
        "the row shows {shown} columns of {visible} visible"
    );
}

#[gpui_kit::test]
async fn ac15_a_line_of_10_mb_between_two_short_ones(cx: &mut TestAppContext) {
    let long = ten_mib_line();
    let dir = temp_dir();
    let path = write_file(
        &dir,
        "long.log",
        format!("first\n{long}\nlast\n").as_bytes(),
    );
    let mut ui = Ui::start(file(&path), cx).await;
    ui.wait_until_indexed("3 lines", &path).await;

    let rows = ui.rows();
    assert_eq!(
        rows.len(),
        3,
        "rows {:?}",
        rows.iter().map(|row| &row.1).collect::<Vec<_>>()
    );
    assert_eq!(rows[0], (0, "1".to_string(), "first".to_string()));
    assert_eq!(rows[2], (2, "3".to_string(), "last".to_string()));
    assert_eq!((rows[1].0, rows[1].1.as_str()), (1, "2"));
    let (position, visible) = ui.columns();
    assert_eq!(position, ColumnPosition::default());
    assert_shows_from(&rows[1].2, &long, 0, visible);

    // Cmd-Right shows the last characters.
    ui.press("secondary-right");
    let (position, _) = ui.columns();
    let start = position.column as usize;
    assert!(start > 0 && start < long.len(), "at {position:?}");
    let rows = ui.rows();
    assert_eq!(rows[1].2, long[start..], "at {position:?}");
    assert!(rows[1].2.ends_with("|END"));

    // Dragging the thumb to the middle shows what is there.
    let log = ui.log().expect("a log is open");
    let (thumb, track) = ui.read(|_, cx| {
        let frame = log.read(cx).frame().expect("no frame yet");
        (frame.bottom_thumb.expect("no thumb"), frame.bottom_track)
    });
    let middle = point(track.center().x, thumb.center().y);
    ui.act(|window, cx| window.pointer_down(thumb.center(), MouseButton::Left, cx));
    ui.act(|window, cx| window.pointer_move(middle, Some(MouseButton::Left), cx));
    ui.act(|window, cx| window.pointer_up(middle, MouseButton::Left, cx));
    let (position, visible) = ui.columns();
    let start = position.column as usize;
    assert!(
        start.abs_diff(long.len() / 2) < long.len() / 100,
        "at {position:?} of {} columns",
        long.len()
    );
    let rows = ui.rows();
    assert_eq!(rows.len(), 3);
    assert_shows_from(&rows[1].2, &long, start, visible);
}

#[gpui_kit::test]
async fn ac16_after_a_click_on_the_status_bar_the_keys_of_the_log_work(cx: &mut TestAppContext) {
    let mut ui = Ui::start(generated(1_000), cx).await;
    ui.wait_for_status("1,000 lines").await;
    let id = ElementId::from(STATUS_LEFT);
    let at = ui.read(|window, _| {
        texts(window)
            .iter()
            .find(|text| text.path().contains(&id))
            .expect("no text in the status bar")
            .bounds()
            .center()
    });
    ui.act(|window, cx| window.pointer_down(at, MouseButton::Left, cx));
    ui.act(|window, cx| window.pointer_up(at, MouseButton::Left, cx));
    ui.press("down");
    assert_eq!(ui.position(), (1, 0.0));
}
