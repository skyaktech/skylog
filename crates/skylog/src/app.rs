//! Starts the app and opens its window.

use std::time::Duration;

use gpui_kit::{
    AnyWindowHandle, App, AppContext as _, Bounds, Entity, KeyBinding, Menu, MenuItem, Result,
    SharedString, Task, TitlebarOptions, Window, WindowBounds, WindowOptions, actions,
    component::{ActiveTheme as _, Theme},
    font, px, size,
};
use skylog_core::scroll::ScrollPosition;

use crate::{
    args::{Options, Start},
    bench,
    log_view::{self, LogStyle, LogView},
    main_view::MainView,
};

actions!(skylog, [Open, Quit]);

const BENCH_GRACE: Duration = Duration::from_secs(3);

/// Runs the app until it quits.
pub fn run(options: Options) {
    gpui_kit::application()
        .with_assets(gpui_kit::assets::Assets)
        .run(move |cx| {
            init(cx);
            let window = open(options, cx);
            cx.spawn(async move |cx| {
                if let Err(error) = window.await {
                    eprintln!("skylog: cannot open a window: {error:#}");
                    cx.update(|cx| cx.quit());
                }
            })
            .detach();
            cx.activate(true);
        });
}

/// Sets up keys, menu and theme. Call once, before [`open`].
pub fn init(cx: &mut App) {
    gpui_kit::init(cx);
    Theme::sync_system_appearance(None, cx);
    log_view::bind_keys(cx);
    cx.bind_keys([
        KeyBinding::new("cmd-o", Open, None),
        KeyBinding::new("cmd-q", Quit, None),
    ]);
    cx.on_action(|_: &Quit, cx| cx.quit());
    cx.set_menus([
        Menu::new("skylog").items([MenuItem::action("Quit skylog", Quit)]),
        Menu::new("File").items([MenuItem::action("Open…", Open)]),
        Menu::new("Edit").items([
            MenuItem::action("Copy", log_view::Copy),
            MenuItem::action("Select All", log_view::SelectAll),
        ]),
    ]);
    cx.on_window_closed(|cx, _| {
        if cx.windows().is_empty() {
            cx.quit();
        }
    })
    .detach();
}

/// Opens a window, on what the options say.
pub fn open(options: Options, cx: &mut App) -> Task<Result<(AnyWindowHandle, Entity<MainView>)>> {
    let window_options = WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(Bounds::centered(
            None,
            size(px(1100.), px(760.)),
            cx,
        ))),
        titlebar: Some(TitlebarOptions {
            // `MainView` names what it shows.
            title: Some(SharedString::from("skylog")),
            ..Default::default()
        }),
        ..Default::default()
    };
    gpui_kit::open_window(window_options, cx, move |window, cx| {
        let style = log_style(cx);
        let main = cx.new(|cx| MainView::new(style, window, cx));
        match options.start {
            Start::Empty => {}
            Start::File(path) => main.update(cx, |main, cx| main.open_file(path, window, cx)),
            Start::Generated { lines } => {
                main.update(cx, |main, cx| main.show_generated(lines, window, cx));
                if let Some(duration) = options.bench {
                    let view = main.read(cx).log_view().cloned();
                    let view = view.expect("a generated log is shown");
                    start_bench(view, lines, duration, window, cx);
                }
            }
        }
        main
    })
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
            println!("{name}: {times}");
        }
        cx.quit();
    });
    // A window that is covered, or behind the lock screen, gets no
    // frames, and the bench would never end.
    let timer = cx.background_executor().timer(duration + BENCH_GRACE);
    cx.spawn(async move |_| {
        timer.await;
        eprintln!("skylog: too few frames to measure. Is the window visible?");
        // Not `quit`, which would report success.
        std::process::exit(1);
    })
    .detach();
}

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
