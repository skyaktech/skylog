//! What the window shows while files are dragged over it, and what a dialog
//! does to that. Spec M7-3, AC-13 and AC-14.

use std::path::Path;

use gpui_kit::{
    Bounds, FileDropEvent, InputEvent as _, MouseButton, Pixels, Point, Role, ShapedLine,
    TestAppContext, Window,
    base::test_support::texts,
    point, px,
    test::{TestEventExt as _, TestQueryExt as _, TestWindowExt as _},
};
use skylog::{
    args::Options,
    filter_bar, go_to_line, highlighters,
    log_view::{LogView, Row},
    main_view::{DROP_ZONE, TAB_BAR},
};
use skylog_core::rules::RuleColor;

use crate::filter_ui::{Chip, Ui, text_field};
use crate::find_ui::Find as _;
use crate::follow_ui::{init_unwatched, rest, window, window_on};
use crate::marks_ui::Marks as _;
use crate::outside_ui::{DROP_TEXT, LATER, Outside as _, dialogs, enter, missing, submit};
use crate::rules_ui::{Close as CloseRules, Rules as _, rule};
use crate::scan_ui::Mode;
use crate::split_ui::{Pane, Split as _, shows_within};
use crate::tabs_ui::{OPEN_KEY, Tabs as _, log_files, tabs};

// AC-13

/// All that the window has inside, from edge to edge.
fn content(window: &Window) -> Bounds<Pixels> {
    Bounds::new(Point::default(), window.viewport_size())
}

/// Asserts that the frame drawn last has the zone.
#[track_caller]
fn assert_zone(window: &Window, when: &str) {
    let zone = window.try_find(DROP_ZONE);
    let zone = zone.unwrap_or_else(|| panic!("{when}: no zone"));
    assert_eq!(zone.bounds(), content(window), "{when}: where the zone is");
    assert!(zone.visible(), "{when}: the zone is hidden");
    assert!(
        shows_within(window, DROP_TEXT, DROP_ZONE),
        "{when}: the text of the zone"
    );
    let drawn = texts(window)
        .iter()
        .filter(|text| text.text() == DROP_TEXT)
        .count();
    assert_eq!(drawn, 1, "{when}: how often the text is drawn");
}

/// Asserts that the frame drawn last has no zone.
#[track_caller]
fn assert_no_zone(window: &Window, when: &str) {
    assert!(window.try_find(DROP_ZONE).is_none(), "{when}: a zone");
    let told = texts(window).iter().any(|text| text.text() == DROP_TEXT);
    assert!(!told, "{when}: the text of the zone");
}

/// Sends `event`, draws one frame, and reads from that.
fn after(ui: &mut Ui, event: FileDropEvent, read: impl FnOnce(&Window)) {
    ui.act(|window, cx| {
        window.dispatch_event(event.to_platform_input(), cx);
        window.render_frame(cx);
        read(window);
    });
}

/// Drags `path` in, over the places `over` and out, and in again and drops it.
fn assert_zone_while_dragged(ui: &mut Ui, path: &Path, over: &[Point<Pixels>], what: &str) {
    ui.read(|window, _| assert_no_zone(window, &format!("{what}, before")));
    for leaves in [true, false] {
        let when = |then: &str| format!("{what}, leaves: {leaves}, {then}");
        ui.act(|window, cx| {
            enter(&[path], over[0], window, cx);
            window.render_frame(cx);
            assert_zone(window, &when("entered"));
        });
        for &position in over {
            after(ui, FileDropEvent::Pending { position }, |window| {
                assert_zone(window, &when(&format!("at {position:?}")));
            });
        }
        // While they do not move.
        ui.read(|window, _| assert_zone(window, &when("at rest")));
        let last = if leaves {
            FileDropEvent::Exited
        } else {
            FileDropEvent::Submit { position: over[0] }
        };
        after(ui, last, |window| assert_no_zone(window, &when("over")));
        ui.read(|window, _| assert_no_zone(window, &when("later")));
    }
}

#[gpui_kit::test]
async fn ac13_the_zone_covers_a_window_with_tabs(cx: &mut TestAppContext) {
    let (dir, _, mut ui) = tabs(2, cx).await;
    ui.add(&Chip::include("b 1"));
    ui.open_find();
    rest(&mut ui).await;
    let new = crate::files::write_file(&dir, "new.log", b"one\n");
    let over = [
        ui.middle(),
        ui.middle_of(TAB_BAR),
        ui.middle_of(filter_bar::FIELD),
        ui.middle_of(Pane::Lower.id()),
        ui.on_status_bar(),
        Point::default(),
    ];
    assert_zone_while_dragged(&mut ui, &new, &over, "two tabs");
    // Only what was dropped is opened.
    ui.assert_gets_tabs(&["a.log", "b.log", "new.log"], 2, "one drop")
        .await;
}

#[gpui_kit::test]
async fn ac13_the_zone_covers_a_window_without_a_file(cx: &mut TestAppContext) {
    let (_dir, paths) = log_files(1);
    init_unwatched(cx);
    let mut ui = window(Mode::Split, Options::default(), cx).await;
    let over = [ui.middle(), Point::default(), ui.on_status_bar()];
    assert_zone_while_dragged(&mut ui, &paths[0], &over, "no file");
    ui.assert_gets_tabs(&["a.log"], 0, "one drop").await;
}

#[gpui_kit::test]
async fn ac13_files_that_leave_open_nothing(cx: &mut TestAppContext) {
    let (dir, paths, mut ui) = tabs(1, cx).await;
    let at = ui.middle();
    ui.drag_files(&[&dir.path().join("missing.log"), &paths[0]], at);
    ui.leave();
    ui.assert_gets_tabs(&["a.log"], 0, "they left").await;
    assert_eq!(ui.alert(), None);
}

/// A line of text where it is drawn.
fn shaped(line: &ShapedLine) -> (String, Pixels) {
    (line.text.to_string(), line.width())
}

fn row_look(row: &Row) -> String {
    let text: Vec<_> = row
        .text
        .iter()
        .map(|piece| (piece.column, piece.left, shaped(&piece.text)))
        .collect();
    let highlights = row.highlights.len();
    format!(
        "{:?}",
        (
            (row.line, row.top, shaped(&row.number), text),
            (row.tint, row.selected, highlights, row.strip, row.mark),
        )
    )
}

/// All of the `Frame` of a pane: where everything is, and then each row.
fn frame_look(view: &LogView) -> Vec<String> {
    let frame = view.frame().expect("no frame yet");
    let places = format!(
        "{:?}",
        (
            (frame.bounds, frame.marks, frame.text),
            (frame.track, frame.thumb, &frame.ticks),
            (frame.column_width, frame.bottom_track, frame.bottom_thumb),
            (frame.strip_color, frame.mark_color, frame.selection_is_hit),
        )
    );
    let rows = frame.rows.iter().map(row_look);
    std::iter::once(places).chain(rows).collect()
}

/// The `Frame` of both panes, where the elements around them are, and what
/// the panes select.
fn both_panes(ui: &mut Ui) -> Vec<(Bounds<Pixels>, String, Vec<String>)> {
    Pane::BOTH
        .into_iter()
        .map(|pane| {
            let (bounds, state) = (ui.bounds_of(pane), format!("{:?}", ui.state(pane)));
            let view = ui.pane(pane);
            let frame = ui.read(|_, cx| frame_look(view.read(cx)));
            (bounds, state, frame)
        })
        .collect()
}

#[gpui_kit::test]
async fn ac13_the_zone_moves_nothing(cx: &mut TestAppContext) {
    let (_dir, paths) = log_files(1);
    init_unwatched(cx);
    let mut ui = window_on(Mode::Split, &paths[0], &[Chip::include("1")], cx).await;
    ui.mark_at(Pane::Upper, 5);
    ui.scroll_in(Pane::Upper, 3, 5.0);
    ui.scroll_in(Pane::Lower, 40, 7.0);
    let number = ui.numbers_in(Pane::Upper)[4];
    ui.click_number_in(Pane::Upper, number);
    // The pointer is where the files come to, so that nothing else changes.
    let at = ui.middle_of(Pane::Upper.id());
    ui.act(|window, cx| window.pointer_move(at, None, cx));
    rest(&mut ui).await;
    let before = both_panes(&mut ui);

    let places = [
        at,
        ui.middle_of(Pane::Lower.id()),
        ui.middle_of(filter_bar::FIELD),
        at,
    ];
    for place in places {
        ui.drag_files(&[&paths[0]], place);
        assert!(ui.zone().is_some(), "no zone at {place:?}");
        assert_eq!(both_panes(&mut ui), before, "with the zone, at {place:?}");
    }
    ui.leave();
    assert_eq!(ui.zone(), None, "they left");
    assert_eq!(both_panes(&mut ui), before, "after they left");
}

/// Only files from outside show it, not what the app drags itself.
#[gpui_kit::test]
async fn ac13_no_zone_while_the_border_is_dragged(cx: &mut TestAppContext) {
    let (_dir, paths) = log_files(1);
    init_unwatched(cx);
    let mut ui = window_on(Mode::Split, &paths[0], &[Chip::include("1")], cx).await;
    // Files that were there before and left tell nothing of what comes later.
    let at = ui.middle();
    ui.drag_files(&[&paths[0]], at);
    ui.leave();
    let lower = ui.bounds_of(Pane::Lower);
    let from = point(lower.center().x, lower.top() - px(1.));
    let to = from + point(px(0.), px(60.));
    let left = MouseButton::Left;
    ui.act(|window, cx| window.pointer_move(from, None, cx));
    ui.act(|window, cx| window.pointer_down(from, left, cx));
    for n in 1..=4 {
        let on_the_way = from + (to - from) * (n as f32 / 4.0);
        ui.act(|window, cx| window.pointer_move(on_the_way, Some(left), cx));
        assert_eq!(ui.zone(), None, "while the border is dragged");
    }
    ui.act(|window, cx| window.pointer_up(to, left, cx));
    assert!(
        ui.bounds_of(Pane::Lower).top() > lower.top(),
        "the test needs a border that moves"
    );
}

// AC-14

/// Drags `path` over the window and drops it, at `places`, while a dialog is
/// open. `look` tells what is in the dialog.
async fn assert_drop_does_nothing<T: PartialEq + std::fmt::Debug>(
    ui: &mut Ui,
    path: &Path,
    places: &[Point<Pixels>],
    what: &str,
    mut look: impl FnMut(&mut Ui) -> T,
) {
    let (before, titles, front) = (look(ui), ui.tab_titles(), ui.front_tab());
    assert_eq!(ui.read(|window, _| dialogs(window)), 1, "{what}: not open");
    for &at in places {
        let when = format!("{what}, at {at:?}");
        ui.drag_files(&[path], at);
        ui.read(|window, _| assert_no_zone(window, &when));
        assert_eq!(look(ui), before, "{when}: the dialog during the drag");
        ui.act(|window, cx| submit(at, window, cx));
        ui.read(|window, _| assert_no_zone(window, &when));
        ui.idle(LATER).await;
        assert_eq!(ui.read(|window, _| dialogs(window)), 1, "{when}: dialogs");
        assert_eq!(look(ui), before, "{when}: the dialog");
        assert_eq!(ui.tab_titles(), titles, "{when}: the tabs");
        assert_eq!(ui.front_tab(), front, "{when}: the tab in front");
    }
}

/// Asserts that nothing dropped before is opened once the dialog is closed,
/// and that a drop opens a file again.
async fn assert_drops_work_again(ui: &mut Ui, path: &Path, what: &str) {
    ui.idle(LATER).await;
    ui.settle();
    assert_eq!(ui.read(|window, _| dialogs(window)), 0, "{what}: closed");
    ui.assert_tabs(&["a.log", "b.log"], 1, &format!("{what}, closed"));
    let at = ui.middle();
    ui.drag_files(&[path], at);
    assert!(ui.zone().is_some(), "{what}: no zone after it");
    ui.let_go(at);
    ui.assert_gets_tabs(&["a.log", "b.log", "c.log"], 2, what)
        .await;
}

/// The middle of the field with the label `label`.
#[track_caller]
fn on_field(ui: &mut Ui, label: &str) -> Point<Pixels> {
    ui.read(|window, _| {
        window
            .find_all_by_role(Role::TextInput)
            .into_iter()
            .find(|field| field.label() == Some(label))
            .unwrap_or_else(|| panic!("no field {label}"))
            .bounds()
            .center()
    })
}

/// A place beside every dialog.
fn beside() -> Point<Pixels> {
    point(px(20.), px(200.))
}

#[gpui_kit::test]
async fn ac14_nothing_while_go_to_line_is_open(cx: &mut TestAppContext) {
    let (dir, _, mut ui) = tabs(2, cx).await;
    let new = crate::files::write_file(&dir, "c.log", b"one\n");
    ui.press("secondary-l");
    ui.settle();
    ui.type_text("12");
    let field = |ui: &mut Ui| ui.read(|window, _| text_field(window, go_to_line::FIELD));
    assert_eq!(field(&mut ui), Some(("12".to_string(), true)), "typed");
    let places = [on_field(&mut ui, go_to_line::FIELD), ui.middle(), beside()];
    assert_drop_does_nothing(&mut ui, &new, &places, "Go to Line", field).await;
    ui.press("escape");
    assert_drops_work_again(&mut ui, &new, "Go to Line").await;
}

#[gpui_kit::test]
async fn ac14_nothing_while_highlighters_is_open(cx: &mut TestAppContext) {
    let (dir, _, mut ui) = tabs(2, cx).await;
    let new = crate::files::write_file(&dir, "c.log", b"one\n");
    let rules = [rule("b 1", RuleColor::ALL[0])];
    ui.set_rules(&rules);
    ui.open_highlighters();
    ui.click_in_rule(0, highlighters::PATTERN);
    assert!(ui.pattern_focused(0), "the pattern has no keys");
    let on_pattern = ui.read(|window, _| {
        let row = window.within((highlighters::RULE, 0usize));
        row.find(highlighters::PATTERN).bounds().center()
    });
    let places = [on_pattern, ui.middle(), beside()];
    let look = |ui: &mut Ui| {
        assert_eq!(ui.highlighters(), 1, "the dialog");
        ui.assert_rules(&rules, "in the dialog");
        (ui.rules(), ui.pattern_focused(0))
    };
    assert_drop_does_nothing(&mut ui, &new, &places, "Highlighters", look).await;
    ui.close_highlighters(CloseRules::Done).await;
    assert_drops_work_again(&mut ui, &new, "Highlighters").await;
}

#[gpui_kit::test]
async fn ac14_nothing_while_an_error_is_told(cx: &mut TestAppContext) {
    let (dir, _, mut ui) = tabs(2, cx).await;
    let new = crate::files::write_file(&dir, "c.log", b"one\n");
    ui.choose_with(OPEN_KEY, &[&missing(&dir, "missing.log")]);
    ui.wait_for_alert().await;
    ui.idle(LATER).await;
    let places = [ui.middle(), beside()];
    assert_drop_does_nothing(&mut ui, &new, &places, "Cannot open", Ui::alert).await;
    ui.close_alert().await;
    assert_drops_work_again(&mut ui, &new, "Cannot open").await;
}
