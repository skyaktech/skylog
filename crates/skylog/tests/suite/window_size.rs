//! The smallest size of the window. Spec 23-2, AC-18.

use gpui_kit::{ScrollDelta, TestAppContext, point, px, size, test::TestWindowExt as _};
use skylog::{
    app::{MIN_WINDOW_HEIGHT, MIN_WINDOW_WIDTH},
    filter_bar::{BAR, CHIP, SWITCH},
};

use crate::filter_ui::{Chip, Ui, bar_and_log};

const CHIPS: usize = 50;

#[test]
fn ac18_the_smallest_size() {
    assert_eq!((MIN_WINDOW_WIDTH, MIN_WINDOW_HEIGHT), (480., 320.));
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
    assert_eq!(window, size(px(480.), px(320.)), "the size of the window");
    assert!(
        log >= window.height / 2.,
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
