//! That rules change nothing but colors, and that a change shows at once and
//! without a scan. Spec M6-2, AC-12 and AC-14.

use gpui_kit::{AppContext as _, Bounds, Pixels, TestAppContext};
use skylog::app;
use skylog_core::rules::{Rule, RuleColor};

use crate::chip_ui::panes;
use crate::filter_ui::{Chip, Shown, Ui, file, keep_drop};
use crate::find_ui::{Find as _, Hit};
use crate::follow_ui::{init_unwatched, window_on};
use crate::marks_ui::{Marks as _, NEXT_KEY, PREVIOUS_KEY, in_place_disk, split_disk};
use crate::match_ui::{split_table, table_bytes};
use crate::rules_ui::{Rules as _, regex, rule, which_color, whole};
use crate::scan_ui::{Mode, Scans as _};
use crate::split_ui::{Pane, Split as _, State, split_file};

use RuleColor::{Blue, Green, Red};

/// Each of them colors every line.
fn everywhere() -> [Rule; 3] {
    [
        regex(whole(".", Red)),
        regex(rule("[a-z]+", Blue)),
        rule(" ", Green),
    ]
}

// AC-12

/// A row without its colors.
#[derive(Debug, PartialEq)]
struct Plain {
    line: u64,
    number: String,
    top: Pixels,
    /// Text, first column and left edge of each piece.
    text: Vec<(String, u64, Pixels)>,
    selected: Option<Bounds<Pixels>>,
    strip: Option<Bounds<Pixels>>,
    mark: Option<Bounds<Pixels>>,
}

/// All that rules must leave as it is.
type Look = (
    (String, String),
    Vec<Shown>,
    Vec<(Pane, u64, State, Vec<Plain>)>,
);

fn look(ui: &mut Ui) -> Look {
    let of_panes = panes(ui)
        .into_iter()
        .map(|pane| {
            let view = ui.pane(pane);
            let rows = ui.read(|_, cx| {
                let frame = view.read(cx).frame().expect("no frame yet");
                frame
                    .rows
                    .iter()
                    .map(|row| Plain {
                        line: row.line,
                        number: row.number.text.to_string(),
                        top: row.top,
                        text: row
                            .text
                            .iter()
                            .map(|piece| (piece.text.text.to_string(), piece.column, piece.left))
                            .collect(),
                        selected: row.selected,
                        strip: row.strip,
                        mark: row.mark,
                    })
                    .collect()
            });
            (pane, ui.count_in(pane), ui.state(pane), rows)
        })
        .collect();
    (ui.status(), ui.chips(), of_panes)
}

/// Asserts that every row on screen has a tint and a `Highlighted`.
#[track_caller]
fn assert_all_colored(ui: &mut Ui) {
    for pane in panes(ui) {
        let numbers = ui.numbers_in(pane);
        let tinted: Vec<u64> = ui.tinted_in(pane).into_keys().collect();
        assert_eq!(tinted, numbers, "{pane:?}: the rows with a tint");
        let cells = ui.cells_in(pane);
        for number in numbers {
            assert!(
                cells.contains_key(&(number, 0)),
                "{pane:?}: line {number} has no color at column 0"
            );
        }
    }
}

/// `ui` has the chip include `disk`.
async fn assert_only_colors_change(ui: &mut Ui) {
    for number in [2, 5] {
        ui.press_margin(Pane::Upper, number);
    }
    ui.double_click_in(Pane::Upper, 5, 6);
    let before = look(ui);
    let rows = &before.2[0].3;
    assert!(
        rows.iter().any(|row| row.selected.is_some()),
        "no selection"
    );
    assert!(rows.iter().any(|row| row.mark.is_some()), "no marks");
    let copied = ui.copy().await;
    assert_eq!(copied, "error");

    ui.set_rules(&everywhere());
    assert_all_colored(ui);
    ui.settle();
    assert_eq!(look(ui), before);
    assert_eq!(ui.copy().await, copied, "what Cmd-C copies");
    ui.press("secondary-a");
    let whole = ui.copy().await;
    ui.set_rules(&[]);
    assert_eq!(ui.copy().await, whole, "what Cmd-C copies of all lines");
}

#[gpui_kit::test]
async fn ac12_nothing_else_changes_when_split(cx: &mut TestAppContext) {
    let (_dir, mut ui) = split_disk(cx).await;
    assert_eq!(ui.strips_count(), 2, "the strips");
    assert_only_colors_change(&mut ui).await;
}

#[gpui_kit::test]
async fn ac12_nothing_else_changes_in_place(cx: &mut TestAppContext) {
    let (_dir, mut ui) = in_place_disk(cx).await;
    assert_only_colors_change(&mut ui).await;
}

/// The strips of the upper pane.
trait Strips {
    fn strips_count(&mut self) -> usize;
}

impl Strips for Ui {
    fn strips_count(&mut self) -> usize {
        use crate::match_ui::Colors as _;
        self.striped_in(Pane::Upper).len()
    }
}

/// Goes from hit to hit and from mark to mark. Gives what was selected.
async fn walk(ui: &mut Ui, when: &str) -> Vec<Option<Hit>> {
    for number in [1, 3, 6] {
        ui.press_margin(Pane::Upper, number);
    }
    ui.type_find("error");
    let hits = [(2, 0..5), (4, 10..15), (5, 5..10), (2, 0..5)];
    for (number, columns) in hits {
        ui.wait_hit(Pane::Upper, number, columns, when).await;
        ui.press("enter");
    }
    ui.wait_hit(Pane::Upper, 4, 10..15, when).await;
    ui.press("escape");
    ui.wait_for_log_focus().await;
    let mut went = Vec::new();
    for key in [NEXT_KEY, NEXT_KEY, NEXT_KEY, PREVIOUS_KEY, PREVIOUS_KEY] {
        ui.press(key);
        went.push(ui.whole_line_in(Pane::Upper).map(|line| (line, 0..0)));
    }
    assert!(went.iter().all(Option::is_some), "{when}: {went:?}");
    went
}

#[gpui_kit::test]
async fn ac12_hits_and_marks_are_gone_to_as_before(cx: &mut TestAppContext) {
    init_unwatched(cx);
    let dir = crate::files::temp_dir();
    let path = crate::files::write_file(&dir, "table.log", &table_bytes());
    let mut first = window_on(Mode::Split, &path, &[], cx).await;
    let without = walk(&mut first, "without rules").await;
    first.set_rules(&everywhere());
    let mut second = window_on(Mode::Split, &path, &[], cx).await;
    assert_all_colored(&mut second);
    assert_eq!(walk(&mut second, "with rules").await, without);
}

// AC-14

/// The lines, counted from 0 in the pane, with a tint in the last frame that the window drew
/// by itself.
fn tinted_by_itself(ui: &mut Ui, pane: Pane) -> Vec<(u64, RuleColor)> {
    let view = match pane {
        Pane::Upper => ui.log(),
        Pane::Lower => {
            let main = ui.main.clone();
            ui.cx.read(|cx| main.read(cx).matches_view().cloned())
        }
    };
    let view = view.expect("the pane is there");
    ui.cx
        .update_window(ui.window, |_, window, cx| window.simulate_next_frame(cx))
        .expect("the window is open");
    ui.cx.read(|cx| {
        let frame = view.read(cx).frame().expect("no frame yet");
        frame
            .rows
            .iter()
            .filter_map(|row| Some((row.line, which_color(row.tint?))))
            .collect()
    })
}

#[gpui_kit::test]
async fn ac14_every_window_shows_a_change(cx: &mut TestAppContext) {
    let (dir, first) = split_table(cx).await;
    let path = dir.path().join("table.log");
    let chips = [Chip::include("disk")];
    let second = window_on(Mode::Split, &path, &chips, cx).await;
    let third = window_on(Mode::InPlace, &path, &chips, cx).await;
    let mut windows = [first, second, third];
    for ui in &mut windows {
        ui.settle();
    }
    // From here on nothing asks the windows for a frame but the app.
    for (rules, upper, lower) in [
        (
            vec![whole("error", Red)],
            vec![(1, Red), (3, Red), (4, Red)],
            vec![(0, Red), (1, Red)],
        ),
        (
            vec![whole("info", Green), whole("error", Red)],
            vec![(0, Green), (1, Red), (3, Red), (4, Green)],
            vec![(0, Red), (1, Green)],
        ),
        (vec![whole("a.b", Blue)], vec![(1, Blue)], vec![(0, Blue)]),
        (vec![], vec![], vec![]),
    ] {
        cx.update(|cx| app::set_rules(rules.clone(), cx));
        cx.run_until_parked();
        for (n, pane, expected) in [
            (0, Pane::Upper, &upper),
            (1, Pane::Upper, &upper),
            (1, Pane::Lower, &lower),
            (2, Pane::Upper, &lower),
        ] {
            assert_eq!(
                &tinted_by_itself(&mut windows[n], pane),
                expected,
                "the {pane:?} pane of window {n}, with {rules:?}"
            );
        }
    }
}

#[gpui_kit::test]
async fn ac14_a_window_that_opens_later(cx: &mut TestAppContext) {
    let (dir, mut first) = split_table(cx).await;
    first.set_rules(&[whole("error", Red)]);
    let options = file(&dir.path().join("table.log"));
    let mut second = crate::follow_ui::window(Mode::Split, options, cx).await;
    second.wait_for_status("6 lines").await;
    second.assert_tinted(Pane::Upper, &[(2, Red), (4, Red), (5, Red)], "opened later");
}

const LINES: u64 = 20_000;

#[gpui_kit::test]
async fn ac14_no_chip_scans_because_of_it(cx: &mut TestAppContext) {
    let (_dir, mut ui) = split_file("keep.log", &keep_drop(LINES), LINES, cx).await;
    ui.add(&Chip::include("keep"));
    ui.press("escape");
    let kept = LINES.div_ceil(3);
    ui.wait_for_lower_count(kept).await;
    ui.settle();
    let (chips, right) = (ui.chips(), ui.right());
    assert_eq!(chips[0].count, "6,667");
    for rules in [
        vec![whole("keep", Red)],
        vec![rule("keep", Red), whole("drop", Blue)],
        vec![whole("drop", Blue)],
        vec![],
    ] {
        ui.set_rules(&rules);
        for frame in 0..20 {
            assert_eq!(ui.chips(), chips, "frame {frame} with {rules:?}");
            assert_eq!(ui.right(), right, "frame {frame} with {rules:?}");
            assert_eq!(ui.count_in(Pane::Lower), kept, "frame {frame}: the lines");
            ui.idle(1).await;
        }
        let has = |text: &str| {
            let mut rules = rules.iter();
            rules.any(|rule| rule.whole_line && rule.text == text)
        };
        let above = ui.tinted_in(Pane::Upper);
        assert_eq!(above.contains_key(&1), has("keep"), "line 1, {rules:?}");
        assert_eq!(above.contains_key(&2), has("drop"), "line 2, {rules:?}");
    }
}
