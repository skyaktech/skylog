//! The bar of tabs, the title of the window, and the room the bar takes.
//! Spec M7-1, AC-1 to AC-3, AC-26 and AC-27.

use std::path::{Path, PathBuf};

use gpui_kit::{Bounds, Pixels, TestAppContext, bounds, point, px, size, test::TestWindowExt as _};
use skylog::{
    app::{MIN_WINDOW_HEIGHT, MIN_WINDOW_WIDTH},
    args::Options,
    filter_bar::BAR,
    main_view::{TAB, TAB_BAR, TAB_CLOSE},
};

use crate::chip_ui::click;
use crate::files::{numbered, temp_dir, write_file};
use crate::filter_ui::{Chip, Ui, generated};
use crate::follow_ui::{init_unwatched, rest, wait_until_shown, window, window_on};
use crate::instance_ui::take;
use crate::linux_ui::ROW;
use crate::scan_ui::Mode;
use crate::session_ui::Sessions as _;
use crate::split_ui::{Pane, Split as _};
use crate::tabs_ui::{CLOSE_KEY, NEXT_KEYS, OPEN_HERE_KEY, OPEN_KEY, Tabs as _, log_files, tabs};

fn rect(x: f32, y: f32, width: f32, height: f32) -> Bounds<Pixels> {
    bounds(point(px(x), px(y)), size(px(width), px(height)))
}

/// The filter bar, and the frame of each pane on screen.
fn layout(ui: &mut Ui) -> (Bounds<Pixels>, Vec<Bounds<Pixels>>) {
    let bar = ui.read(|window, _| window.find(BAR).bounds());
    let panes = crate::chip_ui::panes(ui);
    (
        bar,
        panes
            .into_iter()
            .map(|pane| ui.frame_bounds(pane))
            .collect(),
    )
}

/// The layout of a window of 1,100 by 760 pixels before spec M7-1: without
/// chips, and with one, split and in place. All of it is below the row that a
/// window has on Linux, which the panes give the room for.
fn plain() -> (Bounds<Pixels>, Vec<Bounds<Pixels>>) {
    (
        rect(0., ROW, 1100., 33.),
        vec![rect(0., ROW + 33., 1100., 686. - ROW)],
    )
}

fn split_with_chip() -> (Bounds<Pixels>, Vec<Bounds<Pixels>>) {
    (
        rect(0., ROW, 1100., 63.),
        vec![
            rect(0., ROW + 63., 1100., 317.5 - ROW / 2.),
            rect(0., 397.5 + ROW / 2., 1100., 321.5 - ROW / 2.),
        ],
    )
}

fn in_place_with_chip() -> (Bounds<Pixels>, Vec<Bounds<Pixels>>) {
    (
        rect(0., ROW, 1100., 63.),
        vec![rect(0., ROW + 63., 1100., 656. - ROW)],
    )
}

// AC-1

#[gpui_kit::test]
async fn ac1_a_window_with_a_file_has_one_tab_and_no_bar(cx: &mut TestAppContext) {
    let (_dir, _, mut ui) = tabs(1, cx).await;
    ui.assert_tabs(&["a.log"], 0, "a file");
    assert_eq!(layout(&mut ui), plain(), "without a chip");
    ui.add(&Chip::include("a"));
    ui.press("escape");
    rest(&mut ui).await;
    ui.assert_tabs(&["a.log"], 0, "a file and a chip");
    assert_eq!(layout(&mut ui), split_with_chip(), "split");
    ui.switch();
    assert_eq!(layout(&mut ui), in_place_with_chip(), "in place");
}

#[gpui_kit::test]
async fn ac1_a_window_without_a_file_has_one_tab_and_no_bar(cx: &mut TestAppContext) {
    init_unwatched(cx);
    let mut ui = window(Mode::Split, Options::default(), cx).await;
    ui.assert_tabs(&["Skylog"], 0, "without a file");
    assert!(ui.shows("No file open"));
}

#[gpui_kit::test]
async fn ac1_a_window_with_a_generated_log_has_one_tab_and_no_bar(cx: &mut TestAppContext) {
    init_unwatched(cx);
    let mut ui = window(Mode::Split, generated(1_000), cx).await;
    ui.wait_for_status("1,000 lines").await;
    ui.assert_tabs(&["Skylog: 1000 generated lines"], 0, "a generated log");
    assert_eq!(layout(&mut ui), plain());
}

#[gpui_kit::test]
async fn ac1_with_one_tab_left_the_window_is_as_before(cx: &mut TestAppContext) {
    let (_dir, _, mut ui) = tabs(2, cx).await;
    assert_ne!(layout(&mut ui), plain(), "the bar takes no room");
    ui.press(CLOSE_KEY);
    rest(&mut ui).await;
    ui.assert_tabs(&["a.log"], 0, "one tab left");
    assert_eq!(layout(&mut ui), plain());
}

// AC-2 and AC-3

/// Asserts that the bar is at the top of the window, below the row that Linux
/// has there, and over the filter bar.
#[track_caller]
fn assert_at_top(ui: &mut Ui, when: &str) {
    let (tabs, filters) =
        ui.read(|window, _| (window.find(TAB_BAR).bounds(), window.find(BAR).bounds()));
    assert_eq!(tabs.top(), px(ROW), "{when}: the top of the bar");
    assert!(tabs.size.height > px(0.), "{when}: the bar has no height");
    assert!(
        filters.top() >= tabs.bottom(),
        "{when}: the bar is at {tabs:?}, the filter bar at {filters:?}"
    );
}

#[gpui_kit::test]
async fn ac2_ac3_two_tabs(cx: &mut TestAppContext) {
    let (_dir, _, mut ui) = tabs(2, cx).await;
    ui.assert_tabs(&["a.log", "b.log"], 1, "opened");
    assert_at_top(&mut ui, "opened");
    ui.go_to_tab(0);
    ui.assert_tabs(&["a.log", "b.log"], 0, "the first");
    ui.add(&Chip::include("a"));
    assert_at_top(&mut ui, "with a chip");
    ui.go_to_tab(1);
    ui.assert_tabs(&["a.log", "b.log"], 1, "the second again");
}

#[gpui_kit::test]
async fn ac2_ac3_five_tabs(cx: &mut TestAppContext) {
    let (_dir, _, mut ui) = tabs(5, cx).await;
    let titles = ["a.log", "b.log", "c.log", "d.log", "e.log"];
    ui.assert_tabs(&titles, 4, "opened");
    for n in [2, 0, 3, 1, 4] {
        ui.go_to_tab(n);
        ui.assert_tabs(&titles, n, &format!("tab {n}"));
        assert_at_top(&mut ui, &format!("tab {n}"));
    }
}

#[gpui_kit::test]
async fn ac3_the_title_after_the_first_file_and_after_closing(cx: &mut TestAppContext) {
    let (_dir, paths) = log_files(3);
    init_unwatched(cx);
    let mut ui = window(Mode::Split, Options::default(), cx).await;
    assert_eq!(ui.title(), "Skylog");
    ui.choose_with(OPEN_KEY, &[&paths[0]]);
    ui.wait_for_tabs(&["a.log"], 0).await;
    assert_eq!(ui.title(), "a.log", "the first file");
    ui.open_tabs(&paths[1..]).await;
    assert_eq!(ui.title(), "c.log", "three tabs");
    ui.go_to_tab(1);
    assert_eq!(ui.title(), "b.log", "switched");
    ui.press(CLOSE_KEY);
    ui.assert_tabs(&["a.log", "c.log"], 1, "the one in front closed");
    ui.click_close(0);
    ui.assert_tabs(&["c.log"], 0, "the other one closed");
}

#[gpui_kit::test]
async fn ac3_the_title_with_another_file_in_this_tab(cx: &mut TestAppContext) {
    let (_dir, paths, mut ui) = tabs(2, cx).await;
    ui.choose_with(OPEN_HERE_KEY, &[&paths[0]]);
    ui.wait_for_tabs(&["a.log", "a.log"], 1).await;
    ui.assert_tabs(&["a.log", "a.log"], 1, "in this tab");
}

/// With the pictures that the log has for them.
#[gpui_kit::test]
async fn control_characters_in_a_name_are_shown_on_one_line(cx: &mut TestAppContext) {
    let (dir, mut paths) = log_files(1);
    let name = "new\nline\t\x7f\u{85}.log";
    paths.push(write_file(&dir, name, b"one\ntwo\n"));
    init_unwatched(cx);
    let mut ui = window_on(Mode::Split, &paths[0], &[], cx).await;
    ui.choose_with(OPEN_KEY, &[&paths[1]]);
    let shown = "new\u{240a}line\u{2409}\u{2421}\u{fffd}.log";
    ui.wait_for_tabs(&["a.log", shown], 1).await;
    ui.assert_tabs(&["a.log", shown], 1, "opened");
    wait_until_shown(&mut ui, &paths[1], &[]).await;

    let gone = ["x\ny.log", "z.log"].map(|name| dir.path().join(name));
    ui.choose_with(OPEN_KEY, &[&gone[0]]);
    let (title, _) = ui.wait_for_alert().await;
    assert_eq!(title, "Cannot open x\u{240a}y.log");
    ui.close_alert().await;
    ui.assert_no_dialog("closed").await;
    take(&[&gone[0], &gone[1]], &ui.cx);
    let (_, text) = ui.wait_for_alert().await;
    let lines: Vec<_> = text.lines().collect();
    assert_eq!(lines.len(), 2, "one line for each file, in {text:?}");
    assert!(lines[0].contains("x\u{240a}y.log: "), "{text:?}");
}

// AC-26

const MANY: usize = 30;

/// `count` files. The name of one in the middle is longer than the smallest
/// window is wide.
fn many_files(dir: &Path, count: usize) -> Vec<PathBuf> {
    (0..count)
        .map(|n| {
            let name = if n == 15 {
                format!("log-{}.log", "long-".repeat(30))
            } else {
                format!("log-{n:02}.log")
            };
            let path = dir.join(name);
            std::fs::write(&path, numbered("line", 10)).expect("write the test file");
            path
        })
        .collect()
}

fn make_smallest(ui: &mut Ui) {
    let smallest = size(px(MIN_WINDOW_WIDTH), px(MIN_WINDOW_HEIGHT));
    ui.cx.simulate_window_resize(ui.window, smallest);
    ui.settle();
    let found = ui.read(|window, _| window.viewport_size());
    assert_eq!(found, size(px(480.), px(MIN_WINDOW_HEIGHT)));
}

fn bar_height(ui: &mut Ui) -> f32 {
    ui.read(|window, _| f32::from(window.find(TAB_BAR).bounds().size.height))
}

/// Asserts that the tab in front lies in the window and in the bar, once the
/// bar has come to rest.
async fn assert_front_inside(ui: &mut Ui, front: usize, when: &str) {
    ui.idle(100).await;
    assert_eq!(ui.front_tab(), front, "{when}: the tab in front");
    let (bar, tab) = ui.read(|window, _| {
        (
            window.find(TAB_BAR).bounds(),
            window.find((TAB, front)).bounds(),
        )
    });
    assert!(
        tab.left() >= px(0.) && tab.right() <= px(MIN_WINDOW_WIDTH) && tab.size.width > px(0.),
        "{when}: tab {front} is at {tab:?}"
    );
    assert!(
        tab.top() >= bar.top() && tab.bottom() <= bar.bottom(),
        "{when}: tab {front} is at {tab:?}, the bar at {bar:?}"
    );
}

#[gpui_kit::test]
async fn ac26_thirty_tabs_in_the_smallest_window(cx: &mut TestAppContext) {
    let dir = temp_dir();
    let paths = many_files(dir.path(), MANY);
    init_unwatched(cx);
    let mut ui = window_on(Mode::Split, &paths[0], &[], cx).await;
    make_smallest(&mut ui);
    ui.open_tabs(&paths[1..2]).await;
    let height = bar_height(&mut ui);
    ui.open_tabs(&paths[2..]).await;
    assert_eq!(ui.tab_count(), MANY);
    let now = bar_height(&mut ui);
    assert!(now <= height + 0.5, "{now} px high, {height} with two tabs");
    let tops: Vec<Pixels> = ui.read(|window, _| {
        (0..MANY)
            .map(|n| window.find((TAB, n)).bounds().top())
            .collect()
    });
    assert!(tops.iter().all(|top| *top == tops[0]), "rows: {tops:?}");

    assert_front_inside(&mut ui, MANY - 1, "opened").await;
    ui.press("secondary-1");
    assert_front_inside(&mut ui, 0, "Cmd-1").await;
    ui.press("secondary-9");
    assert_front_inside(&mut ui, MANY - 1, "Cmd-9").await;
    // Round the end, and then each tab.
    for n in 0..MANY {
        ui.press(NEXT_KEYS[0]);
        assert_front_inside(&mut ui, n, "the next tab").await;
    }
    ui.press(CLOSE_KEY);
    assert_front_inside(&mut ui, MANY - 2, "the last one closed").await;
    assert!(bar_height(&mut ui) <= height + 0.5, "later");
}

#[gpui_kit::test]
async fn ac26_a_window_with_thirty_tabs_gets_smaller(cx: &mut TestAppContext) {
    let dir = temp_dir();
    let paths = many_files(dir.path(), MANY);
    init_unwatched(cx);
    let mut ui = window_on(Mode::Split, &paths[0], &[], cx).await;
    ui.open_tabs(&paths[1..]).await;
    make_smallest(&mut ui);
    assert_front_inside(&mut ui, MANY - 1, "smaller").await;
}

/// Where the button of tab `n` is.
fn close_button(ui: &mut Ui, n: usize) -> Bounds<Pixels> {
    ui.read(|window, _| window.within((TAB, n)).find(TAB_CLOSE).bounds())
}

/// A window with tabs of which one, whose number is given, is cut off at the
/// right edge, right before its button. The first one is in front.
async fn cut_off(cx: &mut TestAppContext) -> (tempfile::TempDir, Ui, usize) {
    const CUT: usize = 8;
    let dir = temp_dir();
    let paths = many_files(dir.path(), 14);
    init_unwatched(cx);
    let mut ui = window_on(Mode::Split, &paths[0], &[], cx).await;
    ui.open_tabs(&paths[1..]).await;
    ui.press("secondary-1");
    ui.idle(100).await;
    let width = close_button(&mut ui, CUT).left();
    ui.cx
        .simulate_window_resize(ui.window, size(width, px(760.)));
    ui.idle(100).await;
    assert_eq!(close_button(&mut ui, CUT).left(), width, "the tabs moved");
    (dir, ui, CUT)
}

#[gpui_kit::test]
async fn clicks_of_one_series_on_a_tab_that_is_cut_off_do_not_close_it(cx: &mut TestAppContext) {
    let (_dir, mut ui, n) = cut_off(cx).await;
    let titles = ui.tab_titles();
    let bar = ui.read(|window, _| window.find(TAB_BAR).bounds());
    let at = point(bar.right() - px(12.), bar.center().y);
    click(&mut ui, at, 1);
    assert_eq!(ui.front_tab(), n, "the first click");
    // It came into view whole, with its button under the pointer.
    let button = close_button(&mut ui, n);
    assert!(
        button.contains(&at),
        "the button is at {button:?}, not {at:?}"
    );
    for count in 2..=4 {
        click(&mut ui, at, count);
        assert_eq!(ui.tab_titles(), titles, "click {count}");
        assert_eq!(ui.front_tab(), n, "click {count}");
    }
    // A click that is not of the series closes it.
    click(&mut ui, at, 1);
    assert_eq!(ui.tab_count(), titles.len() - 1, "a click later on");
}

#[gpui_kit::test]
async fn quick_clicks_on_the_button_of_a_tab_close_one_tab_each(cx: &mut TestAppContext) {
    let (_dir, mut ui, _) = cut_off(cx).await;
    let titles = ui.tab_titles();
    // A click on a title before that.
    ui.click_tab(3);
    assert_eq!(ui.front_tab(), 3);
    let at = close_button(&mut ui, 1).center();
    for count in 1..=3 {
        click(&mut ui, at, count);
        let left: Vec<_> = [&titles[..1], &titles[1 + count..]].concat();
        assert_eq!(ui.tab_titles(), left, "click {count}");
    }
}

// AC-27

/// A split window on 1,000 lines with a chip that all of them pass, and both
/// panes a little below the top of line 400.
async fn at_400(cx: &mut TestAppContext) -> (tempfile::TempDir, PathBuf, Ui) {
    let dir = temp_dir();
    let path = write_file(&dir, "a.log", &numbered("line", 1_000));
    let other = write_file(&dir, "b.log", &numbered("other", 1_000));
    init_unwatched(cx);
    let chips = [Chip::include("line")];
    let mut ui = window_on(Mode::Split, &path, &chips, cx).await;
    for pane in Pane::BOTH {
        ui.scroll_in(pane, 399, 5.0);
    }
    rest(&mut ui).await;
    (dir, other, ui)
}

/// Position, first row, and where each pane lies.
fn tops(ui: &mut Ui) -> Vec<((u64, f32), u64)> {
    Pane::BOTH
        .map(|pane| (ui.position_in(pane), ui.numbers_in(pane)[0]))
        .to_vec()
}

fn heights(ui: &mut Ui) -> f32 {
    let bounds = Pane::BOTH.map(|pane| ui.bounds_of(pane));
    for bounds in bounds {
        assert_eq!(bounds.left(), px(0.), "a pane moved sideways");
        assert_eq!(bounds.size.width, px(1100.), "the width of a pane");
    }
    bounds.iter().map(|each| f32::from(each.size.height)).sum()
}

#[gpui_kit::test]
async fn ac27_the_panes_keep_their_lines_as_the_bar_comes_and_goes(cx: &mut TestAppContext) {
    let (_dir, other, mut ui) = at_400(cx).await;
    let before = tops(&mut ui);
    assert_eq!(before, [((399, 5.0), 400); 2]);
    let height = heights(&mut ui);

    ui.open_tabs(&[other]).await;
    let bar = bar_height(&mut ui);
    ui.go_to_tab(0);
    assert_eq!(tops(&mut ui), before, "the bar came");
    rest(&mut ui).await;
    assert_eq!(tops(&mut ui), before, "the bar came, at rest");
    let lower = heights(&mut ui);
    assert!(
        (height - lower - bar).abs() <= 1.0,
        "the panes are {lower} px high, {height} before, with a bar of {bar}"
    );

    ui.click_close(1);
    ui.assert_tabs(&["a.log"], 0, "closed");
    assert_eq!(tops(&mut ui), before, "the bar went");
    rest(&mut ui).await;
    assert_eq!(tops(&mut ui), before, "the bar went, at rest");
    assert!((heights(&mut ui) - height).abs() <= 1.0, "the heights");
}

#[gpui_kit::test]
async fn ac27_the_tab_in_front_closes_and_the_bar_goes(cx: &mut TestAppContext) {
    let (_dir, other, mut ui) = at_400(cx).await;
    let before = tops(&mut ui);
    ui.open_tabs(&[other]).await;
    ui.press(CLOSE_KEY);
    ui.assert_tabs(&["a.log"], 0, "closed");
    assert_eq!(tops(&mut ui), before);
    rest(&mut ui).await;
    assert_eq!(tops(&mut ui), before, "at rest");
}
