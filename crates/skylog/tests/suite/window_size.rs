//! The smallest size of the window. Spec 23-2, AC-18.

use gpui_kit::{Pixels, ScrollDelta, TestAppContext, point, px, size, test::TestWindowExt as _};
use skylog::{
    app::{MIN_WINDOW_HEIGHT, MIN_WINDOW_WIDTH},
    filter_bar::{BAR, CHIP, SWITCH},
    find_bar,
    main_view::STATUS_LEFT,
};

use crate::files::{numbered, write_file};
use crate::filter_ui::{Chip, Ui, bar_and_log};
use crate::find_ui::Find as _;
use crate::linux_ui::ROW;
use crate::split_ui::{Pane, Split as _, kept};
use crate::tabs_ui::Tabs as _;

const CHIPS: usize = 50;

#[test]
fn ac18_the_smallest_size() {
    // On Linux with the row of the menus. Spec M9-2, AC-11.
    let height = if cfg!(target_os = "linux") {
        354.
    } else {
        320.
    };
    assert_eq!((MIN_WINDOW_WIDTH, MIN_WINDOW_HEIGHT), (480., height));
}

#[gpui_kit::test]
async fn ac18_fifty_chips_in_the_smallest_window(cx: &mut TestAppContext) {
    let (_dir, mut ui) = Ui::table(cx).await;
    for index in 0..CHIPS {
        ui.add(&Chip::include(&format!("chip{index}")));
    }
    assert_eq!(ui.chip_count(), CHIPS);
    let smallest = size(px(MIN_WINDOW_WIDTH), px(MIN_WINDOW_HEIGHT));
    ui.cx.simulate_window_resize(ui.window, smallest);
    ui.settle();

    let (log, window) = ui.read(|window, _| {
        let (_, log) = bar_and_log(window);
        (log.size.height, window.viewport_size())
    });
    assert_eq!(window, smallest, "the size of the window");
    assert_eq!(window.width, px(480.), "the width of the window");
    // Half of what is below the row that Linux has at the top.
    assert!(
        log >= (window.height - px(ROW)) / 2.,
        "the log is {log:?} high in a window of {window:?}"
    );

    let mut seen = [false; CHIPS];
    for _ in 0..200 {
        ui.read(|window, _| {
            for (n, seen) in seen.iter_mut().enumerate() {
                if window.within((CHIP, n)).find(SWITCH).visible() {
                    *seen = true;
                }
            }
        });
        let down = ScrollDelta::Pixels(point(px(0.), px(-20.)));
        ui.act(|window, cx| window.scroll(BAR, down, cx));
    }
    let unseen: Vec<usize> = (0..CHIPS).filter(|&n| !seen[n]).collect();
    assert!(unseen.is_empty(), "chips never visible: {unseen:?}");

    ui.click_chip(CHIPS - 1);
    assert!(!ui.chip(CHIPS - 1).on, "the last chip could not be clicked");
}

// Both panes of a split window. Spec M3-3, AC-10

fn make_smallest(ui: &mut Ui) {
    let smallest = size(px(MIN_WINDOW_WIDTH), px(MIN_WINDOW_HEIGHT));
    ui.cx.simulate_window_resize(ui.window, smallest);
}

/// Asserts that the panes are equally high and that nothing lies over them:
/// the lower one ends above the find bar, or else above the status bar.
#[track_caller]
fn assert_between_the_bars(ui: &mut Ui, when: &str) {
    let below: Pixels = ui.read(|window, _| {
        let find = window.try_find(find_bar::BAR).map(|bar| bar.bounds().top());
        find.unwrap_or_else(|| window.find(STATUS_LEFT).bounds().top())
    });
    let [upper, lower] = Pane::BOTH.map(|pane| ui.bounds_of(pane));
    assert!(
        lower.bottom() <= below,
        "{when}: the lower pane is at {lower:?}, what is below it at {below:?}"
    );
    assert!(
        upper.bottom() <= lower.top() && upper.size.height > px(0.),
        "{when}: the panes are at {upper:?} and {lower:?}"
    );
    let apart = f32::from(upper.size.height - lower.size.height).abs();
    assert!(
        apart <= 1.0,
        "{when}: the panes are at {upper:?} and {lower:?}"
    );
}

/// Asserts that End in the lower pane brings its last line, numbered
/// `number`, into sight.
#[track_caller]
fn assert_end_in_sight(ui: &mut Ui, number: u64) {
    let first = ui.numbers_in(Pane::Lower)[0];
    ui.click_number_in(Pane::Lower, first);
    ui.press("end");
    ui.settle();
    assert!(ui.focused(Pane::Lower), "the lower pane has no keys");
    let row = ui.on_number_in(Pane::Lower, number);
    let bounds = ui.bounds_of(Pane::Lower);
    assert!(
        bounds.contains(&row),
        "line {number} is at {row:?}, the pane at {bounds:?}"
    );
}

#[gpui_kit::test]
async fn ac10_the_panes_below_many_chips_in_the_smallest_window(cx: &mut TestAppContext) {
    let (_dir, mut ui) = kept(1_000, cx).await;
    for index in 0..11 {
        ui.add(&Chip::include(&format!("chip number {index}")));
    }
    ui.press("escape");
    ui.wait_until_scanned().await;
    let before = Pane::BOTH.map(|pane| ui.bounds_of(pane));
    make_smallest(&mut ui);
    // Already in the first frame.
    assert_between_the_bars(&mut ui, "in the first frame");
    ui.settle();
    assert_between_the_bars(&mut ui, "at rest");
    assert_end_in_sight(&mut ui, 1_000);

    // There is no room to move the border.
    let height = ui.upper_height();
    for to in [130., 300.] {
        ui.drag_border_to(to);
        ui.settle();
        let now = ui.upper_height();
        assert!((now - height).abs() <= 1.0, "{now} px high, from {height}");
    }

    ui.cx
        .simulate_window_resize(ui.window, size(px(1100.), px(760.)));
    ui.settle();
    for (pane, before) in Pane::BOTH.into_iter().zip(before) {
        let now = ui.bounds_of(pane);
        let apart = f32::from(now.size.height - before.size.height).abs();
        assert!(apart <= 1.0, "{pane:?} is at {now:?}, before at {before:?}");
    }
}

#[gpui_kit::test]
async fn ac10_the_panes_between_tabs_and_the_find_bar_in_the_smallest_window(
    cx: &mut TestAppContext,
) {
    let (dir, mut ui) = kept(1_000, cx).await;
    let other = write_file(&dir, "other.log", &numbered("other", 10));
    ui.open_tabs(&[other]).await;
    ui.go_to_tab(0);
    make_smallest(&mut ui);
    ui.settle();
    ui.press("secondary-f");
    assert!(ui.bar_open(), "no find bar");
    assert_between_the_bars(&mut ui, "in the first frame");
    ui.settle();
    assert_between_the_bars(&mut ui, "at rest");
    assert_end_in_sight(&mut ui, 1_000);
}

#[gpui_kit::test]
async fn a_pane_at_the_end_stays_there_when_the_window_gets_higher(cx: &mut TestAppContext) {
    let (_dir, mut ui) = kept(1_000, cx).await;
    let resize = |ui: &mut Ui, height| {
        ui.cx
            .simulate_window_resize(ui.window, size(px(1100.), px(height)));
        ui.settle();
    };
    for border in [230., 600., 700.] {
        resize(&mut ui, 760.);
        ui.drag_border_to(border);
        ui.settle();
        for pane in Pane::BOTH {
            let end = ui.end_in(pane);
            ui.scroll_in(pane, end.0, end.1);
        }
        resize(&mut ui, 1160.);
        for pane in Pane::BOTH {
            let end = ui.end_in(pane);
            let position = ui.position_in(pane);
            assert_eq!(position, end, "{pane:?}, with the border at {border}");
        }
    }
}
