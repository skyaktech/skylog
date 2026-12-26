//! The marks that come back, and those that are not kept. Spec M7-2, AC-10 and
//! AC-14.

use std::{fs::OpenOptions, io::Write as _};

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
use crate::tabs_ui::Tabs as _;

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
