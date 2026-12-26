use std::time::Duration;

use gpui_kit::{
    AnyWindowHandle, AppContext as _, Entity, TestAppContext, test::TestWindowExt as _,
};
use skylog::{
    app,
    args::{Options, Start},
    log_view::LogView,
};

fn generated(lines: u64, bench: Option<Duration>) -> Options {
    Options {
        start: Start::Generated { lines },
        bench,
        session: true,
    }
}

/// Opens a window on a generated log and returns its log view.
fn open(options: Options, cx: &mut TestAppContext) -> (AnyWindowHandle, Entity<LogView>) {
    cx.update(app::init);
    let opened = cx.update(|cx| app::open(options, cx));
    let (window, main) = cx
        .foreground_executor()
        .clone()
        .block_test(opened)
        .expect("the window did not open");
    cx.run_until_parked();
    cx.update_window(window, |_, window, cx| window.render_frame(cx))
        .unwrap();
    let view = cx.read(|cx| main.read(cx).log_view().cloned());
    (window, view.expect("a generated log has a log view"))
}

#[gpui_kit::test]
fn the_window_opens_ready_for_the_keyboard(cx: &mut TestAppContext) {
    let (window, view) = open(generated(1_000_000_000, None), cx);
    cx.update_window(window, |_, window, cx| window.press("end", cx))
        .unwrap();
    cx.read(|cx| {
        let view = view.read(cx);
        assert_eq!(view.position(), view.viewport().end());
        assert!(view.viewport().height > 400.0);
        let last = view.frame().unwrap().rows.last().unwrap();
        assert_eq!(last.number.text.as_ref(), "1000000000");
    });
}

#[gpui_kit::test]
fn ac6_the_length_comes_from_the_options(cx: &mut TestAppContext) {
    let (_, view) = open(generated(7, None), cx);
    cx.read(|cx| assert_eq!(view.read(cx).frame().unwrap().rows.len(), 7));
}

#[gpui_kit::test]
fn ac6_a_bench_starts_in_the_middle(cx: &mut TestAppContext) {
    let (_, view) = open(generated(1_000_000, Some(Duration::from_secs(3600))), cx);
    cx.read(|cx| {
        let line = view.read(cx).position().line;
        assert!((500_000..501_000).contains(&line), "at line {line}");
    });
}
