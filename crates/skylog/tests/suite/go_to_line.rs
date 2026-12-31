//! Going to a line with Cmd-L or the menu `Go`, and following the light and
//! dark mode of the system. Spec M2-4.
//!
//! Files are indexed on real threads while the clock of the tests is
//! simulated. Every wait polls for up to 600 seconds of test time and sleeps
//! 1 ms of real time on each try.
//!
//! A window of the tests is always light, and gpui cannot simulate another
//! appearance. `Theme::change` sets another mode, and
//! `simulate_window_decorations_change` makes the window report its
//! appearance again: a theme that follows the window is light after it.
//!
//! The huge file of spec M1-2 is never drawn at its line 300, which is a gap
//! of 1 GiB: tests go only to lines up to 200 in it.

use std::{
    fs,
    ops::Range,
    path::{Path, PathBuf},
    thread,
    time::{Duration, Instant},
};

use gpui_kit::{
    Action, AnyWindowHandle, App, AppContext as _, ClipboardItem, Decorations, ElementId, Entity,
    EntityId, Focusable as _, Hsla, InputEvent as _, Modifiers, MouseButton, MouseDownEvent,
    MouseUpEvent, OwnedMenuItem, Pixels, Point, Role, TestAppContext, VisualTestContext, Window,
    base::test_support::{ElementSnapshot, texts},
    component::{ActiveTheme as _, Theme, ThemeMode},
    point, px,
    test::{TestAppContextExt as _, TestEventExt as _, TestQueryExt as _, TestWindowExt as _},
};
use skylog::{
    app,
    args::{Options, Start},
    log_view::LogView,
    main_view::{MainView, STATUS_LEFT, STATUS_RIGHT},
    status,
};
use skylog_core::{
    scroll::{ColumnPosition, ScrollPosition},
    selection::TextPosition,
};

use crate::files::{GUARD, huge_file, numbered, temp_dir, write_file};

/// How long a wait may take, in test time.
const LIMIT: Duration = Duration::from_secs(600);

const TITLE: &str = "Go to Line";
const FIELD: &str = "Line";
const MENU: &str = "Go";
const MENU_ITEM: &str = "Go to Line…";
const INVALID: &str = "Enter a line number, such as 1200.";
/// 2^64, one more than the largest number of 64 bits.
const TWO_TO_THE_64: &str = "18446744073709551616";
/// Between line numbers and text, as in `log_view.rs`.
const GUTTER_PADDING: f32 = 10.0;
/// What the clipboard holds before Cmd-C.
const SENTINEL: &str = "on the clipboard before";
/// Lines of the file of 20 MB at most: 18,388,890 bytes.
const BIG_LINES: u64 = 1_500_000;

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

/// The ways to show the dialog.
#[derive(Clone, Copy, Debug)]
enum Ask {
    Keys,
    Menu,
}

/// The ways to go to the line that was typed.
#[derive(Clone, Copy, Debug)]
enum Submit {
    Enter,
    Button,
}

/// The ways to close the dialog without going anywhere.
#[derive(Clone, Copy, Debug)]
enum Dismiss {
    Escape,
    Button,
}

/// The colors a log is drawn with.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Colors {
    background: Hsla,
    text: Hsla,
    line_number: Hsla,
    thumb: Hsla,
    selection: Hsla,
}

/// The colors of the theme a log is drawn with, as `log_style` in `app.rs`
/// takes them.
fn theme_colors(cx: &App) -> Colors {
    let theme = cx.theme();
    Colors {
        background: theme.background,
        text: theme.foreground,
        line_number: theme.muted_foreground,
        thumb: theme.muted_foreground.opacity(0.5),
        selection: theme.selection,
    }
}

fn log_colors(view: &LogView) -> Colors {
    let style = view.style();
    Colors {
        background: style.background,
        text: style.text,
        line_number: style.line_number,
        thumb: style.thumb,
        selection: style.selection,
    }
}

/// Everything that going nowhere, or another theme, must not change.
#[derive(Debug, PartialEq)]
struct State {
    title: Option<String>,
    status: (String, String),
    log: Option<EntityId>,
    position: Option<(u64, f32)>,
    column: Option<ColumnPosition>,
    selection: Option<Range<TextPosition>>,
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

    /// Runs what is due and draws two frames: enough for a dialog to show
    /// up or go.
    fn settle(&mut self) {
        self.cx.run_until_parked();
        self.act(|_, _| {});
        self.act(|_, _| {});
    }

    /// Polls `ready` after each frame until it holds.
    async fn wait(&mut self, mut ready: impl FnMut(&mut Window, &mut App) -> bool) {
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

    /// Lets the app run for `frames` frames.
    async fn idle(&mut self, frames: usize) {
        let mut count = 0;
        self.wait(move |_, _| {
            count += 1;
            count > frames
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

    /// Waits until a log is on screen with at least `lines` lines.
    async fn wait_for_lines(&mut self, lines: u64) {
        let main = self.main.clone();
        self.wait(move |_, cx| {
            main.read(cx)
                .log_view()
                .is_some_and(|log| log.read(cx).viewport().line_count >= lines)
        })
        .await;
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

    fn log(&mut self) -> Option<Entity<LogView>> {
        let main = self.main.clone();
        self.cx.read(|cx| main.read(cx).log_view().cloned())
    }

    fn view(&mut self) -> Entity<LogView> {
        self.log().expect("a log is open")
    }

    fn position(&mut self) -> (u64, f32) {
        let view = self.view();
        self.read(|_, cx| {
            let position = view.read(cx).position();
            (position.line, position.offset)
        })
    }

    /// The position at the end of the log.
    fn end(&mut self) -> (u64, f32) {
        let view = self.view();
        self.read(|_, cx| {
            let end = view.read(cx).viewport().end();
            (end.line, end.offset)
        })
    }

    fn line_height(&mut self) -> f32 {
        let view = self.view();
        self.cx.read(|cx| view.read(cx).viewport().line_height)
    }

    /// How far the log is scrolled down, in pixels.
    fn scrolled(&mut self) -> f64 {
        let (line, offset) = self.position();
        line as f64 * f64::from(self.line_height()) + f64::from(offset)
    }

    fn column(&mut self) -> ColumnPosition {
        let view = self.view();
        self.read(|_, cx| view.read(cx).column_position())
    }

    fn selection(&mut self) -> Option<Range<TextPosition>> {
        let view = self.view();
        self.read(|_, cx| view.read(cx).selection())
    }

    fn scroll_to_line(&mut self, line: u64) {
        let view = self.view();
        self.act(|_, cx| {
            view.update(cx, |view, cx| {
                view.scroll_to(ScrollPosition { line, offset: 0. }, cx)
            })
        });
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

    /// The percentage of indexing is left out: it may go on while a test
    /// looks.
    fn state(&mut self) -> State {
        let log = self.log();
        let (left, right) = self.status();
        let right = if right.starts_with("Indexing ") {
            "Indexing".to_string()
        } else {
            right
        };
        State {
            title: self.title(),
            status: (left, right),
            log: log.as_ref().map(|log| log.entity_id()),
            position: log.as_ref().map(|_| self.position()),
            column: log.as_ref().map(|_| self.column()),
            selection: log.as_ref().and_then(|_| self.selection()),
        }
    }

    fn shows(&mut self, text: &str) -> bool {
        self.read(|window, _| shows(window, text))
    }

    fn alert(&mut self) -> Option<(String, String)> {
        self.read(|window, _| alert(window))
    }

    /// Shows the file dialog with Cmd-Shift-O and answers it with `path`.
    fn choose(&mut self, path: &Path) {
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

    async fn wait_for_alert(&mut self) -> (String, String) {
        self.wait(|window, _| alert(window).is_some()).await;
        self.alert().unwrap()
    }

    // The dialog

    /// Asks for the dialog, and lets it show up.
    fn ask(&mut self, way: Ask) {
        match way {
            Ask::Keys => self.press("secondary-l"),
            Ask::Menu => {
                let action = self.cx.update(go_menu_item);
                self.act(|window, cx| window.dispatch_action(action, cx));
            }
        }
        self.settle();
    }

    /// Shows the dialog, which must show up.
    #[track_caller]
    fn open_dialog(&mut self, way: Ask) {
        self.ask(way);
        assert_eq!(
            self.dialogs(),
            1,
            "{way:?} did not show the dialog '{TITLE}'"
        );
    }

    /// How many dialogs `Go to Line` are shown.
    fn dialogs(&mut self) -> usize {
        self.read(|window, _| dialogs(window))
    }

    /// Label and text of the field.
    fn field(&mut self) -> Option<(String, String)> {
        self.read(|window, _| field(window))
    }

    /// The text in the field.
    #[track_caller]
    fn value(&mut self) -> String {
        self.field().expect("no text field is shown").1
    }

    /// Types into what has the keys, without a click.
    fn type_text(&mut self, text: &str) {
        self.act(|window, cx| window.input(text, cx));
    }

    /// Empties the field.
    fn clear(&mut self) {
        self.press("secondary-a");
        self.press("backspace");
    }

    fn click_button(&mut self, label: &str) {
        let at = self.read(|window, _| {
            dialog_buttons(window)
                .into_iter()
                .find(|button| button.label() == Some(label) && button.visible())
                .unwrap_or_else(|| panic!("no button '{label}' is shown"))
                .bounds()
                .center()
        });
        self.act(|window, cx| window.pointer_move(at, None, cx));
        self.act(|window, cx| window.pointer_down(at, MouseButton::Left, cx));
        self.act(|window, cx| window.pointer_up(at, MouseButton::Left, cx));
    }

    /// Presses Tab until the button has the keys.
    #[track_caller]
    fn tab_to(&mut self, label: &str) {
        for _ in 0..5 {
            self.press("tab");
            let focused = self.read(|window, _| {
                dialog_buttons(window)
                    .into_iter()
                    .any(|button| button.label() == Some(label) && button.focused() == Some(true))
            });
            if focused {
                return;
            }
        }
        panic!("Tab does not reach the button '{label}'");
    }

    /// What a screen reader is told about the button.
    #[track_caller]
    fn accessible_button(&mut self, label: &str) -> String {
        VisualTestContext::from_window(self.window, &self.cx).simulate_accessibility_activation();
        self.settle();
        let tree = self
            .read(|window, _| window.debug_a11y_tree_json())
            .expect("no accessibility tree");
        let label = format!("\"label\": \"{label}\"");
        // The nodes of the tree are indented by four spaces.
        // On Linux the window has a button for the menu `Go`, too.
        tree.split("\n    }")
            .filter(|node| !node.contains(r#"Name(\"menu\")"#))
            .find(|node| node.contains("\"role\": \"Button\"") && node.contains(&label))
            .unwrap_or_else(|| panic!("no button with {label} in {tree}"))
            .to_string()
    }

    fn submit(&mut self, way: Submit) {
        match way {
            Submit::Enter => self.press("enter"),
            Submit::Button => self.click_button("Go"),
        }
        self.settle();
    }

    fn dismiss(&mut self, way: Dismiss) {
        match way {
            Dismiss::Escape => self.press("escape"),
            Dismiss::Button => self.click_button("Cancel"),
        }
        self.settle();
    }

    async fn wait_until_dialog_is_gone(&mut self) {
        self.wait(|window, _| dialogs(window) == 0).await;
    }

    /// Goes to `typed` with Cmd-L and Enter, and waits until the log has the
    /// keys again.
    async fn go_to(&mut self, typed: &str) {
        self.open_dialog(Ask::Keys);
        self.type_text(typed);
        assert_eq!(self.value(), typed, "typed into the field");
        self.submit(Submit::Enter);
        self.wait_until_dialog_is_gone().await;
        self.wait_for_log_focus().await;
    }

    /// Types `typed` into the empty field of the open dialog, presses Enter,
    /// and checks that the dialog stays with the text and `message`, and
    /// that the log did not change.
    #[track_caller]
    fn assert_refused(&mut self, typed: &str, message: &str) {
        let before = self.state();
        self.clear();
        assert_eq!(self.value(), "", "the field was not emptied");
        self.type_text(typed);
        self.submit(Submit::Enter);
        assert_eq!(self.dialogs(), 1, "'{typed}': the dialog was closed");
        assert_eq!(self.value(), typed, "'{typed}': the text changed");
        assert!(
            self.shows(message),
            "'{typed}': the message '{message}' is not shown"
        );
        assert_eq!(self.state(), before, "'{typed}': the log changed");
    }

    // Where the log is

    /// How far the middle of `line` (counted from 1) is below the middle of
    /// the rows, in pixels.
    #[track_caller]
    fn off_center(&mut self, line: u64) -> f32 {
        let view = self.view();
        self.read(|_, cx| {
            let view = view.read(cx);
            let frame = view.frame().expect("no frame yet");
            let row = frame
                .rows
                .iter()
                .find(|row| row.line == line - 1)
                .unwrap_or_else(|| panic!("line {line} is not drawn"));
            let middle = f32::from(row.top) + view.viewport().line_height / 2.0;
            middle - f32::from(frame.bounds.center().y)
        })
    }

    #[track_caller]
    fn assert_centered(&mut self, line: u64) {
        let off = self.off_center(line);
        assert!(
            off.abs() <= 1.0,
            "line {line} is {off} px from the middle of the rows, at {:?}",
            self.position()
        );
    }

    /// Asserts that `line` (counted from 1) is selected as a whole line.
    #[track_caller]
    fn assert_selected(&mut self, line: u64) {
        assert_eq!(
            self.selection(),
            Some(TextPosition::whole_line(line - 1)),
            "line {line} is not selected as a whole line"
        );
    }

    /// Asserts that the dialog is gone and `line` (counted from 1) is
    /// selected and drawn.
    #[track_caller]
    fn assert_went_to(&mut self, line: u64) {
        assert_eq!(self.dialogs(), 0, "the dialog is still open");
        self.assert_selected(line);
        self.off_center(line);
    }

    /// On the number of `line`, counted from 0.
    fn on_number(&mut self, line: u64) -> Point<Pixels> {
        let view = self.view();
        self.read(|_, cx| {
            let view = view.read(cx);
            let frame = view.frame().expect("no frame yet");
            let row = frame
                .rows
                .iter()
                .find(|row| row.line == line)
                .unwrap_or_else(|| panic!("line {} is not drawn", line + 1));
            let y = row.top + px(view.viewport().line_height / 2.0);
            let right = frame.text.left() - px(GUTTER_PADDING);
            point(right - row.number.width() / 2., y)
        })
    }

    fn shift_click(&mut self, at: Point<Pixels>) {
        let shift = Modifiers {
            shift: true,
            ..Modifiers::default()
        };
        self.act(|window, cx| window.change_modifiers(shift, cx));
        self.act(|window, cx| {
            window.dispatch_event(
                MouseDownEvent {
                    button: MouseButton::Left,
                    position: at,
                    modifiers: shift,
                    click_count: 1,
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
                    modifiers: shift,
                    click_count: 1,
                }
                .to_platform_input(),
                cx,
            );
        });
        self.act(|window, cx| window.change_modifiers(Modifiers::default(), cx));
    }

    /// Presses Cmd-C and returns what it put on the clipboard.
    async fn copy(&mut self) -> String {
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

    // The theme

    fn set_theme(&mut self, mode: ThemeMode) {
        self.cx.update(|cx| Theme::change(mode, None, cx));
        self.settle();
    }

    fn is_dark(&mut self) -> bool {
        self.cx.read(|cx| cx.theme().is_dark())
    }

    /// Makes the window report its appearance again, which is light.
    fn report_appearance(&mut self) {
        self.cx
            .simulate_window_decorations_change(self.window, Decorations::Server);
        self.settle();
    }

    fn theme_colors(&mut self) -> Colors {
        self.cx.read(theme_colors)
    }

    fn log_colors(&mut self) -> Colors {
        let view = self.view();
        self.read(|_, cx| log_colors(view.read(cx)))
    }

    #[track_caller]
    fn assert_log_has_theme_colors(&mut self, when: &str) {
        let theme = self.theme_colors();
        assert_eq!(
            self.log_colors(),
            theme,
            "{when}: the log does not have the colors of the theme"
        );
    }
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

fn dialogs(window: &Window) -> usize {
    window
        .find_all_by_role(Role::Dialog)
        .into_iter()
        .filter(|dialog| dialog.label() == Some(TITLE))
        .count()
}

fn field(window: &Window) -> Option<(String, String)> {
    window
        .find_all_by_role(Role::TextInput)
        .into_iter()
        .find(|field| field.label() == Some(FIELD))
        .map(|field| {
            (
                field.label().unwrap_or_default().to_string(),
                field.value().unwrap_or_default().to_string(),
            )
        })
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

/// The action of the item `Go to Line…` in the menu `Go`.
fn go_menu_item(cx: &mut App) -> Box<dyn Action> {
    let menus = cx.get_menus().expect("the app has menus");
    let menu = menus
        .iter()
        .find(|menu| menu.name.as_ref() == MENU)
        .unwrap_or_else(|| panic!("no menu {MENU}"));
    menu.items
        .iter()
        .find_map(|item| match item {
            OwnedMenuItem::Action { name, action, .. } if name == MENU_ITEM => {
                Some(action.boxed_clone())
            }
            _ => None,
        })
        .unwrap_or_else(|| panic!("no item {MENU_ITEM} in the menu {MENU}"))
}

/// `count` lines `{index} xxx…` of 500 `x`.
fn wide(count: usize) -> Vec<u8> {
    (0..count)
        .flat_map(|index| format!("{index} {}\n", "x".repeat(500)).into_bytes())
        .collect()
}

/// The buttons of the dialog. On Linux the window has one for the menu `Go`, too.
fn dialog_buttons(window: &Window) -> Vec<ElementSnapshot> {
    let mut buttons = window.find_all_by_role(Role::Button);
    buttons.retain(|button| button.path().contains(&ElementId::from("dialog")));
    buttons
}

/// A file of 1,500,000 lines `line 0` to `line 1499999`, under 20 MB.
fn big_file(dir: &tempfile::TempDir) -> PathBuf {
    let bytes = numbered("line", BIG_LINES);
    assert!(bytes.len() <= 20_000_000, "{} bytes", bytes.len());
    write_file(dir, "big.log", &bytes)
}

// The dialog

#[gpui_kit::test]
async fn ac1_keys_and_menu_show_the_dialog_and_the_field_has_the_keys(cx: &mut TestAppContext) {
    let mut ui = Ui::start(generated(1_000_000), cx).await;
    ui.wait_for_status("1,000,000 lines").await;
    for way in [Ask::Keys, Ask::Menu] {
        ui.open_dialog(way);
        let field = ui.field();
        assert_eq!(
            field,
            Some((FIELD.to_string(), String::new())),
            "{way:?}: the field"
        );
        let buttons: Vec<String> = ui.read(|window, _| {
            dialog_buttons(window)
                .into_iter()
                .filter(|button| button.visible())
                .filter_map(|button| button.label().map(str::to_string))
                .collect()
        });
        for label in ["Go", "Cancel"] {
            assert!(
                buttons.iter().any(|button| button == label),
                "{way:?}: no button '{label}' in {buttons:?}"
            );
        }

        // No click: the keys go to the field.
        ui.type_text("1200");
        assert_eq!(ui.value(), "1200", "{way:?}: typed without a click");

        ui.dismiss(Dismiss::Escape);
        ui.wait_until_dialog_is_gone().await;
        ui.wait_for_log_focus().await;
    }
}

#[gpui_kit::test]
async fn ac2_without_a_log_keys_and_menu_do_nothing(cx: &mut TestAppContext) {
    let mut ui = Ui::start(Options::default(), cx).await;
    let before = ui.state();
    for way in [Ask::Keys, Ask::Menu] {
        ui.ask(way);
        assert_eq!(ui.dialogs(), 0, "{way:?} showed the dialog without a log");
        assert_eq!(ui.field(), None, "{way:?} showed a text field");
        assert_eq!(ui.alert(), None, "{way:?} showed an error");
        assert_eq!(ui.state(), before, "{way:?} changed the window");
        assert!(ui.shows("No file open"), "{way:?}: 'No file open' is gone");
    }
}

#[gpui_kit::test]
async fn ac2_while_the_dialog_is_open_no_second_one(cx: &mut TestAppContext) {
    let mut ui = Ui::start(generated(1_000), cx).await;
    ui.wait_for_status("1,000 lines").await;
    ui.open_dialog(Ask::Keys);
    ui.type_text("12");
    for way in [Ask::Keys, Ask::Menu, Ask::Keys] {
        ui.ask(way);
        assert_eq!(ui.dialogs(), 1, "{way:?} showed another dialog");
    }
}

#[gpui_kit::test]
async fn ac2_while_an_error_is_shown_no_dialog(cx: &mut TestAppContext) {
    let dir = temp_dir();
    let missing = dir.path().join("missing.log");
    let mut ui = Ui::start(generated(1_000), cx).await;
    ui.wait_for_status("1,000 lines").await;
    ui.choose(&missing);
    let error = ui.wait_for_alert().await;
    for way in [Ask::Keys, Ask::Menu] {
        ui.ask(way);
        assert_eq!(ui.dialogs(), 0, "{way:?} showed the dialog over the error");
        assert_eq!(ui.alert(), Some(error.clone()), "{way:?}: the error");
    }
}

#[gpui_kit::test]
async fn ac3_enter_and_go_go_to_a_line_or_say_why_not(cx: &mut TestAppContext) {
    let mut ui = Ui::start(generated(1_000), cx).await;
    ui.wait_for_status("1,000 lines").await;
    for (way, line) in [(Submit::Enter, 300), (Submit::Button, 700)] {
        ui.open_dialog(Ask::Keys);
        ui.type_text(&line.to_string());
        ui.submit(way);
        ui.wait_until_dialog_is_gone().await;
        ui.assert_went_to(line);
        ui.assert_centered(line);
        ui.wait_for_log_focus().await;

        ui.open_dialog(Ask::Keys);
        let before = ui.state();
        ui.type_text("1001");
        ui.submit(way);
        assert_eq!(ui.dialogs(), 1, "{way:?}: the dialog was closed");
        assert_eq!(ui.value(), "1001", "{way:?}: the text changed");
        assert!(
            ui.shows("There are only 1,000 lines."),
            "{way:?}: no message"
        );
        assert_eq!(ui.state(), before, "{way:?}: the log changed");
        ui.dismiss(Dismiss::Escape);
        ui.wait_until_dialog_is_gone().await;
        ui.wait_for_log_focus().await;
    }
}

#[gpui_kit::test]
async fn ac3_space_on_go_goes_to_a_line_or_says_why_not(cx: &mut TestAppContext) {
    let mut ui = Ui::start(generated(1_000), cx).await;
    ui.wait_for_status("1,000 lines").await;
    ui.open_dialog(Ask::Keys);
    ui.type_text("1001");
    ui.tab_to("Go");
    ui.press("space");
    ui.settle();
    assert_eq!(ui.dialogs(), 1, "the dialog was closed");
    assert_eq!(ui.value(), "1001", "the text changed");
    assert!(ui.shows("There are only 1,000 lines."), "no message");
    ui.dismiss(Dismiss::Escape);
    ui.wait_until_dialog_is_gone().await;
    ui.wait_for_log_focus().await;

    ui.open_dialog(Ask::Keys);
    ui.type_text("700");
    ui.tab_to("Go");
    ui.press("space");
    ui.settle();
    ui.wait_until_dialog_is_gone().await;
    ui.assert_went_to(700);
    ui.assert_centered(700);
    ui.wait_for_log_focus().await;
}

#[gpui_kit::test]
async fn ac3_a_screen_reader_can_click_the_buttons(cx: &mut TestAppContext) {
    let mut ui = Ui::start(generated(1_000), cx).await;
    ui.wait_for_status("1,000 lines").await;
    ui.open_dialog(Ask::Keys);
    for label in ["Go", "Cancel"] {
        let button = ui.accessible_button(label);
        assert!(
            button.contains("\"Click\""),
            "'{label}' offers no click: {button}"
        );
    }
}

#[gpui_kit::test]
async fn ac4_enter_and_space_on_cancel_change_nothing(cx: &mut TestAppContext) {
    let mut ui = Ui::start(generated(1_000), cx).await;
    ui.wait_for_status("1,000 lines").await;
    ui.press("pagedown");
    let before = ui.state();
    for key in ["enter", "space"] {
        ui.open_dialog(Ask::Keys);
        ui.type_text("700");
        ui.tab_to("Cancel");
        ui.press(key);
        ui.wait_until_dialog_is_gone().await;
        assert_eq!(ui.state(), before, "{key} on Cancel");
        ui.wait_for_log_focus().await;
    }
}

#[gpui_kit::test]
async fn ac4_escape_and_cancel_change_nothing(cx: &mut TestAppContext) {
    let mut ui = Ui::start(generated(1_000), cx).await;
    ui.wait_for_status("1,000 lines").await;
    ui.press("pagedown");
    ui.press("down");
    ui.press("secondary-a");
    let before = ui.state();
    assert_ne!(before.position, Some((0, 0.0)), "the log is not scrolled");
    assert!(before.selection.is_some(), "Cmd-A selected nothing");
    for way in [Dismiss::Escape, Dismiss::Button] {
        ui.open_dialog(Ask::Keys);
        ui.type_text("5");
        ui.dismiss(way);
        ui.wait_until_dialog_is_gone().await;
        assert_eq!(ui.state(), before, "after {way:?}");
        assert_eq!(ui.field(), None, "{way:?}: a field is still shown");
        ui.wait_for_log_focus().await;
        assert_eq!(ui.state(), before, "after {way:?}, with the keys back");
    }
}

/// Closes the dialog in one of four ways, then presses Down.
async fn check_keys_after(close: &str, cx: &mut TestAppContext) {
    let mut ui = Ui::start(generated(1_000), cx).await;
    ui.wait_for_status("1,000 lines").await;
    ui.press("pagedown");
    ui.open_dialog(Ask::Keys);
    ui.type_text("500");
    match close {
        "Go" => ui.submit(Submit::Button),
        "Enter" => ui.submit(Submit::Enter),
        "Cancel" => ui.dismiss(Dismiss::Button),
        "Escape" => ui.dismiss(Dismiss::Escape),
        _ => unreachable!(),
    }
    ui.wait_until_dialog_is_gone().await;
    ui.wait_for_log_focus().await;
    let before = ui.scrolled();
    let line_height = f64::from(ui.line_height());
    ui.press("down");
    let after = ui.scrolled();
    assert!(
        (after - before - line_height).abs() < 0.01,
        "after {close}, Down scrolled from {before} to {after} px"
    );
}

#[gpui_kit::test]
async fn ac5_after_go_the_keys_of_the_log_work(cx: &mut TestAppContext) {
    check_keys_after("Go", cx).await;
}

#[gpui_kit::test]
async fn ac5_after_enter_the_keys_of_the_log_work(cx: &mut TestAppContext) {
    check_keys_after("Enter", cx).await;
}

#[gpui_kit::test]
async fn ac5_after_cancel_the_keys_of_the_log_work(cx: &mut TestAppContext) {
    check_keys_after("Cancel", cx).await;
}

#[gpui_kit::test]
async fn ac5_after_escape_the_keys_of_the_log_work(cx: &mut TestAppContext) {
    check_keys_after("Escape", cx).await;
}

#[gpui_kit::test]
async fn ac6_lines_are_counted_from_1_with_spaces_and_commas(cx: &mut TestAppContext) {
    let mut ui = Ui::start(generated(1_000_000), cx).await;
    ui.wait_for_status("1,000,000 lines").await;
    for (typed, line) in [
        ("1200", 1_200),
        ("1,200", 1_200),
        (" 1200 ", 1_200),
        ("007", 7),
        ("1", 1),
        ("1,000,000", 1_000_000),
    ] {
        ui.go_to(typed).await;
        assert_eq!(
            ui.selection(),
            Some(TextPosition::whole_line(line - 1)),
            "'{typed}' did not go to line {line}"
        );
        ui.off_center(line);
    }
}

#[gpui_kit::test]
async fn ac7_what_is_not_a_line_number(cx: &mut TestAppContext) {
    let mut ui = Ui::start(generated(1_000), cx).await;
    ui.wait_for_status("1,000 lines").await;
    ui.press("pagedown");
    ui.press("secondary-a");
    ui.open_dialog(Ask::Keys);
    for typed in [
        "", "   ", ",", " , ,", "0", "-5", "+5", "1.5", "12:3", "abc",
    ] {
        ui.assert_refused(typed, INVALID);
    }
}

#[gpui_kit::test]
async fn ac7_past_the_last_of_1000_lines(cx: &mut TestAppContext) {
    let mut ui = Ui::start(generated(1_000), cx).await;
    ui.wait_for_status("1,000 lines").await;
    ui.open_dialog(Ask::Keys);
    for typed in [
        "1001",
        "1,001",
        "18446744073709551615",
        TWO_TO_THE_64,
        "999999999999999999999999999999",
    ] {
        ui.assert_refused(typed, "There are only 1,000 lines.");
    }
}

#[gpui_kit::test]
async fn ac7_past_the_last_of_1_line(cx: &mut TestAppContext) {
    let mut ui = Ui::start(generated(1), cx).await;
    ui.wait_for_status("1 line").await;
    ui.open_dialog(Ask::Keys);
    for typed in ["2", TWO_TO_THE_64] {
        ui.assert_refused(typed, "There is only 1 line.");
    }
}

#[gpui_kit::test]
async fn ac7_in_a_log_without_lines(cx: &mut TestAppContext) {
    let dir = temp_dir();
    let path = write_file(&dir, "empty.log", b"");
    let mut ui = Ui::start(file(&path), cx).await;
    ui.wait_until_indexed("0 lines", &path).await;
    ui.open_dialog(Ask::Keys);
    for typed in ["1", "2", TWO_TO_THE_64] {
        ui.assert_refused(typed, "There are no lines.");
    }
}

#[gpui_kit::test]
async fn ac7_past_the_lines_indexed_so_far(cx: &mut TestAppContext) {
    let huge = huge_file();
    let mut ui = Ui::start(file(&huge.path), cx).await;
    ui.wait_for_status("601 lines").await;
    ui.open_dialog(Ask::Keys);
    for typed in ["602", "1,000", TWO_TO_THE_64] {
        ui.assert_refused(typed, "Only 601 lines are indexed so far.");
    }
    let (_, right) = ui.status();
    assert!(right.starts_with("Indexing"), "right text '{right}'");
}

#[gpui_kit::test]
async fn ac8_the_message_goes_away_when_the_text_changes(cx: &mut TestAppContext) {
    let mut ui = Ui::start(generated(1_000), cx).await;
    ui.wait_for_status("1,000 lines").await;
    ui.open_dialog(Ask::Keys);

    ui.type_text("abc");
    ui.submit(Submit::Enter);
    assert!(ui.shows(INVALID), "no message after Enter");
    ui.type_text("d");
    assert_eq!(ui.value(), "abcd");
    assert!(!ui.shows(INVALID), "the message stays after typing");

    ui.clear();
    ui.type_text("2000");
    ui.submit(Submit::Enter);
    assert!(ui.shows("There are only 1,000 lines."), "no message");
    ui.press("backspace");
    assert_eq!(ui.value(), "200");
    assert!(
        !ui.shows("There are only 1,000 lines."),
        "the message stays after Backspace"
    );
    assert_eq!(ui.dialogs(), 1);
}

#[gpui_kit::test]
async fn ac8_each_enter_tries_again_with_the_lines_found_by_then(cx: &mut TestAppContext) {
    let dir = temp_dir();
    let path = big_file(&dir);
    let mut ui = Ui::start(file(&path), cx).await;
    ui.wait_for_lines(1).await;
    ui.open_dialog(Ask::Keys);
    ui.type_text("1,500,000");

    let start = Instant::now();
    loop {
        ui.submit(Submit::Enter);
        if ui.dialogs() == 0 {
            break;
        }
        assert_eq!(ui.value(), "1,500,000", "the text changed");
        let refused = ui.read(|window, _| {
            texts(window).iter().any(|text| {
                text.visible()
                    && text.text().starts_with("Only ")
                    && text.text().ends_with(" lines are indexed so far.")
            })
        });
        assert!(refused, "the dialog stays without saying why");
        assert!(
            start.elapsed() < GUARD,
            "the last line was not gone to after {GUARD:?}"
        );
        ui.idle(1).await;
    }
    ui.wait_for_log_focus().await;
    ui.assert_went_to(BIG_LINES);
    assert_eq!(ui.position(), ui.end(), "the log is not at its end");
}

#[gpui_kit::test]
async fn ac9_lines_found_while_typing_do_not_disturb_the_field(cx: &mut TestAppContext) {
    let huge = huge_file();
    let mut ui = Ui::start(file(&huge.path), cx).await;
    ui.wait_for_lines(1).await;
    ui.open_dialog(Ask::Keys);
    ui.type_text("1");
    ui.wait_for_status("601 lines").await;
    assert_eq!(ui.value(), "1", "lines found changed the text");
    ui.type_text("50");
    assert_eq!(ui.value(), "150", "the field lost the keys");
    ui.submit(Submit::Enter);
    ui.wait_until_dialog_is_gone().await;
    ui.assert_went_to(150);
    ui.assert_centered(150);
}

#[gpui_kit::test]
async fn ac10_another_log_closes_the_dialog_and_has_the_keys(cx: &mut TestAppContext) {
    let dir = temp_dir();
    let first = write_file(&dir, "first.log", &numbered("first", 300));
    let second = write_file(&dir, "second.log", &numbered("second", 300));
    let mut ui = Ui::start(file(&first), cx).await;
    ui.wait_until_indexed("300 lines", &first).await;
    ui.press("pagedown");
    ui.press("down");

    let main = ui.main.clone();
    ui.act(|window, cx| {
        main.update(cx, |main, cx| main.open_file(second.clone(), window, cx));
        window.press("secondary-l", cx);
    });
    // Nothing has run in the background yet: the file cannot be there.
    assert_eq!(
        ui.dialogs(),
        1,
        "Cmd-L showed no dialog while the file was opened"
    );
    ui.type_text("5");

    ui.wait_until_indexed("300 lines", &second).await;
    assert_eq!(ui.title().as_deref(), Some("second.log"));
    ui.wait_until_dialog_is_gone().await;
    assert_eq!(ui.field(), None, "a text field is still shown");
    assert_eq!(ui.position(), (0, 0.0), "the new log is not at its start");
    ui.wait_for_log_focus().await;
    ui.press("down");
    assert_eq!(
        ui.position(),
        (1, 0.0),
        "the new log does not have the keys"
    );
}

// Going to the line

#[gpui_kit::test]
async fn ac11_the_line_is_in_the_middle_or_as_far_as_scrolling_goes(cx: &mut TestAppContext) {
    let mut ui = Ui::start(generated(1_000), cx).await;
    ui.wait_for_status("1,000 lines").await;
    let end = ui.end();
    for (line, expected) in [
        (1, Some((0, 0.0))),
        (2, Some((0, 0.0))),
        (500, None),
        (999, Some(end)),
        (1_000, Some(end)),
    ] {
        // From somewhere else, so that the log has to move.
        ui.scroll_to_line(if line == 500 { 100 } else { 400 });
        ui.go_to(&line.to_string()).await;
        ui.assert_went_to(line);
        match expected {
            Some(position) => assert_eq!(ui.position(), position, "line {line}"),
            None => ui.assert_centered(line),
        }
    }
}

#[gpui_kit::test]
async fn ac11_a_visible_line_is_moved_to_the_middle(cx: &mut TestAppContext) {
    let mut ui = Ui::start(generated(1_000), cx).await;
    ui.wait_for_status("1,000 lines").await;
    ui.scroll_to_line(99);
    let off = ui.off_center(105);
    assert!(off < -50.0, "line 105 is already near the middle: {off} px");
    ui.go_to("105").await;
    ui.assert_went_to(105);
    ui.assert_centered(105);
}

#[gpui_kit::test]
async fn ac11_a_log_that_fits_the_window_does_not_scroll(cx: &mut TestAppContext) {
    let mut ui = Ui::start(generated(10), cx).await;
    ui.wait_for_status("10 lines").await;
    for line in [5, 10, 1] {
        ui.go_to(&line.to_string()).await;
        ui.assert_went_to(line);
        assert_eq!(ui.position(), (0, 0.0), "line {line}");
    }
}

#[gpui_kit::test]
async fn ac11_in_a_log_of_a_billion_lines(cx: &mut TestAppContext) {
    let mut ui = Ui::start(generated(1_000_000_000), cx).await;
    ui.wait_for_status("1,000,000,000 lines").await;
    ui.go_to("500,000,000").await;
    ui.assert_went_to(500_000_000);
    ui.assert_centered(500_000_000);

    ui.go_to("1,000,000,000").await;
    ui.assert_went_to(1_000_000_000);
    let end = ui.end();
    assert_eq!(ui.position(), end, "the last line");

    ui.go_to("1").await;
    ui.assert_went_to(1);
    assert_eq!(ui.position(), (0, 0.0), "the first line");
}

#[gpui_kit::test]
async fn ac12_the_line_is_selected_as_after_a_click_on_its_number(cx: &mut TestAppContext) {
    let dir = temp_dir();
    let path = write_file(&dir, "server.log", &numbered("line", 1_000));
    let mut ui = Ui::start(file(&path), cx).await;
    ui.wait_until_indexed("1,000 lines", &path).await;
    ui.press("secondary-a");
    assert!(ui.selection().is_some(), "Cmd-A selected nothing");

    ui.go_to("25").await;
    ui.assert_selected(25);
    assert_eq!(ui.copy().await, "line 24", "Cmd-C");

    // Shift-click on a number before it, then after it.
    let before = ui.on_number(14);
    ui.shift_click(before);
    assert_eq!(
        ui.selection(),
        Some(
            TextPosition {
                line: 14,
                column: 0
            }..TextPosition::whole_line(24).end
        ),
        "after a shift-click on line 15"
    );
    let after = ui.on_number(34);
    ui.shift_click(after);
    assert_eq!(
        ui.selection(),
        Some(
            TextPosition {
                line: 24,
                column: 0
            }..TextPosition::whole_line(34).end
        ),
        "after a shift-click on line 35"
    );
}

#[gpui_kit::test]
async fn ac13_the_log_does_not_move_sideways(cx: &mut TestAppContext) {
    let dir = temp_dir();
    let path = write_file(&dir, "wide.log", &wide(300));
    let mut ui = Ui::start(file(&path), cx).await;
    ui.wait_until_indexed("300 lines", &path).await;
    for _ in 0..3 {
        ui.press("right");
    }
    let column = ui.column();
    assert_ne!(column, ColumnPosition::default(), "not scrolled sideways");

    ui.go_to("200").await;
    ui.assert_went_to(200);
    assert_eq!(ui.column(), column);
}

#[gpui_kit::test]
async fn ac14_while_indexing_and_lines_found_later_move_nothing(cx: &mut TestAppContext) {
    let huge = huge_file();
    let mut ui = Ui::start(file(&huge.path), cx).await;
    ui.wait_for_status("601 lines").await;
    ui.go_to("200").await;
    ui.assert_went_to(200);
    ui.assert_centered(200);
    let (position, selection) = (ui.position(), ui.selection());
    let (_, right) = ui.status();
    assert!(right.starts_with("Indexing"), "right text '{right}'");

    ui.idle(50).await;
    assert_eq!(ui.position(), position);
    assert_eq!(ui.selection(), selection);
}

#[gpui_kit::test]
async fn ac14_lines_found_after_going_do_not_move_the_log(cx: &mut TestAppContext) {
    let dir = temp_dir();
    let path = big_file(&dir);
    let mut ui = Ui::start(file(&path), cx).await;
    ui.wait_for_lines(200).await;
    ui.go_to("200").await;
    ui.assert_went_to(200);
    ui.assert_centered(200);
    let (position, selection) = (ui.position(), ui.selection());

    ui.wait_until_indexed("1,500,000 lines", &path).await;
    assert_eq!(ui.position(), position);
    assert_eq!(ui.selection(), selection);
}

// Light and dark

#[gpui_kit::test]
async fn ac15_the_theme_follows_the_window_without_a_file(cx: &mut TestAppContext) {
    let mut ui = Ui::start(Options::default(), cx).await;
    ui.set_theme(ThemeMode::Dark);
    assert!(ui.is_dark());
    ui.report_appearance();
    assert!(
        !ui.is_dark(),
        "the theme did not follow the light appearance of the window"
    );
    assert!(ui.shows("No file open"));
}

#[gpui_kit::test]
async fn ac15_the_theme_and_the_log_follow_the_window(cx: &mut TestAppContext) {
    let mut ui = Ui::start(generated(1_000), cx).await;
    ui.wait_for_status("1,000 lines").await;
    ui.set_theme(ThemeMode::Dark);
    ui.assert_log_has_theme_colors("dark");
    ui.report_appearance();
    assert!(
        !ui.is_dark(),
        "the theme did not follow the light appearance of the window"
    );
    ui.assert_log_has_theme_colors("back to light");
}

#[gpui_kit::test]
async fn ac15_the_log_takes_the_colors_of_the_theme_both_ways(cx: &mut TestAppContext) {
    let mut ui = Ui::start(generated(1_000), cx).await;
    ui.wait_for_status("1,000 lines").await;
    ui.assert_log_has_theme_colors("light at the start");
    let light = ui.theme_colors();

    ui.set_theme(ThemeMode::Dark);
    let dark = ui.theme_colors();
    assert_ne!(dark.background, light.background, "the themes look alike");
    ui.assert_log_has_theme_colors("dark");

    ui.set_theme(ThemeMode::Light);
    ui.assert_log_has_theme_colors("light again");
    assert_eq!(ui.log_colors(), light);
}

#[gpui_kit::test]
async fn ac16_another_theme_changes_nothing_else(cx: &mut TestAppContext) {
    let dir = temp_dir();
    let path = write_file(&dir, "wide.log", &wide(300));
    let mut ui = Ui::start(file(&path), cx).await;
    ui.wait_until_indexed("300 lines", &path).await;
    ui.press("pagedown");
    ui.press("down");
    for _ in 0..3 {
        ui.press("right");
    }
    ui.press("secondary-a");
    ui.open_dialog(Ask::Keys);
    ui.type_text("12");
    let before = ui.state();
    assert_ne!(before.position, Some((0, 0.0)));
    assert_ne!(before.column, Some(ColumnPosition::default()));
    assert!(before.selection.is_some());

    for mode in [ThemeMode::Dark, ThemeMode::Light] {
        ui.set_theme(mode);
        ui.assert_log_has_theme_colors(&format!("{mode:?}"));
        assert_eq!(ui.state(), before, "{mode:?}");
        assert_eq!(ui.dialogs(), 1, "{mode:?}: the dialog");
        assert_eq!(ui.value(), "12", "{mode:?}: the typed text");
    }
    ui.report_appearance();
    assert_eq!(
        ui.state(),
        before,
        "after the window reported its appearance"
    );
    assert_eq!(ui.dialogs(), 1);
    assert_eq!(ui.value(), "12");
}

#[gpui_kit::test]
async fn ac16_another_theme_does_not_disturb_indexing(cx: &mut TestAppContext) {
    let huge = huge_file();
    let mut ui = Ui::start(file(&huge.path), cx).await;
    ui.wait_for_status("601 lines").await;
    ui.press("pagedown");
    let before = ui.state();
    assert!(
        before.status.1 == "Indexing",
        "right text '{}'",
        before.status.1
    );

    ui.set_theme(ThemeMode::Dark);
    ui.assert_log_has_theme_colors("dark");
    assert_eq!(ui.state(), before);
    ui.idle(20).await;
    assert_eq!(ui.state(), before, "a while later");
}

#[gpui_kit::test]
async fn ac17_a_file_opened_after_the_change_without_a_log_before(cx: &mut TestAppContext) {
    let dir = temp_dir();
    let path = write_file(&dir, "server.log", &numbered("line", 100));
    let mut ui = Ui::start(Options::default(), cx).await;
    ui.set_theme(ThemeMode::Dark);
    ui.choose(&path);
    ui.wait_until_indexed("100 lines", &path).await;
    ui.assert_log_has_theme_colors("a file opened in dark mode");
}

#[gpui_kit::test]
async fn ac17_a_file_opened_after_the_change_with_a_log_before(cx: &mut TestAppContext) {
    let dir = temp_dir();
    let first = write_file(&dir, "first.log", &numbered("first", 100));
    let second = write_file(&dir, "second.log", &numbered("second", 200));
    let mut ui = Ui::start(file(&first), cx).await;
    ui.wait_until_indexed("100 lines", &first).await;
    ui.set_theme(ThemeMode::Dark);
    ui.choose(&second);
    ui.wait_until_indexed("200 lines", &second).await;
    assert_eq!(ui.title().as_deref(), Some("second.log"));
    ui.assert_log_has_theme_colors("a file opened in dark mode");

    ui.set_theme(ThemeMode::Light);
    ui.assert_log_has_theme_colors("back to light");
}
