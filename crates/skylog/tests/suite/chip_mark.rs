//! The mark `Aa` of a chip with `Match case`. Spec 36, AC-1 to AC-5.
//!
//! The mark is what the window draws within the id [`CASE`] of a chip, as the
//! number is what it draws within [`COUNT`].
//!
//! The text of a chip is no element of its own, so nothing tells its bounds.
//! On a chip that excludes it has a line through it: that line, as far as it
//! is not cut away, is as long as the text that is seen. A chip that includes
//! has its parts at the same places.

use gpui_kit::{
    Bounds, ElementId, Pixels, Point, TestAppContext, Window,
    base::test_support::{TextSnapshot, texts},
    point, px,
    test::TestWindowExt as _,
};
use skylog::filter_bar::{CASE, CHIP, COUNT};

use crate::chip_ui::{click, height, is_changing, rest, set_on};
use crate::filter_ui::{Chip, Kind, Ui, Way};
use crate::split_ui::lies_within;

const MARK: &str = "Aa";
/// A chip is at most this wide.
const MAX_WIDTH: f32 = 280.0;
/// Two places closer than this are the same.
const TOLERANCE: f32 = 0.5;

/// The texts drawn on chip `n`.
fn texts_on(window: &Window, n: usize) -> Vec<TextSnapshot> {
    let chip = ElementId::from((CHIP, n));
    texts(window)
        .into_iter()
        .filter(|text| text.path().contains(&chip))
        .collect()
}

/// Those of them within the element `id`.
fn texts_within(window: &Window, n: usize, id: &'static str) -> Vec<TextSnapshot> {
    let id = ElementId::from(id);
    let mut texts = texts_on(window, n);
    texts.retain(|text| text.path().contains(&id));
    texts
}

/// Asserts that chip `n` shows the mark once, or has no element for it.
#[track_caller]
fn assert_mark(ui: &mut Ui, n: usize, marked: bool, when: &str) {
    let (marks, elements) = ui.read(|window, _| {
        let marks: Vec<(String, bool)> = texts_within(window, n, CASE)
            .iter()
            .map(|text| (text.text().to_string(), text.visible()))
            .collect();
        (marks, window.within((CHIP, n)).find_all(CASE).len())
    });
    if marked {
        assert_eq!(marks, [(MARK.to_string(), true)], "{when}: the mark");
        assert_eq!(elements, 1, "{when}: the element of the mark");
    } else {
        assert_eq!(marks, [], "{when}: a mark without `Match case`");
        assert_eq!(elements, 0, "{when}: an element without `Match case`");
    }
}

/// Where the mark of chip `n` is.
#[track_caller]
fn mark_bounds(window: &Window, n: usize) -> Bounds<Pixels> {
    let marks = texts_within(window, n, CASE);
    assert_eq!(marks.len(), 1, "marks on chip {n}");
    marks[0].bounds()
}

// AC-1

#[gpui_kit::test]
async fn ac1_every_kind_of_chip(cx: &mut TestAppContext) {
    let (_dir, mut ui) = Ui::table(cx).await;
    let mut chips = Vec::new();
    for chip in [Chip::include("error"), Chip::exclude("error")] {
        for chip in [chip.clone(), chip.regex()] {
            chips.extend([chip.clone(), chip.case()]);
        }
    }
    for chip in &chips {
        ui.add(chip);
    }
    rest(&mut ui).await;
    assert_eq!(ui.chip_count(), 8, "chips");
    for (n, chip) in chips.iter().enumerate() {
        let when = chip.label();
        assert_eq!(ui.chip(n).label, when, "chip {n}");
        assert_mark(&mut ui, n, chip.case, &when);
        // Nor is there one outside of the element.
        let drawn = ui.read(|window, _| {
            texts_on(window, n)
                .iter()
                .filter(|text| text.text() == MARK)
                .count()
        });
        assert_eq!(drawn, usize::from(chip.case), "{when}: every `Aa`");
    }
}

#[gpui_kit::test]
async fn ac1_a_chip_whose_text_is_the_mark(cx: &mut TestAppContext) {
    let (_dir, mut ui) = Ui::table(cx).await;
    let chips = [
        Chip::include(MARK),
        Chip::include(MARK).case(),
        Chip::exclude(MARK),
        Chip::exclude(MARK).case(),
    ];
    for chip in &chips {
        ui.add(chip);
    }
    rest(&mut ui).await;
    for (n, chip) in chips.iter().enumerate() {
        assert_eq!(ui.chip(n).label, chip.label(), "chip {n}");
        assert_mark(&mut ui, n, chip.case, &chip.label());
    }
}

// AC-2

/// Where the parts of a chip with the mark are.
struct Parts {
    chip: Bounds<Pixels>,
    /// The `+` or `−` before the text.
    sign: Bounds<Pixels>,
    mark: Bounds<Pixels>,
    count: Bounds<Pixels>,
}

#[track_caller]
fn parts(ui: &mut Ui, n: usize) -> Parts {
    ui.read(|window, _| {
        let signs: Vec<_> = texts_on(window, n)
            .into_iter()
            .filter(|text| ["+", "−"].contains(&text.text()))
            .collect();
        assert_eq!(signs.len(), 1, "signs on chip {n}");
        let counts = texts_within(window, n, COUNT);
        assert_eq!(counts.len(), 1, "numbers on chip {n}");
        assert!(!counts[0].text().is_empty(), "the number of chip {n}");
        Parts {
            chip: window.find((CHIP, n)).bounds(),
            sign: signs[0].bounds(),
            mark: mark_bounds(window, n),
            count: counts[0].bounds(),
        }
    })
}

/// The line through the text of chip `n`, which excludes, as far as it is
/// seen.
#[track_caller]
fn line_through_text(ui: &mut Ui, n: usize) -> Bounds<Pixels> {
    ui.read(|window, _| {
        let chip = window.find((CHIP, n)).bounds();
        let scale = window.scale_factor();
        let lines: Vec<Bounds<Pixels>> = window
            .painted_underlines()
            .into_iter()
            .map(|line| line.bounds.intersect(&line.content_mask.bounds))
            .map(|line| {
                Bounds::from_corners(
                    point(px(line.left().0 / scale), px(line.top().0 / scale)),
                    point(px(line.right().0 / scale), px(line.bottom().0 / scale)),
                )
            })
            .filter(|line| line.size.width > px(0.) && chip.contains(&line.center()))
            .collect();
        // The text is the first part of a chip that may have one.
        lines
            .into_iter()
            .min_by_key(|line| line.left())
            .unwrap_or_else(|| panic!("no line through the text of chip {n}"))
    })
}

#[track_caller]
fn assert_left_of(left: Bounds<Pixels>, right: Bounds<Pixels>, what: &str) {
    assert!(
        left.right() <= right.left() + px(TOLERANCE),
        "{what}: {left:?} does not end before {right:?}"
    );
}

#[track_caller]
fn assert_same(found: Pixels, expected: Pixels, what: &str) {
    assert!(
        (found - expected).abs() <= px(TOLERANCE),
        "{what}: {found:?}, not {expected:?}"
    );
}

#[gpui_kit::test]
async fn ac2_the_mark_is_between_the_text_and_the_number(cx: &mut TestAppContext) {
    let (_dir, mut ui) = Ui::table(cx).await;
    let long = "a".repeat(300);
    for text in ["a", &long] {
        ui.add(&Chip::exclude(text).case());
        ui.add(&Chip::include(text).case());
    }
    rest(&mut ui).await;
    assert_eq!(ui.chip_count(), 4, "chips");
    let short_mark = parts(&mut ui, 0).mark.size.width;
    for (n, text) in [(0, "a"), (2, "300 characters")] {
        let exclude = parts(&mut ui, n);
        let line = line_through_text(&mut ui, n);
        assert_left_of(exclude.sign, line, &format!("{text}: sign and text"));
        assert_left_of(line, exclude.mark, &format!("{text}: text and mark"));
        assert!(
            exclude.mark.top() < line.top() && line.bottom() < exclude.mark.bottom(),
            "{text}: the mark {:?} is not in the row of the text {line:?}",
            exclude.mark
        );

        let include = parts(&mut ui, n + 1);
        assert_same(
            include.mark.left() - include.sign.right(),
            exclude.mark.left() - exclude.sign.right(),
            &format!("{text}: room for the text of a chip that includes"),
        );
        assert_same(
            include.mark.center().y,
            exclude.mark.center().y,
            &format!("{text}: the row of the mark of a chip that includes"),
        );

        for (kind, parts) in [("exclude", exclude), ("include", include)] {
            let what = format!("{kind} {text}");
            assert_left_of(parts.mark, parts.count, &format!("{what}: mark and number"));
            assert!(
                parts.mark.top() < parts.count.center().y
                    && parts.count.center().y < parts.mark.bottom(),
                "{what}: the mark {:?} is not in the row of the number {:?}",
                parts.mark,
                parts.count
            );
            assert!(
                lies_within(parts.mark, parts.chip),
                "{what}: the mark {:?} is not inside the chip {:?}",
                parts.mark,
                parts.chip
            );
            assert!(
                parts.chip.size.width <= px(MAX_WIDTH + TOLERANCE),
                "{what}: the chip is {:?} wide",
                parts.chip.size.width
            );
            assert!(parts.mark.size.width > px(0.), "{what}: an empty mark");
            assert_same(
                parts.mark.size.width,
                short_mark,
                &format!("{what}: the width of the mark"),
            );
        }
    }
}

// AC-3

#[gpui_kit::test]
async fn ac3_a_chip_with_the_mark_is_as_high_as_one_without(cx: &mut TestAppContext) {
    for chip in [Chip::include("error"), Chip::exclude("error")] {
        let (_dir, mut ui) = Ui::table(cx).await;
        ui.add(&chip);
        ui.add(&chip.clone().case());
        rest(&mut ui).await;
        assert_mark(&mut ui, 0, false, "chip 0");
        assert_mark(&mut ui, 1, true, "chip 1");
        let (without, with) = (height(&mut ui, 0), height(&mut ui, 1));
        assert!(
            (with - without).abs() <= TOLERANCE,
            "{:?}: {with} px high with the mark, {without} px without",
            chip.kind
        );
        ui.close();
    }
}

// AC-4

const KINDS: [(Kind, Way); 2] = [
    (Kind::Include, Way::Enter),
    (Kind::Exclude, Way::ShiftEnter),
];

fn error_chip(kind: Kind, case: bool) -> Chip {
    Chip {
        kind,
        case,
        ..Chip::include("error")
    }
}

#[gpui_kit::test]
async fn ac4_while_the_chip_is_off(cx: &mut TestAppContext) {
    let (_dir, mut ui) = Ui::table(cx).await;
    for (kind, _) in KINDS {
        for case in [true, false] {
            ui.add(&error_chip(kind, case));
        }
    }
    for n in 0..4 {
        let label = ui.chip(n).label;
        let marked = n % 2 == 0;
        assert_mark(&mut ui, n, marked, &format!("{label}: on"));
        set_on(&mut ui, n, false);
        assert_mark(&mut ui, n, marked, &format!("{label}: off"));
        rest(&mut ui).await;
        assert_mark(&mut ui, n, marked, &format!("{label}: off, at rest"));
        set_on(&mut ui, n, true);
        assert_mark(&mut ui, n, marked, &format!("{label}: on again"));
    }
}

/// One chip `error`, whose change has started with a double-click, and then
/// `Match case` clicked. Tells how high the chip is without a change.
async fn change_case(ui: &mut Ui, kind: Kind, case: bool) -> f32 {
    ui.add(&error_chip(kind, case));
    rest(ui).await;
    let plain = height(ui, 0);
    let when = format!("{kind:?}, match case: {case}");
    assert_mark(ui, 0, case, &format!("{when}, before the change"));
    ui.double_click_chip(0);
    assert_eq!(ui.field(), "error", "{when}: the field");
    assert_eq!(ui.toggles(), (false, case), "{when}: the toggles");
    assert!(is_changing(ui, 0, plain), "{when}: no change started");
    assert_mark(ui, 0, case, &format!("{when}, while it is changed"));
    ui.set_toggles(false, !case);
    assert!(is_changing(ui, 0, plain), "{when}: the change ended");
    assert_mark(ui, 0, case, &format!("{when}, with the toggle clicked"));
    plain
}

async fn assert_mark_after_submit(case: bool, cx: &mut TestAppContext) {
    let (_dir, mut ui) = Ui::table(cx).await;
    for (kind, way) in KINDS {
        change_case(&mut ui, kind, case).await;
        ui.submit(way);
        let when = format!("{kind:?}, match case: {}, submitted", !case);
        assert_eq!(ui.labels(), [error_chip(kind, !case).label()], "{when}");
        assert_mark(&mut ui, 0, !case, &when);
        rest(&mut ui).await;
        assert_mark(&mut ui, 0, !case, &format!("{when}, at rest"));
        ui.remove_all();
    }
}

#[gpui_kit::test]
async fn ac4_a_change_submitted_with_match_case_on(cx: &mut TestAppContext) {
    assert_mark_after_submit(false, cx).await;
}

#[gpui_kit::test]
async fn ac4_a_change_submitted_with_match_case_off(cx: &mut TestAppContext) {
    assert_mark_after_submit(true, cx).await;
}

#[gpui_kit::test]
async fn ac4_a_change_given_up_with_escape(cx: &mut TestAppContext) {
    let (_dir, mut ui) = Ui::table(cx).await;
    for (kind, _) in KINDS {
        for case in [true, false] {
            let plain = change_case(&mut ui, kind, case).await;
            let before = ui.chips();
            ui.press("escape");
            ui.settle();
            let when = format!("{kind:?}, match case: {case}, after Escape");
            assert_eq!(ui.field(), "", "{when}: the field");
            assert!(!is_changing(&mut ui, 0, plain), "{when}: still changed");
            assert_eq!(ui.chips(), before, "{when}: the chip");
            assert_eq!(ui.labels(), [error_chip(kind, case).label()], "{when}");
            assert_mark(&mut ui, 0, case, &when);
            ui.remove_all();
        }
    }
}

// AC-5

/// One chip `error` with the mark, on or off, for each kind. `check` gets the
/// middle of the mark, and how high the chip is without a change.
async fn for_each_marked_chip(
    cx: &mut TestAppContext,
    check: impl Fn(&mut Ui, Point<Pixels>, f32, bool, &str),
) {
    let (_dir, mut ui) = Ui::table(cx).await;
    for (kind, _) in KINDS {
        for on in [true, false] {
            let when = format!("{kind:?}, chip on: {on}");
            ui.add(&error_chip(kind, true));
            ui.press("escape");
            set_on(&mut ui, 0, on);
            rest(&mut ui).await;
            let plain = height(&mut ui, 0);
            let at = ui.read(|window, _| mark_bounds(window, 0).center());
            check(&mut ui, at, plain, on, &when);
            ui.press("escape");
            ui.remove_all();
        }
    }
}

#[gpui_kit::test]
async fn ac5_a_click_on_the_mark_switches_the_chip(cx: &mut TestAppContext) {
    for_each_marked_chip(cx, |ui, at, plain, on, when| {
        click(ui, at, 1);
        ui.settle();
        assert_eq!(ui.chip(0).on, !on, "{when}: after a click");
        assert_eq!(ui.field(), "", "{when}: the field");
        assert!(!is_changing(ui, 0, plain), "{when}: a change started");
        click(ui, at, 1);
        ui.settle();
        assert_eq!(ui.chip(0).on, on, "{when}: after another click");
        assert!(!is_changing(ui, 0, plain), "{when}: a change started");
    })
    .await;
}

#[gpui_kit::test]
async fn ac5_a_double_click_on_the_mark_starts_the_change(cx: &mut TestAppContext) {
    for_each_marked_chip(cx, |ui, at, plain, on, when| {
        click(ui, at, 1);
        click(ui, at, 2);
        ui.settle();
        assert_eq!(ui.chip(0).on, on, "{when}: after a double-click");
        assert_eq!(ui.field(), "error", "{when}: the field");
        assert!(ui.field_focused(), "{when}: the field has no keys");
        assert_eq!(ui.toggles(), (false, true), "{when}: the toggles");
        assert!(is_changing(ui, 0, plain), "{when}: no change started");
    })
    .await;
}
