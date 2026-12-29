//! Files from outside in an app that keeps its session: a start with files,
//! drops, and files asked for while the tabs come back. Spec M7-3, AC-8, AC-9,
//! AC-16 and AC-19.

use std::{
    fs,
    os::unix::fs::symlink,
    path::{Path, PathBuf},
};

use gpui_kit::{AppContext as _, TestAppContext, base::Root};
use skylog::{
    app::{self, Os},
    args::Options,
    main_view::MainView,
};
use skylog_core::session::{Session, TabSession};

use crate::files::{numbered, write_file};
use crate::filter_ui::{Chip, Ui};
use crate::follow_ui::on;
use crate::linux_paths::vars;
use crate::marks_ui::Marks as _;
use crate::outside_ui::{
    FOLDER, MISSING, Outside as _, assert_lines, files, folder, missing, open_in_tab, submit,
};
use crate::session_ui::{
    Kept, Sessions as _, chip, end, first_app, session, start, start_with, tab, titles,
};
use crate::split_ui::Pane;
use crate::tabs_ui::{Tabs as _, log_files};

/// The chip of the first tab of [`three`].
fn one() -> Chip {
    Chip::include("a 1")
}

/// A session of `a b c` with `b` in front. `a` has a chip, a mark and a place.
fn three(paths: &[PathBuf]) -> Kept {
    let first = TabSession {
        chips: vec![chip(&one(), 0)],
        marks: vec![(2, 2)],
        top: 301,
        ..tab(&paths[0])
    };
    Kept::with(&session(1, vec![first, tab(&paths[1]), tab(&paths[2])]))
}

/// What the session tells of its tabs: the one in front, and the path and the
/// texts of the chips of each.
type Told = (usize, Vec<(PathBuf, Vec<String>)>);

fn told(session: Session) -> Told {
    let tabs = session.tabs.into_iter().map(|tab| {
        let chips = tab.chips.into_iter().map(|chip| chip.text).collect();
        (PathBuf::from(tab.path), chips)
    });
    (session.front, tabs.collect())
}

/// What [`told`] gives for tabs at `paths` of which only `a` has its chip.
fn expected(front: usize, paths: &[PathBuf], a: &Path) -> Told {
    let chips = |path: &PathBuf| {
        if path == a { vec![one().text] } else { vec![] }
    };
    let tabs = paths.iter().map(|path| (path.clone(), chips(path)));
    (front, tabs.collect())
}

/// Asserts that the tab in front, which is that of `a`, has what the session
/// has for it.
#[track_caller]
fn assert_first_as_it_was(ui: &mut Ui, when: &str) {
    ui.assert_marked(&[2], when);
    ui.assert_top(Pane::Upper, 301, when);
}

// AC-8 and AC-9

#[gpui_kit::test]
async fn ac8_ac9_new_files_come_after_those_of_the_session(cx: &mut TestAppContext) {
    let (dir, paths) = log_files(4);
    let link = dir.path().join("link.log");
    symlink(&paths[0], &link).expect("make a link");
    for a in [&paths[0], &link] {
        let when = format!("a start with d and {a:?}");
        let kept = three(&paths);
        let mut ui = start_with(&kept.path, files(&[&paths[3], a]), cx).await;
        ui.wait_until_back(&paths, 0, &on(&[one()]), &when).await;
        assert_first_as_it_was(&mut ui, &when);
        ui.assert_no_dialog(&when).await;
        ui.assert_tabs(&["a.log", "b.log", "c.log", "d.log"], 0, &when);
        ui.assert_saves(&kept, expected(0, &paths, &paths[0]), told, &when)
            .await;
        ui.show(3, &paths[3], &[]).await;
        ui.assert_clean("the new tab");
        let last = expected(3, &paths, &paths[0]);
        ui.assert_saves(&kept, last, told, "d in front").await;
        end(ui);

        let mut ui = start(&kept.path, cx).await;
        ui.wait_until_back(&paths, 3, &[], "a start without files")
            .await;
        ui.show(0, &paths[0], &on(&[one()])).await;
        assert_first_as_it_was(&mut ui, "a start without files");
        end(ui);
    }
}

#[gpui_kit::test(iterations = 3)]
async fn ac8_the_new_files_are_in_the_order_given(cx: &mut TestAppContext) {
    let (_dir, paths) = log_files(6);
    let kept = three(&paths);
    let given = [&paths[5], &paths[1], &paths[3], &paths[4]];
    let mut ui = start_with(&kept.path, files(&given), cx).await;
    let tabs = [0, 1, 2, 5, 3, 4].map(|n| paths[n].clone());
    ui.wait_until_back(&tabs, 5, &[], "f b d e").await;
    ui.assert_saves(&kept, expected(5, &tabs, &paths[0]), told, "f b d e")
        .await;
}

#[gpui_kit::test]
async fn ac8_files_of_both_that_cannot_be_opened(cx: &mut TestAppContext) {
    let (dir, paths) = log_files(4);
    let kept = three(&paths);
    let gone = missing(&dir, "missing.log");
    fs::remove_file(&paths[2]).expect("remove the test file");
    let mut ui = start_with(&kept.path, files(&[&paths[3], &gone]), cx).await;
    let (title, text) = ui.only_dialog("c and one more").await;
    assert_eq!(title, "Cannot open 2 files");
    assert_lines(&text, &[(&paths[2], MISSING), (&gone, MISSING)]);
    let left = [0, 1, 3].map(|n| paths[n].clone());
    ui.wait_until_back(&left, 2, &[], "d in front").await;
    ui.assert_saves(&kept, expected(2, &left, &paths[0]), told, "without them")
        .await;
    end(ui);

    let mut ui = start(&kept.path, cx).await;
    ui.wait_until_back(&left, 2, &[], "the next start").await;
    ui.assert_no_dialog("the next start").await;
}

#[gpui_kit::test]
async fn ac8_none_of_the_files_can_be_opened(cx: &mut TestAppContext) {
    let (dir, paths) = log_files(3);
    let kept = three(&paths);
    let (gone, logs) = (missing(&dir, "missing.log"), folder(&dir, "logs"));
    let mut ui = start_with(&kept.path, files(&[&gone, &logs]), cx).await;
    let (title, text) = ui.only_dialog("none of two").await;
    assert_eq!(title, "Cannot open 2 files");
    assert_lines(&text, &[(&gone, MISSING), (&logs, FOLDER)]);
    ui.wait_until_back(&paths, 1, &[], "b was in front").await;
    end(ui);

    // The last one given that could be opened is one of the session.
    let kept = three(&paths);
    let given = [&paths[2], &gone];
    let mut ui = start_with(&kept.path, files(&given), cx).await;
    let (title, text) = ui.only_dialog("the last of two").await;
    assert_eq!((&*title, &*text), ("Cannot open missing.log", MISSING));
    ui.wait_until_back(&paths, 2, &[], "c in front").await;
    ui.assert_saves(&kept, expected(2, &paths, &paths[0]), told, "c in front")
        .await;
}

/// As spec M7-2 has it for one file.
#[test]
fn ac8_a_start_with_files_keeps_its_session() {
    let home = vars(&[("HOME", "/Users/someone")]);
    let options = files(&["a.log", "b.log"]);
    let path = PathBuf::from("/Users/someone/Library/Application Support/skylog/session.json");
    assert_eq!(app::session_path(&options, Os::MacOs, &home), Some(path));
    let without = Options {
        session: false,
        ..options
    };
    assert_eq!(app::session_path(&without, Os::MacOs, &home), None);
}

// AC-16

#[gpui_kit::test]
async fn ac16_a_dropped_file_is_in_the_session(cx: &mut TestAppContext) {
    let (_dir, paths) = log_files(3);
    let kept = Kept::new();
    let mut ui = first_app(&kept.path, &paths[..1], cx).await;
    ui.drop_files(&[&paths[2], &paths[1]]);
    let tabs = [0, 2, 1].map(|n| paths[n].clone());
    ui.wait_until_back(&tabs, 2, &[], "two files dropped").await;
    let none = Path::new("");
    ui.assert_saves(&kept, expected(2, &tabs, none), told, "two files dropped")
        .await;
    // One that a tab has.
    ui.drop_files(&[&paths[2]]);
    ui.wait_until_back(&tabs, 1, &[], "one of them again").await;
    ui.assert_saves(&kept, expected(1, &tabs, none), told, "one of them again")
        .await;
    end(ui);

    let mut ui = start(&kept.path, cx).await;
    ui.wait_until_back(&tabs, 1, &[], "the next start").await;
}

// AC-19

/// How files are asked for while the tabs come back.
#[derive(Clone, Copy, Debug)]
enum Way {
    /// In one update of the window.
    OpenInTab,
    /// One drop.
    Drop,
}

/// A window of an app that is set up, before anything else of its start has
/// run. To await the window would let the app run, and the tabs could be back
/// before the test goes on.
fn open_at_once(cx: &TestAppContext) -> Ui {
    let _opened = cx.update(|cx| app::open(Options::default(), cx));
    while cx.windows().is_empty() {
        assert!(cx.executor().tick(), "the window did not open");
    }
    let window = cx.windows()[0];
    let mut cx = cx.clone();
    let main = cx
        .update_window(window, |root, _, cx| {
            let root = root.downcast::<Root>().expect("the root of the window");
            let main = root.read(cx).view().clone().downcast::<MainView>();
            main.expect("the view of the window")
        })
        .expect("the window is open");
    Ui { cx, window, main }
}

/// A session of `a b c`, `a` with 20,000 lines and `b` with a chip and a mark.
/// `c` is in front. Asks for `asked`, by their places in `a b c d`, right after
/// the start: the tab `front` is in front then.
async fn assert_asked_while_returning(
    way: Way,
    asked: &[usize],
    front: usize,
    cx: &mut TestAppContext,
) {
    let when = format!("{way:?} of {asked:?}");
    let (dir, mut paths) = log_files(4);
    paths[0] = write_file(&dir, "a.log", &numbered("a", 20_000));
    let hit = Chip::include("b 1");
    let second = TabSession {
        chips: vec![chip(&hit, 0)],
        marks: vec![(3, 5)],
        top: 301,
        ..tab(&paths[1])
    };
    let tabs = vec![tab(&paths[0]), second, tab(&paths[2])];
    let kept = Kept::with(&session(2, tabs));
    let count = if asked.contains(&3) { 4 } else { 3 };

    let mut later = cx.new_app();
    crate::session_ui::init_kept(&kept.path, &mut later);
    let mut ui = match way {
        Way::OpenInTab => {
            let ui = open_at_once(&later);
            let asks: Vec<_> = asked.iter().map(|&n| open_in_tab(&ui, &paths[n])).collect();
            later
                .update_window(ui.window, |_, window, cx| {
                    for ask in asks {
                        ask(window, cx);
                    }
                })
                .expect("the window is open");
            ui
        }
        Way::Drop => {
            let mut ui = open_at_once(&later);
            let dropped: Vec<&Path> = asked.iter().map(|&n| paths[n].as_path()).collect();
            let at = ui.middle();
            ui.drag_files(&dropped, at);
            assert_eq!(ui.tab_count(), 1, "{when}: the tabs are back already");
            ui.act(|window, cx| submit(at, window, cx));
            ui
        }
    };

    let paths = &paths[..count];
    let hits = on(&[hit]);
    let chips = if front == 1 { &hits[..] } else { &[] };
    ui.wait_until_back(paths, front, chips, &when).await;
    ui.assert_no_dialog(&when).await;
    let names = titles(paths);
    let names: Vec<&str> = names.iter().map(String::as_str).collect();
    ui.assert_tabs(&names, front, &when);
    let paths_of = |session: Session| {
        let (front, tabs) = told(session);
        (front, tabs.into_iter().map(|tab| tab.0).collect::<Vec<_>>())
    };
    ui.assert_saves(&kept, (front, paths.to_vec()), paths_of, &when)
        .await;
    if front == 3 {
        ui.assert_clean(&when);
        ui.show(1, &paths[1], &hits).await;
    }
    if front == 1 || front == 3 {
        ui.assert_marked(&[3, 4, 5], &when);
        ui.assert_top(Pane::Upper, 301, &when);
    }
    end(ui);
}

#[gpui_kit::test(iterations = 3)]
async fn ac19_open_in_tab_while_the_session_comes_back(cx: &mut TestAppContext) {
    // A fourth file and then the second of the session, the other way round,
    // and only one that the session has.
    assert_asked_while_returning(Way::OpenInTab, &[3, 1], 1, cx).await;
    assert_asked_while_returning(Way::OpenInTab, &[1, 3], 3, cx).await;
    assert_asked_while_returning(Way::OpenInTab, &[1], 1, cx).await;
}

#[gpui_kit::test(iterations = 3)]
async fn ac19_a_drop_while_the_session_comes_back(cx: &mut TestAppContext) {
    assert_asked_while_returning(Way::Drop, &[3, 1], 1, cx).await;
    assert_asked_while_returning(Way::Drop, &[1, 3], 3, cx).await;
    assert_asked_while_returning(Way::Drop, &[1], 1, cx).await;
}
