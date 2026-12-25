//! A file that is not at its path, a rotation, and the status bar of a small
//! window. Spec M5-3, AC-26 to AC-28.

use std::{
    fs::{self, File, Permissions},
    os::unix::fs::PermissionsExt as _,
};

use gpui_kit::{
    Bounds, ElementId, Pixels, TestAppContext, base::test_support::texts, px, size,
    test::TestWindowExt as _,
};
use skylog::{
    app::{MIN_WINDOW_HEIGHT, MIN_WINDOW_WIDTH},
    main_view::{STATUS_FOLLOW, STATUS_LEFT, STATUS_RIGHT},
};

use crate::files::huge_file;
use crate::filter_ui::{Chip, NO_MATCH, Ui, file, keep_drop};
use crate::find_ui::Find as _;
use crate::follow_ui::{
    FOLLOW_KEY, FOLLOWING, GONE, Log, MODES, WATCH, assert_as_fresh, assert_follow, filtered_pane,
    init, on, texts_in, wait_for_right, wait_for_text, wait_until_shown, watched, window,
    window_on,
};
use crate::scan_ui::{Mode, Scans as _, size_of};
use crate::split_ui::{Pane, Split as _};

/// What comes to the path of a log, and the right text for it.
const OTHERS: [(Other, &str); 4] = [
    (Other::Nothing, GONE),
    (Other::Folder, "Not a file any more"),
    (Other::Utf16, "New file is UTF-16"),
    (Other::Forbidden, "New file: no permission"),
];

#[derive(Clone, Copy, Debug)]
enum Other {
    Nothing,
    Folder,
    Utf16,
    Forbidden,
}

impl Other {
    /// Puts it in place of the file at the path, which is still open.
    fn put(self, log: &Log) {
        fs::remove_file(&log.path).expect("delete the test file");
        match self {
            Self::Nothing => {}
            Self::Folder => fs::create_dir(&log.path).expect("make a folder"),
            // Complete before it comes to the path.
            Self::Utf16 => log.replace(b"\xFF\xFEa\0\n\0"),
            Self::Forbidden => {
                let other = log.beside("forbidden.log");
                fs::write(&other, "secret\n").expect("write the other file");
                fs::set_permissions(&other, Permissions::from_mode(0o000))
                    .expect("take the permissions");
                assert!(
                    File::open(&other).is_err(),
                    "this user may read a file of the mode 000: run the tests as another one"
                );
                fs::rename(&other, &log.path).expect("rename it over the path");
            }
        }
    }
}

// AC-26

#[gpui_kit::test]
async fn ac26_the_right_text_tells_why(cx: &mut TestAppContext) {
    init(cx);
    for (other, text) in OTHERS {
        let mut log = Log::table();
        let chips = [Chip::include("disk")];
        let mut ui = window_on(Mode::Split, &log.path, &chips, cx).await;
        other.put(&log);
        wait_for_right(&mut ui, text).await;
        for _ in 0..WATCH {
            assert_eq!(
                ui.status(),
                ("2 of 6 lines".to_string(), text.to_string()),
                "{other:?}"
            );
            ui.idle(1).await;
        }
        assert_eq!(ui.numbers_in(Pane::Upper), [1, 2, 3, 4, 5, 6], "{other:?}");
        assert_eq!(ui.numbers_in(Pane::Lower), [2, 5], "{other:?}");

        // Through the handle that is still open.
        log.append("disk late\nlast");
        ui.wait_for_status("3 of 8 lines").await;
        wait_for_text(&mut ui, Pane::Upper, 8, "last").await;
        assert_eq!(ui.numbers_in(Pane::Lower), [2, 5, 7], "{other:?}");
        assert_eq!(ui.right(), text, "{other:?}: after an append");
    }
}

#[gpui_kit::test]
async fn ac26_the_file_comes_back(cx: &mut TestAppContext) {
    let mut log = Log::table();
    let mut ui = watched(Mode::Split, &log.path, &[], cx).await;
    let away = log.beside("away.log");
    fs::rename(&log.path, &away).expect("rename the file");
    wait_for_right(&mut ui, GONE).await;
    fs::rename(&away, &log.path).expect("rename it back");
    wait_for_right(&mut ui, &size_of(&log.path)).await;
    log.append("ERROR late\n");
    ui.wait_for_status("7 lines").await;
    wait_until_shown(&mut ui, &log.path, &[]).await;
}

#[gpui_kit::test]
async fn ac26_everything_else_works_while_the_file_is_gone(cx: &mut TestAppContext) {
    init(cx);
    for mode in MODES {
        let log = Log::new("keep.log", &keep_drop(2_000));
        let mut ui = window_on(mode, &log.path, &[], cx).await;
        fs::remove_file(&log.path).expect("delete the test file");
        wait_for_right(&mut ui, GONE).await;

        ui.press("end");
        assert_eq!(ui.numbers_in(Pane::Upper).last(), Some(&2_000), "End");
        ui.press("home");
        ui.wheel_in(Pane::Upper, 0.0, -180.0);
        assert_eq!(ui.position_in(Pane::Upper), (10, 0.0), "the wheel");
        assert_eq!(
            texts_in(&mut ui, Pane::Upper).remove(&13).as_deref(),
            Some("keep 12")
        );

        ui.add(&Chip::include("keep"));
        ui.wait_for_status("667 of 2,000 lines").await;
        ui.wait_for_chip(0, |count| count == "667").await;
        assert_eq!(ui.right(), GONE, "{mode:?}: after a chip");
        ui.press("escape");

        ui.paste_find("keep 900");
        ui.wait_hit(Pane::Upper, 901, 0..8, "a search").await;
        assert_eq!(ui.right(), GONE, "{mode:?}: after a search");
        ui.press("escape");
        assert_eq!(ui.copy().await, "keep 900", "{mode:?}: Cmd-C");
        ui.press(FOLLOW_KEY);
        assert_follow(&mut ui, true, "while the file is gone");
        let last = ui.numbers_in(filtered_pane(mode)).last().copied();
        assert_eq!(last, Some(1_999), "{mode:?}: the last line that passes");
    }
}

#[gpui_kit::test]
async fn ac26_it_wins_over_indexing(cx: &mut TestAppContext) {
    let huge = huge_file();
    init(cx);
    let mut ui = window(Mode::Split, file(&huge.path), cx).await;
    ui.wait_for_status("601 lines").await;
    assert!(ui.right().starts_with("Indexing"), "before");
    let away = huge.path.with_file_name("away.log");
    fs::rename(&huge.path, &away).expect("rename the file");
    wait_for_right(&mut ui, GONE).await;
    for _ in 0..WATCH {
        assert_eq!(ui.right(), GONE);
        ui.idle(1).await;
    }
    // A chip that scans does not show either.
    ui.add_now(&Chip::include("first"));
    ui.wait_for_chip(0, |count| count == "300…").await;
    assert_eq!(ui.right(), GONE, "while a chip scans");
    ui.stop_key();
    assert_eq!(ui.right(), GONE, "with a chip that is stopped");

    fs::rename(&away, &huge.path).expect("rename it back");
    ui.wait(|window, _| {
        crate::filter_ui::status_text(window, STATUS_RIGHT).starts_with("Indexing")
    })
    .await;
    ui.close();
}

// AC-27

#[gpui_kit::test]
async fn ac27_a_rotation(cx: &mut TestAppContext) {
    let mut log = Log::table();
    let mut ui = watched(Mode::Split, &log.path, &[], cx).await;
    fs::rename(&log.path, log.beside("table.log.1")).expect("rename the log");
    wait_for_right(&mut ui, GONE).await;
    assert_eq!(ui.left_status(), "6 lines");

    log.append("late\n");
    ui.wait_for_status("7 lines").await;
    wait_for_text(&mut ui, Pane::Upper, 7, "late").await;
    assert_eq!(ui.right(), GONE);

    fs::write(&log.path, "first\n").expect("write a new log");
    ui.wait_until(
        "the new log",
        ("1 line".to_string(), "6 bytes".to_string()),
        Ui::status,
    )
    .await;
    assert_eq!(
        ui.rows_in(Pane::Upper),
        [(0, 1, "first".to_string())],
        "its line"
    );
    // What still comes to the earlier file does not show.
    log.append("later\n");
    ui.idle(WATCH).await;
    assert_eq!(ui.left_status(), "1 line");
    assert_eq!(ui.right(), "6 bytes");
}

#[gpui_kit::test]
async fn ac27_a_rotation_with_chips(cx: &mut TestAppContext) {
    init(cx);
    for mode in MODES {
        let log = Log::table();
        let chips = [Chip::include("disk")];
        let mut ui = window_on(mode, &log.path, &chips, cx).await;
        fs::rename(&log.path, log.beside("table.log.1")).expect("rename the log");
        wait_for_right(&mut ui, GONE).await;
        fs::write(&log.path, "first\n").expect("write a new log");
        ui.wait_for_status("0 of 1 line").await;
        ui.wait_until("the message", true, |ui| ui.shows(NO_MATCH))
            .await;
        assert_as_fresh(&mut ui, &log.path, &on(&chips), &format!("{mode:?}")).await;
    }
}

// AC-28

/// The bounds of the text in the element `id`, and of the element.
fn bounds_of(ui: &mut Ui, id: &'static str, text: &str) -> [Bounds<Pixels>; 2] {
    ui.read(|window, _| {
        let element = window.find(id).bounds();
        let path = ElementId::from(id);
        let found = texts(window)
            .into_iter()
            .find(|found| found.path().contains(&path) && found.text() == text)
            .unwrap_or_else(|| panic!("no '{text}' in {id}"));
        assert!(found.visible(), "'{text}' is not visible");
        [found.bounds(), element]
    })
}

#[gpui_kit::test]
async fn ac28_the_status_bar_of_the_smallest_window(cx: &mut TestAppContext) {
    init(cx);
    let smallest = size(px(MIN_WINDOW_WIDTH), px(MIN_WINDOW_HEIGHT));
    assert_eq!(MIN_WINDOW_WIDTH, 480.0);
    for (other, right) in OTHERS {
        let log = Log::table();
        let mut ui = window_on(Mode::Split, &log.path, &[], cx).await;
        ui.cx.simulate_window_resize(ui.window, smallest);
        ui.press(FOLLOW_KEY);
        other.put(&log);
        wait_for_right(&mut ui, right).await;
        let window = ui.read(|window, _| window.viewport_size());
        assert_eq!(window, smallest, "the size of the window");

        let shown = [
            (STATUS_LEFT, "6 lines"),
            (STATUS_FOLLOW, FOLLOWING),
            (STATUS_RIGHT, right),
        ];
        let bounds = shown.map(|(id, text)| bounds_of(&mut ui, id, text));
        for (bounds, (_, text)) in bounds.iter().zip(shown) {
            for bounds in bounds {
                assert!(
                    bounds.left() >= px(0.)
                        && bounds.top() >= px(0.)
                        && bounds.right() <= window.width
                        && bounds.bottom() <= window.height,
                    "{other:?}: '{text}' is at {bounds:?}, outside the window"
                );
                assert!(
                    bounds.size.width > px(0.) && bounds.size.height > px(0.),
                    "{other:?}: '{text}' has no size"
                );
            }
        }
        for pair in bounds.windows(2) {
            for n in 0..2 {
                assert!(
                    pair[0][n].right() <= pair[1][n].left(),
                    "{other:?}: {:?} and {:?} overlap",
                    pair[0][n],
                    pair[1][n]
                );
            }
        }
    }
}
