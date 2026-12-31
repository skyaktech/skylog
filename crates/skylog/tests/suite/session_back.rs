//! The tabs, the window and the chips come back. Spec M7-2, AC-12, AC-13 and
//! AC-19.

use gpui_kit::TestAppContext;
use skylog::args::Options;
use skylog_core::session::{Session, TabSession, WindowPlace};

use crate::files::{numbered, temp_dir, write_file};
use crate::filter_ui::{Chip, Way, file, keep_drop, lines_file};
use crate::follow_ui::{
    assert_follow, follow, init_unwatched, on, rest, wait_until_shown, window_on,
};
use crate::match_ui::Colors as _;
use crate::scan_ui::Mode;
use crate::session_ui::{
    Kept, Sessions as _, assert_stays_empty, chip, end, first_app, init_kept, off, open, session,
    start, tab,
};
use crate::split_ui::Split as _;
use crate::tabs_ui::{Tabs as _, assert_as_fresh_window_of, log_files};

// AC-12

#[gpui_kit::test]
async fn ac12_the_tabs_and_the_window_come_back(cx: &mut TestAppContext) {
    let dir = temp_dir();
    // The first one takes the longest.
    let paths = vec![
        write_file(&dir, "large.log", &numbered("large", 20_000)),
        write_file(&dir, "b.log", &numbered("b", 30)),
        write_file(&dir, "c.log", &numbered("c", 40)),
    ];
    let kept = Kept::new();
    let mut ui = first_app(&kept.path, &paths, cx).await;
    ui.go_to_tab(1);
    ui.resize(900.0, 600.0);
    let place = ui.place();
    let observe = |session: Session| (session.front, session.window);
    ui.assert_saves(&kept, (1, Some(place)), observe, "the first app")
        .await;
    end(ui);

    let mut ui = start(&kept.path, cx).await;
    assert_eq!(ui.place(), place, "the window, at once");
    ui.wait_until_back(&paths, 1, &[], "a start").await;
    assert_eq!(ui.place(), place, "the window");
    for (n, path) in paths.iter().enumerate() {
        ui.show(n, path, &[]).await;
    }

    let mut cx = ui.cx.clone();
    let mut second = open(Options::default(), &mut cx).await;
    assert_stays_empty(&mut second, "a second window").await;
    let mut third = open(file(&paths[2]), &mut cx).await;
    wait_until_shown(&mut third, &paths[2], &[]).await;
    third.long_rest().await;
    third.assert_tabs(&["c.log"], 0, "one more, with a file");
}

#[gpui_kit::test]
async fn ac12_the_window_is_where_it_was(cx: &mut TestAppContext) {
    let (_dir, paths) = log_files(2);
    let place = WindowPlace {
        x: 100.0,
        y: 80.0,
        width: 900.0,
        height: 600.0,
    };
    let kept = Kept::with(&Session {
        window: Some(place),
        ..session(0, paths.iter().map(|path| tab(path)).collect())
    });
    let mut ui = start(&kept.path, cx).await;
    assert_eq!(ui.place(), place);
    ui.wait_until_back(&paths, 0, &[], "a start").await;
    assert_eq!(ui.place(), place, "later");
}

#[gpui_kit::test]
async fn ac12_a_session_without_a_place_of_the_window(cx: &mut TestAppContext) {
    let (_dir, paths) = log_files(1);
    init_unwatched(cx);
    let place = open(Options::default(), cx).await.place();
    let kept = Kept::with(&session(0, vec![tab(&paths[0])]));
    let mut ui = start(&kept.path, cx).await;
    assert_eq!(ui.place(), place, "not as a window without a session");
    ui.wait_until_back(&paths, 0, &[], "a start").await;
}

/// The files are opened in the background, each iteration in another order.
#[gpui_kit::test(iterations = 5)]
async fn ac12_the_order_is_that_of_the_session(cx: &mut TestAppContext) {
    let (_dir, mut paths) = log_files(5);
    paths.swap(0, 3);
    paths.swap(1, 4);
    let tabs = paths.iter().map(|path| tab(path)).collect();
    let kept = Kept::with(&session(2, tabs));
    let mut ui = start(&kept.path, cx).await;
    ui.wait_until_back(&paths, 2, &[], "a start").await;
    ui.long_rest().await;
    ui.assert_tabs(&["d.log", "e.log", "c.log", "a.log", "b.log"], 2, "at rest");
}

// AC-13

#[gpui_kit::test]
async fn ac13_chips_mode_and_follow(cx: &mut TestAppContext) {
    let dir = temp_dir();
    let paths = vec![
        write_file(&dir, "keep.log", &keep_drop(1_000)),
        lines_file(
            &dir,
            "table.log",
            &["INFO start", "ERROR disk", "WARN slow ERROR", "INFO error"].repeat(100),
        ),
    ];
    let kept = Kept::new();
    let mut ui = first_app(&kept.path, &paths, cx).await;

    // In place, with one that was changed, a regex, and one that is off.
    ui.go_to_tab(0);
    for one in [
        Chip::include("nothing of this"),
        Chip::exclude(r"1\d").regex(),
        Chip::include("KEEP 5").case(),
    ] {
        ui.add(&one);
    }
    ui.double_click_chip(0);
    ui.enter("keep", false, false, Way::Enter);
    ui.click_chip(2);
    ui.press("escape");
    ui.switch();
    let first = [
        (Chip::include("keep"), true),
        (Chip::exclude(r"1\d").regex(), true),
        (Chip::include("KEEP 5").case(), false),
    ];
    rest(&mut ui).await;
    let first_shown = (ui.chips(), ui.chip_colors());

    // Split, with `Follow`. The first chip is gone, so the colors are not
    // those of new chips.
    ui.go_to_tab(1);
    for one in ["start", "ERROR", "WARN"] {
        ui.add(&Chip::include(one).case());
    }
    ui.remove_chip(0);
    ui.press("escape");
    let second = on(&[Chip::include("ERROR").case(), Chip::include("WARN").case()]);
    follow(&mut ui);
    rest(&mut ui).await;
    let second_shown = (ui.chips(), ui.chip_colors());
    let observe = |session: Session| {
        let of = |tab: &TabSession| (tab.chips.clone(), tab.in_place, tab.follow);
        session.tabs.iter().map(of).collect::<Vec<_>>()
    };
    let expected = vec![
        (
            vec![
                chip(&first[0].0, 0),
                chip(&first[1].0, 1),
                off(chip(&first[2].0, 2)),
            ],
            true,
            false,
        ),
        (
            vec![chip(&second[0].0, 1), chip(&second[1].0, 2)],
            false,
            true,
        ),
    ];
    ui.assert_saves(&kept, expected, observe, "the first app")
        .await;
    end(ui);

    let mut ui = start(&kept.path, cx).await;
    ui.wait_until_back(&paths, 1, &second, "a start").await;
    assert!(!ui.is_in_place(), "the mode of the second tab");
    assert_follow(&mut ui, true, "the second tab");
    assert_eq!((ui.chips(), ui.chip_colors()), second_shown);
    ui.show(0, &paths[0], &first).await;
    assert!(ui.is_in_place(), "the mode of the first tab");
    assert_follow(&mut ui, false, "the first tab");
    assert_eq!((ui.chips(), ui.chip_colors()), first_shown);

    let mut other = cx.new_app();
    init_unwatched(&mut other);
    assert_as_fresh_window_of(&mut other, &mut ui, &paths[0], &first, "the first tab").await;
    ui.show(1, &paths[1], &second).await;
    assert_as_fresh_window_of(&mut other, &mut ui, &paths[1], &second, "the second tab").await;
}

#[gpui_kit::test]
async fn a_chip_with_a_text_over_10_000_bytes_is_left_out(cx: &mut TestAppContext) {
    let dir = temp_dir();
    let path = write_file(&dir, "a.log", &numbered("a", 30));
    let kept = Kept::with(&session(
        0,
        vec![TabSession {
            chips: vec![
                chip(&Chip::include(&"k".repeat(10_001)), 0),
                chip(&Chip::include("a 1"), 1),
            ],
            ..tab(&path)
        }],
    ));
    init_kept(&kept.path, cx);
    let mut ui = start(&kept.path, cx).await;
    ui.wait_until_back(&[path], 0, &on(&[Chip::include("a 1")]), "a start")
        .await;
    assert_eq!(ui.labels(), ["Include a 1"]);
}

/// `split` and in place once more, with every chip on: what is shown is worked
/// out anew, in the front and behind.
#[gpui_kit::test]
async fn ac13_every_chip_scans_again(cx: &mut TestAppContext) {
    let dir = temp_dir();
    let paths: Vec<_> = ["a.log", "b.log"]
        .map(|name| write_file(&dir, name, &keep_drop(20_000)))
        .into();
    let chips = [Chip::include("keep"), Chip::exclude("7")];
    let of = |n: usize| TabSession {
        chips: vec![chip(&chips[0], 0), chip(&chips[1], 1)],
        in_place: n == 1,
        ..tab(&paths[n])
    };
    let kept = Kept::with(&session(0, vec![of(0), of(1)]));
    // Lines that came between the two apps are looked at, too.
    use std::io::Write as _;
    for path in &paths {
        let mut file = std::fs::OpenOptions::new().append(true).open(path).unwrap();
        file.write_all(b"keep late\ndrop late\n").unwrap();
    }
    let mut ui = start(&kept.path, cx).await;
    ui.wait_until_back(&paths, 0, &on(&chips), "a start").await;
    let mut other = cx.new_app();
    init_unwatched(&mut other);
    for (n, path) in paths.iter().enumerate() {
        let when = format!("tab {n}");
        ui.show(n, path, &on(&chips)).await;
        assert_eq!(ui.is_in_place(), n == 1, "{when}: the mode");
        assert_as_fresh_window_of(&mut other, &mut ui, path, &on(&chips), &when).await;
    }
}

#[gpui_kit::test]
async fn ac13_the_colors_of_the_bar(cx: &mut TestAppContext) {
    let (_dir, paths) = log_files(1);
    let texts = ["a 1", "a 2", "a 3", "a 4"];
    let chips = texts.map(Chip::include);
    init_unwatched(cx);
    let mut ui = window_on(Mode::Split, &paths[0], &chips, cx).await;
    let colors = ui.chip_colors();
    end(ui);

    for (of_session, expected) in [
        ([3, 1, 1, 0], [3, 1, 1, 0]),
        // The bar has eight. For another one: as for a new chip.
        ([0, 1_000, 2, 3], [0, 1, 2, 3]),
    ] {
        let kept_chips = std::iter::zip(&chips, of_session)
            .map(|(one, color)| chip(one, color))
            .collect();
        let kept = Kept::with(&session(
            0,
            vec![TabSession {
                chips: kept_chips,
                ..tab(&paths[0])
            }],
        ));
        let mut ui = start(&kept.path, cx).await;
        let when = format!("the colors {of_session:?}");
        ui.wait_until_back(&paths, 0, &on(&chips), &when).await;
        let found = ui.chip_colors();
        assert_eq!(found, expected.map(|n: usize| colors[n]), "{when}");
        end(ui);
    }
}

// AC-19

#[gpui_kit::test]
async fn ac19_a_path_that_is_there_twice(cx: &mut TestAppContext) {
    let (_dir, paths) = log_files(2);
    let (one, two) = (Chip::include("a 1"), Chip::include("a 2"));
    let first = TabSession {
        chips: vec![chip(&one, 0)],
        marks: vec![(2, 2)],
        ..tab(&paths[0])
    };
    let again = TabSession {
        chips: vec![chip(&two, 0)],
        marks: vec![(3, 3)],
        in_place: true,
        ..tab(&paths[0])
    };
    let kept = Kept::with(&session(1, vec![first, tab(&paths[1]), again]));
    let mut ui = start(&kept.path, cx).await;
    ui.wait_until_back(&paths, 1, &[], "a start").await;
    ui.long_rest().await;
    ui.assert_tabs(&["a.log", "b.log"], 1, "at rest");
    ui.show(0, &paths[0], &on(&[one])).await;
    use crate::marks_ui::Marks as _;
    ui.assert_marked(&[2], "the tab");
    assert!(!ui.is_in_place(), "the mode");
}
