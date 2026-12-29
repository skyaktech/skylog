//! Other files, scans that run, lines that can no longer be read, generated
//! logs, copying, and light and dark, with two panes. Spec M3-3, AC-29 to
//! AC-34.
//!
//! Line numbers are those on screen, counted from 1.

use std::time::Instant;

use gpui_kit::{TestAppContext, component::ThemeMode};
use skylog_core::{
    selection::TextPosition,
    source::{LineSource, SyntheticLog},
};

use crate::files::{GUARD, file_id, huge_file, is_open, numbered, temp_dir, write_file};
use crate::filter_ui::{Chip, NO_MATCH, count_of, cut, file, generated, is_final, keep_drop};
use crate::split_ui::{
    Pane, Split as _, endless, generated_matches, log_colors, split, split_file, theme_colors,
    wide_kept,
};

#[gpui_kit::test]
async fn ac29_another_file_from_its_first_line_and_the_earlier_one_closed(cx: &mut TestAppContext) {
    let huge = huge_file();
    let id = file_id(&huge.path);
    let dir = temp_dir();
    let small = write_file(&dir, "small.log", &numbered("first small", 50));
    let mut ui = split(file(&huge.path), cx).await;
    ui.wait_for_lines(1).await;
    ui.add(&Chip::include("first"));
    ui.press("escape");
    ui.wait_for_chip(0, |count| count == "300…").await;
    ui.wait_for_lower_at_least(300).await;
    ui.scroll_in(Pane::Upper, 50, 0.0);
    ui.scroll_in(Pane::Lower, 100, 0.0);
    let number = ui.numbers_in(Pane::Lower)[2];
    ui.click_number_in(Pane::Lower, number);

    ui.choose(&small);
    ui.wait_for_status("50 of 50 lines").await;
    ui.wait_for_lower_count(50).await;
    assert!(!ui.is_in_place());
    assert_eq!(ui.position_in(Pane::Upper), (0, 0.0), "the upper pane");
    assert_eq!(ui.count_in(Pane::Upper), 50, "the upper pane");
    assert_eq!(ui.numbers_in(Pane::Upper)[0], 1, "the upper pane");
    ui.wait_for_focus(Pane::Upper).await;
    assert_eq!(ui.position_in(Pane::Lower), (0, 0.0), "the lower pane");
    assert_eq!(ui.numbers_in(Pane::Lower)[0], 1, "the lower pane");
    assert_eq!(ui.rows_in(Pane::Lower)[0].2, "first small 0");

    let start = Instant::now();
    ui.wait(move |_, _| {
        assert!(
            start.elapsed() < GUARD,
            "the file was still open after {GUARD:?}"
        );
        is_open(id) == Some(false)
    })
    .await;
    ui.close();
}

#[gpui_kit::test]
async fn ac30_both_panes_work_during_an_endless_scan(cx: &mut TestAppContext) {
    let mut ui = endless(100, cx).await;
    let expected = generated_matches("INFO", 100);
    let numbers = ui.numbers_in(Pane::Lower);
    assert!(!numbers.is_empty(), "no rows below");
    assert_eq!(numbers, expected[..numbers.len()], "the rows below");
    assert!(ui.chip(0).count.ends_with('…'), "the scan ended");

    for pane in Pane::BOTH {
        let number = ui.numbers_in(pane)[3];
        ui.click_text_in(pane, number, 1);
        let before = ui.position_in(pane);
        ui.press("pagedown");
        assert_ne!(
            ui.position_in(pane),
            before,
            "Page Down in the {pane:?} pane"
        );
    }

    let pressed = expected[5];
    ui.scroll_in(Pane::Upper, pressed.saturating_sub(4), 0.0);
    ui.click_number_in(Pane::Upper, pressed);
    ui.assert_went_to(Pane::Lower, pressed, "a press above");
    assert_eq!(
        ui.selection_in(Pane::Lower),
        Some(TextPosition::whole_line(5))
    );

    ui.scroll_in(Pane::Lower, 10, 0.0);
    let pressed = expected[14];
    ui.click_number_in(Pane::Lower, pressed);
    ui.assert_went_to(Pane::Upper, pressed, "a press below");
    assert_eq!(
        ui.selection_in(Pane::Upper),
        Some(TextPosition::whole_line(pressed - 1))
    );
    ui.close();
}

#[gpui_kit::test]
async fn ac30_lines_come_in_order_below_and_only_after_the_last(cx: &mut TestAppContext) {
    let mut ui = split(generated(u64::MAX), cx).await;
    ui.wait_for_lines(1).await;
    ui.add(&Chip::include("INFO"));
    let expected = generated_matches("INFO", 100);
    let log = SyntheticLog::new(u64::MAX);
    let start = Instant::now();
    let mut last: (u64, Vec<u64>) = (0, Vec::new());
    loop {
        ui.idle(1).await;
        assert!(
            start.elapsed() < GUARD,
            "only {} lines below after {GUARD:?}",
            last.0
        );
        let Some(count) = ui.lower_count() else {
            assert!(last.0 == 0, "the lower pane went");
            continue;
        };
        let rows = ui.rows_in(Pane::Lower);
        assert!(count >= last.0, "{count} lines below after {}", last.0);
        let numbers: Vec<u64> = rows.iter().map(|row| row.1).collect();
        assert!(
            numbers.len() >= last.1.len() && numbers[..last.1.len()] == last.1[..],
            "the rows {numbers:?} after {:?}",
            last.1
        );
        assert!(numbers.len() <= expected.len(), "{} rows", numbers.len());
        assert_eq!(numbers, expected[..numbers.len()], "the rows");
        for (index, (line, number, text)) in rows.iter().enumerate() {
            assert_eq!(*line, index as u64, "row {index}");
            assert_eq!(Some(text.clone()), log.line(number - 1), "line {number}");
        }
        last = (count, numbers);
        if count > 10_000 && !last.1.is_empty() {
            break;
        }
    }
    assert!(ui.chip(0).count.ends_with('…'), "the scan ended");
    ui.close();
}

#[gpui_kit::test]
async fn ac30_both_panes_work_while_the_file_is_indexed(cx: &mut TestAppContext) {
    let huge = huge_file();
    let mut ui = split(file(&huge.path), cx).await;
    ui.wait_for_lines(1).await;
    ui.add(&Chip::include("first"));
    ui.press("escape");
    ui.wait_for_chip(0, |count| count == "300…").await;
    ui.wait_for_status("300 of 601 lines").await;
    ui.wait_for_lower_at_least(300).await;
    let rows = ui.rows_in(Pane::Lower);
    assert!(rows.len() > 5, "only {} rows below", rows.len());
    for (index, (line, number, text)) in rows.iter().enumerate() {
        assert_eq!((*line, *number), (index as u64, index as u64 + 1));
        assert_eq!(*text, format!("first {index}"));
    }
    let (_, right) = ui.status();
    assert!(right.starts_with("Indexing"), "right text '{right}'");

    ui.scroll_in(Pane::Lower, 100, 0.0);
    ui.click_number_in(Pane::Lower, 110);
    ui.assert_went_to(Pane::Upper, 110, "a press below");
    assert_eq!(
        ui.selection_in(Pane::Upper),
        Some(TextPosition::whole_line(109))
    );
    ui.click_number_in(Pane::Upper, 112);
    ui.assert_went_to(Pane::Lower, 112, "a press above");
    assert_eq!(
        ui.selection_in(Pane::Lower),
        Some(TextPosition::whole_line(111))
    );
    ui.close();
}

#[gpui_kit::test]
async fn ac31_a_file_cut_in_the_middle(cx: &mut TestAppContext) {
    let lines = 300_000;
    let bytes = keep_drop(lines);
    let len = bytes.len();
    let (dir, mut ui) = split_file("keep.log", &bytes, lines, cx).await;
    let upper = ui.state(Pane::Upper);
    cut(&dir.path().join("keep.log"), len as u64 / 2);
    ui.add(&Chip::include("keep"));
    ui.wait_for_chip(0, is_final).await;
    let count = ui.chip(0).count;
    assert!(count.ends_with(" (incomplete)"), "the number {count:?}");
    let found = count_of(&count);
    let before_cut = bytes[..len / 2]
        .split(|byte| *byte == b'\n')
        .filter(|line| line.starts_with(b"keep"))
        .count() as u64;
    assert!(found <= before_cut, "{found} found of {before_cut}");
    ui.wait_for_lower_count(found).await;
    let numbers = ui.numbers_in(Pane::Lower);
    let kept: Vec<u64> = (0..lines).step_by(3).map(|index| index + 1).collect();
    assert_eq!(numbers, kept[..numbers.len()], "the rows below");
    assert!(!ui.shows(NO_MATCH), "'{NO_MATCH}' is shown");
    assert_eq!(ui.state(Pane::Upper), upper, "the upper pane");
}

#[gpui_kit::test]
async fn ac31_a_file_cut_to_nothing(cx: &mut TestAppContext) {
    let (dir, mut ui) = split_file("keep.log", &keep_drop(100), 100, cx).await;
    let upper = ui.state(Pane::Upper);
    cut(&dir.path().join("keep.log"), 0);
    ui.add(&Chip::include("keep"));
    ui.wait_for_chip(0, is_final).await;
    assert_eq!(ui.chip(0).count, "0 (incomplete)");
    ui.idle(10).await;
    assert_eq!(ui.lower_count(), Some(0));
    assert!(!ui.shows(NO_MATCH), "'{NO_MATCH}' is shown");
    assert_eq!(ui.state(Pane::Upper), upper, "the upper pane");
}

#[gpui_kit::test]
async fn ac32_a_generated_log_splits_too(cx: &mut TestAppContext) {
    let mut ui = split(generated(1_000), cx).await;
    ui.wait_for_status("1,000 lines").await;
    let log = SyntheticLog::new(1_000);
    let expected: Vec<u64> = (0..1_000)
        .filter(|index| {
            log.line(*index)
                .is_some_and(|line| line.to_lowercase().contains("error"))
        })
        .map(|index| index + 1)
        .collect();
    assert!(expected.len() > 20, "only {} lines", expected.len());
    ui.add(&Chip::include("ERROR"));
    ui.press("escape");
    ui.wait_for_lower_count(expected.len() as u64).await;
    let rows = ui.rows_in(Pane::Lower);
    assert!(!rows.is_empty(), "no rows below");
    for (index, (line, number, text)) in rows.iter().enumerate() {
        assert_eq!((*line, *number), (index as u64, expected[index]));
        assert_eq!(Some(text.clone()), log.line(number - 1), "line {number}");
    }

    let pressed = expected[3];
    ui.click_number_in(Pane::Lower, pressed);
    ui.assert_went_to(Pane::Upper, pressed, "a press below");
    assert_eq!(
        ui.selection_in(Pane::Upper),
        Some(TextPosition::whole_line(pressed - 1))
    );

    let pressed = expected[1];
    ui.scroll_in(Pane::Upper, pressed.saturating_sub(3), 0.0);
    ui.click_number_in(Pane::Upper, pressed);
    ui.assert_went_to(Pane::Lower, pressed, "a press above");
    assert_eq!(
        ui.selection_in(Pane::Lower),
        Some(TextPosition::whole_line(1))
    );
}

#[gpui_kit::test]
async fn ac33_copying_from_the_lower_pane_that_fails_tells_why(cx: &mut TestAppContext) {
    // 600,000 lines of 12 bytes: more than the 4 MiB read at a time, so the
    // lines after the first screen are read only when copying.
    let bytes: Vec<u8> = (0..600_000)
        .flat_map(|index| format!("line {index:06}\n").into_bytes())
        .collect();
    let (dir, mut ui) = split_file("cut.log", &bytes, 600_000, cx).await;
    ui.add(&Chip::include("line"));
    ui.press("escape");
    ui.wait_for_lower_count(600_000).await;
    assert_eq!(ui.chip(0).count, "600,000");
    cut(&dir.path().join("cut.log"), 0);

    ui.press("secondary-alt-down");
    assert!(ui.focused(Pane::Lower), "the lower pane has no keys");
    ui.set_clipboard(crate::split_ui::SENTINEL);
    ui.press("secondary-a");
    ui.press("secondary-c");
    let (title, text) = ui.wait_for_alert().await;
    assert_eq!(title, "Cannot copy");
    assert_eq!(text, "Some of the lines can no longer be read.");
    ui.idle(30).await;
    let clipboard = ui.cx.read_from_clipboard().and_then(|item| item.text());
    assert_eq!(clipboard.as_deref(), Some(crate::split_ui::SENTINEL));
}

#[gpui_kit::test]
async fn ac34_light_and_dark_keep_both_panes(cx: &mut TestAppContext) {
    let (_dir, mut ui) = wide_kept(1_000, cx).await;
    let top = f32::from(ui.bounds_of(Pane::Lower).top());
    ui.drag_border_to(top - 60.0);
    ui.scroll_in(Pane::Upper, 400, 5.0);
    ui.scroll_column_in(Pane::Upper, 15);
    ui.double_click_in(Pane::Upper, 403, 20);
    ui.scroll_in(Pane::Lower, 40, 2.0);
    ui.scroll_column_in(Pane::Lower, 25);
    ui.double_click_in(Pane::Lower, 130, 30);
    let states = (ui.state(Pane::Upper), ui.state(Pane::Lower));
    let height = ui.upper_height();
    let lower = ui.pane(Pane::Lower).entity_id();

    for mode in [ThemeMode::Dark, ThemeMode::Light, ThemeMode::Dark] {
        ui.set_theme(mode);
        let theme = ui.cx.read(theme_colors);
        for pane in Pane::BOTH {
            let view = ui.pane(pane);
            let colors = ui.read(|_, cx| log_colors(view.read(cx)));
            assert_eq!(colors, theme, "{mode:?}: the colors of the {pane:?} pane");
        }
        assert!(!ui.is_in_place(), "{mode:?}: the mode");
        assert_eq!(
            ui.pane(Pane::Lower).entity_id(),
            lower,
            "{mode:?}: the lower pane"
        );
        assert_eq!(
            (ui.state(Pane::Upper), ui.state(Pane::Lower)),
            states,
            "{mode:?}: positions and selections"
        );
        let now = ui.upper_height();
        assert!(
            (now - height).abs() <= 1.0,
            "{mode:?}: the border, {now} px not {height}"
        );
    }
}
