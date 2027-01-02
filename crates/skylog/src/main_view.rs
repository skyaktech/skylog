//! What is in the window: on Linux the row with the menus, which is also the
//! title bar where the desktop draws none, the bar of tabs, and of the tab in front the filter
//! bar and the log, or an offer to open one, and the status bar. Opens files in the background and explains why
//! one cannot be opened. Scans the log for the chips of the bar, and shows
//! the lines that pass them: split, in a pane below the whole log, or in
//! place of it. Searches the log for the text of the find bar, and goes to
//! what was found. Keeps the marks of the log, and goes from one to the next.
//! Shows what is appended to a file that is watched, and
//! keeps the panes at their ends while `Follow` is on.

use std::{
    cell::{Cell, OnceCell},
    cmp::Reverse,
    collections::{HashMap, HashSet, VecDeque},
    fs, io, mem,
    ops::Range,
    path::{self, Path, PathBuf},
    rc::Rc,
    sync::Arc,
    time::{Duration, Instant},
};

use gpui_kit::{
    Action, AnyElement, App, AppContext as _, ClickEvent, Context, Decorations, DispatchPhase,
    DragMoveEvent, Entity, ExternalPaths, FocusHandle, Focusable, Hsla, IntoElement, KeyBinding,
    MouseButton, MouseDownEvent, MouseUpEvent, PathPromptOptions, Pixels, Render, ScrollHandle,
    SharedString, Subscription, Task, TestSupportExt as _, WeakEntity, Window, WindowId,
    base::{self, actions::Cancel},
    canvas,
    component::{
        ActiveTheme as _, IconName, Sizable as _, TITLE_BAR_HEIGHT, Theme, TitleBar,
        WindowExt as _,
        button::{Button, ButtonVariants as _},
        dialog::{Confirm, DialogClose, DialogFooter, DialogId},
        h_flex,
        input::Escape,
        label::Label,
        menu::AppMenuBar,
        resizable::{ResizableState, resizable_panel, v_resizable},
        status_bar::StatusBar,
        v_flex,
    },
    container_query, deferred, div, font, hsla,
    prelude::*,
    px,
};
use skylog_core::{
    file::{FileLog, FollowOptions, Following, Indexing, OpenError, Progress},
    filter::{Filtered, Matches, Pattern, Role, Scan, ScanError, combine, combine_after},
    instance::is_of_this_process,
    marks::Marks,
    scroll::{ColumnPosition, ScrollPosition, Viewport},
    search::{Direction, Hit, Search},
    selection::{self, CopyError, TextPosition},
    session::{ChipSession, Session, Stamp as FileStamp, TabSession, WindowPlace},
    source::{LineSource, SyntheticLog},
};

use crate::{
    app::{
        self, AddFilter, ClearMarks, CloseTab, FilterInPlace, Find, FindNext, FindPrevious,
        FocusLogPane, FocusMatchesPane, FocusOtherPane, Follow, GoToLine, Highlighters, MenuState,
        NextMark, NextTab, Open, OpenInThisTab, PreviousMark, PreviousTab, ScanItem, ShowTab,
        StopFiltering, ToggleMark,
    },
    filter_bar::{BarEvent, Chip, ChipStatus, FilterBar, Switched},
    find_bar::{FindBar, FindEvent},
    go_to_line::{self, Form},
    highlighters, instance,
    log_view::{
        Highlight, Hits, LeftEnd, LogStyle, LogView, MarginPressed, Place, Pressed, Selecting,
        Strips, copy_limit,
    },
    news::News,
    rule_store::Rules,
    session_store, status,
};

/// The button that shows the file dialog while no file is open.
pub const OPEN_BUTTON: &str = "open-file";
/// The element around the left text of the status bar.
pub const STATUS_LEFT: &str = "status-left";
/// The element around the right text of the status bar.
pub const STATUS_RIGHT: &str = "status-right";
/// The element around `Following` in the status bar. There while `Follow`
/// is on.
pub const STATUS_FOLLOW: &str = "status-follow";
/// The element around the upper pane, or the only pane. Always there with a
/// log.
pub const LOG_PANE: &str = "log-pane";
/// The element around the lower pane.
pub const MATCHES_PANE: &str = "matches-pane";
/// The bar of tabs. There while the window has more than one.
pub const TAB_BAR: &str = "tab-bar";
/// Tab `n`, counted from 0 in the order of the bar, is `(TAB, n)`.
pub const TAB: &str = "tab";
/// Within a tab: the button that closes it.
pub const TAB_CLOSE: &str = "tab-close";
/// Over all of the window while files are dragged over it.
pub const DROP_ZONE: &str = "drop-zone";
/// The text of a dialog that may be too high for the window.
pub const ALERT_TEXT: &str = "alert-text";
/// The two panes, one above the other.
const PANES: &str = "panes";

const TITLE: &str = "Skylog";
const TAB_BAR_HEIGHT: Pixels = px(30.);
/// A tab is as wide as its title needs, within these. The widest fits in the
/// smallest window.
const TAB_MIN_WIDTH: Pixels = px(80.);
const TAB_MAX_WIDTH: Pixels = px(240.);
/// Over every dialog, and below what opens over all, as a tooltip.
const TITLE_BAR_PRIORITY: usize = base::POPUP_PRIORITY - 1;
/// So many characters fit in a row of a dialog, however wide they are.
const DIALOG_ROW: usize = 24;
/// A row of its text or its title is not higher.
const DIALOG_ROW_HEIGHT: Pixels = px(24.);
/// Nor is all that is above and below these.
const DIALOG_REST: Pixels = px(140.);
/// Shown while `Follow` is on.
const FOLLOWING: &str = "Following";
/// Shown where the desktop has no dialog to choose files.
const NO_FILE_DIALOG: &str = "No file dialog";
const NO_FILE_DIALOG_TEXT: &str = "This desktop gave Skylog no dialog to choose files. It comes \
    from xdg-desktop-portal. Without it, drop the files on the window, or name them when you \
    start skylog.";
const DROP_TEXT: &str = "Drop to open in new tabs";
/// Shown when no line passes the chips.
const NO_MATCH: &str = "No matching lines";
/// The opacity of what a chip colors in the log.
const MATCH_OPACITY: f32 = 0.35;
/// How far above the line between the panes the border is caught. The upper
/// pane ends above that, so that its scrollbar is not covered.
const BORDER_REACH: Pixels = px(4.);
/// How high each pane is at least, if there is room for both.
const MIN_PANE_HEIGHT: Pixels = px(100.);

/// The most bytes of selected text that Cmd-F puts in the find field.
const FIND_LIMIT: usize = 1_000;
/// How long a search runs before the find bar tells how far it is.
const SEARCH_SHOWN_AFTER: Duration = Duration::from_millis(200);
/// How long a chip that has looked at every line scans what was appended
/// before it shows that it does.
const SCAN_SHOWN_AFTER: Duration = Duration::from_millis(200);
/// How long after a change the session is saved. While something changes all
/// the time, as in a pane that scrolls, it is saved this often.
const SAVE_AFTER: Duration = Duration::from_millis(300);
/// Marks of more ranges than this are not kept in the session.
const MOST_MARK_RANGES: usize = 10_000;
/// Notices of the find bar.
const FROM_START: &str = "Continued from the start";
const FROM_END: &str = "Continued from the end";
const NOT_FOUND: &str = "Not found";
const NOT_FOUND_SO_FAR: &str = "Not found so far";
const UNREADABLE: &str = "Some lines can no longer be read";
/// The key context of the bar of tabs.
const TAB_BAR_CONTEXT: &str = "TabBar";

/// Registers the keys of the bar of tabs. Call once at startup.
pub(crate) fn bind_keys(cx: &mut App) {
    cx.bind_keys([KeyBinding::new("escape", Escape, Some(TAB_BAR_CONTEXT))]);
}

pub struct MainView {
    focus_handle: FocusHandle,
    /// In the order of the bar. Never empty.
    tabs: Vec<Tab>,
    /// The place of the tab in front.
    front: usize,
    /// Tells each tab apart from the ones before.
    next_tab: u64,
    /// Where the bar of tabs is scrolled to.
    tabs_scroll: ScrollHandle,
    /// What the bar of tabs was last scrolled for: the tab in front, the
    /// titles, which make the widths of the tabs, and the width of the window.
    scrolled_for: (u64, Vec<SharedString>, Pixels),
    /// Whether a press on the title of a tab is among those of the last
    /// series of clicks. That may scroll the button of the tab under the
    /// pointer, so the rest of the series closes no tab.
    title_pressed: bool,
    /// Whether the file dialog is shown.
    choosing: bool,
    /// The files asked for that wait until those before them have their tabs.
    asked: VecDeque<Asked>,
    /// Whether files asked for are being opened.
    opening: bool,
    /// The menus in the window. Only on Linux.
    menu_row: Option<MenuRow>,
    /// The files dragged over the window last. The drag may have ended since.
    dragged: Option<ExternalPaths>,
    /// Logs of closed tabs. As `Tab::replaced`.
    closed: Vec<Replaced>,
    /// If the session of this window is kept.
    keeping: Option<Keeping>,
    /// Follows the light or dark appearance of the window, whether it is in
    /// front, the theme and the rules.
    _subscriptions: [Subscription; 5],
}

/// The menus of the app, as a window on Linux shows them.
struct MenuRow {
    bar: Entity<AppMenuBar>,
    /// Around the bar. It has the keys while a menu is open.
    focus_handle: FocusHandle,
    /// What the bar has.
    shown: MenuState,
    /// `Tab::id` of the tab that was in front when it was last drawn.
    tab: u64,
    /// Whether a dialog was shown then.
    dialog: bool,
    /// Follows the menus of the app.
    _subscription: Subscription,
}

impl MenuRow {
    /// Shows the menus as the app has them. A menu that is open is closed, and
    /// what had the keys before it gets them back.
    fn reload(&self, window: &mut Window, cx: &mut App) {
        if self.focus_handle.contains_focused(window, cx) {
            window.dispatch_action(Box::new(Cancel), cx);
        }
        // Once that is done.
        let bar = self.bar.clone();
        cx.defer(move |cx| bar.update(cx, |bar, cx| bar.reload(cx)));
    }
}

/// How the session of the window is kept.
struct Keeping {
    /// The session that the file has, or gets. Without the stamps.
    last: Session,
    /// Where the window is, or was before it filled the screen.
    place: Option<WindowPlace>,
    /// Whether the files of the session are still being opened. Nothing is
    /// saved until then.
    returning: bool,
    /// Whether something may have changed since the last look.
    due: bool,
    /// While it is due, or on its way to the file.
    saving: Option<Task<()>>,
    /// Follows the place of the window, and its end.
    _subscriptions: [Subscription; 2],
}

/// A file that a start brings back.
struct Returning {
    file: TabFile,
    opened: Result<Opened, OpenError>,
    /// `None` for one that the session does not have.
    had: Option<TabSession>,
}

/// One file with all that belongs to it. While it is not in front it is not
/// drawn, and goes on by itself: see `Tab::go_on_behind`.
struct Tab {
    /// `MainView::next_tab` when it was made.
    id: u64,
    window: WindowId,
    title: SharedString,
    file: Option<TabFile>,
    /// Whether it is the tab that the window shows.
    in_front: bool,
    /// Whether something came for it while it was not in front.
    due: bool,
    style: LogStyle,
    /// That of the window, which has the keys while there is no log.
    focus_handle: FocusHandle,
    log: Option<Log>,
    /// The file asked for last, while it is being opened.
    opening: Option<Task<()>>,
    /// Whether a file was asked for in this tab: see `Tab::open_file`.
    asked: bool,
    /// Whether the next frame looks for progress of indexing.
    watching: bool,
    replaced: Vec<Replaced>,
    /// The dialog `Go to Line` shown last. It may be closed.
    go_to_line: Option<DialogId>,
    bar: Entity<FilterBar>,
    /// Tells each log apart from the one before.
    logs: u64,
    /// Whether the lines that pass are shown in place of the whole log, not
    /// in a pane below it.
    in_place: bool,
    /// Where the border between the panes is. It stays while the tab is
    /// open.
    panes: Entity<ResizableState>,
    /// The pane that had the keys last.
    last_pane: Pane,
    /// Whether a log was shown that has yet to get the keys: at the next
    /// frame, or once the dialog that has them closed.
    keys_due: bool,
    /// Before the last click that switched a chip.
    before: Option<Before>,
    /// Whether every pane on screen is kept at its end.
    follow: bool,
    find_bar: Entity<FindBar>,
    /// Whether the find bar is shown.
    finding: bool,
    searching: Option<Searching>,
    /// Where a changed text is searched from.
    origin: Option<Origin>,
    /// Follows the two bars.
    _subscriptions: [Subscription; 2],
}

/// A log no longer on screen, with what shows why copying failed. It lives on
/// while it copies.
type Replaced = (WeakEntity<LogView>, Subscription);

/// The file of a tab.
struct TabFile {
    /// As it was given.
    path: PathBuf,
    /// The same from the root. Made only once, as the current folder may be
    /// removed later, and then no path from there can be told any more.
    full: PathBuf,
    /// Where it led when the file was opened: see [`real_path`].
    real: PathBuf,
}

impl TabFile {
    fn new(path: PathBuf) -> Self {
        // Fails without a current folder, and then the file cannot be opened.
        let full = path::absolute(&path).unwrap_or_else(|_| path.clone());
        let real = real_path(&full);
        Self { path, full, real }
    }
}

/// Files to open, each in a tab.
enum Asked {
    /// Those of a start: of the session, and then the ones given.
    Start(Option<Session>, Vec<PathBuf>),
    /// Those of `Open…`, of a drop or of [`MainView::open_in_tab`].
    Tabs(Vec<PathBuf>),
    /// Those of a request of another skylog. They wait while a dialog is
    /// shown, and all that cannot be opened are told.
    Request(Vec<PathBuf>),
}

/// One of the files of [`Asked::Tabs`] or [`Asked::Request`].
struct Chosen {
    file: TabFile,
    /// `None` if a tab had the file when it was asked for, and could still read
    /// it.
    opened: Option<Result<Opened, OpenError>>,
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
    /// Dropping it stops the work. `None` until the lines shown are all that
    /// the chips found, if those have looked at every line.
    search: Option<Search>,
    pane: Pane,
    /// The place it started from, in the whole log.
    place: Range<TextPosition>,
    direction: Direction,
    /// If it is among shown lines: the chips that were on, and those of the
    /// lines shown once it looks at them.
    chips: Option<(Key, Option<Key>)>,
    /// The lines of the log when it was asked for.
    lines: u64,
    /// Whether it does not cover all of those, or of the lines there will be
    /// once the log is indexed, as the log or a chip had not come to its end.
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
    /// Whether the pane had no lines, and so no place: once it has some, the
    /// next change of the text takes the place that it has then.
    was_empty: bool,
}

/// The place a pane had just before the find bar was shown, which may cover
/// it. It is where a search starts until the pane changes.
struct BeforeBar {
    /// As [`in_whole_log`] tells it.
    place: Range<TextPosition>,
    /// `LogView::changes` then.
    changes: (u64, u64),
}

impl Searching {
    /// Starts to search, unless it did or the lines shown are not yet all
    /// that the chips found. That is only waited for while every chip has
    /// looked at every line: a scan may take long.
    fn start_if_ready(&mut self, log: &Log, pattern: &Pattern, in_place: bool) {
        if self.search.is_some() {
            return;
        }
        let among = log.shown_matches(self.pane, in_place);
        if let Some((_, shown)) = &mut self.chips {
            let is_shown =
                log.applied.key == log.key && among.is_none_or(|set| set.scanned() >= self.lines);
            if !is_shown && log.on_scans().all(|scan| log.is_complete(scan)) {
                return;
            }
            *shown = Some(log.applied.key.clone());
        }
        let from = match self.direction {
            Direction::Forward => self.place.end,
            Direction::Backward => self.place.start,
        };
        self.partial = !log.indexed || among.is_some_and(|set| set.scanned() < self.lines);
        self.search = Some(log.base.search(pattern, from, self.direction, among));
    }
}

impl Origin {
    /// Changes when the user scrolls or selects in the pane.
    fn seen(view: &LogView) -> (u64, ColumnPosition) {
        (view.moves(), view.column_position())
    }
}

impl BeforeBar {
    /// `None` for a pane without lines, which has no place.
    fn of(view: &LogView) -> Option<Self> {
        (view.source().line_count() > 0).then(|| Self {
            place: in_whole_log(view),
            changes: view.changes(),
        })
    }
}

/// In place of the stamps of files, which are made when the session is
/// written.
const NOT_STAMPED: FileStamp = FileStamp { size: 0, start: 0 };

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
    /// New whenever there are new lines, or more of the last one.
    version: u64,
    /// The right text of the status bar.
    right: SharedString,
    /// Why the file is not at its path, in place of the right text.
    file_notice: Option<&'static str>,
    /// While a file that is not watched is being indexed.
    indexing: Option<Indexing>,
    /// The file, if it is watched.
    watched: Option<Watched>,
    /// Whether all of the log was indexed once. What is appended later does
    /// not count.
    indexed: bool,
    /// The length of a watched file when its lines came on screen first.
    first_len: u64,
    /// The progress the log on screen was taken at.
    shown: Progress,
    /// Shows why copying failed.
    copy_failed: Subscription,
    /// Follows presses on lines and in the margin, and `LeftEnd`.
    _followed: [Subscription; 3],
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
    /// Of the upper pane.
    before_bar: Option<BeforeBar>,
    /// Where the upper pane was when the lower one went. It has more height
    /// since then, and may not get as far down.
    upper_was: Option<Place>,
    /// What the chips that are on color in the panes, and the version and
    /// color of each.
    highlights: (Vec<(u64, Hsla)>, Vec<Highlight>),
    /// What the find bar colors in the panes.
    hits: Option<Hits>,
    /// The marked lines, counted in the whole log. The panes have them, too.
    marks: Rc<Marks>,
    /// The ranges of the marks for the session, since they were last asked
    /// for. `None` if there are too many.
    mark_ranges: OnceCell<Option<Vec<Range<u64>>>>,
    returning: ReturningLines,
}

/// What a start has yet to bring back, as the log does not have the lines so
/// far. Lines are counted in the whole log.
#[derive(Default)]
struct ReturningLines {
    /// Marks, from the last to the first.
    marks: Vec<Range<u64>>,
    /// The top lines of the panes, unless those are moved before.
    upper: Option<u64>,
    lower: Option<u64>,
}

/// A file that is watched. Dropping it ends that.
struct Watched {
    following: Following,
    /// Has the tab take it when something came.
    _draw: Task<()>,
}

/// A file that was just opened.
enum Opened {
    AsItIs(Indexing),
    /// With what tells of changes.
    Watched(Following, Arc<News>),
}

/// The pane below the whole log, with the lines that pass. Kept while it is
/// not on screen, so that it can come back as it was.
struct Lower {
    view: Entity<LogView>,
    /// The lines it shows.
    matches: Matches,
    fixed: Option<Fixed>,
    before_bar: Option<BeforeBar>,
    /// Whether it is on screen.
    shown: bool,
    /// While it is not on screen: where it comes back.
    gone: Option<Gone>,
    /// Shows why copying failed.
    copy_failed: Subscription,
    _followed: [Subscription; 3],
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

    /// How many lines, from the first on, stay as they are.
    fn complete_lines(&self) -> u64 {
        match self {
            Self::Generated(log) => log.line_count(),
            Self::File(log) => log.complete_lines(),
        }
    }

    /// Which load of a watched file it is of.
    fn generation(&self) -> u64 {
        match self {
            Self::Generated(_) => 0,
            Self::File(log) => log.generation(),
        }
    }

    /// How often what could not be read of a watched file was there again.
    fn mended(&self) -> u64 {
        match self {
            Self::Generated(_) => 0,
            Self::File(log) => log.mended(),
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
    /// While it scans.
    running: Option<Running>,
    matches: Matches,
    /// How many lines, from the first on, `matches` still covers when more
    /// lines come: the last one may go on.
    good: u64,
    /// `Log::version` of the lines it looked at last.
    version: u64,
    /// Whether it has looked at every line once. What comes later is scanned
    /// without a word, unless that takes long.
    done_once: bool,
    /// A line could no longer be read.
    failed: bool,
    /// `Base::mended` when it began to scan last.
    mended: u64,
    /// Stopped by `Stop Filtering`, until `Continue Filtering`.
    stopped: bool,
}

/// A scan that runs, on the lines there were when it started.
struct Running {
    scan: Scan,
    started: Instant,
    /// Of those lines: `Base::complete_lines`, `Log::version`, and whether
    /// the log was indexed.
    complete_lines: u64,
    version: u64,
    indexed: bool,
    /// Whether the chip shows nothing of it yet: it had looked at every line
    /// before.
    quiet: bool,
}

impl ChipScan {
    /// Whether it has looked at all of `base`, in its version `version`.
    fn covers(&self, base: &Base, version: u64) -> bool {
        let lines = base.line_count();
        self.matches.scanned() >= lines && (self.good >= lines || self.version == version)
    }

    /// Takes what the scan that runs found so far.
    fn take(&mut self) {
        if let Some(running) = &self.running {
            self.matches = running.scan.matches();
            self.good = self.matches.scanned().min(running.complete_lines);
            self.version = running.version;
        }
    }
}

/// What each chip that is on has looked at: version, lines looked at and
/// lines found.
type Stamp = Vec<(u64, u64, u64)>;

/// The lines shown: of these chips, as far as `stamp` tells. `None` for all
/// lines.
#[derive(Default)]
struct Applied {
    key: Key,
    stamp: Stamp,
    matches: Option<Matches>,
    /// How many lines, from the first on, `matches` still covers when more
    /// lines come.
    good: u64,
    /// Whether every chip had looked at every line.
    complete: bool,
}

/// Combining the matches of the chips in the background.
struct Combining {
    /// What will be shown, still without the lines.
    applied: Applied,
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
    /// How many lines the log had when other lines came on screen. Once those
    /// are looked at, the line has its place, and lines that come later move
    /// nothing. `None` while the log is indexed.
    lines: Option<u64>,
    /// Whether it has its place.
    placed: bool,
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
    /// A window with one tab, without a file. It takes the keys.
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let focus_handle = cx.focus_handle();
        focus_handle.focus(window, cx);
        app::window_came_to_front(window.window_handle().window_id(), cx);
        let subscriptions = [
            window.observe_window_appearance(|window, cx| {
                Theme::sync_system_appearance(Some(window), cx);
            }),
            cx.observe_window_activation(window, |this, window, cx| {
                if window.is_window_active() {
                    app::window_came_to_front(window.window_handle().window_id(), cx);
                    this.front().sync_menus(cx);
                }
            }),
            // What had the keys is gone, as the button of a chip that was
            // removed with them. A window where nothing has them hears no key.
            cx.on_focus_lost(window, |this, window, cx| {
                this.front_mut().take_lost_keys(window, cx);
            }),
            cx.observe_global_in::<Theme>(window, |this, _, cx| {
                for tab in &mut this.tabs {
                    tab.restyle(cx);
                }
                cx.notify();
            }),
            cx.observe_global::<Rules>(|this, cx| {
                for tab in &mut this.tabs {
                    tab.push_rules(cx);
                }
            }),
        ];
        let mut tab = Tab::new(0, focus_handle.clone(), window, cx);
        tab.in_front = true;
        window.set_window_title(&tab.title);
        tab.sync_menus(cx);
        Self {
            focus_handle,
            tabs: vec![tab],
            front: 0,
            next_tab: 1,
            tabs_scroll: ScrollHandle::new(),
            scrolled_for: Default::default(),
            title_pressed: false,
            choosing: false,
            asked: VecDeque::new(),
            opening: false,
            menu_row: cfg!(target_os = "linux").then(|| MenuRow {
                bar: AppMenuBar::new(cx),
                focus_handle: cx.focus_handle(),
                shown: app::shown_menus(cx),
                tab: 0,
                dialog: false,
                _subscription: app::observe_menus(window, cx, Self::menus_changed),
            }),
            dragged: None,
            closed: Vec::new(),
            keeping: None,
            _subscriptions: subscriptions,
        }
    }

    /// Shows the menus of the app as they are now. A menu that is open is closed,
    /// and what had the keys before it gets them back.
    fn menus_changed(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let shown = app::shown_menus(cx);
        let Some(row) = self.menu_row.as_mut().filter(|row| row.shown != shown) else {
            return;
        };
        row.shown = shown;
        row.reload(window, cx);
    }

    /// Closes an open menu if the keys go to another tab, to a new log or to a
    /// dialog: it would keep them, or give its action, and then the keys, to what
    /// had them before.
    fn close_outdated_menu(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let tab = &self.tabs[self.front];
        let dialog = window.has_active_dialog(cx);
        let new_log = tab.keys_due && !dialog;
        if let Some(row) = &mut self.menu_row {
            let other_tab = mem::replace(&mut row.tab, tab.id) != tab.id;
            let new_dialog = !mem::replace(&mut row.dialog, dialog) && dialog;
            if !(other_tab || new_log || new_dialog) {
                return;
            }
            row.bar.update(cx, |bar, cx| bar.reload(cx));
        }
    }

    fn front(&self) -> &Tab {
        &self.tabs[self.front]
    }

    fn front_mut(&mut self) -> &mut Tab {
        &mut self.tabs[self.front]
    }

    /// The tab with this `Tab::id`, unless it is closed.
    fn tab(&mut self, id: u64) -> Option<&mut Tab> {
        self.tabs.iter_mut().find(|tab| tab.id == id)
    }

    pub fn tab_count(&self) -> usize {
        self.tabs.len()
    }

    /// The place of the tab in front, counted from 0.
    pub fn front_tab(&self) -> usize {
        self.front
    }

    /// The titles, in the order of the tabs.
    pub fn tab_titles(&self, _: &App) -> Vec<String> {
        self.tabs.iter().map(|tab| tab.title.to_string()).collect()
    }

    // All that follows tells of the tab in front, and changes it.

    /// The upper pane, or the only pane. `None` while no file is open.
    pub fn log_view(&self) -> Option<&Entity<LogView>> {
        self.front().log.as_ref().map(|log| &log.view)
    }

    /// The lower pane. `None` unless the window is split and a chip is on.
    pub fn matches_view(&self) -> Option<&Entity<LogView>> {
        let log = self.front().log.as_ref()?;
        log.shown_lower().map(|lower| &lower.view)
    }

    /// Whether the lines that pass are shown in place of the whole log.
    pub fn is_in_place(&self) -> bool {
        self.front().in_place
    }

    /// Whether `Follow` is on.
    pub fn follows(&self) -> bool {
        self.front().follow
    }

    /// How many lines of the log are marked. 0 without a log.
    pub fn mark_count(&self) -> u64 {
        self.front().log.as_ref().map_or(0, |log| log.marks.len())
    }

    /// Whether the line is marked. Counted from 0, in the log, not in what
    /// a pane shows.
    pub fn is_marked(&self, line: u64) -> bool {
        let log = self.front().log.as_ref();
        log.is_some_and(|log| log.marks.contains(line))
    }

    /// The color of chip `n`.
    pub fn chip_color(&self, n: usize, cx: &App) -> Option<Hsla> {
        self.front().bar.read(cx).chip_color(n)
    }

    /// The color of the hits in the log, as it is in `Highlighted::color`.
    pub fn find_color(&self, cx: &App) -> Hsla {
        find_color(cx)
    }

    /// The color of the current hit.
    pub fn current_hit_color(&self, cx: &App) -> Hsla {
        current_hit_color(cx)
    }

    /// Shows a generated log of `lines` lines.
    pub fn show_generated(&mut self, lines: u64, window: &mut Window, cx: &mut Context<Self>) {
        self.front_mut().show_generated(lines, window, cx);
    }

    /// Opens the file in the background, and shows it in place of the log on
    /// screen. Replaces a file still being opened.
    pub fn open_file(&mut self, path: PathBuf, window: &mut Window, cx: &mut Context<Self>) {
        self.front_mut().open_file(path, window, cx);
    }

    /// Opens the file in a new tab, or in the tab in front if that is empty.
    /// A tab that has the file comes to the front instead.
    pub fn open_in_tab(&mut self, path: PathBuf, window: &mut Window, cx: &mut Context<Self>) {
        self.open_in_tabs(vec![path], window, cx);
    }

    /// As [`Self::open_in_tab`] for each file, in this order. The last one
    /// comes to the front.
    fn open_in_tabs(&mut self, paths: Vec<PathBuf>, window: &mut Window, cx: &mut Context<Self>) {
        self.ask(Asked::Tabs(paths), window, cx);
    }

    /// Opens the files that are dragged, as the drag ends in the window. Not
    /// while a dialog is shown.
    fn drop_files(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(files) = self.dragged.take()
            && cx.has_active_drag()
            && !window.has_active_dialog(cx)
        {
            self.open_in_tabs(files.paths().to_vec(), window, cx);
        }
    }

    /// Opens files once those asked for before have their tabs.
    fn ask(&mut self, asked: Asked, window: &mut Window, cx: &mut Context<Self>) {
        self.asked.push_back(asked);
        self.open_next(window, cx);
    }

    /// Files of a request, to be opened with [`Self::open_next`].
    pub(crate) fn request_files(&mut self, files: Vec<PathBuf>) {
        if !files.is_empty() {
            self.asked.push_back(Asked::Request(files));
        }
    }

    /// Opens the files asked for next, unless others are still being opened,
    /// or they wait for a dialog to close. So the tabs come in the order of
    /// the asking, and each file finds the tabs of all before it.
    pub(crate) fn open_next(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let is_request = matches!(self.asked.front(), Some(Asked::Request(_)));
        if self.opening || is_request && window.has_active_dialog(cx) {
            return;
        }
        let Some(asked) = self.asked.pop_front() else {
            return;
        };
        self.opening = true;
        match asked {
            Asked::Start(session, files) => self.open_start(session, files, window, cx),
            Asked::Tabs(paths) => self.open_chosen(paths, false, window, cx),
            Asked::Request(paths) => self.open_chosen(paths, true, window, cx),
        }
    }

    /// The files that were being opened are shown.
    fn done_opening(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.opening = false;
        self.open_next(window, cx);
    }

    /// Opens files of `Open…` and the like, or those of a request.
    fn open_chosen(
        &mut self,
        paths: Vec<PathBuf>,
        is_request: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let watch = app::watch_options(cx);
        let tabs: Vec<(PathBuf, bool)> = self
            .tabs
            .iter()
            .filter_map(|tab| Some((tab.file.as_ref()?.full.clone(), tab.is_unreadable())))
            .collect();
        let work = cx.background_spawn(async move {
            // Anew, as a link may lead elsewhere by now.
            let there: HashMap<PathBuf, PathBuf> = tabs
                .iter()
                .map(|(path, _)| (path.clone(), real_path(path)))
                .collect();
            let chosen: Vec<Chosen> = paths
                .into_iter()
                .map(|path| {
                    let file = TabFile::new(path);
                    // Of several tabs the first, as in `show_chosen`.
                    let has = tabs.iter().find(|(path, _)| there[path] == file.real);
                    let opened = match has {
                        Some((_, false)) => None,
                        // By the path of the tab, which may be a link.
                        Some((path, true)) => Some(open(path, watch.clone())),
                        None => Some(open(&file.path, watch.clone())),
                    };
                    Chosen { file, opened }
                })
                .collect();
            (there, chosen)
        });
        cx.spawn_in(window, async move |this, cx| {
            let (there, chosen) = work.await;
            let _ = this.update_in(cx, |this, window, cx| {
                this.show_chosen(&there, chosen, is_request, window, cx);
                this.done_opening(window, cx);
            });
        })
        .detach();
    }

    /// Shows the files that were opened. `there` tells where the paths of the
    /// tabs led when they were.
    fn show_chosen(
        &mut self,
        there: &HashMap<PathBuf, PathBuf>,
        chosen: Vec<Chosen>,
        is_request: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let tab_with = |tabs: &[Tab], file: &TabFile| {
            tabs.iter().position(|tab| {
                let has = tab.file.as_ref();
                has.is_some_and(|has| *there.get(&has.full).unwrap_or(&has.real) == file.real)
            })
        };
        // The tab that had one of them closed meanwhile, or has another file.
        // All are opened again, to keep their order.
        if chosen
            .iter()
            .any(|one| one.opened.is_none() && tab_with(&self.tabs, &one.file).is_none())
        {
            let paths = chosen.into_iter().map(|one| one.file.path).collect();
            self.asked.push_front(if is_request {
                Asked::Request(paths)
            } else {
                Asked::Tabs(paths)
            });
            return;
        }
        if is_request {
            instance::opened(chosen.iter().map(|one| one.file.path.as_path()), cx);
        }
        let mut last = None;
        let mut failed: Vec<(TabFile, OpenError)> = Vec::new();
        for Chosen { file, opened } in chosen {
            if let Some(n) = tab_with(&self.tabs, &file) {
                // Its file may be back, but nothing follows it any more. If it
                // cannot be opened, the tab keeps the lines it has.
                if let Some(Ok(opened)) = opened
                    && self.tabs[n].is_unreadable()
                    && let Some(had) = self.tabs[n].file.take()
                {
                    let real = file.real;
                    let file = TabFile { real, ..had };
                    self.tabs[n].opened(file, opened, window, cx);
                }
                last = Some(n);
                continue;
            }
            match opened {
                Some(Ok(opened)) => {
                    let n = self.empty_tab(window, cx);
                    self.tabs[n].opened(file, opened, window, cx);
                    last = Some(n);
                }
                Some(Err(error)) => {
                    // Of a choice only the first is told, of a request each
                    // file once.
                    let is_told = if is_request {
                        failed.iter().any(|(other, _)| other.real == file.real)
                    } else {
                        !failed.is_empty()
                    };
                    if !is_told {
                        failed.push((file, error));
                    }
                }
                // A tab has it: see above.
                None => {}
            }
        }
        if let Some(n) = last {
            self.bring_to_front(n, window, cx);
        }
        cannot_open(&failed, window, cx);
    }

    /// The tab in front if it is empty and no file is being opened there, or
    /// else a new one at the end.
    fn empty_tab(&mut self, window: &mut Window, cx: &mut Context<Self>) -> usize {
        if self.front().log.is_none() && self.front().opening.is_none() {
            return self.front;
        }
        let focus_handle = self.focus_handle.clone();
        self.tabs
            .push(Tab::new(self.next_tab, focus_handle, window, cx));
        self.next_tab += 1;
        self.tabs.len() - 1
    }

    /// Opens the files of a start in a window that keeps no session. The last
    /// one comes to the front.
    pub(crate) fn start_with(
        &mut self,
        files: Vec<PathBuf>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !files.is_empty() {
            self.ask(Asked::Start(None, files), window, cx);
        }
    }

    /// Keeps the session of this window from now on, and opens the files of
    /// `session`, the one of last time, and then `files`. The last of those
    /// comes to the front.
    pub(crate) fn bring_back(
        &mut self,
        session: Option<Session>,
        files: Vec<PathBuf>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let subscriptions = [
            cx.observe_window_bounds(window, |this, window, cx| {
                if let Some(keeping) = &mut this.keeping {
                    keeping.place = place_of(window, cx).or(keeping.place);
                    this.session_changed(cx);
                }
            }),
            cx.on_release(|this, cx| {
                if let Some(save) = this.save_last(cx) {
                    cx.background_spawn(async move { save.run() }).detach();
                }
            }),
        ];
        session_store::set_main(cx.weak_entity(), cx);
        let place = place_of(window, cx);
        #[cfg(target_os = "linux")]
        let place = place.or_else(|| session.as_ref()?.window.filter(|_| !window.is_fullscreen()));
        let mut last = session.clone().unwrap_or_else(|| self.session(place, cx));
        for tab in &mut last.tabs {
            tab.stamp = NOT_STAMPED;
        }
        let has_tabs = session.as_ref().is_some_and(|had| !had.tabs.is_empty());
        let nothing = !has_tabs && files.is_empty();
        self.keeping = Some(Keeping {
            last,
            place,
            returning: !nothing,
            due: false,
            saving: None,
            _subscriptions: subscriptions,
        });
        if !nothing {
            self.ask(Asked::Start(session, files), window, cx);
        }
    }

    fn open_start(
        &mut self,
        session: Option<Session>,
        given: Vec<PathBuf>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let watch = app::watch_options(cx);
        let work = cx.background_spawn(async move { open_all(session, given, watch) });
        cx.spawn_in(window, async move |this, cx| {
            let (files, front) = work.await;
            let _ = this.update_in(cx, |this, window, cx| {
                this.show_returned(files, front, window, cx);
                this.done_opening(window, cx);
            });
        })
        .detach();
    }

    /// Shows the files that a start opened, each in a tab, with file `front`
    /// in front. If that one could not be opened, the one after it is, or the
    /// one before it.
    fn show_returned(
        &mut self,
        files: Vec<Returning>,
        front: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let mut failed = Vec::new();
        // The tab of each file.
        let mut places = Vec::new();
        let is_only = files.len() == 1;
        // Until a file has the tab that the window opened with: whether the
        // user asked for one there meanwhile. That one is in place of the
        // first one given, whichever was opened first.
        let mut replaces = self.front().asked;
        for Returning { file, opened, had } in files {
            if replaces && had.is_none() && (opened.is_ok() || is_only) {
                replaces = false;
                places.push(Some(self.front));
                continue;
            }
            // The user may have opened it meanwhile.
            let there = self.tabs.iter().position(|tab| {
                let has = tab.file.as_ref();
                has.is_some_and(|has| has.real == file.real)
            });
            places.push(match (there, opened) {
                (Some(n), _) => Some(n),
                (None, Ok(opened)) => {
                    // One of the session replaces a file still being opened.
                    if had.is_some() && self.front().log.is_none() {
                        self.front_mut().opening = None;
                    }
                    let n = self.empty_tab(window, cx);
                    replaces = false;
                    self.tabs[n].bring_back(file, opened, had, window, cx);
                    Some(n)
                }
                (None, Err(error)) => {
                    failed.push((file, error));
                    None
                }
            });
        }
        let after = places.iter().skip(front);
        let before = places.iter().take(front).rev();
        if let Some(n) = after.chain(before).flatten().next() {
            self.bring_to_front(*n, window, cx);
        }
        cannot_open(&failed, window, cx);
        if let Some(keeping) = &mut self.keeping {
            keeping.returning = false;
        }
        self.session_changed(cx);
        cx.notify();
    }

    /// The session as it is now, without the stamps of the files.
    fn session(&self, window: Option<WindowPlace>, cx: &App) -> Session {
        let mut front = 0;
        let mut tabs = Vec::new();
        for (n, tab) in self.tabs.iter().enumerate() {
            if let Some(tab) = tab.session(cx) {
                tabs.push(tab);
                front += usize::from(n < self.front);
            }
        }
        Session {
            window,
            // The tab in front may not be among them.
            front: front.min(tabs.len().saturating_sub(1)),
            tabs,
        }
    }

    /// Something of the session may have changed: looks a while later, and
    /// saves it if so.
    fn session_changed(&mut self, cx: &mut Context<Self>) {
        let Some(keeping) = &mut self.keeping else {
            return;
        };
        keeping.due = true;
        if keeping.saving.is_some() {
            return;
        }
        keeping.saving = Some(cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(SAVE_AFTER).await;
                let Ok(save) = this.update(cx, |this, cx| this.next_save(cx)) else {
                    return;
                };
                let Some(save) = save else { return };
                let version = save.version();
                if cx.background_spawn(async move { save.run() }).await {
                    cx.update(|cx| session_store::saved(version, cx));
                }
            }
        }));
    }

    /// The session if it changed. `None` ends the looks until something
    /// changes again.
    fn next_save(&mut self, cx: &mut App) -> Option<session_store::Save> {
        let is_due = self
            .keeping
            .as_mut()
            .is_some_and(|keeping| mem::take(&mut keeping.due));
        let save = if is_due {
            self.save_unless(brings_back_the_same, cx)
        } else {
            None
        };
        if save.is_none()
            && let Some(keeping) = &mut self.keeping
        {
            keeping.saving = None;
        }
        save
    }

    /// The session if it is another one than the file has, or gets. For the end
    /// of the window or the app: with `Follow` too, lines that came are a
    /// change then, so that the file has how long the log is now.
    pub(crate) fn save_last(&mut self, cx: &mut App) -> Option<session_store::Save> {
        self.save_unless(Session::eq, cx)
    }

    /// The session, unless `is_saved` finds that it and the one that the file
    /// has, or gets, are the same.
    fn save_unless(
        &mut self,
        is_saved: fn(&Session, &Session) -> bool,
        cx: &mut App,
    ) -> Option<session_store::Save> {
        let keeping = self.keeping.as_ref().filter(|keeping| !keeping.returning)?;
        let session = self.session(keeping.place, cx);
        if is_saved(&session, &keeping.last) {
            return None;
        }
        if let Some(keeping) = &mut self.keeping {
            keeping.last = session.clone();
        }
        Some(session_store::save(session, cx))
    }

    /// Asks for files, and opens each in a tab.
    fn choose_files(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.choose(true, window, cx, Self::open_in_tabs);
    }

    /// Asks for a file, and opens it in the tab in front.
    fn choose_for_tab(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let id = self.front().id;
        self.choose(false, window, cx, move |this, paths, window, cx| {
            if let (Some(tab), Some(path)) = (this.tab(id), paths.into_iter().next()) {
                tab.open_file(path, window, cx);
            }
        });
    }

    /// Shows the file dialog, unless it or a dialog of the app is shown
    /// already.
    fn choose(
        &mut self,
        multiple: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
        open: impl FnOnce(&mut Self, Vec<PathBuf>, &mut Window, &mut Context<Self>) + 'static,
    ) {
        if self.choosing || window.has_active_dialog(cx) {
            return;
        }
        self.choosing = true;
        let chosen = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple,
            prompt: None,
        });
        cx.spawn_in(window, async move |this, cx| {
            let chosen = chosen.await;
            let _ = this.update_in(cx, |this, window, cx| {
                this.choosing = false;
                match chosen {
                    Ok(Ok(Some(paths))) => open(this, paths, window, cx),
                    Ok(Ok(None)) => {}
                    Ok(Err(_)) | Err(_) => {
                        if cfg!(target_os = "linux") {
                            this.file_dialog_failed(window, cx);
                        }
                    }
                }
            });
        })
        .detach();
    }

    /// What the window does when the dialog to choose files cannot be shown.
    pub fn file_dialog_failed(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        alert(
            NO_FILE_DIALOG.into(),
            NO_FILE_DIALOG_TEXT.into(),
            window,
            cx,
        );
    }

    /// Brings tab `n` to the front, if there is one and no dialog is shown.
    fn show_tab(&mut self, n: usize, window: &mut Window, cx: &mut Context<Self>) {
        if n < self.tabs.len() && !window.has_active_dialog(cx) {
            self.bring_to_front(n, window, cx);
        }
    }

    fn bring_to_front(&mut self, n: usize, window: &mut Window, cx: &mut Context<Self>) {
        if n != self.front {
            self.front_mut().leave(window, cx);
            self.front = n;
            self.front_mut().come_to_front(window, cx);
        }
    }

    /// Closes the tab, and the window with the last one, unless a dialog is
    /// shown.
    fn close_tab(&mut self, id: u64, window: &mut Window, cx: &mut Context<Self>) {
        let Some(n) = self.tabs.iter().position(|tab| tab.id == id) else {
            return;
        };
        if window.has_active_dialog(cx) {
            return;
        }
        if self.tabs.len() == 1 {
            window.remove_window();
            return;
        }
        let tab = self.tabs.remove(n);
        self.closed.retain(|(view, _)| view.upgrade().is_some());
        self.closed.extend(tab.replaced);
        self.closed
            .extend(tab.log.into_iter().flat_map(Log::replaced));
        if n == self.front {
            self.front = n.min(self.tabs.len() - 1);
            self.front_mut().come_to_front(window, cx);
        } else if n < self.front {
            self.front -= 1;
        }
        cx.notify();
    }

    /// The bar of tabs, in one row. The tab in front is scrolled into view
    /// when it, the tabs or the width of the window change, and stays where
    /// the user scrolls it otherwise.
    fn render_tabs(&mut self, window: &Window, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let shown = (
            self.front().id,
            self.tabs.iter().map(|tab| tab.title.clone()).collect(),
            window.viewport_size().width,
        );
        if self.scrolled_for != shown {
            self.scrolled_for = shown;
            self.tabs_scroll.scroll_to_item(self.front);
        }
        let count = self.tabs.len();
        let tabs: Vec<_> = self
            .tabs
            .iter()
            .enumerate()
            .map(|(n, tab)| render_tab(n, count, tab, cx))
            .collect();
        let theme = cx.theme();
        div()
            .id(TAB_BAR)
            .test_support()
            .key_context(TAB_BAR_CONTEXT)
            // A press gives the keys to a pane, not to the bar.
            .capture_any_mouse_down(|_, window, _| window.prevent_default())
            .on_action(cx.listener(|this, _: &Escape, window, cx| {
                this.front_mut().focus_last_pane(window, cx);
            }))
            .flex_shrink_0()
            .w_full()
            .h(TAB_BAR_HEIGHT)
            .border_b_1()
            .border_color(theme.border)
            .bg(theme.tab_bar)
            .child(
                base::Tabs::new("tabs").size_full().child(
                    h_flex()
                        .id("tabs-scroll")
                        .size_full()
                        .overflow_x_scroll()
                        .track_scroll(&self.tabs_scroll)
                        .children(tabs),
                ),
            )
    }
}

/// The row at the top of a window on Linux: the menus, in the title bar if Skylog
/// draws it. A dialog covers the window, but not that title bar: as one of the
/// desktop, it moves and closes the window all the time.
fn render_menu_row(
    row: &MenuRow,
    title: SharedString,
    window: &mut Window,
    cx: &mut App,
) -> AnyElement {
    let menus = div()
        .track_focus(&row.focus_handle)
        .h_full()
        .min_w_0()
        .child(row.bar.clone());
    if let Decorations::Client { .. } = window.window_decorations() {
        let dialog = window.has_active_dialog(cx);
        // The dialog has the keys, so no menu opens.
        let menus = menus.relative().when(dialog, |menus| {
            menus
                .opacity(0.5)
                .child(div().absolute().inset_0().occlude())
        });
        // In a box of its own, which gives the buttons their room: the title
        // gets what the menus leave.
        let content = h_flex().absolute().inset_0().gap_3().child(menus).child(
            div()
                .flex_1()
                .min_w_0()
                .child(Label::new(title).text_sm().truncate()),
        );
        let bar = TitleBar::new().child(div().relative().flex_1().h_full().child(content));
        return if dialog {
            // A press on it is none beside the dialog, which would close that.
            deferred(div().flex_shrink_0().occlude().child(bar))
                .with_priority(TITLE_BAR_PRIORITY)
                .into_any_element()
        } else {
            bar.into_any_element()
        };
    }
    let theme = cx.theme();
    h_flex()
        .flex_shrink_0()
        .w_full()
        .h(TITLE_BAR_HEIGHT)
        // As the title bar.
        .pl_3()
        .border_b_1()
        .border_color(theme.title_bar_border)
        .bg(theme.title_bar)
        .child(menus)
        .into_any_element()
}

/// Listens to an action of a menu that gives the keys to something else. A menu
/// of the window gives them back to what had them only after its action has
/// come, so `act` runs after that. The key of the action leaves a menu open,
/// which would take them again: it is closed first.
fn after_menu<A: Action>(
    act: impl Fn(&mut MainView, &mut Window, &mut Context<MainView>) + Copy + 'static,
    cx: &mut Context<MainView>,
) -> impl Fn(&A, &mut Window, &mut App) + 'static {
    cx.listener(move |this, _: &A, window, cx| {
        if let Some(row) = &this.menu_row
            && row.focus_handle.contains_focused(window, cx)
        {
            row.reload(window, cx);
        }
        cx.defer_in(window, act);
    })
}

/// Tab `n` of `count` in the bar.
fn render_tab(
    n: usize,
    count: usize,
    tab: &Tab,
    cx: &mut Context<MainView>,
) -> impl IntoElement + use<> {
    let id = tab.id;
    let show = move |this: &mut MainView, window: &mut Window, cx: &mut Context<MainView>| {
        if let Some(n) = this.tabs.iter().position(|tab| tab.id == id) {
            this.show_tab(n, window, cx);
        }
    };
    let close = Button::new(TAB_CLOSE)
        .ghost()
        .xsmall()
        .icon(IconName::Close)
        .accessibility_label(format!("Close {}", tab.title))
        .on_click(cx.listener(move |this, event: &ClickEvent, window, cx| {
            if event.click_count() == 1 || !this.title_pressed {
                this.close_tab(id, window, cx);
            }
        }));
    let theme = cx.theme();
    let (background, foreground) = if tab.in_front {
        (theme.tab_active, theme.tab_active_foreground)
    } else {
        (theme.tab, theme.tab_foreground)
    };
    base::Tab::new((TAB, n))
        .selected(tab.in_front)
        .accessibility_label(tab.title.clone())
        .set_position(n + 1, count)
        // For the keyboard and screen readers. The mouse is faster.
        .on_click(cx.listener(move |this, _, window, cx| show(this, window, cx)))
        .flex_shrink_0()
        .h_full()
        .min_w(TAB_MIN_WIDTH)
        .max_w(TAB_MAX_WIDTH)
        .border_r_1()
        .border_color(theme.border)
        .bg(background)
        .text_color(foreground)
        .text_sm()
        .child(
            h_flex()
                .flex_1()
                .min_w_0()
                .h_full()
                .pl_3()
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, _, window, cx| {
                        this.title_pressed = true;
                        show(this, window, cx);
                    }),
                )
                .child(Label::new(tab.title.clone()).truncate()),
        )
        .child(
            div()
                .flex_shrink_0()
                .px_1()
                // A press here does not reach the tab.
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .child(close),
        )
}

impl Tab {
    /// An empty tab, not in front.
    fn new(
        id: u64,
        focus_handle: FocusHandle,
        window: &mut Window,
        cx: &mut Context<MainView>,
    ) -> Self {
        let bar = cx.new(|cx| FilterBar::new(window, cx));
        let find_bar = cx.new(|cx| FindBar::new(window, cx));
        let subscriptions = [
            cx.subscribe_in(&bar, window, move |this, _, event, window, cx| {
                let Some(tab) = this.tab(id) else { return };
                match event {
                    BarEvent::Changed => tab.changed(window, cx),
                    BarEvent::Done => tab.focus_last_pane(window, cx),
                }
            }),
            cx.subscribe_in(&find_bar, window, move |this, _, event, window, cx| {
                let Some(tab) = this.tab(id) else { return };
                match event {
                    FindEvent::Changed => tab.search_changed(window, cx),
                    FindEvent::Go(direction) => tab.search_on(*direction, window, cx),
                    FindEvent::Close => tab.close_find(window, cx),
                }
            }),
        ];
        Self {
            id,
            window: window.window_handle().window_id(),
            title: TITLE.into(),
            file: None,
            in_front: false,
            due: false,
            style: log_style(cx),
            focus_handle,
            log: None,
            opening: None,
            asked: false,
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
            follow: false,
            find_bar,
            finding: false,
            searching: None,
            origin: None,
            _subscriptions: subscriptions,
        }
    }

    /// Shows a file that a start opened, with what the tab `had`. Lines that
    /// the log does not have yet come later: see `Log::take_returning`.
    fn bring_back(
        &mut self,
        file: TabFile,
        opened: Opened,
        had: Option<TabSession>,
        window: &mut Window,
        cx: &mut Context<MainView>,
    ) {
        let Some(had) = had else {
            self.opened(file, opened, window, cx);
            return;
        };
        self.in_place = had.in_place;
        self.follow = had.follow;
        self.bar.update(cx, |bar, _| bar.bring_back(&had.chips));
        self.opened(file, opened, window, cx);
        let is_split = !had.in_place && self.bar.read(cx).chips().iter().any(|chip| chip.on);
        let Some(log) = &mut self.log else { return };
        log.returning.marks = had
            .marks
            .iter()
            .map(|(first, last)| first - 1..*last)
            .collect();
        log.returning
            .marks
            .sort_unstable_by_key(|range| Reverse(range.start));
        if !had.follow {
            let index = |line: u64| line.saturating_sub(1);
            log.returning.upper = Some(index(had.top));
            log.returning.lower = had.lower_top.filter(|_| is_split).map(index);
        }
    }

    /// What the session has of it. `None` without a file, or if the path of
    /// that is no text, or means nothing to the next start.
    fn session(&self, cx: &App) -> Option<TabSession> {
        let (Some(file), Some(log)) = (&self.file, &self.log) else {
            return None;
        };
        if is_of_this_process(&file.full) {
            return None;
        }
        let chips = self.bar.read(cx).chips().iter().map(|chip| ChipSession {
            text: chip.text.clone(),
            exclude: chip.role == Role::Exclude,
            regex: chip.regex,
            match_case: chip.case,
            on: chip.on,
            color: chip.color,
        });
        Some(TabSession {
            path: file.full.to_str()?.to_string(),
            stamp: NOT_STAMPED,
            chips: chips.collect(),
            in_place: self.in_place,
            follow: self.follow,
            marks: log.kept_marks(),
            top: log.kept_top(Pane::Log, cx).unwrap_or(1),
            lower_top: log.kept_top(Pane::Matches, cx),
        })
    }

    /// Marks the lines selected in the search pane, or the line clicked last,
    /// or takes their marks away if each has one. Of the lines the pane shows
    /// only. Nothing without a log, or while a dialog is shown.
    fn toggle_mark(&mut self, window: &mut Window, cx: &mut Context<MainView>) {
        if window.has_active_dialog(cx) {
            return;
        }
        self.note_focus(window, cx);
        let pane = self.search_pane();
        let Some(log) = &mut self.log else { return };
        let Some(view) = log.pane(pane).map(|view| view.read(cx)) else {
            return;
        };
        let Some(rows) = view.selected_lines() else {
            return;
        };
        let source = view.source();
        let lines = source.number(rows.start)..source.number(rows.end - 1) + 1;
        let shown = log.shown_matches(pane, self.in_place).cloned();
        log.change_marks(|marks| marks.toggle_all(lines, shown.as_ref()), cx);
    }

    /// Takes every mark away, unless a dialog is shown.
    fn clear_marks(&mut self, window: &mut Window, cx: &mut Context<MainView>) {
        if window.has_active_dialog(cx) {
            return;
        }
        if let Some(log) = &mut self.log {
            log.returning.marks.clear();
            log.change_marks(Marks::clear, cx);
        }
    }

    /// Goes to the next or the previous marked line that the search pane
    /// shows, as `Go to Line` does. Nothing without a log, or while a dialog is
    /// shown.
    fn go_to_mark(
        &mut self,
        direction: Direction,
        window: &mut Window,
        cx: &mut Context<MainView>,
    ) {
        if window.has_active_dialog(cx) {
            return;
        }
        self.note_focus(window, cx);
        let pane = self.search_pane();
        let Some(log) = &self.log else { return };
        let Some(view) = log.pane(pane).cloned() else {
            return;
        };
        let shown = log.shown_matches(pane, self.in_place);
        let read = view.read(cx);
        let line = in_whole_log(read).start.line;
        let found = match direction {
            // The top line counts, too, if nothing but the position chose it.
            Direction::Forward if read.chosen_place().is_none() => log.marks.next(line, shown),
            Direction::Forward => log.marks.next(line + 1, shown),
            Direction::Backward => log.marks.previous(line, shown),
        };
        let Some(found) = found else { return };
        let row = shown.map_or(found, |matches| matches.rank(found));
        view.update(cx, |view, cx| view.go_to_line(row, cx));
        self.pressed(pane, row, cx);
    }

    /// Switches `Follow` on or off, if a log is on screen and no dialog is
    /// shown.
    fn switch_follow(&mut self, window: &mut Window, cx: &mut Context<MainView>) {
        if self.log.is_none() || window.has_active_dialog(cx) {
            return;
        }
        // A changed text is searched from where the panes are then.
        self.origin = None;
        self.set_follow(!self.follow, cx);
    }

    /// Keeps the panes on screen at their ends from now on, or leaves them
    /// where they are.
    fn set_follow(&mut self, follow: bool, cx: &mut Context<MainView>) {
        self.follow = follow;
        if let Some(log) = &mut self.log {
            log.returning.upper = None;
            log.returning.lower = None;
            for pane in [Pane::Log, Pane::Matches] {
                if let Some(view) = log.pane(pane) {
                    view.update(cx, |view, cx| view.keep_at_end(follow, cx));
                }
            }
            // Nothing of before moves a pane.
            log.upper_was = None;
            // On screen, the lower pane would be at its end, too.
            let lines = log.line_count;
            if let Some(lower) = &mut log.lower
                && let Some(gone) = &mut lower.gone
            {
                let viewport = lower.view.read(cx).viewport();
                gone.fixed.line = lines.saturating_sub(1);
                gone.fixed.height = viewport.height - viewport.line_height;
            }
            if !follow {
                log.fixed = None;
                if let Some(lower) = &mut log.lower {
                    lower.fixed = None;
                }
            }
        }
        self.sync_menus(cx);
        cx.notify();
    }

    /// Switches between split and in place, unless a dialog is shown.
    fn switch_mode(&mut self, window: &mut Window, cx: &mut Context<MainView>) {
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
    fn sync_lower(&mut self, window: &mut Window, cx: &mut Context<MainView>) {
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
    fn bring_lower(&mut self, window: &mut Window, cx: &mut Context<MainView>) {
        let Some(log) = &mut self.log else { return };
        // The upper pane has the height it had then again.
        if let Some(place) = log.upper_was.take() {
            log.view.update(cx, |view, cx| view.put_back(place, cx));
        }
        let upper = log.view.read(cx);
        // It waits at its first line for its own top line.
        let anchor = match log.returning_top(Pane::Matches, cx) {
            Some(_) => 0,
            None => Fixed::of(upper).line,
        };
        let upper_moves = upper.moves();
        if log.lower.is_none() {
            let style = self.style.clone();
            let highlights = log.highlights.1.clone();
            let hits = log.hits.clone();
            let marks = log.marks.clone();
            let rules = cx.global::<Rules>().colors().clone();
            let view = cx.new(|cx| {
                let mut view = LogView::new(Rc::new(SyntheticLog::new(0)), style, cx);
                view.set_rules(rules, cx);
                view.set_highlights(highlights, cx);
                view.set_hits(hits, cx);
                view.set_marks(Some(marks), cx);
                view
            });
            let copy_failed = subscribe_copy_failed(&view, window, cx);
            let followed = follow_pane(self.id, Pane::Matches, &view, cx);
            log.lower = Some(Lower {
                view,
                matches: Matches::new([], 0),
                fixed: None,
                before_bar: None,
                shown: false,
                gone: None,
                copy_failed,
                _followed: followed,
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
                lines: None,
                placed: false,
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
                    lines: None,
                    placed: false,
                }
            }
        });
        lower.shown = true;
        let follow = self.follow;
        lower
            .view
            .update(cx, |view, cx| view.keep_at_end(follow, cx));
        log.push_lower(false, cx);
        cx.notify();
    }

    /// Takes the lower pane off screen, and gives its keys to the upper pane.
    fn hide_lower(&mut self, window: &mut Window, cx: &mut Context<MainView>) {
        let follow = self.follow;
        let Some(log) = &mut self.log else { return };
        log.returning.lower = None;
        let upper = log.view.read(cx);
        let upper_moves = upper.moves();
        // Not while it has yet to get to its place, or is kept at the end.
        let is_placed = log.returning_top(Pane::Log, cx).is_none()
            && log.fixed.as_ref().is_none_or(|fixed| fixed.placed);
        let place = (is_placed && !follow).then(|| upper.place());
        let Some(lower) = log.lower.as_mut().filter(|lower| lower.shown) else {
            return;
        };
        log.upper_was = place;
        let view = lower.view.read(cx);
        let fixed = lower
            .fixed
            .take()
            .filter(|fixed| fixed.moves == view.moves())
            .unwrap_or_else(|| Fixed::of(view));
        let focused = view.focus_handle(cx).is_focused(window);
        lower.gone = Some(Gone { fixed, upper_moves });
        lower.shown = false;
        lower.before_bar = None;
        lower.matches = Matches::new([], 0);
        // It lets go of its lines. Copying holds them as long as it needs.
        lower.view.update(cx, |view, cx| {
            view.keep_at_end(false, cx);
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
    fn pressed(&mut self, pane: Pane, line: u64, cx: &mut Context<MainView>) {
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
    fn focus_last_pane(&mut self, window: &mut Window, cx: &mut Context<MainView>) {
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

    /// Gives the keys to a log or a tab that was just shown, once no dialog
    /// has them.
    /// A dialog that has faded gives them back to what had them before it,
    /// which may be off screen by now: a log shown earlier, or the window
    /// without a log.
    fn take_due_keys(&mut self, window: &mut Window, cx: &mut Context<MainView>) {
        if window.has_active_dialog(cx) {
            return;
        }
        if self.log.is_none() {
            if mem::take(&mut self.keys_due) {
                self.focus_handle.focus(window, cx);
            }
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

    /// Gives the keys to the pane that had them last, or to the window without
    /// a log, as nothing has them. A dialog sees to its own.
    fn take_lost_keys(&mut self, window: &mut Window, cx: &mut Context<MainView>) {
        if window.has_active_dialog(cx) {
            return;
        }
        if self.log.is_some() {
            self.focus_last_pane(window, cx);
        } else {
            self.focus_handle.focus(window, cx);
        }
        // gpui draws no frame for keys that are given after they were lost.
        window.defer(cx, |window, _| window.refresh());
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
    fn focus_pane(&mut self, pane: Pane, window: &mut Window, cx: &mut Context<MainView>) {
        if let Some(view) = self.log.as_ref().and_then(|log| log.pane(pane)) {
            view.focus_handle(cx).focus(window, cx);
        }
    }

    /// Gives the keys to the pane that does not have them, if both are on screen.
    fn focus_other_pane(&mut self, window: &mut Window, cx: &mut Context<MainView>) {
        self.note_focus(window, cx);
        let other = match self.search_pane() {
            Pane::Log => Pane::Matches,
            Pane::Matches => Pane::Log,
        };
        self.focus_pane(other, window, cx);
    }

    /// Shows a generated log of `lines` lines.
    pub fn show_generated(&mut self, lines: u64, window: &mut Window, cx: &mut Context<MainView>) {
        let title = format!("{TITLE}: {lines} generated lines");
        let base = Base::Generated(SyntheticLog::new(lines));
        self.show(base, title, window, cx);
        self.file = None;
    }

    /// Gives the keys to the field of the filter bar, if a log is on screen
    /// and no dialog is shown.
    fn add_filter(&mut self, window: &mut Window, cx: &mut Context<MainView>) {
        if self.log.is_none() || window.has_active_dialog(cx) {
            return;
        }
        self.note_focus(window, cx);
        self.bar.update(cx, |bar, cx| bar.focus_field(window, cx));
    }

    /// Shows the find bar and gives the keys to its field, with the selected
    /// text in it if it can be. Nothing without a log, or while a dialog is
    /// shown.
    fn open_find(&mut self, window: &mut Window, cx: &mut Context<MainView>) {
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
        self.show_find_bar(cx);
    }

    /// Shows the find bar. If it was not on screen, each pane that is keeps
    /// its place of now for the next search.
    fn show_find_bar(&mut self, cx: &mut Context<MainView>) {
        if !mem::replace(&mut self.finding, true)
            && let Some(log) = &mut self.log
        {
            log.before_bar = BeforeBar::of(log.view.read(cx));
            if let Some(lower) = log.lower.as_mut().filter(|lower| lower.shown) {
                lower.before_bar = BeforeBar::of(lower.view.read(cx));
            }
        }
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
        // The replacement character stands for bytes that are not UTF-8, which
        // it does not match itself.
        let is_odd = |c: char| c.is_control() || c == char::REPLACEMENT_CHARACTER;
        (!text.is_empty() && !text.contains(is_odd)).then_some(text)
    }

    /// Cmd-G and Cmd-Shift-G: to the next hit or the previous one, with the
    /// bar shown and the keys where they are. Without a text as Cmd-F.
    fn find_next(&mut self, direction: Direction, window: &mut Window, cx: &mut Context<MainView>) {
        if self.log.is_none() || window.has_active_dialog(cx) {
            return;
        }
        if self.find_bar.read(cx).is_empty() {
            self.open_find(window, cx);
            return;
        }
        // The search comes first: it waits for the size that the panes get if
        // the bar is not shown yet.
        self.search_on(direction, window, cx);
        self.show_find_bar(cx);
    }

    /// Hides the find bar. Its keys go to the search pane.
    fn close_find(&mut self, window: &mut Window, cx: &mut Context<MainView>) {
        self.stop_search(cx);
        self.origin = None;
        self.finding = false;
        if let Some(log) = &mut self.log {
            log.before_bar = None;
            if let Some(lower) = &mut log.lower {
                lower.before_bar = None;
            }
        }
        if FindBar::has_keys(window) {
            self.focus_last_pane(window, cx);
        }
        cx.notify();
    }

    /// Stops the search that runs, if any. No notice is left.
    fn stop_search(&mut self, cx: &mut Context<MainView>) {
        self.searching = None;
        self.find_bar.update(cx, |bar, cx| bar.set_notice("", cx));
    }

    /// Searches for a changed text, from where the first of these changes
    /// was made. The notice stays until the search tells its own.
    fn search_changed(&mut self, window: &mut Window, cx: &mut Context<MainView>) {
        cx.notify();
        self.note_focus(window, cx);
        let pane = self.search_pane();
        let Some(log) = &self.log else { return };
        let Some(view) = log.pane(pane) else { return };
        let view = view.read(cx);
        let seen = Origin::seen(view);
        let is_empty = view.source().line_count() == 0;
        let origin = self.origin.take().filter(|origin| {
            origin.pane == pane && origin.seen == seen && (is_empty || !origin.was_empty)
        });
        let origin = origin.unwrap_or_else(|| Origin {
            pane,
            at: if is_empty {
                TextPosition { line: 0, column: 0 }
            } else {
                log.search_place(pane, view).start
            },
            seen,
            was_empty: is_empty,
        });
        let at = origin.at;
        self.origin = Some(origin);
        if self.find_bar.read(cx).pattern().is_some() {
            self.search(pane, at..at, Direction::Forward, window, cx);
        } else {
            self.stop_search(cx);
        }
    }

    /// Goes to the next hit or the previous one. While a search runs, only
    /// the other direction does something, from the place of that search.
    fn search_on(&mut self, direction: Direction, window: &mut Window, cx: &mut Context<MainView>) {
        if self.find_bar.read(cx).pattern().is_none() {
            return;
        }
        self.note_focus(window, cx);
        let (pane, place) = match &self.searching {
            Some(running) if running.direction == direction => return,
            Some(running) => (running.pane, running.place.clone()),
            None => {
                let pane = self.search_pane();
                let Some(log) = &self.log else { return };
                let Some(view) = log.pane(pane) else { return };
                (pane, log.search_place(pane, view.read(cx)))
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
        cx: &mut Context<MainView>,
    ) {
        let (Some(log), Some((pattern, _))) = (&self.log, self.find_bar.read(cx).pattern()) else {
            return;
        };
        let is_filtered = pane == Pane::Matches || self.in_place;
        let mut searching = Searching {
            search: None,
            pane,
            place,
            direction,
            chips: is_filtered.then(|| (log.key.clone(), None)),
            lines: log.base.line_count(),
            partial: false,
            started: cx.background_executor().now(),
            laid_out: self.finding,
        };
        searching.start_if_ready(log, pattern, self.in_place);
        self.searching = Some(searching);
        self.watch_next_frame(window, cx);
    }

    /// Stops a search among shown lines once other chips are on.
    fn stop_outdated_search(&mut self, cx: &mut Context<MainView>) {
        let (Some(log), Some(running)) = (&self.log, &self.searching) else {
            return;
        };
        let outdated = running.chips.as_ref().is_some_and(|(on, shown)| {
            *on != key_of(self.bar.read(cx).chips())
                || shown
                    .as_ref()
                    .is_some_and(|shown| *shown != log.applied.key)
        });
        if outdated {
            self.stop_search(cx);
        }
    }

    /// Looks at the search that runs: takes its outcome, or tells how far it
    /// is. Gives whether something changed on screen, and `None` if no
    /// search runs. Only between two frames, so that the panes have their
    /// size.
    fn follow_search(&mut self, cx: &mut Context<MainView>) -> Option<bool> {
        self.searching.as_ref()?;
        self.stop_outdated_search(cx);
        let (Some(running), Some(log)) = (&mut self.searching, &self.log) else {
            return Some(true);
        };
        if let Some((pattern, _)) = self.find_bar.read(cx).pattern() {
            running.start_if_ready(log, pattern, self.in_place);
        }
        if !running.laid_out {
            return Some(false);
        }
        let Some(result) = running.search.as_ref().and_then(Search::result) else {
            let now = cx.background_executor().now();
            if now.duration_since(running.started) >= SEARCH_SHOWN_AFTER {
                let searched = running.search.as_ref().map_or(0, Search::searched);
                let notice = status::searching(searched, running.lines);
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
    fn go_to_hit(&mut self, pane: Pane, hit: &Hit, cx: &mut Context<MainView>) {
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
            origin.was_empty = false;
        }
        self.origin = origin;
        self.pressed(pane, line, cx);
    }

    /// Colors the hits in every pane while the find bar is shown.
    fn color_hits(&mut self, cx: &mut Context<MainView>) {
        let (color, current_color) = (find_color(cx), current_hit_color(cx));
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

    /// Whether a read of its file failed, which ended following it.
    fn is_unreadable(&self) -> bool {
        let watched = self.log.as_ref().and_then(|log| log.watched.as_ref());
        watched.is_some_and(|watched| watched.following.error().is_some())
    }

    /// Opens the file in the background, and shows it in place of the log on
    /// screen. Replaces a file still being opened.
    fn open_file(&mut self, path: PathBuf, window: &mut Window, cx: &mut Context<MainView>) {
        let watch = app::watch_options(cx);
        let work = cx.background_spawn(async move {
            let file = TabFile::new(path);
            let opened = open(&file.path, watch);
            (file, opened)
        });
        let id = self.id;
        self.asked = true;
        // Dropping the task of an earlier file stops it.
        self.opening = Some(cx.spawn_in(window, async move |this, cx| {
            let (file, opened) = work.await;
            let _ = this.update_in(cx, |this, window, cx| {
                let Some(tab) = this.tab(id) else { return };
                tab.opening = None;
                match opened {
                    Ok(opened) => tab.opened(file, opened, window, cx),
                    Err(error) => cannot_open(&[(file, error)], window, cx),
                }
            });
        }));
    }

    /// Takes the colors and fonts of the theme, for the log on screen and the
    /// logs shown later.
    fn restyle(&mut self, cx: &mut Context<MainView>) {
        self.style = log_style(cx);
        if let Some(log) = &self.log {
            for view in log.views() {
                let style = self.style.clone();
                view.update(cx, |view, cx| view.set_style(style, cx));
            }
            log.push_strips(cx);
        }
    }

    /// Has every pane color what the rules match.
    fn push_rules(&mut self, cx: &mut Context<MainView>) {
        let rules = cx.global::<Rules>().colors().clone();
        for view in self.log.iter().flat_map(Log::views) {
            let rules = rules.clone();
            view.update(cx, |view, cx| view.set_rules(rules, cx));
        }
    }

    /// Shows the dialog `Highlighters`, unless a dialog is shown.
    fn edit_rules(&mut self, window: &mut Window, cx: &mut Context<MainView>) {
        if window.has_active_dialog(cx) {
            return;
        }
        self.note_focus(window, cx);
        highlighters::open(window, cx);
    }

    /// Asks for a line to go to, if a log is on screen and no dialog is
    /// shown.
    fn ask_for_line(&mut self, window: &mut Window, cx: &mut Context<MainView>) {
        if self.log.is_none() || window.has_active_dialog(cx) {
            return;
        }
        self.note_focus(window, cx);
        let form = cx.new(|cx| Form::new(window, cx));
        let main = cx.weak_entity();
        let tab = self.id;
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
                        .child(
                            div()
                                .size_full()
                                .key_context(go_to_line::CANCEL_CONTEXT)
                                .child(DialogClose::new().trigger(|button| button.label("Cancel"))),
                        )
                        // As wide as `Cancel`.
                        .child(div().size_full().child(go)),
                )
                .on_ok(move |_, window, cx| {
                    let typed = ok_form.read(cx).text(cx);
                    let went = main.update(cx, |main, cx| {
                        main.tab(tab)
                            .map_or(Ok(()), |tab| tab.go_to_line(&typed, cx))
                    });
                    match went {
                        Ok(Err(message)) => {
                            ok_form.update(cx, |form, cx| form.refuse(message, cx));
                            false
                        }
                        // Gone to the line, or the window is gone.
                        Ok(Ok(())) | Err(_) => {
                            // At once, not after the dialog has faded.
                            let _ = main.update(cx, |main, cx| {
                                if let Some(tab) = main.tab(tab) {
                                    tab.focus_last_pane(window, cx);
                                }
                            });
                            true
                        }
                    }
                })
        });
        self.go_to_line = Some(id);
    }

    /// Goes to the line in `typed`, with the lines found by now, or tells
    /// why not.
    fn go_to_line(&mut self, typed: &str, cx: &mut Context<MainView>) -> Result<(), String> {
        self.update_log(cx);
        let chips = self.bar.read(cx).chips().to_vec();
        let Some(log) = &mut self.log else {
            return Ok(());
        };
        log.follow_chips(&chips);
        let line = go_to_line::parse(typed).ok_or(go_to_line::INVALID)?;
        if line > log.line_count {
            let indexing = !log.indexed;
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

    /// Shows a file that was just opened.
    fn opened(
        &mut self,
        file: TabFile,
        opened: Opened,
        window: &mut Window,
        cx: &mut Context<MainView>,
    ) {
        let name = name_of(&file.path);
        match opened {
            Opened::AsItIs(indexing) => {
                let shown = indexing.progress();
                let snapshot = indexing.snapshot();
                self.show(Base::File(snapshot), name, window, cx);
                if let Some(log) = &mut self.log {
                    log.right = status::indexing(shown).into();
                    log.indexing = Some(indexing);
                    log.indexed = false;
                    log.shown = shown;
                }
            }
            Opened::Watched(following, news) => {
                let snapshot = following.snapshot();
                let shown = snapshot.progress();
                self.show(Base::File(snapshot), name, window, cx);
                let id = self.id;
                let draw = cx.spawn_in(window, async move |this, cx| {
                    loop {
                        news.come().await;
                        // The next frame takes all that came until then.
                        let told = this.update_in(cx, |this, window, cx| {
                            if let Some(tab) = this.tab(id) {
                                tab.changed(window, cx);
                            }
                        });
                        if told.is_err() {
                            return;
                        }
                    }
                });
                if let Some(log) = &mut self.log {
                    log.watched = Some(Watched {
                        following,
                        _draw: draw,
                    });
                    log.begin(shown);
                }
            }
        }
        self.file = Some(file);
        self.changed(window, cx);
    }

    /// Shows `base` from its first line, in place of the log on screen.
    fn show(&mut self, base: Base, title: String, window: &mut Window, cx: &mut Context<MainView>) {
        let style = self.style.clone();
        let line_count = base.line_count();
        let source = base.source();
        let follow = self.follow;
        let rules = cx.global::<Rules>().colors().clone();
        let view = cx.new(|cx| {
            let mut view = LogView::new(source, style, cx);
            view.set_rules(rules, cx);
            view.keep_at_end(follow, cx);
            view
        });
        // The line asked for was one of the log that goes.
        self.close_go_to_line(window, cx);
        self.last_pane = Pane::Log;
        self.stop_search(cx);
        self.origin = None;
        // With the next frame, unless a dialog that tells of an error has
        // them.
        self.keys_due = true;
        let copy_failed = subscribe_copy_failed(&view, window, cx);
        let followed = follow_pane(self.id, Pane::Log, &view, cx);
        self.title = title.into();
        if self.in_front {
            window.set_window_title(&self.title);
        }
        self.replaced.retain(|(view, _)| view.upgrade().is_some());
        if let Some(old) = self.log.take() {
            self.replaced.extend(old.replaced());
        }
        self.logs += 1;
        self.log = Some(Log {
            id: self.logs,
            view,
            base,
            line_count,
            version: 0,
            right: SharedString::default(),
            file_notice: None,
            indexing: None,
            watched: None,
            indexed: true,
            first_len: 0,
            shown: Progress {
                indexed: 0,
                total: 0,
            },
            copy_failed,
            _followed: followed,
            lower: None,
            scans: HashMap::new(),
            key: Vec::new(),
            applied: Applied::default(),
            previous: Applied::default(),
            combining: None,
            fixed: None,
            before_bar: None,
            upper_was: None,
            highlights: Default::default(),
            hits: None,
            marks: Rc::default(),
            mark_ranges: OnceCell::new(),
            returning: ReturningLines::default(),
        });
        if let Some(log) = &self.log {
            log.push_strips(cx);
        }
        cx.notify();
    }

    /// Takes the lines indexed since the last frame, if there are more, and
    /// the outcome of indexing once it has ended. Or shows a watched file
    /// anew that was loaded again.
    fn update_log(&mut self, cx: &mut Context<MainView>) {
        let Some(log) = &mut self.log else { return };
        if let Some(Watched { following, .. }) = &log.watched {
            log.file_notice = match following.error() {
                Some(_) => Some(status::FILE_UNREADABLE),
                None => status::file_status(following.status()),
            };
            let snapshot = following.snapshot();
            if snapshot.generation() != log.base.generation() {
                self.loaded_again(snapshot, cx);
            } else if snapshot.progress() != log.shown {
                log.go_on(snapshot, self.in_place, cx);
            }
            return;
        }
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
            log.indexed = true;
        } else {
            if progress != log.shown {
                log.right = status::indexing(progress).into();
                log.show(indexing.snapshot(), progress, self.in_place, cx);
            }
            log.indexing = Some(indexing);
        }
    }

    /// Shows a watched file that was cut, rewritten or replaced, from its
    /// first line. The panes stay, and whatever has the keys keeps them.
    /// Nothing found in the earlier lines counts.
    fn loaded_again(&mut self, snapshot: FileLog, cx: &mut Context<MainView>) {
        self.stop_search(cx);
        self.origin = None;
        self.before = None;
        self.logs += 1;
        if let Some(log) = &mut self.log {
            log.id = self.logs;
            log.start_over(snapshot, cx);
        }
    }

    /// Scans the log for the chips that are on, and shows what they found
    /// so far.
    fn update_filters(&mut self, window: &mut Window, cx: &mut Context<MainView>) {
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
        log.advance_scans(cx.background_executor().now());
        let counts = log.counts(&chips);
        self.bar.update(cx, |bar, _| bar.set_counts(counts));
        self.combine(window, cx);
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
    fn put_back(&mut self, before: Before, cx: &mut Context<MainView>) {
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
    fn combine(&mut self, window: &mut Window, cx: &mut Context<MainView>) {
        let Some(log) = &mut self.log else { return };
        if log.key.is_empty() {
            log.show_all_without_chips(self.in_place, cx);
            return;
        }
        let next = log.next_applied();
        if log.applied.key == next.key && log.applied.stamp == next.stamp {
            log.combining = None;
            log.applied.complete = next.complete;
            return;
        }
        if let Some(combining) = &log.combining
            && combining.applied.key == log.key
        {
            // Its result is shown, and then the newer matches are combined.
            return;
        }
        let sets: Vec<(Role, Matches)> = log
            .sets()
            .map(|(role, matches)| (role, matches.clone()))
            .collect();
        let lines = log.base.line_count();
        // The lines of what is shown stay, and only those after are looked
        // at, while the same chips are on.
        let earlier = log
            .applied
            .matches
            .clone()
            .filter(|_| log.applied.key == log.key);
        let good = log.applied.good;
        let work = cx.background_spawn(async move {
            let sets: Vec<(Role, &Matches)> = sets.iter().map(|(role, set)| (*role, set)).collect();
            match earlier {
                Some(earlier) => combine_after(&sets, lines, &earlier.first(good)),
                None => combine(&sets, lines),
            }
        });
        let (tab, id) = (self.id, log.id);
        let task = cx.spawn_in(window, async move |this, cx| {
            let matches = work.await;
            let _ = this.update_in(cx, |this, window, cx| {
                if let Some(tab) = this.tab(tab) {
                    tab.combined(id, matches, window, cx);
                }
            });
        });
        log.combining = Some(Combining {
            applied: next,
            _task: task,
        });
    }

    fn combined(
        &mut self,
        id: u64,
        matches: Matches,
        window: &mut Window,
        cx: &mut Context<MainView>,
    ) {
        let Some(log) = &mut self.log else { return };
        if log.id != id {
            return;
        }
        let Some(combining) = log.combining.take() else {
            return;
        };
        let applied = Applied {
            matches: Some(matches),
            ..combining.applied
        };
        log.apply(applied, self.in_place, cx);
        self.changed(window, cx);
    }

    /// Draws again at the next frame if indexing, a scan or a search went
    /// on, and looks again at the frame after that otherwise.
    fn watch_next_frame(&mut self, window: &mut Window, cx: &mut Context<MainView>) {
        if self.watching {
            return;
        }
        self.watching = true;
        let (this, id) = (cx.weak_entity(), self.id);
        window.on_next_frame(move |window, cx| {
            let _ = this.update(cx, |this, cx| {
                if let Some(tab) = this.tab(id) {
                    tab.watching = false;
                    tab.look(window, cx);
                    // A tab that is not in front goes on without a frame.
                    this.session_changed(cx);
                }
            });
        });
    }

    /// Between two frames: whether to draw, or for a tab that is not in front
    /// whether to go on.
    fn look(&mut self, window: &mut Window, cx: &mut Context<MainView>) {
        if !self.in_front {
            let ended = self.log.as_ref().and_then(Log::ended);
            if mem::take(&mut self.due) || ended == Some(true) {
                self.go_on_behind(window, cx);
            }
            if self.log.as_ref().is_some_and(|log| log.ended().is_some()) {
                self.watch_next_frame(window, cx);
            }
            return;
        }
        let searched = self.follow_search(cx);
        let Some(log) = &self.log else { return };
        match (log.news(cx.background_executor().now()), searched) {
            (Some(true), _) | (_, Some(true)) => cx.notify(),
            (None, None) => {}
            _ => self.watch_next_frame(window, cx),
        }
    }

    /// Has the next frame show what came. A tab that is not in front draws
    /// nothing, and takes it between two frames.
    fn changed(&mut self, window: &mut Window, cx: &mut Context<MainView>) {
        if self.in_front {
            cx.notify();
        } else {
            self.due = true;
            self.watch_next_frame(window, cx);
        }
    }

    /// Takes the lines indexed and what the scans found while the tab is not
    /// in front, and starts the scans that are due. The lines that pass are
    /// combined only once no scan runs. A search waits with what it found.
    fn go_on_behind(&mut self, window: &mut Window, cx: &mut Context<MainView>) {
        self.update_log(cx);
        let chips = self.bar.read(cx).chips().to_vec();
        let Some(log) = &mut self.log else { return };
        log.follow_chips(&chips);
        log.advance_scans(cx.background_executor().now());
        if log.scans.values().all(|scan| scan.running.is_none()) {
            self.combine(window, cx);
        }
        if let Some(log) = &mut self.log {
            log.take_returning(self.in_place, cx);
        }
    }

    /// Another tab comes to the front.
    fn leave(&mut self, window: &mut Window, cx: &mut Context<MainView>) {
        self.note_focus(window, cx);
        self.close_go_to_line(window, cx);
        // A chip may have changed since the last frame.
        self.update_filters(window, cx);
        // A selection that is dragged would scroll on by itself.
        for view in self.log.iter().flat_map(Log::views) {
            view.update(cx, |view, _| view.release());
        }
        if let Some(running) = &mut self.searching {
            // The window may have another size when the tab comes back.
            running.laid_out = false;
        }
        self.in_front = false;
        self.changed(window, cx);
    }

    /// The window shows this tab from now on.
    fn come_to_front(&mut self, window: &mut Window, cx: &mut Context<MainView>) {
        self.in_front = true;
        self.keys_due = true;
        self.take_due_keys(window, cx);
        window.set_window_title(&self.title);
        self.sync_menus(cx);
        cx.notify();
    }

    fn close_go_to_line(&mut self, window: &mut Window, cx: &mut Context<MainView>) {
        if let Some(id) = self.go_to_line.take() {
            window.close_dialog_by_id(id, cx);
        }
    }

    fn is_scanning_or_indexing(&self, cx: &App) -> bool {
        let now = cx.background_executor().now();
        self.log.as_ref().is_some_and(|log| log.news(now).is_some())
    }

    /// Sets the menus anew if what they show of the tab in front changed.
    fn sync_menus(&self, cx: &mut App) {
        if self.in_front {
            let item = self.log.as_ref().map_or(ScanItem::Grey, Log::scan_item);
            app::sync_menus(self.window, (self.in_place, item, self.follow), cx);
        }
    }

    /// `Stop Filtering` or `Continue Filtering`, as the menu shows it.
    /// Nothing while the item is grey or a dialog is shown.
    fn stop_or_continue(&mut self, window: &mut Window, cx: &mut Context<MainView>) {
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

    /// Takes all that is new, before a frame shows the tab.
    fn update(&mut self, window: &mut Window, cx: &mut Context<MainView>) {
        self.note_focus(window, cx);
        self.update_log(cx);
        self.update_filters(window, cx);
        if let Some(log) = &mut self.log {
            log.take_returning(self.in_place, cx);
        }
        self.take_due_keys(window, cx);
        self.sync_menus(cx);
        let search_pane = self.search_pane();
        self.origin.take_if(|origin| origin.pane != search_pane);
        if let Some(running) = &mut self.searching {
            running.laid_out |= self.finding;
        }
        if self.searching.is_some() || self.is_scanning_or_indexing(cx) {
            self.watch_next_frame(window, cx);
        }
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
        self.version += 1;
        self.push(false, in_place, cx);
    }

    /// Notes how far a watched file is indexed when its lines come on screen
    /// first.
    fn begin(&mut self, progress: Progress) {
        self.first_len = progress.total;
        self.indexed = false;
        self.note_progress(progress);
    }

    fn note_progress(&mut self, progress: Progress) {
        self.shown = progress;
        // The total gets less if the file has fewer bytes than its length told.
        self.indexed |= progress.indexed >= self.first_len.min(progress.total);
        self.right = if self.indexed {
            status::size(progress.total)
        } else {
            status::indexing(progress)
        }
        .into();
    }

    /// Shows what is new in a watched file.
    fn go_on(&mut self, file: FileLog, in_place: bool, cx: &mut App) {
        let progress = file.progress();
        if progress.indexed == self.shown.indexed && file.line_count() == self.line_count {
            // It got longer, and nothing of that is indexed yet.
            self.base = Base::File(file);
        } else {
            for scan in self.scans.values_mut() {
                // What could not be read may have been cut only for a moment.
                scan.failed = false;
            }
            self.show(file, progress, in_place, cx);
        }
        self.note_progress(progress);
    }

    /// Shows another load of a watched file, in the panes there are.
    fn start_over(&mut self, file: FileLog, cx: &mut App) {
        let progress = file.progress();
        self.line_count = file.line_count();
        self.base = Base::File(file);
        self.version += 1;
        self.begin(progress);
        self.scans.clear();
        self.applied = Applied::default();
        self.previous = Applied::default();
        self.combining = None;
        self.fixed = None;
        self.before_bar = None;
        self.upper_was = None;
        self.returning = ReturningLines::default();
        let source = self.base.source();
        self.view.update(cx, |view, cx| view.start_over(source, cx));
        if let Some(lower) = &mut self.lower {
            lower.fixed = None;
            lower.before_bar = None;
            lower.gone = None;
            lower.matches = Matches::new([], 0);
            lower.view.update(cx, |view, cx| {
                view.start_over(Rc::new(SyntheticLog::new(0)), cx);
            });
        }
        self.push_strips(cx);
        self.change_marks(Marks::clear, cx);
    }

    /// Changes the marks, and shows them in every pane.
    fn change_marks(&mut self, change: impl FnOnce(&mut Marks), cx: &mut App) {
        // Once no pane has them they are changed in place, not copied.
        for view in self.views() {
            view.update(cx, |view, cx| view.set_marks(None, cx));
        }
        change(Rc::make_mut(&mut self.marks));
        self.mark_ranges = OnceCell::new();
        for view in self.views() {
            let marks = self.marks.clone();
            view.update(cx, |view, cx| view.set_marks(Some(marks), cx));
        }
    }

    /// Brings back what a start has yet to, as far as the log has the lines
    /// by now, and every chip that is on has looked at them. After
    /// `Log::follow_chips`.
    fn take_returning(&mut self, in_place: bool, cx: &mut App) {
        self.take_returning_marks(cx);
        for pane in [Pane::Log, Pane::Matches] {
            let (Some(line), Some(view)) = (self.returning_top(pane, cx), self.pane(pane)) else {
                continue;
            };
            let moves = view.read(cx).moves();
            let is_filtered = in_place || pane == Pane::Matches;
            if is_filtered && self.applied.key != self.key {
                continue;
            }
            let lines = self
                .shown_matches(pane, in_place)
                .map_or(self.line_count, Matches::scanned);
            let has_all = self.indexed && lines >= self.line_count;
            if lines <= line && !has_all {
                continue;
            }
            // Until the log is indexed to its end, there may be too few lines
            // below it. So it is fixed there.
            let fixed = Some(Fixed {
                line,
                height: 0.,
                selection: None,
                moves,
                lines: None,
                placed: false,
            });
            match (pane, &mut self.lower) {
                (Pane::Matches, Some(lower)) => {
                    lower.fixed = fixed;
                    self.returning.lower = None;
                    self.push_lower(false, cx);
                }
                _ => {
                    self.fixed = fixed;
                    self.returning.upper = None;
                    self.push_upper(false, in_place, cx);
                }
            }
        }
    }

    /// Marks the lines there are by now. Once the log is indexed, the others
    /// are left out.
    fn take_returning_marks(&mut self, cx: &mut App) {
        let lines = self.line_count;
        let mut marks = mem::take(&mut self.returning.marks);
        let mut ready = Vec::new();
        while let Some(range) = marks.pop_if(|range| range.start < lines) {
            ready.push(range.start..range.end.min(lines));
            if range.end > lines {
                marks.push(lines..range.end);
            }
        }
        if !ready.is_empty() {
            let mark = |marks: &mut Marks| ready.into_iter().for_each(|range| marks.mark(range));
            self.change_marks(mark, cx);
        }
        if !self.indexed {
            self.returning.marks = marks;
        }
    }

    /// The line that `pane` has yet to go to after a start. `None` once it
    /// was moved.
    fn returning_top(&self, pane: Pane, cx: &App) -> Option<u64> {
        let line = match pane {
            Pane::Log => self.returning.upper,
            Pane::Matches => self.returning.lower,
        };
        let view = self.pane(pane);
        line.filter(|_| view.is_none_or(|view| view.read(cx).moves() == 0))
    }

    /// The top line of `pane` for the session, counted from 1. `None` if the
    /// pane is not on screen.
    fn kept_top(&self, pane: Pane, cx: &App) -> Option<u64> {
        if let Some(line) = self.returning_top(pane, cx) {
            return Some(line.saturating_add(1));
        }
        let view = self.pane(pane)?.read(cx);
        let source = view.source();
        let last = source.line_count().checked_sub(1);
        let top = last.map(|last| source.number(view.position().line.min(last)));
        Some(top.unwrap_or(0) + 1)
    }

    /// The marks for the session, also those that are yet to come back. None
    /// if they are too many.
    fn kept_marks(&self) -> Vec<(u64, u64)> {
        let ranges = self
            .mark_ranges
            .get_or_init(|| self.marks.ranges(MOST_MARK_RANGES));
        let Some(mut ranges) = ranges.clone() else {
            return Vec::new();
        };
        for range in self.returning.marks.iter().rev() {
            match ranges.last_mut() {
                Some(last) if range.start <= last.end => last.end = last.end.max(range.end),
                _ => ranges.push(range.clone()),
            }
        }
        if ranges.len() > MOST_MARK_RANGES {
            return Vec::new();
        }
        ranges
            .into_iter()
            .map(|range| (range.start + 1, range.end))
            .collect()
    }

    /// Makes room for what the chips that are on will find, and stops the
    /// scans of chips that are gone, changed or off.
    fn follow_chips(&mut self, chips: &[Chip]) {
        let versions: HashSet<u64> = chips.iter().map(|chip| chip.version).collect();
        self.scans.retain(|version, _| versions.contains(version));
        for chip in chips.iter().filter(|chip| chip.on) {
            let scan = self.scans.entry(chip.version).or_insert_with(|| ChipScan {
                pattern: chip.pattern.clone(),
                changes: chip.changes,
                running: None,
                matches: Matches::new([], 0),
                good: 0,
                version: 0,
                done_once: false,
                failed: false,
                mended: 0,
                stopped: false,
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
                scan.running = None;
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
    fn advance_scans(&mut self, now: Instant) {
        let mended = self.base.mended();
        for (version, scan) in &mut self.scans {
            let on = self.key.binary_search_by_key(version, |(on, _)| *on);
            if scan.stopped || on.is_err() {
                continue;
            }
            if let Some(running) = &mut scan.running {
                let finished = running.scan.is_finished();
                running.quiet &= now.duration_since(running.started) < SCAN_SHOWN_AFTER;
                if finished || !running.quiet {
                    scan.take();
                }
                if finished && let Some(ended) = scan.running.take() {
                    match ended.scan.wait() {
                        Ok(matches) => {
                            scan.good = matches.scanned().min(ended.complete_lines);
                            scan.matches = matches;
                            scan.done_once |= ended.indexed;
                        }
                        Err(ScanError::Unreadable | ScanError::Cancelled) => scan.failed = true,
                    }
                }
            }
            // The file was cut only for a moment, and is whole again.
            scan.failed &= scan.mended == mended;
            if scan.running.is_some() || scan.failed {
                continue;
            }
            if scan.covers(&self.base, self.version) {
                scan.done_once |= self.indexed;
            } else {
                let earlier = scan.matches.first(scan.good);
                scan.mended = mended;
                scan.running = Some(Running {
                    scan: self.base.scan(&scan.pattern, &earlier),
                    started: now,
                    complete_lines: self.base.complete_lines(),
                    version: self.version,
                    indexed: self.indexed,
                    quiet: scan.done_once,
                });
            }
        }
    }

    /// Whether the scan has looked at every line of the log, which is
    /// indexed to its end. Also while it looks at what was appended since, if
    /// that does not take long.
    fn is_complete(&self, scan: &ChipScan) -> bool {
        if scan.failed || !self.indexed {
            return false;
        }
        match &scan.running {
            Some(running) => running.quiet,
            None => scan.done_once && !scan.stopped || scan.covers(&self.base, self.version),
        }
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

    /// The right text of the status bar: that the file is not at its path
    /// wins, then indexing, then the least part
    /// of the chips that scan, then `Filtering stopped`.
    fn right_text(&self) -> SharedString {
        if let Some(notice) = self.file_notice {
            return notice.into();
        }
        if !self.indexed {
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
        let scanning: Vec<u64> = self
            .key
            .iter()
            .map(|(version, _)| *version)
            .filter(|version| {
                let scan = self.scans.get(version);
                scan.is_some_and(|scan| self.is_scanning(scan))
            })
            .collect();
        for version in scanning {
            if let Some(scan) = self.scans.get_mut(&version) {
                // Dropping it cancels the work, without waiting for it.
                scan.running = None;
                scan.stopped = true;
            }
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
        let next = self.next_applied();
        self.combining = None;
        if self.applied.stamp == next.stamp {
            return;
        }
        let matches = {
            let sets: Vec<(Role, &Matches)> = self.sets().collect();
            let earlier = earlier.first(self.applied.good);
            combine_after(&sets, self.base.line_count(), &earlier)
        };
        let applied = Applied {
            matches: Some(matches),
            ..next
        };
        self.apply(applied, in_place, cx);
    }

    /// What is shown once that which the chips found so far is combined, still
    /// without the lines.
    fn next_applied(&self) -> Applied {
        let stamp = self
            .key
            .iter()
            .filter_map(|(version, _)| {
                let matches = &self.scans.get(version)?.matches;
                Some((*version, matches.scanned(), matches.len()))
            })
            .collect();
        Applied {
            key: self.key.clone(),
            stamp,
            matches: None,
            good: self.on_scans().map(|scan| scan.good).min().unwrap_or(0),
            complete: self.on_scans().all(|scan| self.is_complete(scan)),
        }
    }

    /// Whether no line passes the chips, though the log has lines and every
    /// chip that is on has looked at all of them.
    fn shows_no_match(&self) -> bool {
        !self.key.is_empty()
            && self.applied.key == self.key
            && self.applied.complete
            && self.applied.matches.as_ref().is_some_and(Matches::is_empty)
            && self.base.line_count() > 0
            && self.on_scans().all(|scan| self.is_complete(scan))
    }

    /// Whether a scan or indexing runs, and if so whether it went on since
    /// the last frame. `None` if nothing runs. A watched file tells by itself
    /// when it was indexed further.
    fn news(&self, now: Instant) -> Option<bool> {
        let mut is_running = false;
        if let Some(indexing) = &self.indexing {
            if indexing.is_finished() || indexing.progress() != self.shown {
                return Some(true);
            }
            is_running = true;
        }
        for scan in self.scans.values() {
            if let Some(running) = &scan.running {
                let went_on = if running.quiet {
                    now.duration_since(running.started) >= SCAN_SHOWN_AFTER
                } else {
                    running.scan.scanned() != scan.matches.scanned()
                };
                if went_on || running.scan.is_finished() {
                    return Some(true);
                }
                is_running = true;
            }
        }
        is_running.then_some(false)
    }

    /// Whether a scan or indexing runs, and if so whether one has ended.
    /// `None` if nothing runs.
    fn ended(&self) -> Option<bool> {
        let indexing = self.indexing.iter().map(Indexing::is_finished);
        let scans = self.scans.values().filter_map(|scan| scan.running.as_ref());
        indexing
            .chain(scans.map(|running| running.scan.is_finished()))
            .reduce(|one, other| one || other)
    }

    /// What stays of it when it goes.
    fn replaced(self) -> impl Iterator<Item = Replaced> {
        let lower = self.lower.map(|lower| (lower.view, lower.copy_failed));
        [(self.view, self.copy_failed)]
            .into_iter()
            .chain(lower)
            .map(|(view, copy_failed)| (view.downgrade(), copy_failed))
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

    /// Where a search in `pane`, which `view` shows, starts, with the lines
    /// counted in the whole log: the place from before the find bar was shown
    /// while that counts.
    fn search_place(&self, pane: Pane, view: &LogView) -> Range<TextPosition> {
        let before = match pane {
            Pane::Log => self.before_bar.as_ref(),
            Pane::Matches => self
                .shown_lower()
                .and_then(|lower| lower.before_bar.as_ref()),
        };
        before
            .filter(|before| before.changes == view.changes())
            .map_or_else(|| in_whole_log(view), |before| before.place.clone())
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
        if changed {
            self.before_bar = None;
        }
        let lines = self.indexed.then_some(self.line_count);
        let (source, matches) = if in_place {
            (self.source(), self.applied.matches.as_ref())
        } else {
            (self.base.source(), None)
        };
        let fixed = &mut self.fixed;
        place(&self.view, fixed, source, matches, changed, lines, cx);
    }

    /// Puts the lines that pass in the lower pane, if it is on screen.
    fn push_lower(&mut self, filters_changed: bool, cx: &mut App) {
        let Some(lower) = self.lower.as_mut().filter(|lower| lower.shown) else {
            return;
        };
        if filters_changed {
            lower.before_bar = None;
        }
        let matches = self
            .applied
            .matches
            .clone()
            .unwrap_or_else(|| Matches::new([], 0));
        let source = Rc::new(Filtered::new(self.base.source(), matches.clone()));
        let lines = self.indexed.then_some(self.line_count);
        place(
            &lower.view,
            &mut lower.fixed,
            source,
            Some(&matches),
            filters_changed,
            lines,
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
/// or all lines. A line that is fixed keeps its height until it has its
/// place; it is fixed when `changed` tells that other lines are shown than
/// before. Otherwise nothing moves. The log has `lines` lines, or is still
/// indexed.
fn place(
    view: &Entity<LogView>,
    fixed: &mut Option<Fixed>,
    source: Rc<dyn LineSource>,
    matches: Option<&Matches>,
    changed: bool,
    lines: Option<u64>,
    cx: &mut App,
) {
    let read = view.read(cx);
    fixed.take_if(|fixed| fixed.moves != read.moves());
    if changed {
        let fixed = fixed.get_or_insert_with(|| Fixed::of(read));
        fixed.lines = lines;
        fixed.placed = false;
    }
    let Some(kept) = fixed.as_mut().filter(|fixed| !fixed.placed) else {
        // The last line of before may pass no longer, now that it went on.
        // Also that of a click that selected nothing.
        let is_gone = read.selecting().is_some_and(|selecting| {
            let last = selecting.range().end.line;
            last >= source.line_count() || source.number(last) != read.source().number(last)
        });
        let position = read.position();
        view.update(cx, |view, cx| {
            if is_gone {
                view.show_at(source, position, None, cx);
            } else {
                view.set_source(source, cx);
            }
        });
        return;
    };
    // The pane may get another height with the next frame, which sees to it
    // that the lines go down to its lower edge.
    let viewport = Viewport {
        line_count: source.line_count(),
        height: 0.,
        ..read.viewport()
    };
    let (position, selection) = kept.place(matches, viewport);
    kept.lines = kept.lines.or(lines);
    let looked_at = matches.map_or(viewport.line_count, Matches::scanned);
    kept.placed = kept.lines.is_some_and(|lines| looked_at >= lines);
    view.update(cx, |view, cx| {
        view.show_at(source, position, selection, cx);
        kept.moves = view.moves();
    });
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
            lines: None,
            placed: false,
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

/// The place that `view` has as it is on screen, with the lines counted in
/// the whole log.
fn in_whole_log(view: &LogView) -> Range<TextPosition> {
    let place = view.search_place();
    let number = |at: TextPosition| TextPosition {
        line: view.source().number(at.line),
        ..at
    };
    number(place.start)..number(place.end)
}

/// Follows presses on the lines of `pane` and in its margin, and switches
/// `Follow` off once it is scrolled away from its end.
fn follow_pane(
    tab: u64,
    pane: Pane,
    view: &Entity<LogView>,
    cx: &mut Context<MainView>,
) -> [Subscription; 3] {
    [
        cx.subscribe(view, move |this, _, event: &Pressed, cx| {
            if let Some(tab) = this.tab(tab) {
                tab.pressed(pane, event.line, cx);
            }
        }),
        cx.subscribe(view, move |this, view, event: &MarginPressed, cx| {
            let line = view.read(cx).source().number(event.line);
            if let Some(log) = this.tab(tab).and_then(|tab| tab.log.as_mut()) {
                log.change_marks(|marks| marks.toggle(line), cx);
            }
        }),
        cx.subscribe(view, move |this, _, _: &LeftEnd, cx| {
            if let Some(tab) = this.tab(tab) {
                tab.set_follow(false, cx);
            }
        }),
    ]
}

/// Shows the dialog `Cannot copy` when copying from `view` fails.
fn subscribe_copy_failed(
    view: &Entity<LogView>,
    window: &mut Window,
    cx: &mut Context<MainView>,
) -> Subscription {
    cx.subscribe_in(view, window, |_, _, error: &CopyError, window, cx| {
        let reason = match error {
            CopyError::TooLarge => {
                let megabytes = copy_limit(cx.compositor_name()) / 1_000_000;
                format!("The selection is larger than {megabytes} MB.")
            }
            CopyError::Unreadable => "Some of the lines can no longer be read.".into(),
        };
        alert("Cannot copy".into(), reason, window, cx);
    })
}

/// Shows a dialog of the app.
pub(crate) fn alert(title: String, text: String, window: &mut Window, cx: &mut App) {
    // As many rows as they take at the very most.
    let rows = |text: &str| -> usize {
        let of_line = |line: &str| line.chars().count() / DIALOG_ROW + 1;
        text.lines().map(of_line).sum()
    };
    let height = DIALOG_ROW_HEIGHT * (rows(&title) + rows(&text)) as f32 + DIALOG_REST;
    let title = SharedString::from(title);
    let text = SharedString::from(text);
    window.open_alert_dialog(cx, move |alert, window, cx| {
        let alert = alert.title(title.clone());
        // A description that is too high is cut off. A child scrolls.
        if height <= window.viewport_size().height {
            return alert.description(text.clone());
        }
        alert.child(
            div()
                .id(ALERT_TEXT)
                .role(gpui_kit::Role::Label)
                .aria_label(text.clone())
                .text_sm()
                .text_color(cx.theme().muted_foreground)
                .child(text.clone())
                .test_support(),
        )
    });
}

/// Opens the file and starts to index it.
fn open(path: &Path, watch: Option<FollowOptions>) -> Result<Opened, OpenError> {
    let Some(options) = watch else {
        return FileLog::open_in_background(path).map(Opened::AsItIs);
    };
    let news = Arc::new(News::default());
    let tell = Arc::clone(&news);
    let following = FileLog::follow(path, options, move || tell.tell())?;
    Ok(Opened::Watched(following, news))
}

/// Opens the files of `session` and then those `given`, each once. Also tells
/// which one is to be in front: the last one given that can be opened, or
/// else the one that was.
fn open_all(
    session: Option<Session>,
    given: Vec<PathBuf>,
    watch: Option<FollowOptions>,
) -> (Vec<Returning>, usize) {
    let mut files: Vec<Returning> = Vec::new();
    let mut place = |path: PathBuf, mut had: Option<TabSession>| {
        let file = TabFile::new(path);
        if let Some(n) = files.iter().position(|other| other.file.real == file.real) {
            return (n, files[n].opened.is_ok());
        }
        if let Some(had) = had.as_mut().filter(|had| !had.stamp.holds(&file.full)) {
            // Its lines are others now.
            had.marks.clear();
            had.top = 1;
            had.lower_top = None;
        }
        let opened = open(&file.path, watch.clone());
        let is_open = opened.is_ok();
        files.push(Returning { file, opened, had });
        (files.len() - 1, is_open)
    };
    let mut front = 0;
    if let Some(session) = session {
        for (n, tab) in session.tabs.into_iter().enumerate() {
            let (at, _) = place(PathBuf::from(&tab.path), Some(tab));
            if n == session.front {
                front = at;
            }
        }
    }
    for path in given {
        if let (at, true) = place(path, None) {
            front = at;
        }
    }
    (files, front)
}

/// Whether a start does the same with both. A tab with `Follow` starts at its
/// ends, so its top lines, which move with every line that comes, do not count.
fn brings_back_the_same(one: &Session, other: &Session) -> bool {
    let is_same = |(one, other): (&TabSession, &TabSession)| {
        one == other
            || one.follow
                && *one
                    == TabSession {
                        top: one.top,
                        lower_top: one.lower_top,
                        ..other.clone()
                    }
    };
    (one.window, one.front, one.tabs.len()) == (other.window, other.front, other.tabs.len())
        && one.tabs.iter().zip(&other.tabs).all(is_same)
}

/// Where the window is, and how large what is in it. `None` while it fills
/// the screen.
fn place_of(window: &Window, _cx: &App) -> Option<WindowPlace> {
    if window.is_fullscreen() {
        return None;
    }
    #[cfg(target_os = "linux")]
    if app::is_maximized(window, _cx) {
        return None;
    }
    // Not the size of the bounds: those have the title bar, which a window
    // that opens gets on top of its size.
    let (origin, size) = (window.bounds().origin, window.viewport_size());
    Some(WindowPlace {
        x: origin.x.into(),
        y: origin.y.into(),
        width: size.width.into(),
        height: size.height.into(),
    })
}

/// The path after links are followed, or as it is if the file is gone. Two
/// paths to one file have the same.
fn real_path(path: &Path) -> PathBuf {
    fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf())
}

/// The name of the file, for the title and the dialog.
fn name_of(path: &Path) -> String {
    on_one_line(&path.file_name().map_or_else(
        || path.display().to_string(),
        |name| name.to_string_lossy().into_owned(),
    ))
}

/// A name or a path with pictures in place of its control characters, as the
/// log has them. A line break would make two lines of it.
fn on_one_line(name: &str) -> String {
    let shown = |c| match c {
        '\0'..='\x1f' => char::from_u32(0x2400 + u32::from(c)).unwrap_or(c),
        '\x7f' => '\u{2421}',
        '\u{80}'..='\u{9f}' => char::REPLACEMENT_CHARACTER,
        _ => c,
    };
    name.chars().map(shown).collect()
}

/// Tells in one dialog of the files that cannot be opened, if there are any.
fn cannot_open(failed: &[(TabFile, OpenError)], window: &mut Window, cx: &mut App) {
    let (title, text) = match failed {
        [] => return,
        [(file, error)] => (
            format!("Cannot open {}", name_of(&file.path)),
            reason(error),
        ),
        _ => {
            let lines: Vec<String> = failed
                .iter()
                .map(|(file, error)| {
                    let path = on_one_line(&file.path.display().to_string());
                    format!("{path}: {}", reason(error))
                })
                .collect();
            let title = format!("Cannot open {} files", failed.len());
            (title, lines.join("\n"))
        }
    };
    alert(title, text, window, cx);
}

fn find_color(cx: &App) -> Hsla {
    if cx.theme().is_dark() {
        hsla(80. / 360., 1., 0.22, 1.)
    } else {
        hsla(75. / 360., 1., 0.5, 1.)
    }
}

fn current_hit_color(cx: &App) -> Hsla {
    if cx.theme().is_dark() {
        hsla(18. / 360., 1., 0.4, 1.)
    } else {
        hsla(28. / 360., 1., 0.52, 1.)
    }
}

/// Why a file cannot be opened, as a sentence.
fn reason(error: &OpenError) -> String {
    match error {
        OpenError::NotAFile => "It is not a regular file.".into(),
        OpenError::Utf16 => "It is UTF-16, which Skylog cannot read yet.".into(),
        OpenError::NoLength => {
            "The system says that it is empty, but it is not, so Skylog cannot read it.".into()
        }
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
        // Whatever changed what is on screen. The look at it comes later.
        self.session_changed(cx);
        // Nothing tells of every way a drag ends, but it is gone then.
        self.dragged.take_if(|_| !cx.has_active_drag());
        // Files of a request may have waited for a dialog that is closed now.
        if !self.opening && !self.asked.is_empty() && !window.has_active_dialog(cx) {
            cx.defer_in(window, Self::open_next);
        }
        let zone = (self.dragged.is_some() && !window.has_active_dialog(cx)).then(|| drop_zone(cx));
        let bar = (self.tabs.len() > 1).then(|| self.render_tabs(window, cx));
        self.close_outdated_menu(window, cx);
        let title = self.front().title.clone();
        let menu_row = self.menu_row.as_ref();
        let menu_row = menu_row.map(|row| render_menu_row(row, title, window, cx));
        let tab = self.front_mut();
        tab.update(window, cx);
        let tab = self.front();
        let (left, right) = tab.status_texts();
        let content = match &tab.log {
            Some(log) => {
                let no_match = log.shows_no_match();
                match log.shown_lower() {
                    None => pane(LOG_PANE, &log.view, no_match, false).into_any_element(),
                    Some(lower) => {
                        let (upper, lower) = (log.view.clone(), lower.view.clone());
                        let state = tab.panes.clone();
                        let panes = container_query(move |room, _, cx| {
                            let least = MIN_PANE_HEIGHT.min(room.height / 2.);
                            // The panels take their parts of a room that got
                            // higher only in the next frame, and until then share
                            // what is new equally. A pane at its end would have
                            // left it by then, so each grows by its part at once.
                            let sizes = state.read(cx).sizes().clone();
                            let all: Pixels = sizes.iter().copied().sum();
                            let panel = |n: usize| {
                                let grow = sizes.get(n).map_or(1., |size| {
                                    let part = room.height * (*size / all);
                                    f32::from(part.max(least) - (*size).max(least)).max(0.)
                                });
                                resizable_panel()
                                    .size_range(least..Pixels::MAX)
                                    // Together less than 1 would leave room free.
                                    .flex_grow(grow * 1_000.)
                            };
                            v_resizable(PANES)
                                .with_state(&state)
                                .child(panel(0).child(pane(LOG_PANE, &upper, false, true)))
                                // The line of the border lies between the panes.
                                .child(panel(1).pt(px(1.)).child(pane(
                                    MATCHES_PANE,
                                    &lower,
                                    no_match,
                                    true,
                                )))
                        });
                        div().flex_1().min_h_0().child(panes).into_any_element()
                    }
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
                        .on_click(cx.listener(|this, _, window, cx| this.choose_files(window, cx))),
                )
                .into_any_element(),
        };
        // With a log on screen, a click outside it must not take the keys
        // from it: only the window without a log takes the focus.
        let focus = tab.log.is_none().then(|| self.focus_handle.clone());
        v_flex()
            .id("main")
            .when_some(focus, |main, focus| main.track_focus(&focus))
            .relative()
            .size_full()
            .bg(cx.theme().background)
            // Wherever in the window they are.
            .on_drag_move(
                cx.listener(|this, event: &DragMoveEvent<ExternalPaths>, _, cx| {
                    let files = event.drag(cx);
                    if this.dragged.as_ref() != Some(files) {
                        this.dragged = Some(files.clone());
                        cx.notify();
                    }
                }),
            )
            .capture_any_mouse_down(cx.listener(|this, event: &MouseDownEvent, window, cx| {
                if event.click_count == 1 {
                    this.title_pressed = false;
                }
                // Before a click takes the keys from a pane.
                this.front_mut().note_focus(window, cx);
            }))
            .on_action(cx.listener(|this, _: &Open, window, cx| this.choose_files(window, cx)))
            .on_action(cx.listener(|this, _: &OpenInThisTab, window, cx| {
                this.choose_for_tab(window, cx);
            }))
            .on_action(after_menu::<CloseTab>(
                |this, window, cx| this.close_tab(this.front().id, window, cx),
                cx,
            ))
            .on_action(after_menu::<NextTab>(
                |this, window, cx| {
                    this.show_tab((this.front + 1) % this.tabs.len(), window, cx);
                },
                cx,
            ))
            .on_action(after_menu::<PreviousTab>(
                |this, window, cx| {
                    let before = this.front.checked_sub(1);
                    this.show_tab(before.unwrap_or(this.tabs.len() - 1), window, cx);
                },
                cx,
            ))
            .on_action(cx.listener(|this, action: &ShowTab, window, cx| {
                let n = match action {
                    ShowTab::At(n) => *n,
                    ShowTab::Last => this.tabs.len() - 1,
                };
                this.show_tab(n, window, cx);
            }))
            .on_action(after_menu::<GoToLine>(
                |this, window, cx| this.front_mut().ask_for_line(window, cx),
                cx,
            ))
            .on_action(after_menu::<Highlighters>(
                |this, window, cx| this.front_mut().edit_rules(window, cx),
                cx,
            ))
            .on_action(cx.listener(|this, _: &Follow, window, cx| {
                this.front_mut().switch_follow(window, cx)
            }))
            .on_action(after_menu::<AddFilter>(
                |this, window, cx| this.front_mut().add_filter(window, cx),
                cx,
            ))
            .on_action(after_menu::<FilterInPlace>(
                |this, window, cx| this.front_mut().switch_mode(window, cx),
                cx,
            ))
            .on_action(cx.listener(|this, _: &StopFiltering, window, cx| {
                this.front_mut().stop_or_continue(window, cx);
            }))
            .on_action(cx.listener(|this, _: &FocusLogPane, window, cx| {
                this.front_mut().focus_pane(Pane::Log, window, cx);
            }))
            .on_action(cx.listener(|this, _: &FocusMatchesPane, window, cx| {
                this.front_mut().focus_pane(Pane::Matches, window, cx);
            }))
            .on_action(cx.listener(|this, _: &FocusOtherPane, window, cx| {
                this.front_mut().focus_other_pane(window, cx);
            }))
            .on_action(after_menu::<Find>(
                |this, window, cx| this.front_mut().open_find(window, cx),
                cx,
            ))
            .on_action(after_menu::<FindNext>(
                |this, window, cx| this.front_mut().find_next(Direction::Forward, window, cx),
                cx,
            ))
            .on_action(after_menu::<FindPrevious>(
                |this, window, cx| this.front_mut().find_next(Direction::Backward, window, cx),
                cx,
            ))
            .on_action(cx.listener(|this, _: &ToggleMark, window, cx| {
                this.front_mut().toggle_mark(window, cx)
            }))
            .on_action(cx.listener(|this, _: &NextMark, window, cx| {
                this.front_mut().go_to_mark(Direction::Forward, window, cx);
            }))
            .on_action(cx.listener(|this, _: &PreviousMark, window, cx| {
                this.front_mut().go_to_mark(Direction::Backward, window, cx);
            }))
            .on_action(cx.listener(|this, _: &ClearMarks, window, cx| {
                this.front_mut().clear_marks(window, cx)
            }))
            .children(menu_row)
            // The filter bar takes a part of this, not of the window.
            .child(
                v_flex()
                    .flex_1()
                    .min_h_0()
                    .w_full()
                    .children(bar)
                    .when(tab.log.is_some(), |main| main.child(tab.bar.clone()))
                    .child(content)
                    .when(tab.log.is_some() && tab.finding, |main| {
                        main.child(tab.find_bar.clone())
                    })
                    .child(
                        StatusBar::new()
                            .left(div().id(STATUS_LEFT).child(Label::new(left)).test_support())
                            .when(tab.follow, |bar| {
                                bar.child(
                                    div()
                                        .id(STATUS_FOLLOW)
                                        .child(Label::new(FOLLOWING))
                                        .test_support(),
                                )
                            })
                            .right(
                                div()
                                    .id(STATUS_RIGHT)
                                    .child(Label::new(right))
                                    .test_support(),
                            ),
                    ),
            )
            .child(drop_listener(cx))
            .children(zone)
    }
}

/// Takes files that are dropped, wherever in the window. `on_drop` does not
/// after a key was pressed: gpui holds that nothing is hovered until the
/// mouse moves, which it does not while something is dragged from outside.
fn drop_listener(cx: &mut Context<MainView>) -> impl IntoElement + use<> {
    let dropped = cx.listener(|this, _: &MouseUpEvent, window, cx| this.drop_files(window, cx));
    canvas(
        |_, _, _| {},
        move |_, _, window, _| {
            window.on_mouse_event(move |event: &MouseUpEvent, phase, window, cx| {
                if phase == DispatchPhase::Capture {
                    dropped(event, window, cx);
                }
            });
        },
    )
    .absolute()
    .size_0()
}

/// What covers the window while files are dragged over it.
fn drop_zone(cx: &App) -> impl IntoElement + use<> {
    let theme = cx.theme();
    v_flex()
        .id(DROP_ZONE)
        .absolute()
        .inset_0()
        .occlude()
        .items_center()
        .justify_center()
        .border_2()
        .border_color(theme.drag_border)
        .bg(theme.background.opacity(0.85))
        .child(Label::new(DROP_TEXT))
        .test_support()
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
