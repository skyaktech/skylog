//! The bar in a chip that scans, `Filtering 42%`, chips that are switched
//! off, and the rest. Spec M3-4, AC-1 to AC-6 and AC-21 to AC-26.

use gpui_kit::{AppContext as _, TestAppContext, component::ThemeMode, test::TestWindowExt as _};
use skylog::{
    filter_bar::{CHIP, PROGRESS},
    main_view::{STATUS_LEFT, STATUS_RIGHT},
    status,
};

use crate::files::huge_file;
use crate::filter_ui::{Chip, Ui, count_of, cut, file, generated, grouped, is_final, status_text};
use crate::scan_ui::{
    ALL, CONTINUE, LINES, Mode, SCAN_LABEL, STOP, Scans as _, VALUE_TOLERANCE, assert_near,
    count_in, endless, filtering_for, growing, is_scanning, is_stopped, part_of_growing, size_of,
    stop_above, stop_growing,
};
use crate::split_ui::lies_within;

// Progress in a chip

#[gpui_kit::test]
async fn ac1_a_stopped_scan_has_a_bar_with_its_part(cx: &mut TestAppContext) {
    let mut ui = growing(Mode::InPlace, cx).await;
    let count = stop_growing(&mut ui);
    let value = ui.bar(0).expect("the stopped chip has no bar");
    assert_near(
        value,
        part_of_growing(count),
        VALUE_TOLERANCE,
        &format!("the bar after {count} lines"),
    );
    ui.close();
}

#[gpui_kit::test]
async fn ac1_the_endless_scan_has_a_bar_near_zero(cx: &mut TestAppContext) {
    let mut ui = endless(Mode::InPlace, cx).await;
    assert!(is_scanning(&ui.count_text(0)), "the chip does not scan");
    let value = ui.bar(0).expect("the chip that scans has no bar");
    assert_near(value, 0.0, 0.001, "the bar of the endless scan");
    ui.close();
}

#[gpui_kit::test]
async fn ac1_two_chips_that_scan_have_a_bar_each(cx: &mut TestAppContext) {
    let mut ui = endless(Mode::InPlace, cx).await;
    ui.add(&Chip::include("ERROR"));
    ui.wait_for_chip(1, |count| !count.is_empty()).await;
    assert!(ui.bar(0).is_some(), "chip 0 has no bar");
    assert!(ui.bar(1).is_some(), "chip 1 has no bar");
    assert_eq!(ui.bars(), 2, "bars in the window");
    ui.close();
}

#[gpui_kit::test]
async fn ac2_the_bar_lies_along_the_bottom_of_the_chip(cx: &mut TestAppContext) {
    let mut ui = endless(Mode::InPlace, cx).await;
    // From one frame: the chip gets wider with its number.
    let (chip, bar) = ui.read(|window, _| {
        let chip = window.find((CHIP, 0_usize)).bounds();
        let bar = window.within((CHIP, 0_usize)).find(PROGRESS).bounds();
        (chip, bar)
    });
    assert!(
        lies_within(bar, chip),
        "the bar {bar:?} in the chip {chip:?}"
    );
    let width = f32::from(bar.size.width);
    let chip_width = f32::from(chip.size.width);
    assert!(
        (width - chip_width).abs() <= 2.0,
        "the bar is {width} px wide, the chip {chip_width} px"
    );
    let height = f32::from(bar.size.height);
    assert!(height > 0.0 && height <= 4.0, "the bar is {height} px high");
    let gap = f32::from(chip.bottom() - bar.bottom());
    assert!(
        (0.0..=2.0).contains(&gap),
        "the bar ends {gap} px above the bottom of the chip"
    );
    ui.close();
}

#[gpui_kit::test]
async fn ac2_the_label_of_the_bar(cx: &mut TestAppContext) {
    let mut ui = endless(Mode::InPlace, cx).await;
    assert_eq!(ui.bar_label(0).as_deref(), Some(SCAN_LABEL));
    ui.close();
}

#[gpui_kit::test]
async fn ac2_a_chip_with_a_bar_is_as_high_as_one_without(cx: &mut TestAppContext) {
    let mut ui = growing(Mode::InPlace, cx).await;
    assert!(is_scanning(&ui.count_text(0)), "the chip does not scan");
    assert!(ui.bar(0).is_some(), "the chip that scans has no bar");
    let with_bar = f32::from(ui.chip_bounds(0).size.height);
    ui.wait_until_scanned().await;
    ui.idle(2).await;
    assert_eq!(ui.count_text(0), grouped(LINES), "the end of the scan");
    assert_eq!(ui.bar(0), None, "a bar after the scan ended");
    let without = f32::from(ui.chip_bounds(0).size.height);
    assert!(
        (with_bar - without).abs() <= 0.5,
        "the chip is {with_bar} px high with the bar, {without} px without"
    );
}

#[gpui_kit::test]
async fn ac3_the_bar_never_gets_less_while_one_log_is_scanned(cx: &mut TestAppContext) {
    let mut ui = growing(Mode::InPlace, cx).await;
    let mut last = (0, 0.0);
    for frame in 0..20 {
        let count = ui.count_text(0);
        assert!(is_scanning(&count), "frame {frame}: the number {count:?}");
        let found = crate::filter_ui::count_of(&count);
        let value = ui.bar(0).unwrap_or_else(|| panic!("frame {frame}: no bar"));
        assert!(
            value >= last.1,
            "frame {frame}: the bar went from {} to {value}",
            last.1
        );
        assert!(
            found >= last.0,
            "frame {frame}: the number went from {} to {found}",
            last.0
        );
        last = (found, value);
        ui.idle(1).await;
    }
    ui.close();
}

#[gpui_kit::test]
async fn ac4_no_bar_when_all_lines_were_looked_at(cx: &mut TestAppContext) {
    let mut ui = Ui::start(generated(1_000), cx).await;
    ui.wait_for_status("1,000 lines").await;
    ui.add(&Chip::include(ALL));
    ui.wait_until_scanned().await;
    ui.idle(2).await;
    assert_eq!(ui.count_text(0), "1,000");
    assert_eq!(ui.bar(0), None, "a bar on a chip that has ended");
    assert_eq!(ui.bars(), 0, "bars in the window");
}

#[gpui_kit::test]
async fn ac4_no_bar_on_a_chip_that_is_off(cx: &mut TestAppContext) {
    let mut ui = endless(Mode::InPlace, cx).await;
    assert!(ui.bar(0).is_some(), "no bar while it scans");
    ui.click_chip(0);
    assert!(!ui.chip(0).on, "the chip is still on");
    assert_eq!(ui.bar(0), None, "a bar on a chip that is off");
    assert_eq!(ui.bars(), 0, "bars in the window");
    ui.close();
}

#[gpui_kit::test]
async fn ac4_no_bar_on_an_incomplete_chip(cx: &mut TestAppContext) {
    let (dir, mut ui) = Ui::table(cx).await;
    cut(&dir.path().join("table.log"), 0);
    ui.add(&Chip::include("error"));
    ui.wait_for_chip(0, is_final).await;
    assert_eq!(ui.count_text(0), "0 (incomplete)");
    ui.idle(2).await;
    assert_eq!(ui.bar(0), None, "a bar on an incomplete chip");
    assert_eq!(ui.bars(), 0, "bars in the window");
}

// The status bar

#[test]
fn ac5_the_text_of_filtering() {
    for (done, total, text) in [
        (0, 0, "Filtering 0%"),
        (1, 3, "Filtering 33%"),
        (2, 3, "Filtering 66%"),
        (u64::MAX - 1, u64::MAX, "Filtering 99%"),
        (5, 3, "Filtering 100%"),
    ] {
        assert_eq!(
            status::filtering(done, total),
            text,
            "for {done} of {total}"
        );
    }
}

#[test]
fn ac10_the_text_of_filtering_stopped() {
    assert_eq!(status::FILTERING_STOPPED, "Filtering stopped");
}

#[gpui_kit::test]
async fn ac5_the_endless_scan_shows_filtering_0(cx: &mut TestAppContext) {
    let mut ui = endless(Mode::InPlace, cx).await;
    ui.wait_for_chip(0, |count| count.ends_with('…')).await;
    assert_eq!(ui.right(), "Filtering 0%");
    ui.close();
}

#[gpui_kit::test]
async fn ac5_the_percent_is_the_bar_rounded_down(cx: &mut TestAppContext) {
    let mut ui = growing(Mode::InPlace, cx).await;
    stop_above(&mut ui, 0, LINES / 3);
    assert_eq!(ui.item(), (CONTINUE.to_string(), false));
    ui.run_item();
    let mut checked = 0;
    for frame in 0..50 {
        let (count, value, right) = ui.at_once(0);
        if !is_scanning(&count) {
            break;
        }
        let value = value.unwrap_or_else(|| panic!("frame {frame}: no bar"));
        assert!(value >= 33.0, "frame {frame}: the bar is {value}");
        let expected = filtering_for(value);
        let below = filtering_for(value - VALUE_TOLERANCE);
        assert!(
            right == expected || right == below,
            "frame {frame}: the right text {right:?} for a bar of {value}"
        );
        checked += 1;
        ui.idle(1).await;
    }
    assert!(checked > 0, "the scan ended at once after continuing");
    ui.close();
}

#[gpui_kit::test]
async fn ac5_the_least_part_of_two_chips(cx: &mut TestAppContext) {
    let mut ui = growing(Mode::InPlace, cx).await;
    // `Ui::add` waits until nothing is due, and with two chips that scan,
    // what they found is combined again and again until both have ended. So
    // the text is typed before, and only Enter comes while chip 0 scans.
    ui.focus_field();
    ui.type_text("INFO");
    ui.wait_for_count_above(0, LINES / 5).await;
    ui.press("enter");
    // All from one frame.
    let (counts, bars, right) = ui.read(|window, _| {
        let mut bar = |n: usize| {
            window
                .within((CHIP, n))
                .find(PROGRESS)
                .numeric_value()
                .unwrap_or_else(|| panic!("the bar of chip {n} has no value"))
        };
        let bars = [bar(0), bar(1)];
        let counts = [count_in(window, 0), count_in(window, 1)];
        (counts, bars, status_text(window, STATUS_RIGHT))
    });
    assert!(
        counts.iter().all(|count| is_scanning(count)),
        "both chips have to scan: {counts:?}"
    );
    let [ahead, behind] = bars;
    assert!(
        behind < ahead,
        "the later chip {behind} is not behind {ahead}"
    );
    let expected = filtering_for(behind);
    let below = filtering_for(behind - VALUE_TOLERANCE);
    assert!(
        right == expected || right == below,
        "the right text {right:?} for bars of {ahead} and {behind}"
    );
    assert_ne!(
        right,
        filtering_for(ahead),
        "the parts of both chips have the same text: {ahead} and {behind}"
    );
    ui.close();
}

#[gpui_kit::test]
async fn ac6_indexing_wins_over_a_chip_that_scans(cx: &mut TestAppContext) {
    let huge = huge_file();
    let mut ui = Ui::start(file(&huge.path), cx).await;
    ui.wait_for_lines(1).await;
    ui.add(&Chip::include("first"));
    ui.wait_for_chip(0, |count| count == "300…").await;
    let right = ui.right();
    assert!(right.starts_with("Indexing "), "the right text {right:?}");
    ui.close();
}

#[gpui_kit::test]
async fn ac6_a_small_file_after_its_scan_shows_its_size(cx: &mut TestAppContext) {
    let (_dir, path, mut ui) = Ui::keep_drop(1_000, cx).await;
    ui.add(&Chip::include("keep"));
    ui.wait_until_scanned().await;
    let size = size_of(&path);
    ui.wait_for("the right text", size, |ui| ui.right()).await;
    assert_eq!(ui.item(), (STOP.to_string(), true), "the item");
}

#[gpui_kit::test]
async fn ac6_the_left_text_while_running_stopped_and_ended(cx: &mut TestAppContext) {
    let mut ui = growing(Mode::InPlace, cx).await;
    // Running.
    let main = ui.main.clone();
    ui.wait_in_scan(|window, cx| {
        let shown = main
            .read(cx)
            .log_view()
            .map(|view| view.read(cx).viewport().line_count)
            .expect("a log is open");
        let count = count_in(window, 0);
        assert!(
            is_scanning(&count),
            "the left text never counted the shown lines while the chip scanned: {count:?}"
        );
        shown < LINES && status_text(window, STATUS_LEFT) == status::filtered(shown, LINES)
    });

    // Stopped.
    stop_above(&mut ui, 0, 0);
    ui.idle(2).await;
    let count = ui.count(0);
    assert_eq!(
        ui.line_count(),
        count,
        "shown lines of a chip all lines match"
    );
    assert_eq!(ui.left_status(), status::filtered(count, LINES), "stopped");

    // Ended.
    ui.run_item();
    ui.wait_until_scanned().await;
    ui.wait_for(
        "the left text at the end",
        status::filtered(LINES, LINES),
        Ui::left_status,
    )
    .await;
}

// A chip that is switched off

#[gpui_kit::test]
async fn ac21_a_chip_switched_off_does_not_scan(cx: &mut TestAppContext) {
    let mut ui = endless(Mode::InPlace, cx).await;
    assert_eq!(ui.item(), (STOP.to_string(), false), "while it scans");
    ui.click_chip(0);
    assert!(!ui.chip(0).on, "the chip is still on");
    assert_eq!(ui.item(), (STOP.to_string(), true), "with the chip off");
    assert_eq!(ui.right(), "", "the right text of a generated log");
    ui.stop_key();
    ui.run_item();
    ui.settle();
    assert_eq!(ui.count_text(0), "", "the number of a chip that is off");
    ui.click_chip(0);
    let count = ui.count_text(0);
    assert!(is_scanning(&count), "on again: {count:?}");
    ui.close();
}

#[gpui_kit::test]
async fn ac21_stop_does_not_stop_a_chip_that_is_off(cx: &mut TestAppContext) {
    let mut ui = endless(Mode::InPlace, cx).await;
    // Without `Ui::settle`: a scan that never ends may keep it for ever.
    ui.add_now(&Chip::include("ERROR"));
    ui.wait_in_scan(|window, _| !count_in(window, 1).is_empty());
    ui.click_chip_now(1);
    assert!(!ui.chip(1).on, "chip 1 is still on");
    ui.stop_key();
    assert!(is_stopped(&ui.count_text(0)), "chip 0 is not stopped");
    ui.click_chip_now(1);
    let count = ui.count_text(1);
    assert!(is_scanning(&count), "chip 1 on again: {count:?}");
    assert_eq!(ui.item(), (STOP.to_string(), false), "the item");
    ui.close();
}

#[gpui_kit::test]
async fn ac21_a_chip_that_is_off_does_not_count_for_the_percent(cx: &mut TestAppContext) {
    let mut ui = growing(Mode::InPlace, cx).await;
    // As in `ac5_the_least_part_of_two_chips`: only Enter comes while chip 0
    // scans, and then a click, both without `Ui::settle`.
    ui.focus_field();
    ui.type_text("INFO");
    ui.wait_in_frames(|window, _| {
        let count = count_in(window, 0);
        assert!(is_scanning(&count), "chip 0 has to scan: {count:?}");
        count_of(&count) > LINES * 2 / 5
    });
    ui.press("enter");
    ui.click_chip_now(1);
    assert!(!ui.chip(1).on, "chip 1 is still on");
    let (count, value, right) = ui.at_once(0);
    assert!(is_scanning(&count), "chip 0 has to scan: {count:?}");
    let value = value.expect("chip 0 has no bar");
    assert!(value >= 40.0, "the bar of chip 0 is {value}");
    let expected = filtering_for(value);
    let below = filtering_for(value - VALUE_TOLERANCE);
    assert!(
        right == expected || right == below,
        "the right text {right:?} for a bar of {value}"
    );
    ui.close();
}

#[gpui_kit::test]
async fn ac22_switched_on_again_it_scans_from_where_it_was(cx: &mut TestAppContext) {
    let mut ui = growing(Mode::InPlace, cx).await;
    ui.wait_for_count_above(0, LINES / 10).await;
    let before = ui.count_text(0);
    let value = ui.bar(0).expect("no bar before the switch");
    let count = crate::filter_ui::count_of(&before);
    assert!(is_scanning(&before), "the chip does not scan: {before:?}");
    ui.click_chip(0);
    assert!(!ui.chip(0).on, "the chip is still on");
    ui.idle(10).await;
    ui.click_chip(0);
    let after = ui.count_text(0);
    assert!(
        is_scanning(&after) || after == grouped(LINES),
        "on again: {after:?}"
    );
    assert!(
        crate::filter_ui::count_of(&after) >= count,
        "on again the number is {after:?}, before it was {before:?}"
    );
    if is_scanning(&after) {
        let now = ui.bar(0).expect("no bar on again");
        assert!(
            now >= value,
            "on again the bar is {now}, before it was {value}"
        );
    }
    ui.wait_until_scanned().await;
    assert_eq!(ui.count_text(0), grouped(LINES), "the end");
    ui.wait_for_line_count(LINES).await;
}

#[gpui_kit::test]
async fn ac23_a_chip_that_ended_switches_as_today(cx: &mut TestAppContext) {
    let (_dir, _path, mut ui) = Ui::keep_drop(1_000, cx).await;
    ui.add(&Chip::include("keep"));
    ui.wait_until_scanned().await;
    assert_eq!(ui.count_text(0), "334");
    ui.click_chip(0);
    assert_eq!(ui.count_text(0), "", "off");
    let window = ui.window;
    let (count, bars) = ui
        .cx
        .update_window(window, |_, window, cx| {
            window
                .within((CHIP, 0usize))
                .click(skylog::filter_bar::SWITCH, cx);
            window.render_frame(cx);
            let count = count_in(window, 0);
            let bars = window.find_all(skylog::filter_bar::PROGRESS).len();
            (count, bars)
        })
        .expect("the window is open");
    assert_eq!(count, "334", "the number in the first frame");
    assert_eq!(bars, 0, "bars in the first frame");
}

// The rest

#[gpui_kit::test]
async fn ac25_an_incomplete_chip_is_not_stopped(cx: &mut TestAppContext) {
    let (dir, mut ui) = Ui::table(cx).await;
    let path = dir.path().join("table.log");
    cut(&path, 0);
    ui.add(&Chip::include("error"));
    ui.wait_for_chip(0, is_final).await;
    assert_eq!(ui.count_text(0), "0 (incomplete)");
    assert_eq!(ui.item(), (STOP.to_string(), true), "the item");
    let right = ui.right();
    assert_ne!(right, status::FILTERING_STOPPED);
    assert!(!right.starts_with("Filtering"), "the right text {right:?}");
    for _ in 0..2 {
        ui.stop_key();
        ui.settle();
        assert_eq!(ui.count_text(0), "0 (incomplete)");
        assert_eq!(ui.item(), (STOP.to_string(), true), "the item");
        assert_eq!(ui.right(), right, "the right text");
    }
    ui.run_item();
    ui.settle();
    assert_eq!(ui.count_text(0), "0 (incomplete)");
    assert_eq!(ui.bar(0), None);
}

#[gpui_kit::test]
async fn ac26_light_and_dark_change_nothing(cx: &mut TestAppContext) {
    let mut ui = endless(Mode::InPlace, cx).await;
    ui.stop_key();
    assert!(is_stopped(&ui.count_text(0)), "chip 0 is not stopped");
    ui.add(&Chip::include("ERROR"));
    ui.wait_for_chip(1, |count| !count.is_empty()).await;
    let stopped = (ui.count_text(0), ui.bar(0));
    assert!(stopped.1.is_some(), "the stopped chip has no bar");
    for mode in [ThemeMode::Dark, ThemeMode::Light, ThemeMode::Dark] {
        ui.set_theme(mode);
        assert_eq!(
            (ui.count_text(0), ui.bar(0)),
            stopped,
            "{mode:?}: the stopped chip"
        );
        let count = ui.count_text(1);
        assert!(is_scanning(&count), "{mode:?}: chip 1 shows {count:?}");
        assert!(ui.bar(1).is_some(), "{mode:?}: chip 1 has no bar");
        assert_eq!(ui.item(), (STOP.to_string(), false), "{mode:?}: the item");
        assert_eq!(ui.right(), "Filtering 0%", "{mode:?}: the right text");
    }
    ui.stop_key();
    ui.set_theme(ThemeMode::Light);
    assert!(is_stopped(&ui.count_text(1)), "chip 1 is not stopped");
    assert_eq!(ui.item(), (CONTINUE.to_string(), false), "the item");
    assert_eq!(ui.right(), status::FILTERING_STOPPED, "the right text");
    ui.close();
}
