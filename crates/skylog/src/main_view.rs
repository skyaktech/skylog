//! What is in the window: the filter bar and the log, or an offer to open
//! one, and the status bar. Opens files in the background and explains why
//! one cannot be opened. Scans the log for the chips of the bar, and shows
//! the lines that pass them: split, in a pane below the whole log, or in
//! place of it. Searches the log for the text of the find bar, and goes to
//! what was found.

use std::{
    cell::Cell,
    collections::{HashMap, HashSet},
    io, mem,
    ops::Range,
    path::PathBuf,
    rc::Rc,
    sync::Arc,
    time::{Duration, Instant},
};

use gpui_kit::{
    AnyElement, App, AppContext as _, Context, Entity, FocusHandle, Focusable, Hsla, IntoElement,
    PathPromptOptions, Pixels, Render, SharedString, Subscription, Task, TestSupportExt as _,
    WeakEntity, Window,
    component::{
        ActiveTheme as _, Theme, WindowExt as _,
        button::{Button, ButtonVariants as _},
        dialog::{Confirm, DialogClose, DialogFooter, DialogId},
        label::Label,
        resizable::{ResizableState, resizable_panel, v_resizable},
        status_bar::StatusBar,
        v_flex,
    },
    div, font, hsla,
    prelude::*,
    px,
};
use skylog_core::{
    file::{FileLog, Indexing, OpenError, Progress},
    filter::{Filtered, Matches, Pattern, Role, Scan, ScanError, combine, combine_after},
    scroll::{ColumnPosition, ScrollPosition, Viewport},
    search::{Direction, Hit, Search},
    selection::{self, CopyError, TextPosition},
    source::{LineSource, SyntheticLog},
};

use crate::{
    app::{
        self, AddFilter, FilterInPlace, Find, FindNext, FindPrevious, FocusLogPane,
        FocusMatchesPane, GoToLine, Open, ScanItem, StopFiltering,
    },
    filter_bar::{BarEvent, Chip, ChipStatus, FilterBar, Switched},
    find_bar::{FindBar, FindEvent},
    go_to_line::{self, Form},
    log_view::{Highlight, Hits, LogStyle, LogView, Place, Pressed, Selecting, Strips},
    status,
};

/// The button that shows the file dialog while no file is open.
pub const OPEN_BUTTON: &str = "open-file";
/// The element around the left text of the status bar.
pub const STATUS_LEFT: &str = "status-left";
/// The element around the right text of the status bar.
pub const STATUS_RIGHT: &str = "status-right";
/// The element around the upper pane, or the only pane. Always there with a
/// log.
pub const LOG_PANE: &str = "log-pane";
/// The element around the lower pane.
pub const MATCHES_PANE: &str = "matches-pane";
/// The two panes, one above the other.
const PANES: &str = "panes";

const TITLE: &str = "skylog";
/// Shown when no line passes the chips.
const NO_MATCH: &str = "No matching lines";
/// The opacity of what a chip colors in the log.
const MATCH_OPACITY: f32 = 0.35;
/// How far above the line between the panes the border is caught. The upper
/// pane ends above that, so that its scrollbar is not covered.
const BORDER_REACH: Pixels = px(4.);

/// The most bytes of selected text that Cmd-F puts in the find field.
const FIND_LIMIT: usize = 1_000;
/// How long a search runs before the find bar tells how far it is.
const SEARCH_SHOWN_AFTER: Duration = Duration::from_millis(200);
/// Notices of the find bar.
const FROM_START: &str = "Continued from the start";
const FROM_END: &str = "Continued from the end";
const NOT_FOUND: &str = "Not found";
const NOT_FOUND_SO_FAR: &str = "Not found so far";
const UNREADABLE: &str = "Some lines can no longer be read";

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
    bar: Entity<FilterBar>,
    /// Tells each log apart from the one before.
    logs: u64,
    /// Whether the lines that pass are shown in place of the whole log, not
    /// in a pane below it.
    in_place: bool,
    /// Where the border between the panes is. It stays while the window is
    /// open.
    panes: Entity<ResizableState>,
    /// The pane that had the keys last.
    last_pane: Pane,
    /// Whether a log was shown that has yet to get the keys: at the next
    /// frame, or once the dialog that has them closed.
    keys_due: bool,
    /// Before the last click that switched a chip.
    before: Option<Before>,
    /// What the menus show: `Filter in Place` checked, and the item that
    /// stops and continues scans.
    menus: (bool, ScanItem),
    find_bar: Entity<FindBar>,
    /// Whether the find bar is shown.
    finding: bool,
    searching: Option<Searching>,
    /// Where a changed text is searched from.
    origin: Option<Origin>,
    /// Follows the light or dark appearance of the window, and the theme,
    /// and the two bars.
    _subscriptions: [Subscription; 4],
}

/// One of the two panes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Pane {
    /// The upper pane, or the only one.
    Log,
    /// The lower pane, with the lines that pass.
    Matches,
}

/// A search that runs.
struct Searching {
    /// Dropping it stops the work.
    search: Search,
    pane: Pane,
    /// The place it started from, in the whole log.
    place: Range<TextPosition>,
    direction: Direction,
    /// If it is among shown lines: the chips that were on, and those of the
    /// lines shown.
    chips: Option<(Key, Key)>,
    /// The lines of the log when it started.
    lines: u64,
    /// Whether it does not cover all lines there will be, as the log or a
    /// chip had not come to its end.
    partial: bool,
    started: Instant,
    /// Whether the panes have the size they have with the find bar.
    laid_out: bool,
}

/// Where the search for a changed text starts, until the user goes
/// elsewhere.
struct Origin {
    pane: Pane,
    /// In the whole log.
    at: TextPosition,
    /// `Origin::seen` of the pane when a search last looked at it or moved
    /// it.
    seen: (u64, ColumnPosition),
}

impl Origin {
    /// Changes when the user scrolls or selects in the pane.
    fn seen(view: &LogView) -> (u64, ColumnPosition) {
        (view.moves(), view.column_position())
    }
}

/// The chips that are on: the version and the role of each, sorted by
/// version.
type Key = Vec<(u64, Role)>;

/// The log on screen.
struct Log {
    id: u64,
    view: Entity<LogView>,
    /// All its lines found so far.
    base: Base,
    line_count: u64,
    /// The right text of the status bar.
    right: SharedString,
    /// While the file is being indexed.
    indexing: Option<Indexing>,
    /// The progress the log on screen was taken at.
    shown: Progress,
    /// Shows why copying failed.
    copy_failed: Subscription,
    /// Follows presses on lines.
    _pressed: Subscription,
    /// The pane below, once it was on screen.
    lower: Option<Lower>,
    /// The scan of each chip that was on while it was shown, by version.
    scans: HashMap<u64, ChipScan>,
    key: Key,
    /// The lines on screen.
    applied: Applied,
    /// The lines on screen before other chips were on, for when those are on
    /// again.
    previous: Applied,
    combining: Option<Combining>,
    fixed: Option<Fixed>,
    /// What the chips that are on color in the panes, and the version and
    /// color of each.
    highlights: (Vec<(u64, Hsla)>, Vec<Highlight>),
    /// What the find bar colors in the panes.
    hits: Option<Hits>,
}

/// The pane below the whole log, with the lines that pass. Kept while it is
/// not on screen, so that it can come back as it was.
struct Lower {
    view: Entity<LogView>,
    /// The lines it shows.
    matches: Matches,
    fixed: Option<Fixed>,
    /// Whether it is on screen.
    shown: bool,
    /// While it is not on screen: where it comes back.
    gone: Option<Gone>,
    /// Shows why copying failed.
    copy_failed: Subscription,
    _pressed: Subscription,
}

/// How a pane that went comes back as if it had been on screen all the
/// time, unless the upper pane moved since.
struct Gone {
    fixed: Fixed,
    /// `LogView::moves` of the upper pane when it went.
    upper_moves: u64,
}

/// The lines of a log, without filters.
#[derive(Clone)]
enum Base {
    Generated(SyntheticLog),
    File(FileLog),
}

impl Base {
    fn source(&self) -> Rc<dyn LineSource> {
        match self {
            Self::Generated(log) => Rc::new(*log),
            Self::File(log) => Rc::new(log.clone()),
        }
    }

    fn line_count(&self) -> u64 {
        match self {
            Self::Generated(log) => log.line_count(),
            Self::File(log) => log.line_count(),
        }
    }

    /// Scans the lines that `earlier` does not cover.
    fn scan(&self, pattern: &Pattern, earlier: &Matches) -> Scan {
        match self {
            Self::Generated(log) => Scan::lines_after(Arc::new(*log), pattern, earlier),
            Self::File(log) => Scan::file_after(log, pattern, earlier),
        }
    }

    /// Searches the lines there are now, or those `among` them.
    fn search(
        &self,
        pattern: &Pattern,
        from: TextPosition,
        direction: Direction,
        among: Option<&Matches>,
    ) -> Search {
        match self {
            Self::Generated(log) => Search::lines(Arc::new(*log), pattern, from, direction, among),
            Self::File(log) => Search::file(log, pattern, from, direction, among),
        }
    }

    /// How much of the log the first `scanned` lines are: lines of all
    /// lines, or for a file bytes of its size.
    fn part(&self, scanned: u64) -> (u64, u64) {
        match self {
            Self::Generated(log) => (scanned, log.line_count()),
            Self::File(log) => (log.position_before(scanned), log.file_len()),
        }
    }
}

/// What one chip found in the log on screen.
struct ChipScan {
    pattern: Pattern,
    /// `Chip::changes` when it was last looked at.
    changes: u64,
    /// While it runs.
    scan: Option<Scan>,
    matches: Matches,
    /// A line could no longer be read.
    failed: bool,
    /// Stopped by `Stop Filtering`, until `Continue Filtering`.
    stopped: bool,
}

/// What each chip that is on has looked at: version, lines looked at and
/// lines found, and the lines of the log.
#[derive(Clone, Debug, Default, PartialEq)]
struct Stamp {
    lines: u64,
    sets: Vec<(u64, u64, u64)>,
}

/// The lines shown: of these chips, as far as `stamp` tells. `None` for all
/// lines.
#[derive(Default)]
struct Applied {
    key: Key,
    stamp: Stamp,
    matches: Option<Matches>,
}

/// Combining the matches of the chips in the background.
struct Combining {
    key: Key,
    stamp: Stamp,
    _task: Task<()>,
}

/// The line that keeps its height on screen when the chips change, with the
/// selection that goes along. Lines are counted in the whole log.
#[derive(Clone)]
struct Fixed {
    line: u64,
    height: f32,
    /// A selection within one line, or the place of a click that selected
    /// nothing, until it is known whether the line is shown.
    selection: Option<Selecting>,
    /// `LogView::moves` when it was last put on screen. Once the log moved
    /// otherwise, the line is fixed no longer.
    moves: u64,
}

/// The panes as they were before a click switched a chip, for a second click
/// that switches it back.
struct Before {
    /// Which click it was: `Switched::click`.
    click: u64,
    /// `Log::id`
    log: u64,
    /// The chips of the lines shown: `Applied::key`.
    key: Key,
    last_pane: Pane,
    upper: PaneBefore,
    /// If it was on screen.
    lower: Option<PaneBefore>,
}

struct PaneBefore {
    place: Place,
    fixed: Option<Fixed>,
}

impl MainView {
    /// A window without a file. It takes the keys.
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let focus_handle = cx.focus_handle();
        focus_handle.focus(window, cx);
        window.set_window_title(TITLE);
        let bar = cx.new(|cx| FilterBar::new(window, cx));
        let find_bar = cx.new(|cx| FindBar::new(window, cx));
        let subscriptions = [
            window.observe_window_appearance(|window, cx| {
                Theme::sync_system_appearance(Some(window), cx);
            }),
            cx.observe_global_in::<Theme>(window, |this, _, cx| this.restyle(cx)),
            cx.subscribe_in(&bar, window, |this, _, event, window, cx| match event {
                BarEvent::Changed => cx.notify(),
                BarEvent::Done => this.focus_last_pane(window, cx),
            }),
            cx.subscribe_in(
                &find_bar,
                window,
                |this, _, event, window, cx| match event {
                    FindEvent::Changed => this.search_changed(window, cx),
                    FindEvent::Go(direction) => this.search_on(*direction, window, cx),
                    FindEvent::Close => this.close_find(window, cx),
                },
            ),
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
            bar,
            logs: 0,
            in_place: false,
            panes: cx.new(|_| ResizableState::default()),
            last_pane: Pane::Log,
            keys_due: false,
            before: None,
            menus: (false, ScanItem::Grey),
            find_bar,
            finding: false,
            searching: None,
            origin: None,
            _subscriptions: subscriptions,
        }
    }

    /// The upper pane, or the only pane. `None` while no file is open.
    pub fn log_view(&self) -> Option<&Entity<LogView>> {
        self.log.as_ref().map(|log| &log.view)
    }

    /// The lower pane. `None` unless the window is split and a chip is on.
    pub fn matches_view(&self) -> Option<&Entity<LogView>> {
        self.log.as_ref()?.shown_lower().map(|lower| &lower.view)
    }

    /// Whether the lines that pass are shown in place of the whole log.
    pub fn is_in_place(&self) -> bool {
        self.in_place
    }

    /// Switches between split and in place, unless a dialog is shown.
    fn switch_mode(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        // A dialog that has the keys gets the action first, and it does not
        // come here. This is for a dialog that is open while something else
        // has the keys.
        if window.has_active_dialog(cx) {
            return;
        }
        self.in_place = !self.in_place;
        self.sync_menus(cx);
        self.before = None;
        if self.searching.is_some() {
            self.stop_search(cx);
        }
        let Some(log) = &mut self.log else { return };
        // Without chips both modes show the same.
        if !log.key.is_empty() {
            if self.in_place {
                self.hide_lower(window, cx);
            }
            if let Some(log) = &mut self.log {
                log.push_upper(true, self.in_place, cx);
            }
        }
        // After a switch, the lower pane comes where the upper pane is.
        if let Some(lower) = self.log.as_mut().and_then(|log| log.lower.as_mut()) {
            lower.gone = None;
        }
        self.sync_lower(window, cx);
        cx.notify();
    }

    /// Shows the lower pane, or hides it, as the mode and the chips ask.
    fn sync_lower(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(log) = &self.log else { return };
        let wanted = !self.in_place && !log.key.is_empty();
        let shown = log.shown_lower().is_some();
        if wanted && !shown {
            self.bring_lower(window, cx);
        } else if !wanted && shown {
            self.hide_lower(window, cx);
        }
    }

    /// Puts the lower pane on screen: as it was if it went for the chips
    /// only, else at the first line that passes at or after the fixed line
    /// of the upper pane.
    fn bring_lower(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(log) = &mut self.log else { return };
        let upper = log.view.read(cx);
        let anchor = Fixed::of(upper).line;
        let upper_moves = upper.moves();
        if log.lower.is_none() {
            let style = self.style.clone();
            let highlights = log.highlights.1.clone();
            let hits = log.hits.clone();
            let view = cx.new(|cx| {
                let mut view = LogView::new(Rc::new(SyntheticLog::new(0)), style, cx);
                view.set_highlights(highlights, cx);
                view.set_hits(hits, cx);
                view
            });
            let copy_failed = subscribe_copy_failed(&view, window, cx);
            let pressed = follow_pane(Pane::Matches, &view, cx);
            log.lower = Some(Lower {
                view,
                matches: Matches::new([], 0),
                fixed: None,
                shown: false,
                gone: None,
                copy_failed,
                _pressed: pressed,
            });
        }
        let Some(lower) = &mut log.lower else { return };
        let moves = lower.view.read(cx).moves();
        let back = lower
            .gone
            .take()
            .filter(|gone| gone.upper_moves == upper_moves);
        lower.fixed = Some(match back {
            Some(gone) => Fixed {
                moves,
                ..gone.fixed
            },
            None => {
                lower.view.update(cx, |view, cx| {
                    view.scroll_to_column(ColumnPosition::default(), cx);
                });
                Fixed {
                    line: anchor,
                    height: 0.,
                    selection: None,
                    moves,
                }
            }
        });
        lower.shown = true;
        log.push_lower(false, cx);
        cx.notify();
    }

    /// Takes the lower pane off screen, and gives its keys to the upper pane.
    fn hide_lower(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(log) = &mut self.log else { return };
        let upper_moves = log.view.read(cx).moves();
        let Some(lower) = log.lower.as_mut().filter(|lower| lower.shown) else {
            return;
        };
        let view = lower.view.read(cx);
        let fixed = lower
            .fixed
            .take()
            .filter(|fixed| fixed.moves == view.moves())
            .unwrap_or_else(|| Fixed::of(view));
        let focused = view.focus_handle(cx).is_focused(window);
        lower.gone = Some(Gone { fixed, upper_moves });
        lower.shown = false;
        lower.matches = Matches::new([], 0);
        // It lets go of its lines. Copying holds them as long as it needs.
        lower.view.update(cx, |view, cx| {
            view.set_source(Rc::new(SyntheticLog::new(0)), cx);
        });
        log.push_strips(cx);
        if focused {
            log.view.focus_handle(cx).focus(window, cx);
        }
        cx.notify();
    }

    /// A press on `line` of `pane` shows the line in the other pane, while
    /// split.
    fn pressed(&mut self, pane: Pane, line: u64, cx: &mut Context<Self>) {
        let Some(log) = &self.log else { return };
        let Some(lower) = log.shown_lower() else {
            return;
        };
        match pane {
            Pane::Log => lower.follow(line, cx),
            Pane::Matches => {
                if let Some(number) = lower.matches.nth(line) {
                    log.view.update(cx, |view, cx| view.go_to_line(number, cx));
                }
            }
        }
    }

    /// Gives the keys to the pane that had them last, or to the upper pane
    /// if that one is gone.
    fn focus_last_pane(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.focus_pane(self.search_pane(), window, cx);
    }

    /// The pane that had the keys last, or the upper pane if that one is
    /// gone. It is the one that is searched.
    fn search_pane(&self) -> Pane {
        match self.log.as_ref().and_then(Log::shown_lower) {
            Some(_) => self.last_pane,
            None => Pane::Log,
        }
    }

    /// Gives the keys to a log that was just shown, once no dialog has them.
    /// A dialog that has faded gives them back to what had them before it,
    /// which may be off screen by now: a log shown earlier, or the window
    /// without a log.
    fn take_due_keys(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.log.is_none() || window.has_active_dialog(cx) {
            return;
        }
        let off_screen = self.focus_handle.is_focused(window)
            || self
                .replaced
                .iter()
                .filter_map(|(view, _)| view.upgrade())
                .any(|view| view.focus_handle(cx).is_focused(window));
        if mem::take(&mut self.keys_due) || off_screen {
            self.focus_last_pane(window, cx);
        }
    }

    /// Remembers which pane has the keys, before something else takes them.
    fn note_focus(&mut self, window: &Window, cx: &App) {
        let Some(log) = &self.log else { return };
        if log.view.focus_handle(cx).is_focused(window) {
            self.last_pane = Pane::Log;
        } else if log
            .shown_lower()
            .is_some_and(|lower| lower.view.focus_handle(cx).is_focused(window))
        {
            self.last_pane = Pane::Matches;
        }
    }

    /// Gives the keys to `pane`, if it is on screen.
    fn focus_pane(&mut self, pane: Pane, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(view) = self.log.as_ref().and_then(|log| log.pane(pane)) {
            view.focus_handle(cx).focus(window, cx);
        }
    }

    /// The color of chip `n`.
    pub fn chip_color(&self, n: usize, cx: &App) -> Option<Hsla> {
        self.bar.read(cx).chip_color(n)
    }

    /// Shows a generated log of `lines` lines.
    pub fn show_generated(&mut self, lines: u64, window: &mut Window, cx: &mut Context<Self>) {
        let title = format!("{TITLE}: {lines} generated lines");
        let base = Base::Generated(SyntheticLog::new(lines));
        self.show(base, &title, window, cx);
    }

    /// Gives the keys to the field of the filter bar, if a log is on screen
    /// and no dialog is shown.
    fn add_filter(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.log.is_none() || window.has_active_dialog(cx) {
            return;
        }
        self.note_focus(window, cx);
        self.bar.update(cx, |bar, cx| bar.focus_field(window, cx));
    }

    /// The color of the hits in the log, as it is in `Highlighted::color`.
    pub fn find_color(&self, cx: &App) -> Hsla {
        if cx.theme().is_dark() {
            hsla(80. / 360., 1., 0.22, 1.)
        } else {
            hsla(75. / 360., 1., 0.5, 1.)
        }
    }

    /// The color of the current hit.
    pub fn current_hit_color(&self, cx: &App) -> Hsla {
        if cx.theme().is_dark() {
            hsla(18. / 360., 1., 0.4, 1.)
        } else {
            hsla(28. / 360., 1., 0.52, 1.)
        }
    }

    /// Shows the find bar and gives the keys to its field, with the selected
    /// text in it if it can be. Nothing without a log, or while a dialog is
    /// shown.
    fn open_find(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.log.is_none() || window.has_active_dialog(cx) {
            return;
        }
        self.note_focus(window, cx);
        let selected = self.selected_text(cx);
        let changed = self.find_bar.update(cx, |bar, cx| {
            let changed = selected.is_some_and(|text| bar.fill(text, window, cx));
            bar.focus_field(window, cx);
            changed
        });
        // Nothing is searched: opening the bar moves nothing.
        if changed {
            self.stop_search(cx);
        }
        self.finding = true;
        cx.notify();
    }

    /// The text that Cmd-F puts in the field: characters or words selected
    /// within one line of the search pane, other than the current hit.
    fn selected_text(&self, cx: &App) -> Option<String> {
        let view = self.log.as_ref()?.pane(self.search_pane())?.read(cx);
        let range = view.selection()?;
        let selecting = view.selecting()?;
        // No character takes more columns than bytes, but for a tab.
        let columns = range.end.column.saturating_sub(range.start.column);
        if selecting.is_of_lines()
            || selecting.is_hit()
            || selecting.line().is_none()
            || columns > FIND_LIMIT as u64
        {
            return None;
        }
        let text = selection::text(view.source().as_ref(), range, FIND_LIMIT).ok()?;
        (!text.is_empty() && !text.contains(char::is_control)).then_some(text)
    }

    /// Cmd-G and Cmd-Shift-G: to the next hit or the previous one, with the
    /// bar shown and the keys where they are. Without a text as Cmd-F.
    fn find_next(&mut self, direction: Direction, window: &mut Window, cx: &mut Context<Self>) {
        if self.log.is_none() || window.has_active_dialog(cx) {
            return;
        }
        if self.find_bar.read(cx).is_empty() {
            self.open_find(window, cx);
            return;
        }
        self.search_on(direction, window, cx);
        self.finding = true;
        cx.notify();
    }

    /// Hides the find bar. Its keys go to the search pane.
    fn close_find(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.stop_search(cx);
        self.origin = None;
        self.finding = false;
        if FindBar::has_keys(window) {
            self.focus_last_pane(window, cx);
        }
        cx.notify();
    }

    /// Stops the search that runs, if any. No notice is left.
    fn stop_search(&mut self, cx: &mut Context<Self>) {
        self.searching = None;
        self.find_bar.update(cx, |bar, cx| bar.set_notice("", cx));
    }

    /// Searches for a changed text, from where the first of these changes
    /// was made. The notice stays until the search tells its own.
    fn search_changed(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        cx.notify();
        self.note_focus(window, cx);
        let pane = self.search_pane();
        let Some(view) = self.log.as_ref().and_then(|log| log.pane(pane)) else {
            return;
        };
        let view = view.read(cx);
        let seen = Origin::seen(view);
        let at = match &self.origin {
            Some(origin) if origin.pane == pane && origin.seen == seen => origin.at,
            _ => in_whole_log(view).start,
        };
        self.origin = Some(Origin { pane, at, seen });
        if self.find_bar.read(cx).pattern().is_some() {
            self.search(pane, at..at, Direction::Forward, window, cx);
        } else {
            self.stop_search(cx);
        }
    }

    /// Goes to the next hit or the previous one. While a search runs, only
    /// the other direction does something, from the place of that search.
    fn search_on(&mut self, direction: Direction, window: &mut Window, cx: &mut Context<Self>) {
        if self.find_bar.read(cx).pattern().is_none() {
            return;
        }
        self.note_focus(window, cx);
        let (pane, place) = match &self.searching {
            Some(running) if running.direction == direction => return,
            Some(running) => (running.pane, running.place.clone()),
            None => {
                let pane = self.search_pane();
                let Some(view) = self.log.as_ref().and_then(|log| log.pane(pane)) else {
                    return;
                };
                (pane, in_whole_log(view.read(cx)))
            }
        };
        self.origin = None;
        self.search(pane, place, direction, window, cx);
    }

    /// Searches the lines of `pane`, in place of the search that runs.
    fn search(
        &mut self,
        pane: Pane,
        place: Range<TextPosition>,
        direction: Direction,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let (Some(log), Some((pattern, _))) = (&self.log, self.find_bar.read(cx).pattern()) else {
            return;
        };
        let among = log.shown_matches(pane, self.in_place);
        let from = match direction {
            Direction::Forward => place.end,
            Direction::Backward => place.start,
        };
        let lines = log.base.line_count();
        let is_filtered = pane == Pane::Matches || self.in_place;
        self.searching = Some(Searching {
            search: log.base.search(pattern, from, direction, among),
            pane,
            place,
            direction,
            chips: is_filtered.then(|| (log.key.clone(), log.applied.key.clone())),
            lines,
            partial: log.indexing.is_some() || among.is_some_and(|set| set.scanned() < lines),
            started: cx.background_executor().now(),
            laid_out: self.finding,
        });
        self.watch_next_frame(window, cx);
    }

    /// Stops a search among shown lines once other chips are on.
    fn stop_outdated_search(&mut self, cx: &mut Context<Self>) {
        let (Some(log), Some(running)) = (&self.log, &self.searching) else {
            return;
        };
        let outdated = running.chips.as_ref().is_some_and(|(on, shown)| {
            *on != key_of(self.bar.read(cx).chips()) || *shown != log.applied.key
        });
        if outdated {
            self.stop_search(cx);
        }
    }

    /// Looks at the search that runs: takes its outcome, or tells how far it
    /// is. Gives whether something changed on screen, and `None` if no
    /// search runs. Only between two frames, so that the panes have their
    /// size.
    fn follow_search(&mut self, cx: &mut Context<Self>) -> Option<bool> {
        self.searching.as_ref()?;
        self.stop_outdated_search(cx);
        let Some(running) = &self.searching else {
            return Some(true);
        };
        if !running.laid_out {
            return Some(false);
        }
        let Some(result) = running.search.result() else {
            let now = cx.background_executor().now();
            if now.duration_since(running.started) >= SEARCH_SHOWN_AFTER {
                let notice = status::searching(running.search.searched(), running.lines);
                self.find_bar
                    .update(cx, |bar, cx| bar.set_notice(notice, cx));
            }
            return Some(false);
        };
        let running = self.searching.take()?;
        let notice = match result {
            Ok(Some(hit)) => {
                self.go_to_hit(running.pane, &hit, cx);
                match running.direction {
                    _ if !hit.wrapped => "",
                    Direction::Forward => FROM_START,
                    Direction::Backward => FROM_END,
                }
            }
            Ok(None) if running.partial => NOT_FOUND_SO_FAR,
            Ok(None) => NOT_FOUND,
            Err(ScanError::Unreadable) => UNREADABLE,
            Err(ScanError::Cancelled) => "",
        };
        self.find_bar
            .update(cx, |bar, cx| bar.set_notice(notice, cx));
        Some(true)
    }

    /// Selects `hit` in `pane`, and shows its line in the other pane.
    fn go_to_hit(&mut self, pane: Pane, hit: &Hit, cx: &mut Context<Self>) {
        let Some(log) = &self.log else { return };
        let Some(view) = log.pane(pane).cloned() else {
            return;
        };
        let line = match log.shown_matches(pane, self.in_place) {
            None => hit.line,
            Some(matches) if matches.contains(hit.line) => matches.rank(hit.line),
            Some(_) => return,
        };
        // The user may have gone elsewhere while it was searched.
        let mut origin = self
            .origin
            .take()
            .filter(|origin| origin.pane == pane && origin.seen == Origin::seen(view.read(cx)));
        view.update(cx, |view, cx| view.go_to_hit(line, hit.columns.clone(), cx));
        if let Some(origin) = &mut origin {
            origin.seen = Origin::seen(view.read(cx));
        }
        self.origin = origin;
        self.pressed(pane, line, cx);
    }

    /// Colors the hits in every pane while the find bar is shown.
    fn color_hits(&mut self, cx: &mut Context<Self>) {
        let (color, current_color) = (self.find_color(cx), self.current_hit_color(cx));
        let bar = self.find_bar.read(cx);
        let found = bar.pattern().filter(|_| self.finding);
        let Some(log) = &mut self.log else { return };
        let key = |hits: &Hits| (hits.version, hits.color, hits.current_color);
        let wanted = found.map(|(_, version)| (version, color, current_color));
        if log.hits.as_ref().map(key) == wanted {
            return;
        }
        log.hits = found.map(|(pattern, version)| Hits {
            pattern: pattern.clone(),
            version,
            color,
            current_color,
        });
        for view in log.views() {
            let hits = log.hits.clone();
            view.update(cx, |view, cx| view.set_hits(hits, cx));
        }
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
            for view in log.views() {
                let style = self.style.clone();
                view.update(cx, |view, cx| view.set_style(style, cx));
            }
            log.push_strips(cx);
        }
        cx.notify();
    }

    /// Asks for a line to go to, if a log is on screen and no dialog is
    /// shown.
    fn ask_for_line(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.log.is_none() || window.has_active_dialog(cx) {
            return;
        }
        self.note_focus(window, cx);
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
                    let went = main.update(cx, |main, cx| main.go_to_line(&typed, cx));
                    match went {
                        Ok(Err(message)) => {
                            ok_form.update(cx, |form, cx| form.refuse(message, cx));
                            false
                        }
                        // Gone to the line, or the window is gone.
                        Ok(Ok(())) | Err(_) => {
                            // At once, not after the dialog has faded.
                            let _ = main.update(cx, |main, cx| main.focus_last_pane(window, cx));
                            true
                        }
                    }
                })
        });
        self.go_to_line = Some(id);
    }

    /// Goes to the line in `typed`, with the lines found by now, or tells
    /// why not.
    fn go_to_line(&mut self, typed: &str, cx: &mut Context<Self>) -> Result<(), String> {
        self.update_log(cx);
        let chips = self.bar.read(cx).chips().to_vec();
        let Some(log) = &mut self.log else {
            return Ok(());
        };
        log.follow_chips(&chips);
        let line = go_to_line::parse(typed).ok_or(go_to_line::INVALID)?;
        if line > log.line_count {
            let indexing = log.indexing.is_some();
            return Err(go_to_line::past_the_end(log.line_count, indexing));
        }
        let index = line - 1;
        if !self.in_place {
            log.view.update(cx, |view, cx| view.go_to_line(index, cx));
            if let Some(lower) = log.shown_lower() {
                lower.follow(index, cx);
            }
            return Ok(());
        }
        // Not by the lines of the chips that were on before.
        log.show_all_without_chips(self.in_place, cx);
        if log.applied.key != log.key {
            return Err(go_to_line::not_filtered(line));
        }
        let shown = match &log.applied.matches {
            None => index,
            Some(matches) if matches.contains(index) => matches.rank(index),
            Some(matches) if index < matches.scanned() => return Err(go_to_line::hidden(line)),
            Some(_) if log.failed_before(index) => return Err(go_to_line::could_not_filter(line)),
            Some(_) => return Err(go_to_line::not_filtered(line)),
        };
        log.view.update(cx, |view, cx| view.go_to_line(shown, cx));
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
                self.show(Base::File(snapshot), &name, window, cx);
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

    /// Shows `base` from its first line, in place of the log on screen.
    fn show(&mut self, base: Base, title: &str, window: &mut Window, cx: &mut Context<Self>) {
        let style = self.style.clone();
        let line_count = base.line_count();
        let source = base.source();
        let view = cx.new(|cx| LogView::new(source, style, cx));
        // The line asked for was one of the log that goes.
        if let Some(id) = self.go_to_line.take() {
            window.close_dialog_by_id(id, cx);
        }
        self.last_pane = Pane::Log;
        self.stop_search(cx);
        self.origin = None;
        // With the next frame, unless a dialog that tells of an error has
        // them.
        self.keys_due = true;
        let copy_failed = subscribe_copy_failed(&view, window, cx);
        let pressed = follow_pane(Pane::Log, &view, cx);
        window.set_window_title(title);
        self.replaced.retain(|(view, _)| view.upgrade().is_some());
        if let Some(old) = self.log.take() {
            self.replaced.push((old.view.downgrade(), old.copy_failed));
            if let Some(lower) = old.lower {
                self.replaced
                    .push((lower.view.downgrade(), lower.copy_failed));
            }
        }
        self.logs += 1;
        self.log = Some(Log {
            id: self.logs,
            view,
            base,
            line_count,
            right: SharedString::default(),
            indexing: None,
            shown: Progress {
                indexed: 0,
                total: 0,
            },
            copy_failed,
            _pressed: pressed,
            lower: None,
            scans: HashMap::new(),
            key: Vec::new(),
            applied: Applied::default(),
            previous: Applied::default(),
            combining: None,
            fixed: None,
            highlights: Default::default(),
            hits: None,
        });
        if let Some(log) = &self.log {
            log.push_strips(cx);
        }
        cx.notify();
    }

    /// Takes the lines indexed since the last frame, if there are more, and
    /// the outcome of indexing once it has ended.
    fn update_log(&mut self, cx: &mut Context<Self>) {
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
            log.show(lines, progress, self.in_place, cx);
        } else {
            if progress != log.shown {
                log.right = status::indexing(progress).into();
                log.show(indexing.snapshot(), progress, self.in_place, cx);
            }
            log.indexing = Some(indexing);
        }
    }

    /// Scans the log for the chips that are on, and shows what they found
    /// so far.
    fn update_filters(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let bar = self.bar.read(cx);
        let (chips, switched) = (bar.chips().to_vec(), bar.switched());
        let undone = self.follow_clicks(switched, cx);
        let Some(log) = &mut self.log else { return };
        log.follow_chips(&chips);
        log.show_previous(self.in_place, cx);
        let bar = self.bar.read(cx);
        let colors: Vec<Option<Hsla>> = (0..chips.len()).map(|n| bar.chip_color(n)).collect();
        log.highlight(&chips, &colors, cx);
        self.color_hits(cx);
        self.sync_lower(window, cx);
        let Some(log) = &mut self.log else { return };
        log.advance_scans();
        let counts = log.counts(&chips);
        self.bar.update(cx, |bar, _| bar.set_counts(counts));
        self.combine(cx);
        if let Some(before) = undone {
            self.put_back(before, cx);
        }
        self.stop_outdated_search(cx);
    }

    /// Remembers the panes when a click switched a chip, before the lines
    /// change. Returns them once a second click has switched it back.
    fn follow_clicks(&mut self, switched: Option<Switched>, cx: &App) -> Option<Before> {
        let switched = switched?;
        let known = self
            .before
            .as_ref()
            .is_some_and(|before| before.click == switched.click);
        if switched.undone {
            return self.before.take().filter(|_| known);
        }
        if let Some(log) = self.log.as_ref().filter(|_| !known) {
            let pane = |view: &Entity<LogView>, fixed: &Option<Fixed>| PaneBefore {
                place: view.read(cx).place(),
                fixed: fixed.clone(),
            };
            self.before = Some(Before {
                click: switched.click,
                log: log.id,
                key: log.applied.key.clone(),
                last_pane: self.last_pane,
                upper: pane(&log.view, &log.fixed),
                lower: log
                    .shown_lower()
                    .map(|lower| pane(&lower.view, &lower.fixed)),
            });
        }
        None
    }

    /// Puts the panes back as they were `before` a click, with the
    /// selections, if they show the same lines again and did not move
    /// otherwise.
    fn put_back(&mut self, before: Before, cx: &mut Context<Self>) {
        let Some(log) = self.log.as_mut().filter(|log| log.id == before.log) else {
            return;
        };
        self.last_pane = before.last_pane;
        if log.applied.key != before.key {
            return;
        }
        let mut put_back = |view: &Entity<LogView>, fixed: &mut Option<Fixed>, pane: PaneBefore| {
            if view.update(cx, |view, cx| view.put_back(pane.place, cx)) {
                *fixed = pane.fixed;
            }
        };
        put_back(&log.view, &mut log.fixed, before.upper);
        if let (Some(lower), Some(pane)) =
            (log.lower.as_mut().filter(|lower| lower.shown), before.lower)
        {
            put_back(&lower.view, &mut lower.fixed, pane);
        }
    }

    /// Shows what the chips that are on found, once it is combined in the
    /// background.
    fn combine(&mut self, cx: &mut Context<Self>) {
        let Some(log) = &mut self.log else { return };
        let stamp = log.stamp();
        if log.key.is_empty() {
            log.show_all_without_chips(self.in_place, cx);
            return;
        }
        if log.applied.key == log.key && log.applied.stamp == stamp {
            log.combining = None;
            return;
        }
        if let Some(combining) = &log.combining
            && combining.key == log.key
        {
            // Its result is shown, and then the newer matches are combined.
            return;
        }
        let sets: Vec<(Role, Matches)> = log
            .sets()
            .map(|(role, matches)| (role, matches.clone()))
            .collect();
        let lines = stamp.lines;
        // The lines of what is shown stay, and only those after are looked
        // at, while the same chips are on.
        let earlier = log
            .applied
            .matches
            .clone()
            .filter(|_| log.applied.key == log.key);
        let work = cx.background_spawn(async move {
            let sets: Vec<(Role, &Matches)> = sets.iter().map(|(role, set)| (*role, set)).collect();
            match earlier {
                Some(earlier) => combine_after(&sets, lines, &earlier),
                None => combine(&sets, lines),
            }
        });
        let id = log.id;
        let task = cx.spawn(async move |this, cx| {
            let matches = work.await;
            let _ = this.update(cx, |this, cx| this.combined(id, matches, cx));
        });
        log.combining = Some(Combining {
            key: log.key.clone(),
            stamp,
            _task: task,
        });
    }

    fn combined(&mut self, id: u64, matches: Matches, cx: &mut Context<Self>) {
        let Some(log) = &mut self.log else { return };
        if log.id != id {
            return;
        }
        let Some(combining) = log.combining.take() else {
            return;
        };
        let applied = Applied {
            key: combining.key,
            stamp: combining.stamp,
            matches: Some(matches),
        };
        log.apply(applied, self.in_place, cx);
        cx.notify();
    }

    /// Draws again at the next frame if indexing, a scan or a search went
    /// on, and looks again at the frame after that otherwise.
    fn watch_next_frame(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.watching {
            return;
        }
        self.watching = true;
        let this = cx.weak_entity();
        window.on_next_frame(move |window, cx| {
            let _ = this.update(cx, |this, cx| {
                this.watching = false;
                let searched = this.follow_search(cx);
                let Some(log) = &this.log else { return };
                match (log.news(), searched) {
                    (Some(true), _) | (_, Some(true)) => cx.notify(),
                    (None, None) => {}
                    _ => this.watch_next_frame(window, cx),
                }
            });
        });
    }

    /// Sets the menus anew if what they show changed.
    fn sync_menus(&mut self, cx: &mut App) {
        let item = self.log.as_ref().map_or(ScanItem::Grey, Log::scan_item);
        let menus = (self.in_place, item);
        if self.menus != menus {
            self.menus = menus;
            app::set_menus(self.in_place, item, cx);
        }
    }

    /// `Stop Filtering` or `Continue Filtering`, as the menu shows it.
    /// Nothing while the item is grey or a dialog is shown.
    fn stop_or_continue(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if window.has_active_dialog(cx) {
            return;
        }
        let chips = self.bar.read(cx).chips().to_vec();
        let Some(log) = &mut self.log else { return };
        log.follow_chips(&chips);
        match log.scan_item() {
            ScanItem::Stop => log.stop_scans(self.in_place, cx),
            ScanItem::Continue => log.continue_scans(),
            ScanItem::Grey => return,
        }
        self.sync_menus(cx);
        cx.notify();
    }

    fn status_texts(&self) -> (SharedString, SharedString) {
        match &self.log {
            Some(log) => {
                let left = match (&log.applied.matches, log.key.is_empty()) {
                    (_, true) => status::lines(log.line_count),
                    (Some(matches), false) => status::filtered(matches.len(), log.line_count),
                    (None, false) => status::filtered(log.line_count, log.line_count),
                };
                (left.into(), log.right_text())
            }
            None => Default::default(),
        }
    }
}

impl Log {
    /// Shows the lines of `file` indexed up to `progress`.
    fn show(&mut self, file: FileLog, progress: Progress, in_place: bool, cx: &mut App) {
        self.shown = progress;
        self.line_count = file.line_count();
        self.base = Base::File(file);
        self.push(false, in_place, cx);
    }

    /// Starts to scan for the chips that are on and have not been, and stops
    /// the scans of chips that are gone or changed.
    fn follow_chips(&mut self, chips: &[Chip]) {
        let versions: HashSet<u64> = chips.iter().map(|chip| chip.version).collect();
        self.scans.retain(|version, _| versions.contains(version));
        for chip in chips.iter().filter(|chip| chip.on) {
            let scan = self.scans.entry(chip.version).or_insert_with(|| {
                let none = Matches::new([], 0);
                ChipScan {
                    pattern: chip.pattern.clone(),
                    changes: chip.changes,
                    scan: Some(self.base.scan(&chip.pattern, &none)),
                    matches: none,
                    failed: false,
                    stopped: false,
                }
            });
            // A chip that was changed is stopped no longer.
            if scan.changes != chip.changes {
                scan.changes = chip.changes;
                scan.stopped = false;
            }
        }
        // A chip that is off does not scan. What it found stays.
        for chip in chips.iter().filter(|chip| !chip.on) {
            if let Some(scan) = self.scans.get_mut(&chip.version) {
                scan.scan = None;
            }
        }
        self.key = key_of(chips);
        // Those of chips that are gone never come back.
        let gone = |(version, _): &(u64, Role)| !versions.contains(version);
        if self.previous.key.iter().any(gone) {
            self.previous = Applied::default();
        }
    }

    /// Shows the lines of before at once if their chips are on again. What
    /// was found since is combined later.
    fn show_previous(&mut self, in_place: bool, cx: &mut App) {
        if !self.key.is_empty() && self.applied.key != self.key && self.previous.key == self.key {
            let previous = mem::take(&mut self.previous);
            self.apply(previous, in_place, cx);
        }
    }

    /// Shows all lines at once if no chip is on.
    fn show_all_without_chips(&mut self, in_place: bool, cx: &mut App) {
        if !self.key.is_empty() {
            return;
        }
        self.combining = None;
        if !self.applied.key.is_empty() || self.applied.matches.is_some() {
            self.apply(Applied::default(), in_place, cx);
        }
    }

    /// Colors what the chips that are on match, in every pane, each in the
    /// color of its chip in `colors`. Nothing changes while the chips do not.
    fn highlight(&mut self, chips: &[Chip], colors: &[Option<Hsla>], cx: &mut App) {
        let on = || {
            chips
                .iter()
                .zip(colors)
                .filter(|(chip, _)| chip.on)
                .filter_map(|(chip, color)| Some((chip, color.as_ref()?.opacity(MATCH_OPACITY))))
        };
        let key: Vec<(u64, Hsla)> = on().map(|(chip, color)| (chip.version, color)).collect();
        if key == self.highlights.0 {
            return;
        }
        let highlights: Vec<Highlight> = on()
            .map(|(chip, color)| Highlight {
                pattern: chip.pattern.clone(),
                color,
            })
            .collect();
        for view in self.views() {
            let highlights = highlights.clone();
            view.update(cx, |view, cx| view.set_highlights(highlights, cx));
        }
        self.highlights = (key, highlights);
    }

    /// Gives the upper pane a strip for each line of the lower pane, while
    /// that is on screen. Every pane gets the color of the strips, also
    /// while none has any.
    fn push_strips(&self, cx: &mut App) {
        let color = cx.theme().primary;
        let none = || Matches::new([], 0);
        let lines = self
            .shown_lower()
            .map_or_else(none, |lower| lower.matches.clone());
        let strips = Strips { lines, color };
        self.view
            .update(cx, |view, cx| view.set_strips(Some(strips), cx));
        if let Some(lower) = &self.lower {
            let strips = Strips {
                lines: none(),
                color,
            };
            lower
                .view
                .update(cx, |view, cx| view.set_strips(Some(strips), cx));
        }
    }

    /// Takes what the scans found, and goes on with the lines indexed since,
    /// for the chips that are on and not stopped.
    fn advance_scans(&mut self) {
        let lines = self.base.line_count();
        for (version, scan) in &mut self.scans {
            let on = self.key.binary_search_by_key(version, |(on, _)| *on);
            if scan.stopped || on.is_err() {
                continue;
            }
            if let Some(running) = &scan.scan {
                let finished = running.is_finished();
                scan.matches = running.matches();
                if finished && let Some(ended) = scan.scan.take() {
                    match ended.wait() {
                        Ok(matches) => scan.matches = matches,
                        Err(ScanError::Unreadable | ScanError::Cancelled) => scan.failed = true,
                    }
                }
            }
            if scan.scan.is_none() && !scan.failed && scan.matches.scanned() < lines {
                scan.scan = Some(self.base.scan(&scan.pattern, &scan.matches));
            }
        }
    }

    /// Whether the scan has looked at every line of the log, which is
    /// indexed to its end.
    fn is_complete(&self, scan: &ChipScan) -> bool {
        scan.scan.is_none()
            && !scan.failed
            && self.indexing.is_none()
            && scan.matches.scanned() >= self.base.line_count()
    }

    /// Whether the scan of a chip that is on goes on: it is not stopped,
    /// and has not looked at every line.
    fn is_scanning(&self, scan: &ChipScan) -> bool {
        !scan.stopped && !scan.failed && !self.is_complete(scan)
    }

    /// The scans of the chips that are on.
    fn on_scans(&self) -> impl Iterator<Item = &ChipScan> {
        self.key
            .iter()
            .filter_map(|(version, _)| self.scans.get(version))
    }

    /// What the chips that are on have found so far, with the role of each.
    fn sets(&self) -> impl Iterator<Item = (Role, &Matches)> {
        self.key
            .iter()
            .filter_map(|(version, role)| Some((*role, &self.scans.get(version)?.matches)))
    }

    /// Whether the scan of a chip that is on failed before it looked at line
    /// `index`.
    fn failed_before(&self, index: u64) -> bool {
        self.on_scans()
            .any(|scan| scan.failed && scan.matches.scanned() <= index)
    }

    /// The value of the bar of a scan, from 0 to 100.
    fn bar_value(&self, scan: &ChipScan) -> f32 {
        let (done, total) = self.base.part(scan.matches.scanned());
        if total == 0 {
            0.
        } else {
            (done.min(total) as f64 * 100. / total as f64) as f32
        }
    }

    /// What each chip that is on shows of its scan, by version.
    fn counts(&self, chips: &[Chip]) -> HashMap<u64, ChipStatus> {
        chips
            .iter()
            .filter(|chip| chip.on)
            .filter_map(|chip| {
                let scan = self.scans.get(&chip.version)?;
                let count = status::grouped(scan.matches.len());
                let (text, progress) = if scan.failed {
                    (format!("{count} (incomplete)"), None)
                } else if self.is_complete(scan) {
                    (count, None)
                } else if scan.stopped {
                    (format!("{count} (stopped)"), Some(self.bar_value(scan)))
                } else {
                    (format!("{count}…"), Some(self.bar_value(scan)))
                };
                let status = ChipStatus {
                    count: text.into(),
                    progress,
                };
                Some((chip.version, status))
            })
            .collect()
    }

    /// What the third item of the menu `Filter` does.
    fn scan_item(&self) -> ScanItem {
        if self.on_scans().any(|scan| self.is_scanning(scan)) {
            ScanItem::Stop
        } else if self.on_scans().any(|scan| scan.stopped) {
            ScanItem::Continue
        } else {
            ScanItem::Grey
        }
    }

    /// The right text of the status bar: indexing wins, then the least part
    /// of the chips that scan, then `Filtering stopped`.
    fn right_text(&self) -> SharedString {
        if self.indexing.is_some() {
            return self.right.clone();
        }
        let least = self
            .on_scans()
            .filter(|scan| self.is_scanning(scan))
            .map(|scan| self.base.part(scan.matches.scanned()))
            .min_by(|(done, total), (other_done, other_total)| {
                let left = u128::from((*done).min(*total)) * u128::from(*other_total);
                let right = u128::from((*other_done).min(*other_total)) * u128::from(*total);
                left.cmp(&right)
            });
        match least {
            Some((done, total)) => status::filtering(done, total).into(),
            None if self.on_scans().any(|scan| scan.stopped) => status::FILTERING_STOPPED.into(),
            None => self.right.clone(),
        }
    }

    /// Stops the scans of the chips that are on and scan. What they found
    /// stays, and so do the lines shown.
    fn stop_scans(&mut self, in_place: bool, cx: &mut App) {
        let lines = self.base.line_count();
        let indexed = self.indexing.is_none();
        for (version, _) in &self.key {
            let Some(scan) = self.scans.get_mut(version) else {
                continue;
            };
            if scan.stopped || scan.failed {
                continue;
            }
            // Dropping it cancels the work, without waiting for it.
            scan.scan = None;
            // One that has looked at every line has ended.
            scan.stopped = !(indexed && scan.matches.scanned() >= lines);
        }
        self.combine_now(in_place, cx);
    }

    /// Lets every stopped chip scan again from where it stopped, also those
    /// that are off once they are on.
    fn continue_scans(&mut self) {
        for scan in self.scans.values_mut() {
            scan.stopped = false;
        }
    }

    /// Shows at once what the chips found, while the same chips are on as
    /// in the lines shown: only the lines found since are combined.
    fn combine_now(&mut self, in_place: bool, cx: &mut App) {
        if self.key.is_empty() || self.applied.key != self.key {
            return;
        }
        let Some(earlier) = self.applied.matches.clone() else {
            return;
        };
        let stamp = self.stamp();
        self.combining = None;
        if self.applied.stamp == stamp {
            return;
        }
        let matches = {
            let sets: Vec<(Role, &Matches)> = self.sets().collect();
            combine_after(&sets, stamp.lines, &earlier)
        };
        let applied = Applied {
            key: self.key.clone(),
            stamp,
            matches: Some(matches),
        };
        self.apply(applied, in_place, cx);
    }

    /// What the chips that are on have found so far.
    fn stamp(&self) -> Stamp {
        Stamp {
            lines: self.base.line_count(),
            sets: self
                .key
                .iter()
                .filter_map(|(version, _)| {
                    let matches = &self.scans.get(version)?.matches;
                    Some((*version, matches.scanned(), matches.len()))
                })
                .collect(),
        }
    }

    /// Whether no line passes the chips, though the log has lines and every
    /// chip that is on has looked at all of them.
    fn shows_no_match(&self) -> bool {
        !self.key.is_empty()
            && self.applied.key == self.key
            && self.applied.stamp == self.stamp()
            && self.applied.matches.as_ref().is_some_and(Matches::is_empty)
            && self.base.line_count() > 0
            && self.on_scans().all(|scan| self.is_complete(scan))
    }

    /// Whether a scan or indexing runs, and if so whether it went on since
    /// the last frame. `None` if nothing runs.
    fn news(&self) -> Option<bool> {
        let mut running = false;
        if let Some(indexing) = &self.indexing {
            if indexing.is_finished() || indexing.progress() != self.shown {
                return Some(true);
            }
            running = true;
        }
        for scan in self.scans.values() {
            if let Some(running_scan) = &scan.scan {
                if running_scan.is_finished() || running_scan.scanned() != scan.matches.scanned() {
                    return Some(true);
                }
                running = true;
            }
        }
        running.then_some(false)
    }

    /// Shows `applied`.
    fn apply(&mut self, applied: Applied, in_place: bool, cx: &mut App) {
        let filters_changed = applied.key != self.applied.key;
        let earlier = mem::replace(&mut self.applied, applied);
        if filters_changed {
            self.previous = earlier;
        }
        self.push(filters_changed, in_place, cx);
    }

    /// The lines that pass the chips.
    fn source(&self) -> Rc<dyn LineSource> {
        let base = self.base.source();
        match &self.applied.matches {
            None => base,
            Some(matches) => Rc::new(Filtered::new(base, matches.clone())),
        }
    }

    /// The view of `pane`, if it is on screen.
    fn pane(&self, pane: Pane) -> Option<&Entity<LogView>> {
        match pane {
            Pane::Log => Some(&self.view),
            Pane::Matches => self.shown_lower().map(|lower| &lower.view),
        }
    }

    /// The views of both panes, also while the lower one is not on screen.
    fn views(&self) -> impl Iterator<Item = &Entity<LogView>> {
        [&self.view]
            .into_iter()
            .chain(self.lower.iter().map(|lower| &lower.view))
    }

    /// The lines that `pane` shows. `None` for all lines.
    fn shown_matches(&self, pane: Pane, in_place: bool) -> Option<&Matches> {
        match pane {
            Pane::Matches => self.shown_lower().map(|lower| &lower.matches),
            Pane::Log if in_place => self.applied.matches.as_ref(),
            Pane::Log => None,
        }
    }

    /// The lower pane, while it is on screen.
    fn shown_lower(&self) -> Option<&Lower> {
        self.lower.as_ref().filter(|lower| lower.shown)
    }

    /// Puts the lines on screen: the lines that pass in place, or all lines
    /// above and the lines that pass below.
    fn push(&mut self, filters_changed: bool, in_place: bool, cx: &mut App) {
        self.push_upper(filters_changed && in_place, in_place, cx);
        self.push_lower(filters_changed, cx);
    }

    /// Puts the lines of the upper pane on screen. `changed` tells that it
    /// shows other lines than before: the chips that are on, or the mode.
    fn push_upper(&mut self, changed: bool, in_place: bool, cx: &mut App) {
        if in_place {
            let source = self.source();
            let matches = self.applied.matches.as_ref();
            place(&self.view, &mut self.fixed, source, matches, changed, cx);
        } else {
            let source = self.base.source();
            place(&self.view, &mut self.fixed, source, None, changed, cx);
        }
    }

    /// Puts the lines that pass in the lower pane, if it is on screen.
    fn push_lower(&mut self, filters_changed: bool, cx: &mut App) {
        let Some(lower) = self.lower.as_mut().filter(|lower| lower.shown) else {
            return;
        };
        let matches = self
            .applied
            .matches
            .clone()
            .unwrap_or_else(|| Matches::new([], 0));
        let source = Rc::new(Filtered::new(self.base.source(), matches.clone()));
        place(
            &lower.view,
            &mut lower.fixed,
            source,
            Some(&matches),
            filters_changed,
            cx,
        );
        lower.matches = matches;
        self.push_strips(cx);
    }
}

impl Lower {
    /// Goes to the first line it shows at or after `line` of the whole log,
    /// and selects it if it is that line. Goes to its last line if none is.
    fn follow(&self, line: u64, cx: &mut App) {
        let count = self.matches.len();
        if count == 0 {
            return;
        }
        let rank = self.matches.rank(line);
        self.view.update(cx, |view, cx| {
            if rank >= count {
                view.show_line(count - 1, cx);
            } else if self.matches.nth(rank) == Some(line) {
                view.go_to_line(rank, cx);
            } else {
                view.show_line(rank, cx);
            }
        });
    }
}

/// Shows `source` in `view`, the lines of the whole log that pass `matches`,
/// or all lines. While a line is fixed, it keeps its height; it is fixed
/// when `changed` tells that other lines are shown than before.
fn place(
    view: &Entity<LogView>,
    fixed: &mut Option<Fixed>,
    source: Rc<dyn LineSource>,
    matches: Option<&Matches>,
    changed: bool,
    cx: &mut App,
) {
    let read = view.read(cx);
    let kept = fixed.take().filter(|fixed| fixed.moves == read.moves());
    let mut kept = match kept {
        Some(kept) => kept,
        None if changed => Fixed::of(read),
        None => {
            view.update(cx, |view, cx| view.set_source(source, cx));
            return;
        }
    };
    let viewport = Viewport {
        line_count: source.line_count(),
        ..read.viewport()
    };
    let (position, selection) = kept.place(matches, viewport);
    view.update(cx, |view, cx| {
        view.show_at(source, position, selection, cx);
        kept.moves = view.moves();
    });
    *fixed = Some(kept);
}

impl Fixed {
    /// The first line of the selection if it is at least partly visible, or
    /// else the top line, at its height.
    fn of(view: &LogView) -> Self {
        let source = view.source();
        let position = view.position();
        let viewport = view.viewport();
        let selection = view.selection();
        let visible = viewport.visible_lines(position);
        let shown = match &selection {
            Some(range) if visible.contains(&range.start.line) => range.start.line,
            _ => position.line,
        };
        let height = (shown - position.line) as f32 * viewport.line_height - position.offset;
        let line = if shown < source.line_count() {
            source.number(shown)
        } else {
            0
        };
        let selection = view
            .selecting()
            .and_then(|selecting| Some(selecting.on_line(source.number(selecting.line()?))));
        Self {
            line,
            height,
            selection,
            moves: view.moves(),
        }
    }

    /// Where the log goes, and what is selected, for the lines that pass
    /// `matches`, or all lines.
    fn place(
        &mut self,
        matches: Option<&Matches>,
        viewport: Viewport,
    ) -> (ScrollPosition, Option<Selecting>) {
        let count = viewport.line_count;
        let top = match matches {
            None => self.line.min(count),
            Some(matches) => matches.rank(self.line),
        };
        let position = viewport.scroll_by(
            ScrollPosition {
                line: top,
                offset: 0.,
            },
            -self.height,
        );
        let selection = self.selection.clone().and_then(|selection| {
            let line = selection.line()?;
            // `None` while it is not known whether the line is shown.
            let shown = match matches {
                None => (line < count).then_some(Some(line)),
                Some(matches) => (line < matches.scanned())
                    .then(|| matches.contains(line).then(|| matches.rank(line))),
            };
            match shown {
                None => None,
                Some(None) => {
                    self.selection = None;
                    None
                }
                Some(Some(shown)) => Some(selection.on_line(shown)),
            }
        });
        (position, selection)
    }
}

/// The chips that are on.
fn key_of(chips: &[Chip]) -> Key {
    let mut key: Key = chips
        .iter()
        .filter(|chip| chip.on)
        .map(|chip| (chip.version, chip.role))
        .collect();
    key.sort_unstable_by_key(|(version, _)| *version);
    key
}

/// Where a search from `view` starts, with the lines counted in the whole
/// log.
fn in_whole_log(view: &LogView) -> Range<TextPosition> {
    let place = view.search_place();
    let number = |at: TextPosition| TextPosition {
        line: view.source().number(at.line),
        ..at
    };
    number(place.start)..number(place.end)
}

/// Follows presses on the lines of `pane`.
fn follow_pane(pane: Pane, view: &Entity<LogView>, cx: &mut Context<MainView>) -> Subscription {
    cx.subscribe(view, move |this, _, event: &Pressed, cx| {
        this.pressed(pane, event.line, cx);
    })
}

/// Shows the dialog `Cannot copy` when copying from `view` fails.
fn subscribe_copy_failed(
    view: &Entity<LogView>,
    window: &mut Window,
    cx: &mut Context<MainView>,
) -> Subscription {
    cx.subscribe_in(view, window, |_, _, error: &CopyError, window, cx| {
        let reason = match error {
            CopyError::TooLarge => "The selection is larger than 100 MB.",
            CopyError::Unreadable => "Some of the lines can no longer be read.",
        };
        alert("Cannot copy".into(), reason.into(), window, cx);
    })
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
        self.note_focus(window, cx);
        self.update_log(cx);
        self.update_filters(window, cx);
        self.take_due_keys(window, cx);
        self.sync_menus(cx);
        let search_pane = self.search_pane();
        self.origin.take_if(|origin| origin.pane != search_pane);
        if let Some(running) = &mut self.searching {
            running.laid_out |= self.finding;
        }
        if self.searching.is_some() || self.log.as_ref().and_then(Log::news).is_some() {
            self.watch_next_frame(window, cx);
        }
        let (left, right) = self.status_texts();
        let content = match &self.log {
            Some(log) => {
                let no_match = log.shows_no_match();
                match log.shown_lower() {
                    None => pane(LOG_PANE, &log.view, no_match, false).into_any_element(),
                    Some(lower) => div()
                        .flex_1()
                        .min_h_0()
                        .child(
                            v_resizable(PANES)
                                .with_state(&self.panes)
                                .child(
                                    resizable_panel().child(pane(LOG_PANE, &log.view, false, true)),
                                )
                                // The line of the border lies between the panes.
                                .child(resizable_panel().pt(px(1.)).child(pane(
                                    MATCHES_PANE,
                                    &lower.view,
                                    no_match,
                                    true,
                                ))),
                        )
                        .into_any_element(),
                }
            }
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
            // Before a click takes the keys from a pane.
            .capture_any_mouse_down(cx.listener(|this, _, window, cx| this.note_focus(window, cx)))
            .on_action(cx.listener(|this, _: &Open, window, cx| this.choose_file(window, cx)))
            .on_action(cx.listener(|this, _: &GoToLine, window, cx| this.ask_for_line(window, cx)))
            .on_action(cx.listener(|this, _: &AddFilter, window, cx| this.add_filter(window, cx)))
            .on_action(
                cx.listener(|this, _: &FilterInPlace, window, cx| this.switch_mode(window, cx)),
            )
            .on_action(cx.listener(|this, _: &StopFiltering, window, cx| {
                this.stop_or_continue(window, cx);
            }))
            .on_action(cx.listener(|this, _: &FocusLogPane, window, cx| {
                this.focus_pane(Pane::Log, window, cx);
            }))
            .on_action(cx.listener(|this, _: &FocusMatchesPane, window, cx| {
                this.focus_pane(Pane::Matches, window, cx);
            }))
            .on_action(cx.listener(|this, _: &Find, window, cx| this.open_find(window, cx)))
            .on_action(cx.listener(|this, _: &FindNext, window, cx| {
                this.find_next(Direction::Forward, window, cx);
            }))
            .on_action(cx.listener(|this, _: &FindPrevious, window, cx| {
                this.find_next(Direction::Backward, window, cx);
            }))
            .when(self.log.is_some(), |main| main.child(self.bar.clone()))
            .child(content)
            .when(self.log.is_some() && self.finding, |main| {
                main.child(self.find_bar.clone())
            })
            .child(
                StatusBar::new()
                    .left(div().id(STATUS_LEFT).child(Label::new(left)).test_support())
                    .right(
                        div()
                            .id(STATUS_RIGHT)
                            .child(Label::new(right))
                            .test_support(),
                    ),
            )
    }
}

/// The element around a pane, with `No matching lines` over it if
/// `no_match`. It fills the panel of the panes if `in_panel`, else what is
/// left between the bars.
fn pane(
    id: &'static str,
    view: &Entity<LogView>,
    no_match: bool,
    in_panel: bool,
) -> impl IntoElement {
    let message: Option<AnyElement> = no_match.then(|| {
        v_flex()
            .absolute()
            .inset_0()
            .items_center()
            .justify_center()
            .child(Label::new(NO_MATCH))
            .into_any_element()
    });
    div()
        .id(id)
        .relative()
        .map(|pane| {
            if in_panel {
                pane.size_full()
                    .when(id == LOG_PANE, |pane| pane.pb(BORDER_REACH))
            } else {
                pane.flex_1().min_h_0()
            }
        })
        .child(view.clone())
        .children(message)
        .test_support()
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
