//! The window works while the tabs come back, and comes to rest once they
//! are. Spec M7-2, AC-24 and AC-25.

use gpui_kit::TestAppContext;
use skylog_core::session::TabSession;

use crate::files::{huge_file, temp_dir, write_file};
use crate::filter_ui::{Chip, keep_drop};
use crate::follow_ui::{WATCH, on};
use crate::marks_ui::Marks as _;
use crate::session_ui::{Kept, Sessions as _, chip, session, start, start_watched, tab, tenths};
use crate::split_ui::{Pane, Split as _};
use crate::tabs_ui::Tabs as _;

// AC-24

#[gpui_kit::test]
async fn ac24_another_tab_works_while_one_is_indexed_and_filtered(cx: &mut TestAppContext) {
    let huge = huge_file();
    let dir = temp_dir();
    let keep = write_file(&dir, "keep.log", &keep_drop(1_000));
    let busy = TabSession {
        chips: vec![chip(&Chip::include("first"), 0)],
        top: 30_000_000,
        ..tab(&huge.path)
    };
    let kept = Kept::with(&session(1, vec![busy, tab(&keep)]));
    let mut ui = start(&kept.path, cx).await;
    ui.wait_for_tabs(&["huge.log", "keep.log"], 1).await;
    ui.wait_for_status("1,000 lines").await;
    ui.wait_for_log_focus().await;

    ui.press("pagedown");
    ui.press("down");
    let (line, _) = ui.position();
    assert!((2..200).contains(&line), "the keys: at line {line}");
    ui.wheel_in(Pane::Upper, 0.0, -1_800.0);
    assert!(ui.position().0 >= line + 90, "the wheel");
    let number = ui.numbers_in(Pane::Upper)[3];
    ui.click_number(number);
    assert_eq!(ui.whole_line_in(Pane::Upper), Some(number), "a click");
    ui.press_margin(Pane::Upper, number);
    ui.assert_marked(&[number], "the margin");
    ui.add(&Chip::include("keep"));
    ui.wait_for_lower_count(334).await;
    assert_eq!(ui.chip(0).count, "334", "a chip");
    ui.press("escape");

    ui.go_to_tab(0);
    ui.wait_for_chip(0, |count| count == "300…").await;
    let (left, right) = ui.status();
    assert!(left.ends_with(" of 601 lines"), "the busy tab: {left}");
    assert!(right.starts_with("Indexing"), "the test needs it: {right}");
    ui.go_to_tab(1);
    assert_eq!(ui.status().0, "334 of 1,000 lines", "back");
    ui.close();
}

// AC-25

async fn assert_comes_to_rest(watched: bool, cx: &mut TestAppContext) {
    let dir = temp_dir();
    let paths = ["a.log", "b.log", "c.log"].map(|name| tenths(&dir, name));
    let hit = Chip::include("hit");
    let first = TabSession {
        chips: vec![chip(&hit, 0)],
        marks: vec![(3, 5)],
        top: 300,
        lower_top: Some(501),
        ..tab(&paths[0])
    };
    let second = TabSession {
        chips: vec![chip(&hit, 0)],
        in_place: true,
        follow: true,
        ..tab(&paths[1])
    };
    // A line that the file does not have.
    let third = TabSession {
        top: 5_000,
        ..tab(&paths[2])
    };
    let kept = Kept::with(&session(0, vec![first, second, third]));
    let mut ui = if watched {
        start_watched(&kept.path, cx).await
    } else {
        start(&kept.path, cx).await
    };
    let when = format!("watched: {watched}");
    let hits = on(&[hit]);
    ui.wait_until_back(&paths, 0, &hits, &when).await;
    ui.settle();
    let looks = crate::follow_ui::look(&mut ui);
    for frame in 0..WATCH {
        ui.idle(1).await;
        let now = crate::follow_ui::look(&mut ui);
        assert_eq!(now, looks, "{when}: frame {frame}");
    }
    ui.assert_rests(&when).await;
    for (n, chips) in [(1, &hits[..]), (2, &[])] {
        ui.show(n, &paths[n], chips).await;
        ui.assert_rests(&format!("{when}, tab {n}")).await;
    }
}

#[gpui_kit::test]
async fn ac25_the_window_comes_to_rest(cx: &mut TestAppContext) {
    assert_comes_to_rest(false, cx).await;
}

#[gpui_kit::test]
async fn ac25_the_window_comes_to_rest_with_watched_files(cx: &mut TestAppContext) {
    assert_comes_to_rest(true, cx).await;
}
