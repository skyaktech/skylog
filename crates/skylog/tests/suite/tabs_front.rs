//! What tells of the tab in front and acts on it: `MainView`, the menus, keys
//! and clicks. And the highlighters, which are those of every tab. Spec M7-1,
//! AC-4, AC-5, AC-16 and AC-17.

use gpui_kit::{EntityId, Hsla, TestAppContext};
use skylog_core::rules::RuleColor;

use crate::files::{temp_dir, write_file};
use crate::filter_ui::{Chip, Ui, generated, keep_drop, lines_file};
use crate::find_ui::Find as _;
use crate::follow_ui::{
    follow, follows, init_unwatched, rest, wait_until_shown, window, window_on,
};
use crate::marks_ui::{Marks as _, TOGGLE_KEY};
use crate::match_ui::table_bytes;
use crate::rules_ui::{Rules as _, rule, whole as whole_line};
use crate::scan_ui::{CONTINUE, Mode, STOP, Scans as _, count_in};
use crate::split_ui::{Pane, Split as _, menu_checked};
use crate::tabs_ui::{CLOSE_KEY, Tabs as _, tabs};

// AC-4

/// What the functions of `MainView` tell, without drawing a frame.
#[derive(Clone, Debug, PartialEq)]
struct Told {
    log: Option<EntityId>,
    lower: Option<EntityId>,
    in_place: bool,
    follows: bool,
    colors: Vec<Option<Hsla>>,
    mark_count: u64,
    /// Whether the first six lines are marked.
    marks: Vec<bool>,
}

fn told(ui: &mut Ui) -> Told {
    let main = ui.main.clone();
    ui.cx.read(|cx| {
        let main = main.read(cx);
        Told {
            log: main.log_view().map(|view| view.entity_id()),
            lower: main.matches_view().map(|view| view.entity_id()),
            in_place: main.is_in_place(),
            follows: main.follows(),
            colors: (0..3).map(|n| main.chip_color(n, cx)).collect(),
            mark_count: main.mark_count(),
            marks: (0..6).map(|line| main.is_marked(line)).collect(),
        }
    })
}

#[gpui_kit::test]
async fn ac4_the_functions_tell_of_the_tab_in_front(cx: &mut TestAppContext) {
    let (_dir, _, mut ui) = tabs(2, cx).await;
    ui.go_to_tab(0);
    ui.add(&Chip::include("a"));
    ui.add(&Chip::exclude("9"));
    ui.mark_at(Pane::Upper, 2);
    ui.mark_at(Pane::Upper, 5);
    rest(&mut ui).await;
    let first = told(&mut ui);
    assert!(first.lower.is_some() && !first.in_place && !first.follows);
    assert!(first.colors[0].is_some() && first.colors[1].is_some());
    assert_eq!(first.mark_count, 2);
    assert_eq!(first.marks, [false, true, false, false, true, false]);

    ui.go_to_tab(1);
    ui.switch();
    ui.mark_at(Pane::Upper, 1);
    follow(&mut ui);
    rest(&mut ui).await;
    let second = told(&mut ui);
    assert!(second.log.is_some());
    assert_ne!(second.log, first.log, "both tabs have one log");
    assert_eq!(second.lower, None);
    assert!(second.in_place && second.follows);
    assert_eq!(second.colors, [None; 3]);
    assert_eq!(second.mark_count, 1);
    assert_eq!(second.marks, [true, false, false, false, false, false]);

    ui.go_to_tab(0);
    assert_eq!(told(&mut ui), first, "the first again");
    ui.go_to_tab(1);
    assert_eq!(told(&mut ui), second, "the second again");
}

#[gpui_kit::test]
async fn ac4_open_file_and_show_generated_change_the_tab_in_front(cx: &mut TestAppContext) {
    let (dir, _, mut ui) = tabs(3, cx).await;
    ui.go_to_tab(0);
    let first = told(&mut ui);
    ui.go_to_tab(1);
    let other = write_file(&dir, "other.log", &keep_drop(100));
    let (main, path) = (ui.main.clone(), other.clone());
    ui.act(|window, cx| main.update(cx, |main, cx| main.open_file(path, window, cx)));
    ui.wait_for_tabs(&["a.log", "other.log", "c.log"], 1).await;
    wait_until_shown(&mut ui, &other, &[]).await;

    let main = ui.main.clone();
    ui.act(|window, cx| main.update(cx, |main, cx| main.show_generated(7, window, cx)));
    let titles = ["a.log", "Skylog: 7 generated lines", "c.log"];
    ui.wait_for_tabs(&titles, 1).await;
    ui.assert_tabs(&titles, 1, "a generated log");
    assert_eq!(ui.left_status(), "7 lines");
    ui.go_to_tab(0);
    assert_eq!(told(&mut ui), first, "the first tab");
    ui.go_to_tab(2);
    assert_eq!(ui.left_status(), "1,002 lines", "the third tab");
}

// AC-5

/// The checkmarks of `Filter in Place` and `Follow`, and the third item of
/// the menu `Filter` with whether it is grey.
fn menus(ui: &mut Ui) -> (bool, bool, String, bool) {
    ui.cx.run_until_parked();
    menus_now(ui)
}

/// [`menus`] while a scan runs without end.
fn menus_now(ui: &mut Ui) -> (bool, bool, String, bool) {
    let (in_place, follow) = ui.read(|_, cx| {
        (
            menu_checked("Filter", "Filter in Place", cx),
            menu_checked("Go", "Follow", cx),
        )
    });
    let (name, grey) = ui.item();
    (in_place, follow, name, grey)
}

fn plain() -> (bool, bool, String, bool) {
    (false, false, STOP.to_string(), true)
}

fn both_on() -> (bool, bool, String, bool) {
    (true, true, STOP.to_string(), true)
}

#[gpui_kit::test]
async fn ac5_the_checkmarks_are_those_of_the_tab_in_front(cx: &mut TestAppContext) {
    let (_dir, _, mut ui) = tabs(3, cx).await;
    ui.go_to_tab(1);
    ui.switch();
    follow(&mut ui);
    assert_eq!(menus(&mut ui), both_on(), "set");
    ui.go_to_tab(0);
    assert_eq!(menus(&mut ui), plain(), "the first tab");
    ui.press("ctrl-tab");
    assert_eq!(menus(&mut ui), both_on(), "the second tab");
    ui.click_tab(2);
    assert_eq!(menus(&mut ui), plain(), "the third tab");
    ui.press(CLOSE_KEY);
    assert_eq!(ui.front_tab(), 1);
    assert_eq!(menus(&mut ui), both_on(), "the third tab closed");
}

#[gpui_kit::test]
async fn ac5_stop_filtering_is_that_of_the_tab_in_front(cx: &mut TestAppContext) {
    let dir = temp_dir();
    let table = write_file(&dir, "table.log", &table_bytes());
    init_unwatched(cx);
    let mut ui = window(Mode::Split, generated(u64::MAX), cx).await;
    ui.wait_for_lines(1).await;
    ui.open_tabs(&[table]).await;
    ui.go_to_tab(0);
    ui.add_now(&Chip::include("INFO"));
    ui.wait_in_scan(|window, _| !count_in(window, 0).is_empty());
    let scans = (false, false, STOP.to_string(), false);
    assert_eq!(menus_now(&mut ui), scans, "a chip scans");
    ui.go_to_tab(1);
    // The scan behind draws no menu of its own.
    for frame in 0..100 {
        ui.cx.executor().tick();
        assert_eq!(
            menus_now(&mut ui),
            plain(),
            "frame {frame} of the other tab"
        );
    }
    ui.go_to_tab(0);
    assert_eq!(menus_now(&mut ui), scans, "back");
    ui.stop_key();
    let stopped = (false, false, CONTINUE.to_string(), false);
    assert_eq!(menus_now(&mut ui), stopped, "stopped");
    ui.go_to_tab(1);
    assert_eq!(menus_now(&mut ui), plain(), "the other tab again");
    ui.go_to_tab(0);
    assert_eq!(menus_now(&mut ui), stopped, "still stopped");
    ui.close();
}

fn bring_to_front(ui: &mut Ui) {
    ui.act(|window, _| window.activate_window());
    ui.cx.run_until_parked();
    ui.act(|_, _| {});
    ui.cx.run_until_parked();
}

#[gpui_kit::test]
async fn ac5_the_menus_are_those_of_the_window_in_front(cx: &mut TestAppContext) {
    let (dir, _, mut first) = tabs(2, cx).await;
    let path = write_file(&dir, "other.log", &keep_drop(100));
    let mut second = window_on(Mode::Split, &path, &[], cx).await;
    bring_to_front(&mut first);
    first.go_to_tab(0);
    first.switch();
    follow(&mut first);
    assert_eq!(menus(&mut first), both_on(), "the first window");
    for round in 0..2 {
        bring_to_front(&mut second);
        assert_eq!(menus(&mut second), plain(), "the second window, {round}");
        // What changes in the window behind does not count.
        for n in [1, 0] {
            first.go_to_tab(n);
            let found = menus(&mut second);
            assert_eq!(found, plain(), "tab {n} of the first, {round}");
        }
        bring_to_front(&mut first);
        assert_eq!(menus(&mut first), both_on(), "the first window, {round}");
    }
    first.go_to_tab(1);
    assert_eq!(menus(&mut first), plain(), "its other tab");
    bring_to_front(&mut second);
    second.switch();
    let in_place = (true, false, STOP.to_string(), true);
    assert_eq!(menus(&mut second), in_place, "the second window in place");
    bring_to_front(&mut first);
    assert_eq!(menus(&mut first), plain(), "the first window at the end");
}

// AC-16

/// Two tabs on two copies of `bytes`, the second one in front.
async fn copies(bytes: &[u8], cx: &mut TestAppContext) -> (tempfile::TempDir, Ui) {
    let dir = temp_dir();
    let first = write_file(&dir, "first.log", bytes);
    let second = write_file(&dir, "second.log", bytes);
    init_unwatched(cx);
    let mut ui = window_on(Mode::Split, &first, &[], cx).await;
    ui.open_tabs(&[second]).await;
    (dir, ui)
}

#[gpui_kit::test]
async fn ac16_a_chip_a_mark_and_a_search_in_one_of_two_copies(cx: &mut TestAppContext) {
    let (_dir, mut ui) = copies(&table_bytes(), cx).await;
    for n in [1, 0] {
        let (other, when) = (1 - n, format!("in tab {n}"));
        ui.go_to_tab(other);
        rest(&mut ui).await;
        let before = ui.whole();

        ui.go_to_tab(n);
        ui.add(&Chip::include("disk"));
        ui.wait_for_lower_count(2).await;
        ui.press_margin(Pane::Upper, 2);
        ui.assert_marked(&[2], &when);
        ui.press("secondary-alt-up");
        ui.paste_find("error");
        ui.wait_until("a hit", true, |ui| ui.hit_in(Pane::Upper).is_some())
            .await;
        rest(&mut ui).await;

        ui.go_to_tab(other);
        assert_eq!(ui.whole(), before, "{when}: the other, at once");
        rest(&mut ui).await;
        assert_eq!(ui.whole(), before, "{when}: the other, at rest");
    }
}

#[gpui_kit::test]
async fn ac16_keys_items_and_clicks_act_on_the_tab_in_front(cx: &mut TestAppContext) {
    let (_dir, mut ui) = copies(&keep_drop(1_000), cx).await;
    for _ in 0..2 {
        ui.add(&Chip::include("keep"));
        ui.press("escape");
        ui.go_to_tab(0);
    }
    ui.wait_for_log_focus().await;
    rest(&mut ui).await;
    let mut whole = ui.whole();
    assert_eq!(whole.chips.len(), 1);
    type Act = fn(&mut Ui);
    let acts: [(&str, Act); 11] = [
        ("Go to Line", |ui| ui.go_to("500")),
        ("Cmd-D", |ui| ui.press(TOGGLE_KEY)),
        ("Page Down", |ui| ui.press("pagedown")),
        ("the wheel", |ui| ui.wheel_in(Pane::Lower, 0.0, -300.0)),
        ("a click on a line", |ui| {
            let number = ui.numbers_in(Pane::Lower)[2];
            ui.click_number_in(Pane::Lower, number);
        }),
        ("a click in the margin", |ui| {
            let number = ui.numbers_in(Pane::Upper)[4];
            ui.press_margin(Pane::Upper, number);
        }),
        ("a click on the chip", |ui| ui.click_chip(0)),
        ("the item Next Mark", |ui| ui.menu("Marks", "Next Mark")),
        ("the item Clear All Marks", |ui| {
            ui.menu("Marks", "Clear All Marks");
        }),
        ("Follow", |ui| ui.menu("Go", "Follow")),
        ("the mode", |ui| ui.menu("Filter", "Filter in Place")),
    ];
    // Each is done in the second tab, and the first stays. At the end the
    // same acts change the first, so that none did nothing.
    for (what, act) in acts {
        ui.go_to_tab(1);
        ui.wait_for_pane_keys().await;
        rest(&mut ui).await;
        let before = ui.whole();
        act(&mut ui);
        rest(&mut ui).await;
        assert_ne!(ui.whole(), before, "{what} did nothing");
        ui.go_to_tab(0);
        assert_eq!(ui.whole(), whole, "{what}: the other tab");
    }
    let second = {
        ui.go_to_tab(1);
        rest(&mut ui).await;
        ui.whole()
    };
    ui.go_to_tab(0);
    ui.remove_chip(0);
    ui.press("end");
    rest(&mut ui).await;
    assert_ne!(ui.whole(), whole);
    whole = second;
    ui.go_to_tab(1);
    rest(&mut ui).await;
    assert_eq!(ui.whole(), whole, "the second after the first changed");
}

trait PaneKeys {
    /// Waits until the upper or the lower pane has the keys.
    async fn wait_for_pane_keys(&mut self);
}

impl PaneKeys for Ui {
    async fn wait_for_pane_keys(&mut self) {
        self.wait_until("a pane with the keys", true, |ui| {
            ui.focused(Pane::Upper) || ui.focused(Pane::Lower)
        })
        .await;
    }
}

// AC-17

#[gpui_kit::test]
async fn ac17_the_rules_color_in_every_tab(cx: &mut TestAppContext) {
    use RuleColor::{Blue, Red};

    let (dir, mut ui) = copies(&table_bytes(), cx).await;
    // One comes while the first tab is behind, the other while the second is.
    ui.set_rules(&[rule("disk", Blue)]);
    let blue = |ui: &mut Ui, what: &str| {
        ui.assert_tinted(Pane::Upper, &[], what);
        ui.assert_matched(
            Pane::Upper,
            &[(2, &[(6..10, Blue)]), (5, &[(11..15, Blue)])],
            what,
        );
    };
    blue(&mut ui, "the second tab");
    ui.go_to_tab(0);
    blue(&mut ui, "the first tab");

    ui.set_rules(&[whole_line("disk", Red)]);
    let red = |ui: &mut Ui, what: &str| {
        ui.assert_tinted(Pane::Upper, &[(2, Red), (5, Red)], what);
        ui.assert_matched(Pane::Upper, &[], what);
    };
    red(&mut ui, "the first tab, changed");
    ui.go_to_tab(1);
    red(&mut ui, "the second tab, changed");
    let third = lines_file(&dir, "third.log", &["no", "disk", "no", "no", "a disk"]);
    ui.open_tabs(&[third]).await;
    red(&mut ui, "a new tab");
    assert!(!follows(&mut ui));
}
