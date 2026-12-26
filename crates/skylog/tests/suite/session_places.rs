//! Where the panes are after a start. Spec M7-2, AC-15 to AC-17.

use std::{
    fs::{self, File, OpenOptions},
    io::{Seek as _, SeekFrom, Write as _},
    os::unix::fs::FileExt as _,
    path::{Path, PathBuf},
};

use gpui_kit::TestAppContext;
use skylog::main_view::STATUS_LEFT;
use skylog_core::session::TabSession;
use tempfile::TempDir;

use crate::files::{huge_file, numbered, temp_dir};
use crate::filter_ui::{Chip, Ui, cut, status_text};
use crate::find_ui::Find as _;
use crate::follow_ui::{MODES, assert_at_ends, assert_follow, filtered_pane, follow, on, rest};
use crate::marks_ui::Marks as _;
use crate::scan_ui::{Mode, Scans as _};
use crate::session_ui::{
    Kept, Sessions as _, both, chip, end, first_app, session, start, tab, tenths,
};
use crate::split_ui::{Pane, Split as _};
use crate::tabs_ui::Tabs as _;

fn hit() -> [Chip; 1] {
    [Chip::include("hit")]
}

// AC-15

#[gpui_kit::test]
async fn ac15_split_panes_come_back_to_their_top_lines(cx: &mut TestAppContext) {
    let dir = temp_dir();
    let paths = [tenths(&dir, "a.log"), tenths(&dir, "b.log")];
    let kept = Kept::new();
    let mut ui = first_app(&kept.path, &paths, cx).await;
    // The first row is hidden in part. It comes back whole.
    ui.scroll_in(Pane::Upper, 700, 5.0);
    ui.go_to_tab(0);
    ui.add(&hit()[0]);
    ui.press("escape");
    ui.wait_for_lower_count(100).await;
    rest(&mut ui).await;
    ui.scroll_in(Pane::Upper, 299, 0.0);
    ui.scroll_in(Pane::Lower, 50, 3.0);
    assert_eq!(ui.tops(), (300, Some(501)), "the example");
    ui.assert_saves(
        &kept,
        vec![(300, Some(501)), (701, None)],
        |session| {
            let of = |tab: &TabSession| (tab.top, tab.lower_top);
            session.tabs.iter().map(of).collect()
        },
        "the first app",
    )
    .await;
    end(ui);

    let mut ui = start(&kept.path, cx).await;
    ui.wait_until_back(&paths, 0, &on(&hit()), "a start").await;
    ui.assert_top(Pane::Upper, 300, "the tab in front");
    ui.assert_top(Pane::Lower, 501, "the tab in front");
    assert_eq!(ui.position_in(Pane::Lower), (50, 0.0));
    ui.show(1, &paths[1], &[]).await;
    ui.assert_top(Pane::Upper, 701, "the tab behind");
}

#[gpui_kit::test]
async fn ac15_in_place(cx: &mut TestAppContext) {
    let dir = temp_dir();
    let paths = [tenths(&dir, "a.log")];
    let kept = Kept::new();
    let mut ui = first_app(&kept.path, &paths, cx).await;
    ui.add(&hit()[0]);
    ui.press("escape");
    ui.switch();
    ui.wait_for_line_count(100).await;
    rest(&mut ui).await;
    ui.scroll_in(Pane::Upper, 50, 0.0);
    assert_eq!(ui.tops(), (501, None), "the example");
    let observe = |session: skylog_core::session::Session| session.tabs[0].top;
    ui.assert_saves(&kept, 501, observe, "the first app").await;
    end(ui);

    let mut ui = start(&kept.path, cx).await;
    ui.wait_until_back(&paths, 0, &on(&hit()), "a start").await;
    ui.assert_top(Pane::Upper, 501, "in place");
    assert_eq!(ui.position(), (50, 0.0));
}

/// A tab on the file with the chip `hit` and these top lines.
fn placed(path: &Path, mode: Mode, top: u64, lower_top: Option<u64>) -> TabSession {
    TabSession {
        chips: both(&hit()).1,
        in_place: mode == Mode::InPlace,
        top,
        lower_top,
        ..tab(path)
    }
}

#[gpui_kit::test]
async fn ac15_as_near_as_scrolling_goes(cx: &mut TestAppContext) {
    let dir = temp_dir();
    let paths = [tenths(&dir, "a.log"), tenths(&dir, "b.log")];
    // They were the first rows of panes that were lower.
    let kept = Kept::with(&session(
        0,
        vec![
            placed(&paths[0], Mode::Split, 995, Some(981)),
            placed(&paths[1], Mode::InPlace, 981, None),
        ],
    ));
    let mut ui = start(&kept.path, cx).await;
    for (n, path) in paths.iter().enumerate() {
        if n == 0 {
            ui.wait_until_back(&paths, 0, &on(&hit()), "a start").await;
        } else {
            ui.show(n, path, &on(&hit())).await;
        }
        for pane in crate::chip_ui::panes(&mut ui) {
            let end = ui.end_in(pane);
            assert_eq!(ui.position_in(pane), end, "tab {n}, {pane:?}");
        }
    }
}

#[gpui_kit::test]
async fn ac15_with_follow_every_pane_is_at_its_end(cx: &mut TestAppContext) {
    let dir = temp_dir();
    let paths = [tenths(&dir, "a.log"), tenths(&dir, "b.log")];
    let following = |tab: TabSession| TabSession {
        follow: true,
        ..tab
    };
    let kept = Kept::with(&session(
        0,
        vec![
            following(placed(&paths[0], Mode::Split, 300, Some(501))),
            following(placed(&paths[1], Mode::InPlace, 501, None)),
        ],
    ));
    let mut ui = start(&kept.path, cx).await;
    ui.wait_until_back(&paths, 0, &on(&hit()), "a start").await;
    assert_follow(&mut ui, true, "split");
    assert_at_ends(&mut ui, "split");
    ui.show(1, &paths[1], &on(&hit())).await;
    assert_follow(&mut ui, true, "in place");
    assert_at_ends(&mut ui, "in place");
}

// AC-16

/// Line 450 of the huge file comes after its first gap, and the file is never
/// indexed to its end.
#[gpui_kit::test]
async fn ac16_a_pane_goes_there_as_soon_as_it_has_the_line(cx: &mut TestAppContext) {
    let huge = huge_file();
    let kept = Kept::with(&session(
        0,
        vec![TabSession {
            top: 450,
            ..tab(&huge.path)
        }],
    ));
    let mut ui = start(&kept.path, cx).await;
    ui.wait_for_tabs(&["huge.log"], 0).await;
    ui.wait_for_status("601 lines").await;
    ui.wait_until("the first row", Some(450), first_row).await;
    ui.assert_top(Pane::Upper, 450, "indexed that far");
    let (_, right) = ui.status();
    assert!(right.starts_with("Indexing"), "the test needs it: {right}");

    // It goes there once.
    ui.scroll_to(20, 0.0);
    ui.idle(200).await;
    assert_eq!(ui.position(), (20, 0.0), "the user went elsewhere");
    ui.close();
}

fn first_row(ui: &mut Ui) -> Option<u64> {
    ui.numbers_in(Pane::Upper).first().copied()
}

/// A line that the huge file will not have for a long time: the pane waits,
/// and works.
#[gpui_kit::test]
async fn ac16_a_line_that_is_far_away(cx: &mut TestAppContext) {
    let huge = huge_file();
    let kept = Kept::with(&session(
        0,
        vec![TabSession {
            top: 30_000_000,
            ..tab(&huge.path)
        }],
    ));
    let mut ui = start(&kept.path, cx).await;
    ui.wait_for_tabs(&["huge.log"], 0).await;
    ui.wait_for_status("601 lines").await;
    ui.scroll_to(0, 0.0);
    ui.wheel_in(Pane::Upper, 0.0, -400.0);
    let position = ui.position();
    assert!(position.0 > 5, "the wheel: at {position:?}");
    ui.idle(200).await;
    assert_eq!(ui.position(), position, "it stays where the user put it");
    ui.close();
}

/// As the huge file, but with a first gap so long that a test does something
/// before the lines after it come: 300 lines, the gap, 300 lines, 16 TiB.
fn late_file() -> (TempDir, PathBuf) {
    const GIB: i64 = 1024 * 1024 * 1024;
    let dir = temp_dir();
    let path = dir.path().join("late.log");
    let mut file = File::create(&path).expect("create the test file");
    file.write_all(&numbered("first", 300)).unwrap();
    file.seek(SeekFrom::Current(16 * GIB)).unwrap();
    file.write_all(b"\n").unwrap();
    file.write_all(&numbered("second", 300)).unwrap();
    file.seek(SeekFrom::Current(16 * 1024 * GIB)).unwrap();
    file.write_all(b"\nend\n").unwrap();
    (dir, path)
}

#[gpui_kit::test]
async fn ac16_a_pane_that_the_user_moved_stays(cx: &mut TestAppContext) {
    let (_dir, path) = late_file();
    let kept = Kept::with(&session(
        0,
        vec![TabSession {
            top: 450,
            ..tab(&path)
        }],
    ));
    let mut ui = start(&kept.path, cx).await;
    ui.wait_for_tabs(&["late.log"], 0).await;
    ui.wait_for_lines(300).await;
    ui.wheel_in(Pane::Upper, 0.0, -400.0);
    let position = ui.position();
    assert!(position.0 > 5, "the wheel: at {position:?}");
    let lines = ui.line_count();
    assert!(
        lines < 450,
        "the test needs a line that is to come: {lines}"
    );
    ui.wait_for_status("601 lines").await;
    ui.idle(200).await;
    assert_eq!(ui.position(), position, "once the line is there");
    ui.close();
}

/// The lower pane waits for the chips, and each pane goes by itself: the lower
/// one was moved, the upper one was not.
#[gpui_kit::test]
async fn ac16_the_pane_of_lines_that_pass(cx: &mut TestAppContext) {
    let (_dir, path) = late_file();
    let one = Chip::include("s");
    for moved in [false, true] {
        let kept = Kept::with(&session(
            0,
            vec![TabSession {
                chips: vec![chip(&one, 0)],
                top: 450,
                lower_top: Some(450),
                ..tab(&path)
            }],
        ));
        let when = format!("the lower pane was moved: {moved}");
        let mut ui = start(&kept.path, cx).await;
        ui.wait_for_tabs(&["late.log"], 0).await;
        ui.wait_for_lower_at_least(300).await;
        if moved {
            ui.wheel_in(Pane::Lower, 0.0, -400.0);
            let lines = ui.count_in(Pane::Lower);
            assert!(lines < 400, "the test needs lines to come: {lines}");
        }
        let position = ui.position_in(Pane::Lower);
        ui.wait(|window, _| status_text(window, STATUS_LEFT).ends_with(" of 601 lines"))
            .await;
        ui.wait_until("the upper pane", Some(450), first_row).await;
        ui.wait_for_lower_at_least(600).await;
        if moved {
            ui.idle(200).await;
            assert_eq!(ui.position_in(Pane::Lower), position, "{when}");
        } else {
            ui.wait_until("the lower pane", Some(450), |ui| {
                ui.numbers_in(Pane::Lower).first().copied()
            })
            .await;
            ui.assert_top(Pane::Lower, 450, &when);
        }
        ui.assert_top(Pane::Upper, 450, &when);
        assert!(ui.right().starts_with("Indexing"), "the test needs it");
        ui.close();
    }
}

// AC-17

/// What happens to a file between the two apps.
#[derive(Clone, Copy, Debug)]
enum Change {
    CutToHalf,
    FirstByte,
    Replaced,
}

impl Change {
    const ALL: [Self; 3] = [Self::CutToHalf, Self::FirstByte, Self::Replaced];

    fn make(self, path: &Path) {
        match self {
            Self::CutToHalf => cut(path, fs::metadata(path).unwrap().len() / 2),
            Self::FirstByte => OpenOptions::new()
                .write(true)
                .open(path)
                .and_then(|file| file.write_all_at(b"H", 0))
                .expect("write over the first byte"),
            Self::Replaced => {
                let other = path.with_extension("other");
                let lines: String = (0..2_000)
                    .map(|n| format!("{} {n}\n", if n % 5 == 0 { "hit" } else { "other" }))
                    .collect();
                fs::write(&other, format!("another one\n{lines}")).unwrap();
                fs::rename(&other, path).expect("rename the other file over the path");
            }
        }
    }
}

#[gpui_kit::test]
async fn ac17_a_file_that_is_not_as_it_was(cx: &mut TestAppContext) {
    for change in Change::ALL {
        let dir = temp_dir();
        // The second one is as it was.
        let paths = [tenths(&dir, "a.log"), tenths(&dir, "b.log")];
        let kept = Kept::new();
        let mut ui = first_app(&kept.path, &paths, &mut cx.new_app()).await;
        for n in [1, 0] {
            ui.go_to_tab(n);
            ui.add(&hit()[0]);
            ui.press("escape");
            ui.wait_for_lower_count(100).await;
            rest(&mut ui).await;
            ui.press_margin(Pane::Upper, 3);
            ui.scroll_in(Pane::Upper, 299, 0.0);
            ui.scroll_in(Pane::Lower, 50, 0.0);
        }
        ui.assert_saves(
            &kept,
            (0, vec![(3, 3)], 300, Some(501)),
            |session| {
                let tab = &session.tabs[0];
                (session.front, tab.marks.clone(), tab.top, tab.lower_top)
            },
            "the first app",
        )
        .await;
        end(ui);
        change.make(&paths[0]);

        let mut ui = start(&kept.path, cx).await;
        let when = format!("{change:?}");
        ui.wait_until_back(&paths, 0, &on(&hit()), &when).await;
        assert_eq!(ui.labels(), [hit()[0].label()], "{when}: the chips");
        ui.assert_marked(&[], &when);
        assert!(!ui.is_in_place(), "{when}: the mode");
        for pane in Pane::BOTH {
            assert_eq!(ui.position_in(pane), (0, 0.0), "{when}: {pane:?}");
        }
        ui.show(1, &paths[1], &on(&hit())).await;
        ui.assert_marked(&[3], &format!("{when}, the other file"));
        assert_eq!(ui.tops(), (300, Some(501)), "{when}: the other file");
        end(ui);
    }
}

#[gpui_kit::test]
async fn ac17_mode_and_follow_of_such_a_file(cx: &mut TestAppContext) {
    for change in Change::ALL {
        for mode in MODES {
            for following in [false, true] {
                let when = format!("{change:?}, {mode:?}, Follow: {following}");
                let dir = temp_dir();
                let paths = [tenths(&dir, "a.log")];
                let lower_top = (mode == Mode::Split).then_some(501);
                let kept = Kept::with(&session(
                    0,
                    vec![TabSession {
                        follow: following,
                        marks: vec![(3, 10)],
                        ..placed(&paths[0], mode, 501, lower_top)
                    }],
                ));
                change.make(&paths[0]);
                let mut ui = start(&kept.path, cx).await;
                ui.wait_until_back(&paths, 0, &on(&hit()), &when).await;
                assert_eq!(ui.is_in_place(), mode == Mode::InPlace, "{when}: the mode");
                assert_follow(&mut ui, following, &when);
                ui.assert_marked(&[], &when);
                if following {
                    assert_at_ends(&mut ui, &when);
                } else {
                    assert_eq!(ui.position(), (0, 0.0), "{when}: the upper pane");
                    let pane = filtered_pane(mode);
                    assert_eq!(ui.position_in(pane), (0, 0.0), "{when}: {pane:?}");
                    // `Follow` still works.
                    follow(&mut ui);
                }
                end(ui);
            }
        }
    }
}
