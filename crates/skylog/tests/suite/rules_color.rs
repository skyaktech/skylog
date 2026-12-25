//! What rules color in the log: matches, whole lines, which rule wins, and
//! what lies over them. Spec M6-2, AC-6 to AC-11, AC-13 and AC-15.
//!
//! Most tests use the file of the table of AC-10 of spec M3-2.

use std::{collections::BTreeMap, fs};

use gpui_kit::{Hsla, TestAppContext, component::ThemeMode};
use skylog::highlighters;
use skylog_core::{
    rules::{Rule, RuleColor},
    source::{LineSource, SyntheticLog},
};

use crate::filter_ui::{Chip, Ui, cut, generated, keep_drop};
use crate::find_ui::{Cells, Find as _};
use crate::follow_ui::{Log, wait_for_text, watched};
use crate::marks_ui::{in_place_disk, split_disk};
use crate::match_ui::{Colors as _, is_chip_color, split_table, visible_columns};
use crate::rules_ui::{Rules as _, case, off, regex, rule, which_color, whole};
use crate::scan_ui::{ALL, Mode};
use crate::split_ui::{Pane, Split as _, split, split_file};

use RuleColor::{Blue, Green, Orange, Red};

/// The opacity of all colored columns of the table, which must be one.
#[track_caller]
fn opacity(cells: &Cells) -> f32 {
    let mut opacities = cells.values().map(|color| color.a);
    let first = opacities.next().expect("nothing is colored");
    assert!(opacities.all(|each| each == first), "{cells:?}");
    first
}

// AC-6

#[gpui_kit::test]
async fn ac6_the_example(cx: &mut TestAppContext) {
    let (_dir, mut ui) = split_table(cx).await;
    ui.set_rules(&[rule("disk", Blue)]);
    ui.assert_matched(
        Pane::Upper,
        &[(2, &[(6..10, Blue)]), (5, &[(11..15, Blue)])],
        "disk",
    );
    ui.assert_tinted(Pane::Upper, &[], "disk");
}

#[gpui_kit::test]
async fn ac6_each_color(cx: &mut TestAppContext) {
    let (_dir, mut ui) = split_table(cx).await;
    for color in RuleColor::ALL {
        ui.set_rules(&[rule("disk", color)]);
        let base = highlighters::color(color);
        let cells = ui.cells_in(Pane::Upper);
        assert_eq!(cells.len(), 8, "{color:?}: the colored columns");
        for found in cells.values() {
            assert!(is_chip_color(*found, base), "{color:?}: {found:?}");
            assert!(found.a > 0.0 && found.a < 1.0, "{color:?}: {found:?}");
        }
    }
}

#[gpui_kit::test]
async fn ac6_the_toggles_and_spaces(cx: &mut TestAppContext) {
    let (_dir, mut ui) = split_table(cx).await;
    ui.set_rules(&[regex(rule("a.b", Red))]);
    ui.assert_matched(
        Pane::Upper,
        &[(2, &[(11..14, Red)]), (3, &[(6..9, Red)])],
        "the regex a.b",
    );
    ui.set_rules(&[rule("a.b", Red)]);
    ui.assert_matched(Pane::Upper, &[(2, &[(11..14, Red)])], "the text a.b");
    ui.set_rules(&[case(rule("error", Red))]);
    ui.assert_matched(Pane::Upper, &[(5, &[(5..10, Red)])], "Match case");
    ui.set_rules(&[case(regex(rule("^[A-Z]+ e", Red)))]);
    ui.assert_matched(Pane::Upper, &[(5, &[(0..6, Red)])], "both toggles");
    ui.set_rules(&[rule(" disk ", Red)]);
    ui.assert_matched(Pane::Upper, &[(2, &[(5..11, Red)])], "with spaces");
}

/// Tabs, characters that are two columns wide, and one without a width.
#[gpui_kit::test]
async fn ac6_as_a_chip_colors_them(cx: &mut TestAppContext) {
    let bytes = "ab\tdisk\tab\n日本 disk 日本\ne\u{301} Disk\nplain\n";
    let (_dir, mut ui) = split_file("wide.log", bytes.as_bytes(), 4, cx).await;
    ui.set_rules(&[rule("disk", Red)]);
    ui.assert_matched(
        Pane::Upper,
        &[
            (1, &[(8..12, Red)]),
            (2, &[(5..9, Red)]),
            (3, &[(2..6, Red)]),
        ],
        "disk",
    );
    for (text, is_regex, match_case) in [
        ("disk", false, true),
        ("日", false, false),
        (r"b\td", true, false),
        (r"\s", true, false),
        ("e.? d", true, false),
        (r"\w+$", true, false),
    ] {
        ui.set_rules(&[]);
        ui.add(&Chip {
            regex: is_regex,
            case: match_case,
            ..Chip::include(text)
        });
        let by_chip: Vec<_> = ui.cells_in(Pane::Upper).into_keys().collect();
        assert!(!by_chip.is_empty(), "the chip {text} colors nothing");
        ui.remove_chip(0);
        assert!(!ui.any_highlight_in(Pane::Upper), "the chip has gone");
        ui.set_rules(&[Rule {
            regex: is_regex,
            match_case,
            ..rule(text, Red)
        }]);
        let by_rule: Vec<_> = ui.cells_in(Pane::Upper).into_keys().collect();
        assert_eq!(by_rule, by_chip, "the columns of {text}");
    }
}

// AC-7

#[gpui_kit::test]
async fn ac7_the_example(cx: &mut TestAppContext) {
    let (_dir, mut ui) = split_table(cx).await;
    ui.set_rules(&[whole("error", Red)]);
    ui.assert_tinted(Pane::Upper, &[(2, Red), (4, Red), (5, Red)], "error");
    assert!(
        !ui.any_highlight_in(Pane::Upper),
        "the matches have a color of their own"
    );
    ui.set_rules(&[case(whole("error", Red))]);
    ui.assert_tinted(Pane::Upper, &[(5, Red)], "Match case");
    ui.set_rules(&[regex(whole("^debug", Red))]);
    ui.assert_tinted(Pane::Upper, &[(3, Red), (6, Red)], "a regex");
}

#[gpui_kit::test]
async fn ac7_the_opacity(cx: &mut TestAppContext) {
    let (_dir, mut ui) = split_table(cx).await;
    for color in RuleColor::ALL {
        ui.set_rules(&[rule("disk", color)]);
        let of_match = opacity(&ui.cells_in(Pane::Upper));
        ui.set_rules(&[whole("disk", color)]);
        let base = highlighters::color(color);
        let tints: Vec<Hsla> = ui
            .tints_in(Pane::Upper)
            .into_iter()
            .filter_map(|(_, tint)| tint)
            .collect();
        assert_eq!(tints.len(), 2, "{color:?}: the rows with a tint");
        for tint in tints {
            assert!(is_chip_color(tint, base), "{color:?}: {tint:?}");
            assert!(
                tint.a > 0.0 && tint.a < of_match,
                "{color:?}: the opacity {} of a tint, {of_match} of a match",
                tint.a
            );
        }
    }
}

// AC-8

#[gpui_kit::test]
async fn ac8_both_panes(cx: &mut TestAppContext) {
    let (_dir, mut ui) = split_disk(cx).await;
    ui.set_rules(&[whole("error", Red), rule("info", Green)]);
    ui.assert_tinted(Pane::Upper, &[(2, Red), (4, Red), (5, Red)], "above");
    ui.assert_tinted(Pane::Lower, &[(2, Red), (5, Red)], "below");
    // The chip colors `disk`, at other columns.
    for (pane, lines) in [(Pane::Upper, &[1, 5][..]), (Pane::Lower, &[5])] {
        let cells = ui.cells_in(pane);
        for &number in lines {
            for column in 0..4 {
                let color = cells.get(&(number, column));
                let color = color.unwrap_or_else(|| panic!("{pane:?}: {number}, {column}"));
                assert_eq!(which_color(*color), Green, "{pane:?}: line {number}");
            }
        }
    }
}

/// The lower pane is made after the rules.
#[gpui_kit::test]
async fn ac8_a_pane_that_comes_later(cx: &mut TestAppContext) {
    let (_dir, mut ui) = split_table(cx).await;
    ui.set_rules(&[whole("error", Red)]);
    ui.add(&Chip::include("disk"));
    ui.wait_for_lower_count(2).await;
    ui.assert_tinted(Pane::Lower, &[(2, Red), (5, Red)], "below");
    ui.assert_tinted(Pane::Upper, &[(2, Red), (4, Red), (5, Red)], "above");
}

#[gpui_kit::test]
async fn ac8_in_place(cx: &mut TestAppContext) {
    let (_dir, mut ui) = in_place_disk(cx).await;
    ui.set_rules(&[whole("info", Red)]);
    ui.assert_tinted(Pane::Upper, &[(5, Red)], "in place");
    ui.remove_chip(0);
    ui.wait_for_shown(&[1, 2, 3, 4, 5, 6]).await;
    ui.assert_tinted(Pane::Upper, &[(1, Red), (5, Red)], "without the chip");
}

#[gpui_kit::test]
async fn ac8_a_watched_file_and_a_line_that_comes(cx: &mut TestAppContext) {
    let mut log = Log::table();
    let mut ui = watched(Mode::Split, &log.path, &[], cx).await;
    ui.set_rules(&[whole("error", Red), rule("disk", Blue)]);
    ui.assert_tinted(Pane::Upper, &[(2, Red), (4, Red), (5, Red)], "before");
    log.append("ERROR late disk\nlast\n");
    wait_for_text(&mut ui, Pane::Upper, 8, "last").await;
    ui.assert_tinted(
        Pane::Upper,
        &[(2, Red), (4, Red), (5, Red), (7, Red)],
        "with the new lines",
    );
    ui.assert_matched(
        Pane::Upper,
        &[
            (2, &[(6..10, Blue)]),
            (5, &[(11..15, Blue)]),
            (7, &[(11..15, Blue)]),
        ],
        "with the new lines",
    );
}

#[gpui_kit::test]
async fn ac8_another_file_in_the_same_window(cx: &mut TestAppContext) {
    let (dir, mut ui) = split_table(cx).await;
    ui.set_rules(&[whole("error", Red)]);
    let second = crate::filter_ui::lines_file(&dir, "second.log", &["ok", "error one", "idle"]);
    ui.choose(&second);
    ui.wait_for_status("3 lines").await;
    ui.assert_tinted(Pane::Upper, &[(2, Red)], "the other file");
}

#[gpui_kit::test]
async fn ac8_a_generated_log(cx: &mut TestAppContext) {
    let lines = 1_000_000_000;
    let mut ui = split(generated(lines), cx).await;
    ui.wait_for_lines(lines).await;
    ui.set_rules(&[whole(ALL, Red), rule("INFO", Blue)]);
    let log = SyntheticLog::new(lines);
    for line in [0, lines / 2, lines] {
        ui.scroll_in(Pane::Upper, line, 0.0);
        let numbers = ui.numbers_in(Pane::Upper);
        assert!(numbers.len() > 10, "only {} rows", numbers.len());
        let expected: BTreeMap<_, _> = numbers.iter().map(|number| (*number, Red)).collect();
        assert_eq!(ui.tinted_in(Pane::Upper), expected, "at line {line}");
        let with_info: Vec<u64> = numbers
            .into_iter()
            .filter(|number| log.line(number - 1).expect("a line").contains("INFO"))
            .collect();
        assert!(!with_info.is_empty(), "no INFO at line {line}");
        let matched: Vec<u64> = ui.matched_in(Pane::Upper).into_keys().collect();
        assert_eq!(matched, with_info, "at line {line}");
    }
}

// AC-9

#[gpui_kit::test]
async fn ac9_a_match_shows_on_a_tint(cx: &mut TestAppContext) {
    let (_dir, mut ui) = split_table(cx).await;
    let rules = [whole("error", Red), rule("disk", Blue)];
    let [first, second] = rules.clone();
    for rules in [rules, [second, first]] {
        ui.set_rules(&rules);
        let what = format!("{} first", rules[0].text);
        ui.assert_tinted(Pane::Upper, &[(2, Red), (4, Red), (5, Red)], &what);
        ui.assert_matched(
            Pane::Upper,
            &[(2, &[(6..10, Blue)]), (5, &[(11..15, Blue)])],
            &what,
        );
    }
}

#[gpui_kit::test]
async fn ac9_the_earliest_gives_the_tint(cx: &mut TestAppContext) {
    let (_dir, mut ui) = split_table(cx).await;
    let (error, info) = (whole("error", Red), whole("info", Green));
    ui.set_rules(&[error.clone(), info.clone()]);
    let expected = [(1, Green), (2, Red), (4, Red), (5, Red)];
    ui.assert_tinted(Pane::Upper, &expected, "error first");
    ui.set_rules(&[info, error]);
    let expected = [(1, Green), (2, Red), (4, Red), (5, Green)];
    ui.assert_tinted(Pane::Upper, &expected, "info first");
}

#[gpui_kit::test]
async fn ac9_the_earliest_colors_a_column(cx: &mut TestAppContext) {
    let (_dir, mut ui) = split_table(cx).await;
    let (error, or_d) = (rule("error", Red), rule("or d", Blue));
    ui.set_rules(&[error.clone(), or_d.clone()]);
    ui.assert_matched(
        Pane::Upper,
        &[
            (2, &[(0..5, Red), (5..7, Blue)]),
            (4, &[(10..15, Red)]),
            (5, &[(5..10, Red), (10..12, Blue)]),
        ],
        "error first",
    );
    ui.set_rules(&[or_d, error]);
    ui.assert_matched(
        Pane::Upper,
        &[
            (2, &[(0..3, Red), (3..7, Blue)]),
            (4, &[(10..15, Red)]),
            (5, &[(5..8, Red), (8..12, Blue)]),
        ],
        "or d first",
    );
}

/// An earlier rule with `Whole line` takes no column from a later one.
#[gpui_kit::test]
async fn ac9_a_whole_line_rule_hides_no_match(cx: &mut TestAppContext) {
    let (_dir, mut ui) = split_table(cx).await;
    ui.set_rules(&[whole("error", Red), rule("or d", Blue)]);
    ui.assert_matched(
        Pane::Upper,
        &[(2, &[(3..7, Blue)]), (5, &[(8..12, Blue)])],
        "error as whole line, then or d",
    );
}

// AC-10

/// Asserts that `with` is `without`, and `added` in the color of a rule.
#[track_caller]
fn assert_below(with: &Cells, without: &Cells, added: &[(u64, u64)], color: RuleColor, when: &str) {
    for (at, before) in without {
        assert_eq!(with.get(at), Some(before), "{when}: {at:?}");
    }
    let more: Vec<_> = with
        .iter()
        .filter(|(at, _)| !without.contains_key(at))
        .map(|(at, found)| (*at, which_color(*found)))
        .collect();
    let expected: Vec<_> = added.iter().map(|at| (*at, color)).collect();
    assert_eq!(
        more, expected,
        "{when}: the columns that only a rule colors"
    );
}

#[gpui_kit::test]
async fn ac10_a_chip_lies_over_rules(cx: &mut TestAppContext) {
    let (_dir, mut ui) = split_disk(cx).await;
    let without = Pane::BOTH.map(|pane| ui.cells_in(pane));
    assert!(!without[0].is_empty(), "the chip colors nothing");
    // The color of each rule in turn: one may be that of the chip.
    for color in RuleColor::ALL {
        ui.set_rules(&[whole("disk", Orange)]);
        let tints = Pane::BOTH.map(|pane| ui.tints_in(pane));
        ui.set_rules(&[rule("disk a", color), whole("disk", Orange)]);
        for (n, pane) in Pane::BOTH.into_iter().enumerate() {
            let when = format!("{color:?} in the {pane:?} pane");
            let with = ui.cells_in(pane);
            assert_below(&with, &without[n], &[(2, 10), (2, 11)], color, &when);
            ui.assert_tinted(pane, &[(2, Orange), (5, Orange)], &when);
            assert_eq!(ui.tints_in(pane), tints[n], "{when}: the tints");
        }
    }
}

#[gpui_kit::test]
async fn ac10_the_find_bar_lies_over_rules(cx: &mut TestAppContext) {
    let (_dir, mut ui) = split_table(cx).await;
    ui.type_find("disk");
    ui.wait_hit(Pane::Upper, 2, 6..10, "disk").await;
    let without = ui.cells_in(Pane::Upper);
    let (find, current) = ui.find_colors();
    assert_eq!(without.get(&(2, 6)), Some(&current), "the current hit");
    assert_eq!(without.get(&(5, 11)), Some(&find), "the other hit");
    ui.set_rules(&[rule("disk a", Red), whole("error", Green)]);
    let with = ui.cells_in(Pane::Upper);
    assert_below(&with, &without, &[(2, 10), (2, 11)], Red, "disk");
    ui.assert_tinted(Pane::Upper, &[(2, Green), (4, Green), (5, Green)], "disk");
}

// AC-11

/// A row: its top, its number, its text with the place of each piece, and
/// all that is colored in it.
type Drawn = (f32, String, Vec<(String, u64, f32)>, String);

fn drawn_rows(ui: &mut Ui, pane: Pane) -> Vec<Drawn> {
    let view = ui.pane(pane);
    ui.read(|_, cx| {
        let frame = view.read(cx).frame().expect("no frame yet");
        frame
            .rows
            .iter()
            .map(|row| {
                let text = row.text.iter().map(|piece| {
                    let left = f32::from(piece.left);
                    (piece.text.text.to_string(), piece.column, left)
                });
                let colors = (row.tint, &row.highlights, row.selected, row.strip, row.mark);
                (
                    f32::from(row.top),
                    row.number.text.to_string(),
                    text.collect(),
                    format!("{colors:?}"),
                )
            })
            .collect()
    })
}

#[gpui_kit::test]
async fn ac11_rules_that_do_not_count(cx: &mut TestAppContext) {
    let (_dir, mut ui) = split_disk(cx).await;
    ui.double_click_in(Pane::Upper, 5, 6);
    let before = Pane::BOTH.map(|pane| drawn_rows(&mut ui, pane));
    for pane in Pane::BOTH {
        ui.assert_tinted(pane, &[], "without rules");
    }
    for (what, rule) in [
        ("off", off(rule("error", Red))),
        ("off, a whole line", off(whole("error", Red))),
        ("an empty text", rule("", Red)),
        ("an empty text, a whole line", whole("", Red)),
        ("an invalid regex", regex(rule("(", Red))),
        ("an invalid regex, a whole line", regex(whole("(", Red))),
    ] {
        ui.set_rules(&[rule]);
        let after = Pane::BOTH.map(|pane| drawn_rows(&mut ui, pane));
        assert_eq!(after, before, "{what}");
    }
}

#[gpui_kit::test]
async fn ac11_they_take_nothing_from_later_rules(cx: &mut TestAppContext) {
    let (_dir, mut ui) = split_table(cx).await;
    ui.set_rules(&[
        off(rule("disk", Red)),
        off(whole("disk", Red)),
        rule("", Red),
        regex(whole("(", Red)),
        whole("disk", Green),
        rule("disk", Blue),
    ]);
    ui.assert_tinted(Pane::Upper, &[(2, Green), (5, Green)], "the last two");
    ui.assert_matched(
        Pane::Upper,
        &[(2, &[(6..10, Blue)]), (5, &[(11..15, Blue)])],
        "the last two",
    );
}

// AC-13

#[test]
fn ac13_the_eight_colors_differ() {
    let colors = RuleColor::ALL.map(highlighters::color);
    for (n, one) in colors.iter().enumerate() {
        for (m, other) in colors.iter().enumerate().skip(n + 1) {
            assert!(
                !is_chip_color(*one, *other),
                "{:?} and {:?} are both {one:?}",
                RuleColor::ALL[n],
                RuleColor::ALL[m]
            );
        }
    }
}

#[gpui_kit::test]
async fn ac13_the_same_in_light_and_dark(cx: &mut TestAppContext) {
    let (_dir, mut ui) = split_table(cx).await;
    let colors = |ui: &mut Ui| ui.read(|_, _| RuleColor::ALL.map(highlighters::color));
    ui.set_theme(ThemeMode::Light);
    let light = colors(&mut ui);
    for mode in [ThemeMode::Dark, ThemeMode::Light] {
        ui.set_theme(mode);
        assert_eq!(colors(&mut ui), light, "{mode:?}");
        for color in RuleColor::ALL {
            ui.set_rules(&[whole("error", color), rule("disk", color)]);
            ui.assert_tinted(
                Pane::Upper,
                &[(2, color), (4, color), (5, color)],
                &format!("{mode:?}"),
            );
            ui.assert_matched(
                Pane::Upper,
                &[(2, &[(6..10, color)]), (5, &[(11..15, color)])],
                &format!("{mode:?}"),
            );
        }
    }
}

// AC-15

/// About 18 MB, more than the first chunks of a `FileLog`, so that lines
/// near its end are read only when drawn.
const CUT_LINES: u64 = 1_500_000;

#[gpui_kit::test]
async fn ac15_lines_that_can_no_longer_be_read(cx: &mut TestAppContext) {
    let (dir, mut ui) = split_file("keep.log", &keep_drop(CUT_LINES), CUT_LINES, cx).await;
    let path = dir.path().join("keep.log");
    let len = fs::metadata(&path).unwrap().len();
    cut(&path, len / 2);
    ui.set_rules(&[
        whole("keep", Red),
        rule("drop", Blue),
        regex(whole("^", Green)),
    ]);
    for line in [1_400_000, CUT_LINES] {
        ui.scroll_in(Pane::Upper, line, 0.0);
        let view = ui.pane(Pane::Upper);
        let (unread, colored) = ui.read(|_, cx| {
            let frame = view.read(cx).frame().expect("no frame yet");
            let unread = frame.rows.iter().filter(|row| row.text.is_empty());
            let colored = unread
                .clone()
                .filter(|row| row.tint.is_some() || !row.highlights.is_empty())
                .map(|row| row.line);
            (unread.count(), colored.collect::<Vec<_>>())
        });
        assert!(unread > 3, "at line {line}: {unread} rows cannot be read");
        assert_eq!(colored, [0u64; 0], "at line {line}: colored without text");
    }
    ui.scroll_in(Pane::Upper, 0, 0.0);
    let tinted = ui.tinted_in(Pane::Upper);
    assert_eq!(tinted.get(&1), Some(&Red), "a line before the cut");
    assert!(ui.any_highlight_in(Pane::Upper), "no color before the cut");
}

/// One line of 2,000,000 columns: `start `, then `x`, with `needle` at column
/// 1,000,020.
fn long_line() -> Vec<u8> {
    let mut line = vec![b'x'; 2_000_000];
    line[..6].copy_from_slice(b"start ");
    line[1_000_020..1_000_026].copy_from_slice(b"needle");
    line.push(b'\n');
    line
}

#[gpui_kit::test]
async fn ac15_a_line_of_two_million_columns(cx: &mut TestAppContext) {
    let (_dir, mut ui) = split_file("long.log", &long_line(), 1, cx).await;
    ui.set_rules(&[
        whole("start", Red),
        whole("needle", Green),
        rule("needle", Blue),
    ]);
    ui.assert_tinted(Pane::Upper, &[(1, Red)], "at column 0");
    ui.assert_matched(Pane::Upper, &[], "at column 0");

    ui.scroll_column_in(Pane::Upper, 1_000_000);
    let view = ui.pane(Pane::Upper);
    let visible = ui.read(|_, cx| visible_columns(view.read(cx)));
    assert!(
        visible.start == 1_000_000 && visible.end > 1_000_026,
        "the columns {visible:?} are on screen"
    );
    ui.assert_tinted(Pane::Upper, &[(1, Green)], "at column 1,000,000");
    ui.assert_matched(
        Pane::Upper,
        &[(1, &[(1_000_020..1_000_026, Blue)])],
        "at column 1,000,000",
    );
    ui.set_rules(&[whole("start", Red)]);
    ui.assert_tinted(Pane::Upper, &[], "a text at column 0 only");
}
