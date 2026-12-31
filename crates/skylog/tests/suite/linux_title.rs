//! The row at the top of a window on Linux: the menus, and the title bar where
//! Skylog draws it. Spec M9-2, AC-2 and AC-7 to AC-9.

use std::time::Duration;

use gpui_kit::{
    AppContext as _, Bounds, Decorations, Pixels, Role, TestAppContext, Window, point, px, size,
    test::TestWindowExt as _,
};
use skylog::{
    app,
    args::Options,
    main_view::{LOG_PANE, OPEN_BUTTON, STATUS_LEFT, TAB_BAR},
};
use skylog_core::instance::{Claim, claim};

use crate::files::{GUARD, temp_dir};
use crate::filter_ui::Ui;
use crate::follow_ui::{init_unwatched, window};
use crate::instance_ui::no_files;
use crate::linux_bar::{
    BUTTONS, Bar as _, CLIENT, CLIENT_TILED, TITLE_BAR, TITLES, Title, below, titles,
};
use crate::linux_ui::ROW;
use crate::scan_ui::Mode;
use crate::session_ui::{Kept, Sessions as _, first_app, start};
use crate::split_ui::Split as _;
use crate::tabs_ui::{OPEN_KEY, Tabs as _, log_files, tabs};

/// Asserts that `row` has the seven titles, in order, from its left end, and
/// that there are no others.
#[track_caller]
fn assert_titles(row: Bounds<Pixels>, titles: &[Title], when: &str) {
    let names: Vec<&str> = titles.iter().map(|title| title.name.as_str()).collect();
    assert_eq!(names, TITLES, "{when}: the titles");
    let mut right = row.left();
    for Title {
        name,
        bounds,
        visible,
        ..
    } in titles
    {
        assert!(visible, "{when}: {name} is not visible");
        let gap = bounds.left() - right;
        assert!(
            (px(0.)..px(24.)).contains(&gap),
            "{when}: {name} is {gap:?} right of what is before it"
        );
        assert!(
            bounds.top() >= row.top() && bounds.bottom() <= row.bottom(),
            "{when}: {name} is at {bounds:?}, the row at {row:?}"
        );
        right = bounds.right();
    }
}

/// Asserts that the window draws no title bar.
#[track_caller]
fn assert_no_title_bar(window: &Window, when: &str) {
    for id in BUTTONS.into_iter().chain([TITLE_BAR, "restore"]) {
        assert!(window.find_all(id).is_empty(), "{when}: there is a {id}");
    }
}

/// The row of a window that the desktop gives a title bar.
fn menu_row(window: &Window) -> Bounds<Pixels> {
    let width = window.viewport_size().width;
    Bounds::new(point(px(0.), px(0.)), size(width, px(ROW)))
}

/// Asserts that the window has the row with the menus alone, and right below
/// it all that has to do with the log.
#[track_caller]
fn assert_menu_row(ui: &mut Ui, when: &str) {
    ui.read(|window, _| {
        let row = menu_row(window);
        assert_titles(row, &titles(window), when);
        assert_no_title_bar(window, when);
        let below = below(window);
        assert_eq!(below.top(), row.bottom(), "{when}: the top of the rest");
        assert_eq!(
            (below.left(), below.right()),
            (row.left(), row.right()),
            "{when}: the sides of the rest"
        );
    });
}

// AC-2

#[gpui_kit::test]
async fn m9_2_ac2_the_row_without_a_file(cx: &mut TestAppContext) {
    init_unwatched(cx);
    let mut ui = window(Mode::Split, Options::default(), cx).await;
    assert!(ui.shows("No file open"));
    ui.read(|window, _| {
        assert_titles(menu_row(window), &titles(window), "no file");
        assert_no_title_bar(window, "no file");
        // What is shown is in the middle between the row and the status bar,
        // where `No file open` has the button 12 px below it.
        let height = window.viewport_size().height;
        let status = height - (height - window.find(STATUS_LEFT).bounds().center().y) * 2.;
        let button = window.find(OPEN_BUTTON).bounds();
        let texts = gpui_kit::base::test_support::texts(window);
        let text = texts.iter().find(|text| text.text() == "No file open");
        let top = text.expect("the text").bounds().top();
        let middle = (top + button.bottom()) / 2.;
        let expected = (px(ROW) + status) / 2.;
        assert!(
            (middle - expected).abs() <= px(1.),
            "the middle is at {middle:?}, not {expected:?}"
        );
    });
}

#[gpui_kit::test]
async fn m9_2_ac2_the_row_above_one_tab(cx: &mut TestAppContext) {
    let (_dir, _, mut ui) = tabs(1, cx).await;
    assert_menu_row(&mut ui, "one tab");
}

#[gpui_kit::test]
async fn m9_2_ac2_the_row_above_three_tabs(cx: &mut TestAppContext) {
    let (_dir, _, mut ui) = tabs(3, cx).await;
    assert_menu_row(&mut ui, "three tabs");
    ui.read(|window, _| {
        let (bar, pane) = (
            window.find(TAB_BAR).bounds(),
            window.find(LOG_PANE).bounds(),
        );
        assert_eq!(bar.top(), px(ROW), "the top of the bar of tabs");
        assert!(
            pane.top() >= bar.bottom(),
            "the log is at {pane:?}, the bar of tabs at {bar:?}"
        );
    });
}

#[gpui_kit::test]
async fn m9_2_ac2_a_second_window_has_the_row_too(cx: &mut TestAppContext) {
    let (_dir, _, mut first) = tabs(1, cx).await;
    let (_other, _, mut second) = crate::tabs_ui::window_with_tabs(2, cx).await;
    assert_menu_row(&mut first, "the first window");
    assert_menu_row(&mut second, "the second window");
}

// AC-7

/// Asserts that the row is the title bar.
#[track_caller]
fn assert_title_bar(ui: &mut Ui, decorations: Decorations, when: &str) {
    let texts = ui.title_texts();
    ui.read(|window, _| {
        assert_eq!(window.window_decorations(), decorations, "{when}");
        let bar = window.find(TITLE_BAR).bounds();
        let width = window.viewport_size().width;
        assert_eq!(bar.size.height, px(34.), "{when}: the height of the bar");
        // The shadow and the border of the window are as wide on each side.
        assert_eq!(bar.left(), bar.top(), "{when}: the bar is at {bar:?}");
        assert_eq!(width - bar.right(), bar.left(), "{when}: its right end");
        if decorations == CLIENT_TILED {
            assert_eq!(bar.left(), px(0.), "{when}: a window without a shadow");
        }

        let titles = titles(window);
        assert_titles(bar, &titles, when);
        assert!(
            titles.iter().all(|title| title.in_title_bar),
            "{when}: menus outside of the title bar"
        );
        let mut right = titles.last().expect("seven titles").bounds.right();
        let [(title, bounds)] = &texts[..] else {
            panic!("{when}: not one title: {texts:?}");
        };
        assert!(!title.is_empty(), "{when}: the title is empty");
        assert!(bounds.left() >= right, "{when}: the title is at {bounds:?}");
        right = bounds.right();
        for id in BUTTONS {
            let button = window.within(TITLE_BAR).find(id);
            let bounds = button.bounds();
            assert_eq!(button.role(), Some(Role::Button), "{when}: {id}");
            assert!(button.visible(), "{when}: {id} is not visible");
            assert!(
                bounds.left() >= right && bounds.right() <= bar.right(),
                "{when}: {id} is at {bounds:?}, after {right:?}, in {bar:?}"
            );
            right = bounds.right();
        }

        // No second row.
        let below = below(window);
        assert_eq!(below.top(), bar.bottom(), "{when}: the top of the rest");
        assert_eq!(
            (below.left(), below.right()),
            (bar.left(), bar.right()),
            "{when}: the sides of the rest"
        );
    });
}

#[gpui_kit::test]
async fn m9_2_ac7_the_row_is_the_title_bar_where_skylog_draws_it(cx: &mut TestAppContext) {
    for count in [1, 3] {
        let (_dir, _, mut ui) = tabs(count, cx).await;
        for turn in 0..2 {
            let when = |who: &str| format!("{count} tabs, {who}, turn {turn}");
            assert_menu_row(&mut ui, &when("the desktop draws it"));
            for decorations in [CLIENT, CLIENT_TILED] {
                ui.draw_title_bar_by(decorations);
                assert_title_bar(&mut ui, decorations, &when("skylog draws it"));
            }
            ui.draw_title_bar_by(Decorations::Server);
        }
        assert_menu_row(&mut ui, "at the end");
        ui.close();
    }
}

#[gpui_kit::test]
async fn m9_2_ac7_the_menus_work_in_the_title_bar(cx: &mut TestAppContext) {
    let (_dir, _, mut ui) = tabs(2, cx).await;
    ui.draw_title_bar_by(CLIENT);
    ui.choose_item("Window", "Show Next Tab");
    ui.assert_tabs(&["a.log", "b.log"], 0, "after the item");
}

// AC-8

/// Asserts that the title bar has the title `expected` alone, which is that
/// of the window.
#[track_caller]
fn assert_title(ui: &mut Ui, expected: &str) {
    assert_eq!(ui.title(), expected, "the title of the window");
    let texts = ui.title_texts();
    let texts: Vec<&str> = texts.iter().map(|(text, _)| text.as_str()).collect();
    assert_eq!(texts, [expected], "the title in the row");
}

#[gpui_kit::test]
async fn m9_2_ac8_the_title_follows_the_tab_in_front(cx: &mut TestAppContext) {
    let (_dir, paths) = log_files(3);
    init_unwatched(cx);
    let mut ui = window(Mode::Split, Options::default(), cx).await;
    ui.draw_title_bar_by(CLIENT);
    assert_title(&mut ui, "Skylog");
    ui.choose_with(OPEN_KEY, &[&paths[0]]);
    ui.wait_for_tabs(&["a.log"], 0).await;
    assert_title(&mut ui, "a.log");
    ui.open_tabs(&paths[1..]).await;
    assert_title(&mut ui, "c.log");
    ui.go_to_tab(1);
    assert_title(&mut ui, "b.log");
}

// AC-9

#[gpui_kit::test]
async fn m9_2_ac9_the_button_to_close_keeps_the_session_and_quits(cx: &mut TestAppContext) {
    let (_dir, paths) = log_files(3);
    let kept = Kept::new();
    let mut ui = first_app(&kept.path, &paths, cx).await;
    let folder = temp_dir();
    let Claim::First(listener) = claim(folder.path(), &no_files(), GUARD) else {
        panic!("another has the folder");
    };
    cx.update(|cx| app::take_requests(listener, cx));
    ui.draw_title_bar_by(CLIENT);
    // Not yet in the file when the window is closed.
    ui.go_to_tab(1);
    // As in the app, nothing else holds what the window shows.
    let Ui {
        cx: mut app,
        window,
        main,
    } = ui;
    drop(main);
    let click = app.update_window(window, |_, window, cx| {
        window.within(TITLE_BAR).click("close", cx);
    });
    click.expect("the window is open");
    app.run_until_parked();
    assert!(
        !app.windows().contains(&window),
        "the window is still there"
    );
    // An app that quits takes no more requests of others.
    let claimed = claim(folder.path(), &no_files(), Duration::from_millis(200));
    assert!(matches!(claimed, Claim::Busy), "the app goes on");

    let mut later = start(&kept.path, cx).await;
    later.wait_until_back(&paths, 1, &[], "started again").await;
}

/// As the button of a title bar that the desktop draws does.
#[gpui_kit::test]
async fn m9_2_ac9_the_button_to_close_works_while_a_dialog_is_shown(cx: &mut TestAppContext) {
    let (_dir, _, mut ui) = tabs(1, cx).await;
    ui.draw_title_bar_by(CLIENT);
    ui.press("secondary-l");
    ui.settle();
    assert_eq!(ui.dialogs(), 1, "Go to Line is shown");
    let Ui {
        cx: mut app,
        window,
        main,
    } = ui;
    drop(main);
    let click = app.update_window(window, |_, window, cx| {
        window.within(TITLE_BAR).click("close", cx);
    });
    click.expect("the window is open");
    app.run_until_parked();
    assert!(
        !app.windows().contains(&window),
        "the window is still there"
    );
}

#[gpui_kit::test]
async fn m9_2_ac7_the_title_bar_stays_while_a_dialog_is_shown(cx: &mut TestAppContext) {
    let (_dir, _, mut ui) = tabs(2, cx).await;
    ui.draw_title_bar_by(CLIENT);
    ui.press("secondary-l");
    ui.settle();
    assert_title_bar(&mut ui, CLIENT, "with a dialog");
    // The dialog keeps the keys: no menu opens over it.
    ui.click_title("Go");
    assert!(ui.open_menus().is_empty(), "a menu is open");
    assert_eq!(ui.dialogs(), 1, "the dialogs after a click on a menu");
    ui.press("escape");
    ui.settle();
    assert_eq!(ui.dialogs(), 0, "the dialogs after Escape");
    assert_title_bar(&mut ui, CLIENT, "after the dialog");
    ui.choose_item("Window", "Show Next Tab");
    ui.assert_tabs(&["a.log", "b.log"], 0, "after the item");
}
