//! Starts the app and opens its window.

use std::{rc::Rc, time::Duration};

use gpui_kit::{
    AnyWindowHandle, App, AppContext as _, Bounds, Entity, Focusable as _, KeyBinding, Menu,
    MenuItem, Result, SharedString, Task, TitlebarOptions, WindowBounds, WindowOptions, actions,
    component::{ActiveTheme as _, Theme},
    font, px, size,
};
use skylog_core::{
    scroll::ScrollPosition,
    source::{LineSource as _, SyntheticLog},
};

use crate::{
    args::Options,
    bench,
    log_view::{self, LogStyle, LogView},
};

actions!(skylog, [Quit]);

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
    cx.bind_keys([KeyBinding::new("cmd-q", Quit, None)]);
    cx.on_action(|_: &Quit, cx| cx.quit());
    cx.set_menus([Menu::new("skylog").items([MenuItem::action("Quit skylog", Quit)])]);
    cx.on_window_closed(|cx, _| {
        if cx.windows().is_empty() {
            cx.quit();
        }
    })
    .detach();
}

/// Opens a window on a generated log.
pub fn open(options: Options, cx: &mut App) -> Task<Result<(AnyWindowHandle, Entity<LogView>)>> {
    let log = SyntheticLog::new(options.lines);
    let window_options = WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(Bounds::centered(
            None,
            size(px(1100.), px(760.)),
            cx,
        ))),
        titlebar: Some(TitlebarOptions {
            title: Some(SharedString::from(format!(
                "skylog: {} generated lines",
                log.line_count()
            ))),
            ..Default::default()
        }),
        ..Default::default()
    };
    gpui_kit::open_window(window_options, cx, move |window, cx| {
        let style = log_style(cx);
        let view = cx.new(|cx| LogView::new(Rc::new(log), style, cx));
        view.focus_handle(cx).focus(window, cx);
        if let Some(duration) = options.bench {
            let middle = ScrollPosition {
                line: options.lines / 2,
                offset: 0.,
            };
            view.update(cx, |view, cx| view.scroll_to(middle, cx));
            bench::run(view.clone(), duration, window, |results, cx| {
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
        view
    })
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
    }
}
