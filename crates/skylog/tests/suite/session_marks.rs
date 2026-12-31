//! The marks that come back, and those that are not kept. Spec M7-2, AC-10 and
//! AC-14. Then marks of a file that was away while the session was saved.

use std::{
    fs::{self, OpenOptions, Permissions},
    io::Write as _,
    os::unix::fs::PermissionsExt as _,
};

use gpui_kit::TestAppContext;
use skylog_core::session::{Session, TabSession};

use crate::files::{numbered, temp_dir, write_file};
use crate::filter_ui::Chip;
use crate::follow_ui::on;
use crate::marks_ui::{Marks as _, TOGGLE_KEY};
use crate::session_ui::{
    Kept, Sessions as _, chip, end, first_app, normal, session, start, start_watched, tab,
    tenth_lines, tenths,
};
use crate::split_ui::Pane;
use crate::tabs_ui::{OPEN_HERE_KEY, Tabs as _};

/// The most ranges of marks that are kept.
const MOST: u64 = 10_000;

fn marks_of(n: usize) -> impl Fn(Session) -> Vec<(u64, u64)> {
    move |session| normal(session).tabs[n].marks.clone()
}

// AC-10

#[gpui_kit::test]
async fn ac10_more_than_10_000_ranges(cx: &mut TestAppContext) {
    let dir = temp_dir();
    let paths = [write_file(&dir, "a.log", &numbered("a", 2 * MOST + 100))];
    let marks: Vec<_> = (0..MOST).map(|n| (2 * n + 1, 2 * n + 1)).collect();
    let kept = Kept::with(&session(
        0,
        vec![TabSession {
            marks: marks.clone(),
            ..tab(&paths[0])
        }],
    ));
    let mut ui = start(&kept.path, cx).await;
    ui.wait_until_back(&paths, 0, &[], "a start").await;
    assert_eq!(ui.mark_count(), MOST, "the marks that came back");

    let one = Chip::include("a 1");
    ui.add(&one);
    ui.press("escape");
    let observe = |session: Session| {
        let marks = marks_of(0)(session.clone());
        (marks, session.tabs[0].chips.clone())
    };
    let expected = (marks, vec![chip(&one, 0)]);
    ui.assert_saves(&kept, expected, observe, "10,000 ranges")
        .await;

    ui.mark_at(Pane::Upper, 2 * MOST + 50);
    assert_eq!(ui.mark_count(), MOST + 1);
    let expected = (vec![], vec![chip(&one, 0)]);
    ui.assert_saves(&kept, expected, observe, "one range more")
        .await;
    assert_eq!(ui.mark_count(), MOST + 1, "the window has them all");
}

// AC-14

#[gpui_kit::test]
async fn ac14_marks_come_back_on_the_same_lines(cx: &mut TestAppContext) {
    let dir = temp_dir();
    let paths = [tenths(&dir, "a.log"), tenths(&dir, "b.log")];
    let kept = Kept::new();
    let mut ui = first_app(&kept.path, &paths, cx).await;
    // In the tab that will be behind, by the margin.
    ui.press_margin(Pane::Upper, 2);
    ui.go_to_tab(0);
    ui.press_margin(Pane::Upper, 3);
    ui.press_margin(Pane::Upper, 4);
    ui.click_number(11);
    ui.press(TOGGLE_KEY);
    ui.mark_at(Pane::Upper, 800);
    ui.assert_saves(
        &kept,
        vec![(3, 4), (11, 11), (800, 800)],
        marks_of(0),
        "the first app",
    )
    .await;
    end(ui);

    for path in &paths {
        let mut file = OpenOptions::new().append(true).open(path).unwrap();
        file.write_all(tenth_lines(1_000..1_100).as_bytes())
            .expect("append to the test file");
    }
    let mut ui = start(&kept.path, cx).await;
    ui.wait_until_back(&paths, 0, &[], "a start").await;
    ui.assert_marked(&[3, 4, 11, 800], "the tab in front");
    ui.show(1, &paths[1], &[]).await;
    ui.assert_marked(&[2], "the tab behind");
}

#[gpui_kit::test]
async fn ac14_a_mark_on_a_line_that_is_not_there(cx: &mut TestAppContext) {
    let dir = temp_dir();
    let paths = [tenths(&dir, "a.log"), tenths(&dir, "b.log")];
    let chips = [Chip::include("hit")];
    let first = TabSession {
        chips: vec![chip(&chips[0], 0)],
        marks: vec![(5, 5), (991, 1_010), (5_000, 5_000)],
        ..tab(&paths[0])
    };
    let second = TabSession {
        marks: vec![(1_000, u64::MAX)],
        ..tab(&paths[1])
    };
    for watched in [false, true] {
        let kept = Kept::with(&session(0, vec![first.clone(), second.clone()]));
        let mut ui = if watched {
            start_watched(&kept.path, cx).await
        } else {
            start(&kept.path, cx).await
        };
        let when = |what: &str| format!("{what}, watched: {watched}");
        ui.wait_until_back(&paths, 0, &on(&chips), &when("a start"))
            .await;
        let marked: Vec<u64> = [5].into_iter().chain(991..=1_000).collect();
        ui.assert_marked(&marked, &when("the first tab"));
        ui.show(1, &paths[1], &[]).await;
        ui.assert_marked(&[1_000], &when("the second tab"));
        end(ui);
    }
}

/// How the file is away for a moment.
#[derive(Clone, Copy, Debug)]
enum Away {
    Renamed,
    Unreadable,
}

/// The file of a tab is away while the session is saved, for what was done in
/// another tab. Then it is back, and nothing changes until the app quits.
async fn assert_kept_when_away(away: Away, cx: &mut TestAppContext) {
    let when = format!("{away:?}");
    let dir = temp_dir();
    let paths = [tenths(&dir, "a.log"), tenths(&dir, "b.log")];
    let kept = Kept::new();
    let mut cx = cx.new_app();
    let mut ui = first_app(&kept.path, &paths, &mut cx).await;
    ui.go_to_tab(0);
    ui.mark_at(Pane::Upper, 500);
    let before = [vec![(500, 500)], vec![]];
    let marks = |session: Session| [marks_of(0)(session.clone()), marks_of(1)(session)];
    ui.assert_saves(&kept, before, marks, &when).await;
    let (top, _) = ui.tops();
    assert!(top > 1, "{when}: line 500 is on screen from line {top} on");

    let beside = dir.path().join("away.log");
    let mode = |mode| fs::set_permissions(&paths[0], Permissions::from_mode(mode)).unwrap();
    match away {
        Away::Renamed => fs::rename(&paths[0], &beside).unwrap(),
        Away::Unreadable => mode(0o000),
    }
    ui.go_to_tab(1);
    ui.press_margin(Pane::Upper, 2);
    let after = [vec![(500, 500)], vec![(2, 2)]];
    ui.assert_saves(&kept, after, marks, &when).await;
    match away {
        Away::Renamed => fs::rename(&beside, &paths[0]).unwrap(),
        Away::Unreadable => mode(0o644),
    }
    end(ui);

    let mut ui = start(&kept.path, &cx).await;
    ui.wait_until_back(&paths, 1, &[], &when).await;
    ui.show(0, &paths[0], &[]).await;
    ui.assert_marked(&[500], &when);
    ui.assert_top(Pane::Upper, top, &when);
    end(ui);
}

#[gpui_kit::test]
async fn marks_stay_when_the_file_was_away_during_a_save(cx: &mut TestAppContext) {
    for away in [Away::Renamed, Away::Unreadable] {
        assert_kept_when_away(away, cx).await;
    }
}

/// The session has the file twice, and both tabs need its stamp of before.
#[gpui_kit::test]
async fn marks_stay_when_a_file_with_two_tabs_was_away_during_two_saves(cx: &mut TestAppContext) {
    let dir = temp_dir();
    let paths = [tenths(&dir, "a.log"), tenths(&dir, "b.log")];
    let kept = Kept::new();
    let mut ui = first_app(&kept.path, &paths, cx).await;
    ui.open_tabs(&[tenths(&dir, "c.log")]).await;
    ui.choose_with(OPEN_HERE_KEY, &[&paths[0]]);
    ui.wait_for_tabs(&["a.log", "b.log", "a.log"], 2).await;
    ui.go_to_tab(0);
    ui.press_margin(Pane::Upper, 5);
    ui.assert_saves(&kept, vec![(5, 5)], marks_of(0), "a mark")
        .await;

    let beside = dir.path().join("away.log");
    fs::rename(&paths[0], &beside).unwrap();
    ui.go_to_tab(1);
    for (line, marks) in [(2, vec![(2, 2)]), (4, vec![(2, 2), (4, 4)])] {
        ui.press_margin(Pane::Upper, line);
        ui.assert_saves(&kept, marks, marks_of(1), "the file is away")
            .await;
    }
    fs::rename(&beside, &paths[0]).unwrap();
    end(ui);

    let mut ui = start(&kept.path, cx).await;
    ui.wait_until_back(&paths, 1, &[], "a start").await;
    ui.show(0, &paths[0], &[]).await;
    ui.assert_marked(&[5], "the file is as it was");
}

/// As [`assert_kept_when_away`], but another file is there when the app
/// starts again.
#[gpui_kit::test]
async fn marks_go_when_another_file_came_after_it_was_away(cx: &mut TestAppContext) {
    let dir = temp_dir();
    let paths = [tenths(&dir, "a.log"), tenths(&dir, "b.log")];
    let kept = Kept::new();
    let mut ui = first_app(&kept.path, &paths, cx).await;
    ui.go_to_tab(0);
    ui.press_margin(Pane::Upper, 5);
    ui.assert_saves(&kept, vec![(5, 5)], marks_of(0), "a mark")
        .await;
    fs::remove_file(&paths[0]).unwrap();
    ui.go_to_tab(1);
    ui.press_margin(Pane::Upper, 2);
    ui.assert_saves(&kept, vec![(2, 2)], marks_of(1), "the file is away")
        .await;
    write_file(&dir, "a.log", &numbered("another", 2_000));
    end(ui);

    let mut ui = start(&kept.path, cx).await;
    ui.wait_until_back(&paths, 1, &[], "a start").await;
    ui.show(0, &paths[0], &[]).await;
    ui.assert_marked(&[], "another file");
}
