use proptest::prelude::*;
use skylog_core::scroll::{ScrollPosition, Thumb, Viewport};

const BILLION: u64 = 1_000_000_000;

fn viewport(line_count: u64, line_height: f32, height: f32) -> Viewport {
    Viewport {
        line_count,
        line_height,
        height,
    }
}

fn at(line: u64, offset: f32) -> ScrollPosition {
    ScrollPosition { line, offset }
}

#[test]
fn a_log_that_fits_cannot_scroll() {
    for lines in [0, 1, 10] {
        let view = viewport(lines, 20.0, 200.0);
        assert_eq!(view.end(), ScrollPosition::TOP);
        assert_eq!(
            view.scroll_by(ScrollPosition::TOP, 500.0),
            ScrollPosition::TOP
        );
        assert_eq!(view.visible_lines(ScrollPosition::TOP), 0..lines);
        assert_eq!(view.thumb(ScrollPosition::TOP, 200.0, 24.0), None);
    }
}

#[test]
fn the_end_puts_the_last_line_on_the_bottom_edge() {
    let view = viewport(BILLION, 20.0, 210.0);
    let end = view.end();
    assert_eq!(end, at(BILLION - 11, 10.0));
    assert_eq!(view.visible_lines(end), BILLION - 11..BILLION);
    // 11 lines of 20 px, minus the 10 hidden ones, fill exactly 210 px.
    assert_eq!(11.0 * view.line_height - end.offset, view.height);
}

#[test]
fn one_pixel_moves_one_pixel_a_billion_lines_down() {
    let view = viewport(BILLION, 20.0, 200.0);
    let start = at(BILLION - 500, 19.0);
    assert_eq!(view.scroll_by(start, 1.0), at(BILLION - 499, 0.0));
    assert_eq!(view.scroll_by(start, -0.5), at(BILLION - 500, 18.5));
}

#[test]
fn scrolling_stops_at_both_ends() {
    let view = viewport(BILLION, 20.0, 200.0);
    assert_eq!(view.scroll_by(at(3, 5.0), -1e30), ScrollPosition::TOP);
    assert_eq!(view.scroll_by(at(3, 5.0), 1e30), view.end());
    // Found by `positions_stay_valid`: more lines than an `i128` can count.
    assert_eq!(view.scroll_by(at(3, 5.0), f32::MAX), view.end());
    assert_eq!(view.scroll_by(at(3, 5.0), f32::MIN), ScrollPosition::TOP);
    assert_eq!(
        view.scroll_by_lines(at(3, 5.0), i64::MIN),
        ScrollPosition::TOP
    );
    assert_eq!(view.scroll_by_lines(at(3, 5.0), i64::MAX), view.end());
    assert_eq!(view.scroll_by_pages(at(3, 5.0), i64::MAX), view.end());
}

/// Found by `positions_stay_valid`: the last line an `i128` can count, with
/// an offset that rounds up to one line more.
#[test]
fn the_farthest_scroll_does_not_overflow() {
    let view = viewport(0, 1.058_780_4, 0.0);
    assert_eq!(view.scroll_by(at(0, 0.0), 2.793_816_5e38), view.end());
    let view = viewport(BILLION, 1.058_780_4, 0.0);
    assert_eq!(view.scroll_by(at(0, 0.0), 2.793_816_5e38), view.end());
}

#[test]
fn the_largest_possible_log_does_not_overflow() {
    let view = viewport(u64::MAX, 20.0, 200.0);
    let end = view.end();
    assert_eq!(end, at(u64::MAX - 10, 0.0));
    assert_eq!(view.visible_lines(end), u64::MAX - 10..u64::MAX);
    assert_eq!(view.scroll_by(end, f32::MAX), end);
}

#[test]
fn a_broken_delta_is_ignored() {
    let view = viewport(BILLION, 20.0, 200.0);
    for delta in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
        assert_eq!(view.scroll_by(at(7, 3.0), delta), at(7, 3.0));
    }
}

#[test]
fn lines_keep_the_pixel_offset() {
    let view = viewport(BILLION, 20.0, 200.0);
    assert_eq!(view.scroll_by_lines(at(10, 7.0), 5), at(15, 7.0));
    assert_eq!(view.scroll_by_lines(at(10, 7.0), -5), at(5, 7.0));
}

#[test]
fn a_page_keeps_one_line_on_screen() {
    // 10 full lines fit, so a page is 9.
    let view = viewport(BILLION, 20.0, 215.0);
    assert_eq!(view.scroll_by_pages(at(100, 0.0), 1), at(109, 0.0));
    assert_eq!(view.scroll_by_pages(at(100, 0.0), -1), at(91, 0.0));
}

#[test]
fn a_page_moves_even_when_not_one_line_fits() {
    let view = viewport(BILLION, 20.0, 12.0);
    assert_eq!(view.scroll_by_pages(at(100, 0.0), 1), at(101, 0.0));
}

#[test]
fn clamp_follows_a_shrunken_log_and_a_grown_window() {
    let old = viewport(1_000, 20.0, 200.0).end();
    assert_eq!(viewport(500, 20.0, 200.0).clamp(old), at(490, 0.0));
    assert_eq!(viewport(1_000, 20.0, 400.0).clamp(old), at(980, 0.0));
    assert_eq!(viewport(5, 20.0, 200.0).clamp(old), ScrollPosition::TOP);
}

#[test]
fn clamp_carries_an_offset_larger_than_a_smaller_line() {
    assert_eq!(viewport(1_000, 10.0, 200.0).clamp(at(5, 18.0)), at(6, 8.0));
}

#[test]
fn partly_visible_lines_count_as_visible() {
    let view = viewport(BILLION, 20.0, 200.0);
    assert_eq!(view.visible_lines(at(5, 0.0)), 5..15);
    assert_eq!(view.visible_lines(at(5, 0.5)), 5..16);
}

#[test]
fn a_position_past_the_end_shows_nothing() {
    let view = viewport(10, 20.0, 100.0);
    assert!(view.visible_lines(at(50, 0.0)).is_empty());
}

#[test]
fn the_thumb_shows_share_and_place() {
    let view = viewport(100, 20.0, 200.0);
    let length = 20.0;
    let thumb = |position| view.thumb(position, 200.0, 8.0);
    assert_eq!(thumb(at(0, 0.0)), Some(Thumb { start: 0.0, length }));
    assert_eq!(
        thumb(at(45, 0.0)),
        Some(Thumb {
            start: 90.0,
            length
        })
    );
    assert_eq!(
        thumb(view.end()),
        Some(Thumb {
            start: 180.0,
            length
        })
    );
}

#[test]
fn the_thumb_stays_large_enough_to_grab() {
    let view = viewport(BILLION, 20.0, 200.0);
    let thumb = view.thumb(view.end(), 200.0, 24.0).unwrap();
    assert_eq!(
        thumb,
        Thumb {
            start: 176.0,
            length: 24.0
        }
    );
}

#[test]
fn the_thumb_fits_a_track_shorter_than_its_minimum() {
    let view = viewport(BILLION, 20.0, 200.0);
    assert_eq!(
        view.thumb(view.end(), 10.0, 24.0),
        Some(Thumb {
            start: 0.0,
            length: 10.0
        })
    );
    assert_eq!(view.thumb(view.end(), 0.0, 24.0), None);
    assert_eq!(
        view.position_for_thumb(5.0, 10.0, 10.0),
        ScrollPosition::TOP
    );
}

#[test]
fn dragging_past_the_track_reaches_the_exact_ends() {
    let view = viewport(BILLION, 18.0, 205.0);
    assert_eq!(
        view.position_for_thumb(-30.0, 24.0, 205.0),
        ScrollPosition::TOP
    );
    assert_eq!(view.position_for_thumb(181.0, 24.0, 205.0), view.end());
    assert_eq!(view.position_for_thumb(900.0, 24.0, 205.0), view.end());
}

/// Sizes in 64ths of a pixel, which `f32` holds exactly, so the integer model
/// below and the real code must agree to the last bit.
const UNIT: i128 = 64;

fn px(units: i128) -> f32 {
    units as f32 / UNIT as f32
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(2_000))]

    #[test]
    fn scrolling_matches_exact_arithmetic(
        line_count in prop_oneof![0..200_u64, BILLION - 200..=BILLION, 1..=1_u64 << 48],
        line_height in 8 * UNIT..64 * UNIT,
        height in UNIT..2_000 * UNIT,
        start in 0.0..=1.0_f64,
        deltas in prop::collection::vec(-100_000 * UNIT..100_000 * UNIT, 1..60),
    ) {
        let view = viewport(line_count, px(line_height), px(height));
        let end = (i128::from(line_count) * line_height - height).max(0);
        let mut exact = ((line_count as f64 * start) as i128 * line_height).min(end);
        let mut position = view.clamp(at((exact / line_height) as u64, px(exact % line_height)));
        for delta in deltas {
            exact = (exact + delta).clamp(0, end);
            position = view.scroll_by(position, px(delta));
            prop_assert_eq!(
                position,
                at((exact / line_height) as u64, px(exact % line_height))
            );
        }
    }

    #[test]
    fn visible_lines_cover_the_view_and_nothing_more(
        line_count in 1..=BILLION,
        line_height in 8 * UNIT..64 * UNIT,
        height in UNIT..2_000 * UNIT,
        line in 0..=BILLION,
    ) {
        let view = viewport(line_count, px(line_height), px(height));
        let position = view.clamp(at(line, 0.0));
        let lines = view.visible_lines(position);
        prop_assert_eq!(lines.start, position.line);
        prop_assert!(lines.end <= line_count);
        let top = |line: u64| (line - position.line) as f32 * view.line_height - position.offset;
        prop_assert!(top(lines.start) <= 0.0);
        prop_assert!(top(lines.end - 1) < view.height);
        prop_assert!(lines.end == line_count || top(lines.end) >= view.height);
    }

    /// Any input, including sizes that round badly.
    #[test]
    fn positions_stay_valid(
        line_count in 0..=u64::MAX,
        line_height in 1.0..100.0_f32,
        height in 0.0..5_000.0_f32,
        line in 0..=u64::MAX,
        offset in 0.0..200.0_f32,
        pixels in prop::num::f32::ANY,
        pages in -5..5_i64,
    ) {
        let view = viewport(line_count, line_height, height);
        let position = view.scroll_by_pages(view.scroll_by(at(line, offset), pixels), pages);
        let end = view.end();
        prop_assert!((0.0..line_height).contains(&position.offset));
        prop_assert!((position.line, position.offset) <= (end.line, end.offset));
    }

    #[test]
    fn a_thumb_leads_back_to_where_it_came_from(
        line_count in 1_000..=BILLION,
        place in 0.0..=1.0_f64,
        track in 100.0..2_000.0_f32,
    ) {
        let view = viewport(line_count, 18.0, track);
        let position = view.clamp(at((line_count as f64 * place) as u64, 0.0));
        let thumb = view.thumb(position, track, 24.0).unwrap();
        prop_assert!(thumb.start >= 0.0 && thumb.start + thumb.length <= track + 0.001);

        let back = view.position_for_thumb(thumb.start, thumb.length, track);
        // One f32 step of the thumb is this many lines.
        let tolerance = 2.0 + line_count as f64 * 1e-6;
        prop_assert!((back.line as f64 - position.line as f64).abs() <= tolerance);
    }
}
