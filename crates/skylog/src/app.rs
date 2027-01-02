//! Starts the app and opens its window.

use std::{
    env,
    io::{self, Write as _},
    path::{self, Path},
    process::ExitCode,
    time::Duration,
};

use gpui_kit::{
    Action, AnyWindowHandle, App, AppContext as _, Bounds, Context, Entity, Global, KeyBinding,
    Menu, MenuItem, Pixels, Result, SharedString, Subscription, Task, TitlebarOptions, Window,
    WindowBounds, WindowId, WindowOptions, actions,
    component::{GlobalState, Theme},
    point, px, size,
};
use skylog_core::{
    file::FollowOptions,
    instance::{Claim, Request, claim},
    scroll::ScrollPosition,
    session::{Session, WindowPlace},
};

use crate::{
    args::{Options, Start},
    bench, filter_bar, find_bar, fonts, go_to_line, highlighters, instance,
    keys::system_key,
    log_view::{self, LogView},
    main_view::{self, MainView},
    open_files, rule_store, session_store,
};

pub use crate::fonts::{OWN_LOG_FONT, OWN_UI_FONT, own_log_font_needed, own_ui_font_needed};
pub use crate::instance::{
    UrlQueue, instance_folder, take, take_requests, take_urls, take_urls_from,
};
pub use crate::places::Os;
pub use crate::rule_store::{highlighters_path, keep_highlighters, rules, set_rules};
pub use crate::session_store::{keep_session, session_path};

actions!(
    skylog,
    [
        Open,
        Quit,
        GoToLine,
        AddFilter,
        FilterInPlace,
        FocusLogPane,
        FocusMatchesPane,
        FocusOtherPane,
        StopFiltering,
        Find,
        FindNext,
        FindPrevious,
        Follow,
        ToggleMark,
        NextMark,
        PreviousMark,
        ClearMarks,
        Highlighters,
        OpenInThisTab,
        CloseTab,
        NextTab,
        PreviousTab
    ]
);

/// Brings a tab to the front.
#[derive(Clone, Debug, PartialEq, Action)]
#[action(namespace = skylog, no_json)]
pub(crate) enum ShowTab {
    /// The one at this place, counted from 0, if there is one.
    At(usize),
    Last,
}

/// What a desktop on Linux knows a window of Skylog by: its `.desktop` file and
/// its icon have this name.
pub const APP_ID: &str = "tech.skyak.skylog";

/// The window cannot get smaller than this, in pixels.
pub const MIN_WINDOW_WIDTH: f32 = 480.;
/// The smallest height of a window, for the system this was built for. On Linux
/// with the row of the menus.
pub const MIN_WINDOW_HEIGHT: f32 = if cfg!(target_os = "linux") {
    354.
} else {
    320.
};

/// A window of a session that is larger or further away than this, in pixels,
/// is none that skylog had.
const MAX_WINDOW_SIZE: f32 = 16_000.;
const MAX_WINDOW_DISTANCE: f32 = 100_000.;

const BENCH_GRACE: Duration = Duration::from_secs(3);

/// How long a start waits for the answer of the skylog that runs.
const HAND_OVER_PATIENCE: Duration = Duration::from_secs(3);

/// Runs the app until it quits. If another skylog runs for the session, hands
/// it the files instead. Fails if there is no display to open a window on.
pub fn run(mut options: Options) -> ExitCode {
    let var = |name: &str| env::var_os(name);
    let listener = match instance_folder(&options, Os::HERE, &var) {
        None => None,
        Some(folder) => match claim(&folder, &request_of(&options.start), HAND_OVER_PATIENCE) {
            Claim::First(listener) => Some(listener),
            Claim::Sent => return ExitCode::SUCCESS,
            // The session is that of the other one.
            Claim::Busy => {
                options.session = false;
                None
            }
            Claim::Alone(_) => None,
        },
    };
    // gpui would run on without a window.
    let is_set = |name| var(name).is_some_and(|value| !value.is_empty());
    if cfg!(target_os = "linux") && !is_set("WAYLAND_DISPLAY") && !is_set("DISPLAY") {
        let _ = writeln!(
            io::stderr(),
            "skylog: no display to open a window on: set WAYLAND_DISPLAY or DISPLAY"
        );
        return ExitCode::FAILURE;
    }
    let application = gpui_kit::application().with_assets(gpui_kit::assets::Assets);
    // Before it runs: at a start for a file, macOS gives the URLs before the
    // app has finished launching.
    let urls = UrlQueue::default();
    application.on_open_urls({
        let urls = urls.clone();
        move |given| urls.put(given)
    });
    application.run(move |cx| {
        init(cx);
        watch_files(FollowOptions::default(), cx);
        watch_clipboard(clipboard_count, cx);
        // A generated log is for measuring and trying: without the rules of
        // the user, and nothing that is done there gets into their file.
        let generated = matches!(options.start, Start::Generated { .. });
        if !generated && let Some(path) = highlighters_path(Os::HERE, &var) {
            keep_highlighters(path, cx);
        }
        if let Some(path) = session_path(&options, Os::HERE, &var) {
            keep_session(path, cx);
        }
        if let Some(listener) = listener {
            take_requests(listener, cx);
        }
        take_urls_from(urls, cx);
        let window = open(options, cx);
        cx.spawn(async move |cx| {
            if let Err(error) = window.await {
                let _ = writeln!(io::stderr(), "skylog: cannot open a window: {error:#}");
                cx.update(|cx| instance::quit(cx));
            }
        })
        .detach();
        cx.activate(true);
    });
    ExitCode::SUCCESS
}

/// What a start asks of the skylog that runs, which may be in another folder.
fn request_of(start: &Start) -> Request {
    let files = match start {
        Start::Empty | Start::Generated { .. } => &[],
        Start::File(path) => std::slice::from_ref(path),
        Start::Files(paths) => &paths[..],
    };
    let full = |path: &Path| path::absolute(path).unwrap_or_else(|_| path.to_path_buf());
    Request {
        files: files.iter().map(|path| full(path)).collect(),
    }
}

#[cfg(target_os = "linux")]
struct MaximizedForTest(bool);

#[cfg(target_os = "linux")]
impl Global for MaximizedForTest {}

/// Supplies the maximized state to session observations in a test window.
#[cfg(target_os = "linux")]
pub fn set_maximized_for_test(maximized: bool, cx: &mut App) {
    cx.set_global(MaximizedForTest(maximized));
}

#[cfg(target_os = "linux")]
pub(crate) fn is_maximized(window: &Window, cx: &App) -> bool {
    cx.try_global::<MaximizedForTest>()
        .map_or_else(|| window.is_maximized(), |state| state.0)
}

/// How files are watched that are opened from now on.
struct Watching(FollowOptions);

impl Global for Watching {}

/// Files that are opened from now on are watched, with these options.
/// Without it a file is taken as it is when it is opened. Raises the limit of
/// open files of this process, as each of them takes several.
pub fn watch_files(options: FollowOptions, cx: &mut App) {
    open_files::allow_many();
    cx.set_global(Watching(options));
}

/// The options of [`watch_files`], if it was called.
pub(crate) fn watch_options(cx: &App) -> Option<FollowOptions> {
    cx.try_global::<Watching>()
        .map(|watching| watching.0.clone())
}

/// What gives the change count of the clipboard.
struct ClipboardCount(Box<dyn Fn() -> Option<u64>>);

impl Global for ClipboardCount {}

/// From now on a copy from a log asks `count` for the change count of the
/// clipboard: a number that is another one after each change of the
/// clipboard, by any app. `None`: not known. Without this call nothing is
/// asked.
pub fn watch_clipboard(count: impl Fn() -> Option<u64> + 'static, cx: &mut App) {
    cx.set_global(ClipboardCount(Box::new(count)));
}

/// The change count of the clipboard, if [`watch_clipboard`] was called and it
/// is known.
pub(crate) fn watched_clipboard_count(cx: &App) -> Option<u64> {
    cx.try_global::<ClipboardCount>()
        .and_then(|count| (count.0)())
}

/// The change count that the system gives: on macOS that of the general
/// pasteboard, on Linux `None`. macOS gives no pasteboard to some processes,
/// as to one in a sandbox or of a user without a desktop: `None` there too.
pub fn clipboard_count() -> Option<u64> {
    #[cfg(target_os = "macos")]
    {
        use std::{
            panic,
            sync::{Mutex, PoisonError},
        };

        /// Whether this process was found to have no pasteboard. It does not
        /// get one later.
        static MISSING: Mutex<bool> = Mutex::new(false);

        // Held while the system is asked, so that only one thread can panic.
        let mut missing = MISSING.lock().unwrap_or_else(PoisonError::into_inner);
        if *missing {
            return None;
        }
        // `objc2-app-kit` panics where there is no pasteboard, and writes that
        // to stderr each time.
        let count =
            panic::catch_unwind(|| objc2_app_kit::NSPasteboard::generalPasteboard().changeCount());
        *missing = count.is_err();
        u64::try_from(count.ok()?).ok()
    }
    #[cfg(not(target_os = "macos"))]
    None
}

/// Sets up keys, menu and theme. Call once, before [`open`].
pub fn init(cx: &mut App) {
    // Before gpui-kit looks for them.
    fonts::load_missing(cx);
    gpui_kit::init(cx);
    Theme::sync_system_appearance(None, cx);
    rule_store::init(cx);
    log_view::bind_keys(cx);
    highlighters::bind_keys(cx);
    filter_bar::bind_keys(cx);
    find_bar::bind_keys(cx);
    go_to_line::bind_keys(cx);
    main_view::bind_keys(cx);
    cx.bind_keys([
        system_key("secondary-o", Open, None, cx),
        system_key("secondary-shift-o", OpenInThisTab, None, cx),
        system_key("secondary-w", CloseTab, None, cx),
        system_key("secondary-shift-]", NextTab, None, cx),
        system_key("secondary-shift-[", PreviousTab, None, cx),
        // What macOS makes of these two.
        system_key("secondary-}", NextTab, None, cx),
        system_key("secondary-{", PreviousTab, None, cx),
        KeyBinding::new("ctrl-tab", NextTab, None),
        KeyBinding::new("ctrl-shift-tab", PreviousTab, None),
        system_key("secondary-1", ShowTab::At(0), None, cx),
        system_key("secondary-2", ShowTab::At(1), None, cx),
        system_key("secondary-3", ShowTab::At(2), None, cx),
        system_key("secondary-4", ShowTab::At(3), None, cx),
        system_key("secondary-5", ShowTab::At(4), None, cx),
        system_key("secondary-6", ShowTab::At(5), None, cx),
        system_key("secondary-7", ShowTab::At(6), None, cx),
        system_key("secondary-8", ShowTab::At(7), None, cx),
        system_key("secondary-9", ShowTab::Last, None, cx),
        system_key("secondary-q", Quit, None, cx),
        system_key("secondary-l", GoToLine, None, cx),
        system_key("secondary-alt-f", AddFilter, None, cx),
        system_key("secondary-alt-s", FilterInPlace, None, cx),
        system_key("secondary-.", StopFiltering, None, cx),
        system_key("secondary-f", Find, None, cx),
        system_key("secondary-g", FindNext, None, cx),
        system_key("secondary-shift-g", FindPrevious, None, cx),
        system_key("secondary-shift-f", Follow, None, cx),
        system_key("secondary-shift-h", Highlighters, None, cx),
        // Only in a pane: the filter field keeps what it makes of them.
        system_key(
            "secondary-alt-up",
            FocusLogPane,
            Some(log_view::KEY_CONTEXT),
            cx,
        ),
        system_key(
            "secondary-alt-down",
            FocusMatchesPane,
            Some(log_view::KEY_CONTEXT),
            cx,
        ),
        // A text field has keys of its own for two of these.
        system_key("secondary-d", ToggleMark, Some(log_view::KEY_CONTEXT), cx),
        system_key("secondary-]", NextMark, Some(log_view::KEY_CONTEXT), cx),
        system_key("secondary-[", PreviousMark, Some(log_view::KEY_CONTEXT), cx),
    ]);
    if cfg!(target_os = "linux") {
        // Desktops there have the two keys above for themselves.
        let pane = Some(log_view::KEY_CONTEXT);
        cx.bind_keys([KeyBinding::new("f6", FocusOtherPane, pane)]);
    }
    cx.on_action(|_: &Quit, cx| instance::quit(cx));
    let shown = (false, ScanItem::Grey, false);
    cx.set_global(Menus {
        window: None,
        shown,
    });
    set_menus(shown, cx);
    cx.on_window_closed(|cx, _| {
        if cx.windows().is_empty() {
            instance::quit(cx);
        }
    })
    .detach();
}

/// What the third item of the menu `Filter` shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ScanItem {
    /// `Stop Filtering`: at least one chip scans.
    Stop,
    /// `Continue Filtering`: no chip scans, and a chip that is on is stopped.
    Continue,
    /// `Stop Filtering`, grey.
    Grey,
}

/// What the menus show of a tab: `Filter in Place` checked, the item that
/// stops and continues scans, and `Follow` checked.
pub(crate) type MenuState = (bool, ScanItem, bool);

struct Menus {
    /// The window in front, or the one that was last.
    window: Option<WindowId>,
    shown: MenuState,
}

impl Global for Menus {}

/// The menus are those of `window` from now on.
pub(crate) fn window_came_to_front(window: WindowId, cx: &mut App) {
    cx.global_mut::<Menus>().window = Some(window);
}

/// Sets the menus anew if `window` is in front and they show something else.
pub(crate) fn sync_menus(window: WindowId, state: MenuState, cx: &mut App) {
    let menus = cx.global::<Menus>();
    if menus.window == Some(window) && menus.shown != state {
        cx.global_mut::<Menus>().shown = state;
        set_menus(state, cx);
    }
}

/// What the menus show.
pub(crate) fn shown_menus(cx: &App) -> MenuState {
    cx.global::<Menus>().shown
}

/// Calls `on_change` when the menus may show something else.
pub(crate) fn observe_menus<T: 'static>(
    window: &mut Window,
    cx: &mut Context<T>,
    on_change: impl FnMut(&mut T, &mut Window, &mut Context<T>) + 'static,
) -> Subscription {
    cx.observe_global_in::<Menus>(window, on_change)
}

fn set_menus((in_place, scan, follows): MenuState, cx: &mut App) {
    let scan_name = match scan {
        ScanItem::Continue => "Continue Filtering",
        ScanItem::Stop | ScanItem::Grey => "Stop Filtering",
    };
    let mut file = vec![
        MenuItem::action("Open…", Open),
        MenuItem::action("Open in This Tab…", OpenInThisTab),
        MenuItem::action("Close Tab", CloseTab),
    ];
    let mut menus = Vec::new();
    if cfg!(target_os = "linux") {
        file.extend([MenuItem::separator(), MenuItem::action("Quit", Quit)]);
    } else {
        menus.push(Menu::new("Skylog").items([MenuItem::action("Quit Skylog", Quit)]));
    }
    menus.extend([
        Menu::new("File").items(file),
        Menu::new("Edit").items([
            MenuItem::action("Copy", log_view::Copy),
            MenuItem::action("Select All", log_view::SelectAll),
            MenuItem::action("Find…", Find),
            MenuItem::action("Find Next", FindNext),
            MenuItem::action("Find Previous", FindPrevious),
        ]),
        Menu::new("Filter").items([
            MenuItem::action("Add Filter", AddFilter),
            MenuItem::action("Filter in Place", FilterInPlace).checked(in_place),
            MenuItem::action(scan_name, StopFiltering).disabled(scan == ScanItem::Grey),
        ]),
        Menu::new("Go").items([
            MenuItem::action("Go to Line…", GoToLine),
            MenuItem::action("Follow", Follow).checked(follows),
        ]),
        Menu::new("Marks").items([
            MenuItem::action("Toggle Mark", ToggleMark),
            MenuItem::action("Next Mark", NextMark),
            MenuItem::action("Previous Mark", PreviousMark),
            MenuItem::action("Clear All Marks", ClearMarks),
        ]),
        Menu::new("View").items([MenuItem::action("Highlighters…", Highlighters)]),
        Menu::new("Window").items([
            MenuItem::action("Show Next Tab", NextTab),
            MenuItem::action("Show Previous Tab", PreviousTab),
        ]),
    ]);
    cx.set_menus(menus);
    if cfg!(target_os = "linux") {
        // gpui only keeps them there. The windows show them from here.
        let menus = cx.get_menus().unwrap_or_default();
        GlobalState::global_mut(cx).set_app_menus(menus);
    }
}

/// Where a window of a session is opened, if it can be there.
fn bounds_at(place: WindowPlace) -> Option<Bounds<Pixels>> {
    let WindowPlace {
        x,
        y,
        width,
        height,
    } = place;
    // Not for what is no number, either.
    let fits = x.abs().max(y.abs()) <= MAX_WINDOW_DISTANCE
        && !x.is_nan()
        && !y.is_nan()
        && width <= MAX_WINDOW_SIZE
        && height <= MAX_WINDOW_SIZE;
    fits.then(|| {
        Bounds::new(
            point(px(x), px(y)),
            size(
                px(width.max(MIN_WINDOW_WIDTH)),
                px(height.max(MIN_WINDOW_HEIGHT)),
            ),
        )
    })
}

/// Opens a window, on what the options say. The first one also has the tabs
/// of the session, see [`keep_session`].
pub fn open(options: Options, cx: &mut App) -> Task<Result<(AnyWindowHandle, Entity<MainView>)>> {
    let generated = matches!(options.start, Start::Generated { .. });
    let kept = if options.session && !generated {
        session_store::take(cx)
    } else {
        None
    };
    let place = kept.as_ref().and_then(|kept| kept.as_ref()?.window);
    let bounds = place
        .and_then(bounds_at)
        .unwrap_or_else(|| Bounds::centered(None, size(px(1100.), px(760.)), cx));
    let window_options = WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(bounds)),
        window_min_size: Some(size(px(MIN_WINDOW_WIDTH), px(MIN_WINDOW_HEIGHT))),
        titlebar: Some(TitlebarOptions {
            // `MainView` names what it shows.
            title: Some(SharedString::from("Skylog")),
            ..Default::default()
        }),
        app_id: Some(APP_ID.to_owned()),
        ..Default::default()
    };
    gpui_kit::open_window(window_options, cx, move |window, cx| {
        let main = cx.new(|cx| MainView::new(window, cx));
        // Once the window can show a dialog.
        window.defer(cx, rule_store::tell_untold);
        show_first(&main, options, kept, window, cx);
        instance::window_opened(&main, window, cx);
        main
    })
}

/// Shows in a new window what the options say, and what was `kept` of the
/// session.
fn show_first(
    main: &Entity<MainView>,
    options: Options,
    kept: Option<Option<Session>>,
    window: &mut Window,
    cx: &mut App,
) {
    let files = match options.start {
        Start::Empty => Vec::new(),
        Start::File(path) => vec![path],
        Start::Files(paths) => paths,
        Start::Generated { lines } => {
            main.update(cx, |main, cx| main.show_generated(lines, window, cx));
            if let Some(duration) = options.bench {
                let view = main.read(cx).log_view().cloned();
                let view = view.expect("a generated log is shown");
                start_bench(view, lines, duration, window, cx);
            }
            return;
        }
    };
    main.update(cx, |main, cx| match kept {
        Some(session) => main.bring_back(session, files, window, cx),
        None => main.start_with(files, window, cx),
    });
}

/// Scrolls from the middle of the log, prints frame times, then quits.
fn start_bench(
    view: Entity<LogView>,
    lines: u64,
    duration: Duration,
    window: &mut Window,
    cx: &mut App,
) {
    let middle = ScrollPosition {
        line: lines / 2,
        offset: 0.,
    };
    view.update(cx, |view, cx| view.scroll_to(middle, cx));
    bench::run(view, duration, window, |results, cx| {
        for (name, times) in results {
            let _ = writeln!(io::stdout(), "{name}: {times}");
        }
        cx.quit();
    });
    // A window that is covered, or behind the lock screen, gets no
    // frames, and the bench would never end.
    let timer = cx.background_executor().timer(duration + BENCH_GRACE);
    cx.spawn(async move |_| {
        timer.await;
        let _ = writeln!(
            io::stderr(),
            "skylog: too few frames to measure. Is the window visible?"
        );
        // Not `quit`, which would report success.
        std::process::exit(1);
    })
    .detach();
}
