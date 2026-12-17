//! What is in the window: the log, or an offer to open one, and the status
//! bar. Opens files in the background and explains why one cannot be opened.

use std::{cell::Cell, io, path::PathBuf, rc::Rc};

use gpui_kit::{
    App, AppContext as _, Context, Entity, FocusHandle, Focusable, IntoElement, PathPromptOptions,
    Render, SharedString, Subscription, Task, WeakEntity, Window,
    component::{
        ActiveTheme as _, Theme, WindowExt as _,
        button::{Button, ButtonVariants as _},
        dialog::{Confirm, DialogClose, DialogFooter, DialogId},
        label::Label,
        status_bar::StatusBar,
        v_flex,
    },
    div, font,
    prelude::*,
    px,
};
use skylog_core::{
    file::{FileLog, Indexing, OpenError, Progress},
    selection::CopyError,
    source::{LineSource, SyntheticLog},
};

use crate::{
    app::{GoToLine, Open},
    go_to_line::{self, Form},
    log_view::{LogStyle, LogView},
    status,
};

/// The button that shows the file dialog while no file is open.
pub const OPEN_BUTTON: &str = "open-file";
/// The element around the left text of the status bar.
pub const STATUS_LEFT: &str = "status-left";
/// The element around the right text of the status bar.
pub const STATUS_RIGHT: &str = "status-right";

const TITLE: &str = "skylog";

pub struct MainView {
    style: LogStyle,
    focus_handle: FocusHandle,
    log: Option<Log>,
    /// The file asked for last, while it is being opened.
    opening: Option<Task<()>>,
    /// Whether the file dialog is shown.
    choosing: bool,
    /// Whether the next frame looks for progress of indexing.
    watching: bool,
    /// Logs no longer on screen, with what shows why copying failed. One
    /// lives on while it copies.
    replaced: Vec<(WeakEntity<LogView>, Subscription)>,
    /// The dialog `Go to Line` shown last. It may be closed.
    go_to_line: Option<DialogId>,
    /// Follows the light or dark appearance of the window, and the theme.
    _appearance: [Subscription; 2],
}

/// The log on screen.
struct Log {
    view: Entity<LogView>,
    line_count: u64,
    /// The right text of the status bar.
    right: SharedString,
    /// While the file is being indexed.
    indexing: Option<Indexing>,
    /// The progress the log on screen was taken at.
    shown: Progress,
    /// Shows why copying failed.
    copy_failed: Subscription,
}

impl MainView {
    /// A window without a file. It takes the keys.
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let focus_handle = cx.focus_handle();
        focus_handle.focus(window, cx);
        window.set_window_title(TITLE);
        let appearance = [
            window.observe_window_appearance(|window, cx| {
                Theme::sync_system_appearance(Some(window), cx);
            }),
            cx.observe_global_in::<Theme>(window, |this, _, cx| this.restyle(cx)),
        ];
        Self {
            style: log_style(cx),
            focus_handle,
            log: None,
            opening: None,
            choosing: false,
            watching: false,
            replaced: Vec::new(),
            go_to_line: None,
            _appearance: appearance,
        }
    }

    /// `None` while no file is open.
    pub fn log_view(&self) -> Option<&Entity<LogView>> {
        self.log.as_ref().map(|log| &log.view)
    }

    /// Shows a generated log of `lines` lines.
    pub fn show_generated(&mut self, lines: u64, window: &mut Window, cx: &mut Context<Self>) {
        let title = format!("{TITLE}: {lines} generated lines");
        self.show(Rc::new(SyntheticLog::new(lines)), &title, window, cx);
    }

    /// Opens the file in the background, and shows it in place of the log on
    /// screen. Replaces a file still being opened.
    pub fn open_file(&mut self, path: PathBuf, window: &mut Window, cx: &mut Context<Self>) {
        let opened = cx.background_spawn({
            let path = path.clone();
            async move { FileLog::open_in_background(path) }
        });
        // Dropping the task of an earlier file stops it.
        self.opening = Some(cx.spawn_in(window, async move |this, cx| {
            let opened = opened.await;
            let _ = this.update_in(cx, |this, window, cx| {
                this.opening = None;
                this.opened(path, opened, window, cx);
            });
        }));
    }

    /// Takes the colors and fonts of the theme, for the log on screen and the
    /// logs shown later.
    fn restyle(&mut self, cx: &mut Context<Self>) {
        self.style = log_style(cx);
        if let Some(log) = &self.log {
            let style = self.style.clone();
            log.view.update(cx, |view, cx| view.set_style(style, cx));
        }
        cx.notify();
    }

    /// Asks for a line to go to, if a log is on screen and no dialog is
    /// shown.
    fn ask_for_line(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.log.is_none() || window.has_active_dialog(cx) {
            return;
        }
        let form = cx.new(|cx| Form::new(window, cx));
        let main = cx.weak_entity();
        let first = Cell::new(true);
        let go_focus = cx.focus_handle();
        let id = window.open_dialog(cx, move |dialog, window, cx| {
            if first.replace(false) {
                form.focus_handle(cx).focus(window, cx);
            }
            let (main, ok_form) = (main.clone(), form.clone());
            // Not a `DialogAction`: that handles clicks around the button, so
            // neither Space nor a screen reader can click the button itself.
            let go = Button::new("go")
                .primary()
                .label("Go")
                .track_focus(&go_focus)
                .on_click({
                    let go_focus = go_focus.clone();
                    // From the button, so that it reaches this dialog
                    // whatever has the keys.
                    move |_, window, cx| {
                        go_focus.dispatch_action(&Confirm { secondary: false }, window, cx);
                    }
                });
            dialog
                .title(go_to_line::TITLE)
                .w(px(360.))
                .close_button(false)
                .child(form.clone())
                .footer(
                    DialogFooter::new()
                        .child(DialogClose::new().trigger(|button| button.label("Cancel")))
                        // As wide as `Cancel`.
                        .child(div().size_full().child(go)),
                )
                .on_ok(move |_, window, cx| {
                    let typed = ok_form.read(cx).text(cx);
                    let went = main.update(cx, |main, cx| main.go_to_line(&typed, window, cx));
                    match went {
                        Ok(Err(message)) => {
                            ok_form.update(cx, |form, cx| form.refuse(message, cx));
                            false
                        }
                        // Gone to the line, or the window is gone.
                        Ok(Ok(())) | Err(_) => true,
                    }
                })
        });
        self.go_to_line = Some(id);
    }

    /// Goes to the line in `typed`, with the lines found by now, or tells
    /// why not.
    fn go_to_line(
        &mut self,
        typed: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<(), String> {
        self.update_log(window, cx);
        let Some(log) = &self.log else {
            return Ok(());
        };
        let line = go_to_line::parse(typed).ok_or(go_to_line::INVALID)?;
        if line > log.line_count {
            let indexing = log.indexing.is_some();
            return Err(go_to_line::past_the_end(log.line_count, indexing));
        }
        log.view
            .update(cx, |view, cx| view.go_to_line(line - 1, cx));
        Ok(())
    }

    /// Shows the file dialog, unless it is shown already.
    fn choose_file(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.choosing {
            return;
        }
        self.choosing = true;
        let chosen = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: None,
        });
        cx.spawn_in(window, async move |this, cx| {
            let chosen = chosen.await;
            let _ = this.update_in(cx, |this, window, cx| {
                this.choosing = false;
                let path = chosen
                    .ok()
                    .and_then(Result::ok)
                    .flatten()
                    .and_then(|paths| paths.into_iter().next());
                if let Some(path) = path {
                    this.open_file(path, window, cx);
                }
            });
        })
        .detach();
    }

    fn opened(
        &mut self,
        path: PathBuf,
        opened: Result<Indexing, OpenError>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let name = path.file_name().map_or_else(
            || path.display().to_string(),
            |name| name.to_string_lossy().into_owned(),
        );
        match opened {
            Ok(indexing) => {
                let shown = indexing.progress();
                let snapshot = indexing.snapshot();
                self.show(Rc::new(snapshot), &name, window, cx);
                if let Some(log) = &mut self.log {
                    log.right = status::indexing(shown).into();
                    log.indexing = Some(indexing);
                    log.shown = shown;
                }
            }
            Err(error) => {
                let title = format!("Cannot open {name}");
                alert(title, reason(&error), window, cx);
            }
        }
    }

    /// Shows `source` from its first line, in place of the log on screen.
    fn show(
        &mut self,
        source: Rc<dyn LineSource>,
        title: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let style = self.style.clone();
        let line_count = source.line_count();
        let view = cx.new(|cx| LogView::new(source, style, cx));
        // The line asked for was one of the log that goes.
        if let Some(id) = self.go_to_line.take() {
            window.close_dialog_by_id(id, cx);
        }
        view.focus_handle(cx).focus(window, cx);
        let copy_failed = cx.subscribe_in(&view, window, |_, _, error: &CopyError, window, cx| {
            let reason = match error {
                CopyError::TooLarge => "The selection is larger than 100 MB.",
                CopyError::Unreadable => "Some of the lines can no longer be read.",
            };
            alert("Cannot copy".into(), reason.into(), window, cx);
        });
        window.set_window_title(title);
        self.replaced.retain(|(view, _)| view.upgrade().is_some());
        if let Some(old) = self.log.take() {
            self.replaced.push((old.view.downgrade(), old.copy_failed));
        }
        self.log = Some(Log {
            view,
            line_count,
            right: SharedString::default(),
            indexing: None,
            shown: Progress {
                indexed: 0,
                total: 0,
            },
            copy_failed,
        });
        cx.notify();
    }

    /// Takes the lines indexed since the last frame, if there are more, and
    /// the outcome of indexing once it has ended.
    fn update_log(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(log) = &mut self.log else { return };
        let Some(indexing) = log.indexing.take() else {
            return;
        };
        let progress = indexing.progress();
        if indexing.is_finished() {
            // The lines found before a failed read stay.
            let found = indexing.snapshot();
            // Indexing has ended: `wait` returns at once.
            let (lines, right) = match indexing.wait() {
                Ok(complete) => (complete, status::size(progress.total)),
                Err(error) => (found, format!("Indexing failed: {error}")),
            };
            log.right = right.into();
            log.show(lines, progress, cx);
        } else {
            if progress != log.shown {
                log.right = status::indexing(progress).into();
                log.show(indexing.snapshot(), progress, cx);
            }
            log.indexing = Some(indexing);
            self.watch_next_frame(window, cx);
        }
    }

    /// Draws again at the next frame if indexing went on, and looks again at
    /// the frame after that otherwise.
    fn watch_next_frame(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.watching {
            return;
        }
        self.watching = true;
        let this = cx.weak_entity();
        window.on_next_frame(move |window, cx| {
            let _ = this.update(cx, |this, cx| {
                this.watching = false;
                let Some(log) = &this.log else { return };
                let Some(indexing) = &log.indexing else {
                    return;
                };
                if indexing.is_finished() || indexing.progress() != log.shown {
                    cx.notify();
                } else {
                    this.watch_next_frame(window, cx);
                }
            });
        });
    }

    fn status_texts(&self) -> (SharedString, SharedString) {
        match &self.log {
            Some(log) => (status::lines(log.line_count).into(), log.right.clone()),
            None => Default::default(),
        }
    }
}

impl Log {
    /// Shows the lines of `file` indexed up to `progress`.
    fn show(&mut self, file: FileLog, progress: Progress, cx: &mut App) {
        self.shown = progress;
        self.line_count = file.line_count();
        self.view
            .update(cx, |view, cx| view.set_source(Rc::new(file), cx));
    }
}

/// Shows a dialog of the app.
fn alert(title: String, text: String, window: &mut Window, cx: &mut App) {
    let title = SharedString::from(title);
    let text = SharedString::from(text);
    window.open_alert_dialog(cx, move |alert, _, _| {
        alert.title(title.clone()).description(text.clone())
    });
}

/// Why a file cannot be opened, as a sentence.
fn reason(error: &OpenError) -> String {
    match error {
        OpenError::NotAFile => "It is not a regular file.".into(),
        OpenError::Utf16 => "It is UTF-16, which skylog cannot read yet.".into(),
        OpenError::Io(error) => match error.kind() {
            io::ErrorKind::NotFound => "The file does not exist.".into(),
            io::ErrorKind::PermissionDenied => "You do not have permission to read it.".into(),
            _ => error.to_string(),
        },
    }
}

impl Focusable for MainView {
    fn focus_handle(&self, _: &gpui_kit::App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl Render for MainView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.update_log(window, cx);
        let (left, right) = self.status_texts();
        let content = match &self.log {
            Some(log) => div()
                .flex_1()
                .min_h_0()
                .child(log.view.clone())
                .into_any_element(),
            None => v_flex()
                .flex_1()
                .items_center()
                .justify_center()
                .gap_3()
                .child(Label::new("No file open"))
                .child(
                    Button::new(OPEN_BUTTON)
                        .label("Open…")
                        .on_click(cx.listener(|this, _, window, cx| this.choose_file(window, cx))),
                )
                .into_any_element(),
        };
        // With a log on screen, a click outside it must not take the keys
        // from it: only the window without a log takes the focus.
        let focus = self.log.is_none().then(|| self.focus_handle.clone());
        v_flex()
            .id("main")
            .when_some(focus, |main, focus| main.track_focus(&focus))
            .size_full()
            .bg(cx.theme().background)
            .on_action(cx.listener(|this, _: &Open, window, cx| this.choose_file(window, cx)))
            .on_action(cx.listener(|this, _: &GoToLine, window, cx| this.ask_for_line(window, cx)))
            .child(content)
            .child(
                StatusBar::new()
                    .left(div().id(STATUS_LEFT).child(Label::new(left)))
                    .right(div().id(STATUS_RIGHT).child(Label::new(right))),
            )
    }
}

/// The fonts and colors of the log, from the theme.
fn log_style(cx: &App) -> LogStyle {
    let theme = cx.theme();
    LogStyle {
        font: font(theme.mono_font_family.clone()),
        font_size: px(12.),
        line_height: px(18.),
        background: theme.background,
        text: theme.foreground,
        line_number: theme.muted_foreground,
        thumb: theme.muted_foreground.opacity(0.5),
        selection: theme.selection,
    }
}
