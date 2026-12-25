//! The ticks on a scrollbar. Spec M6-3, against each line looked at by itself.

use std::collections::BTreeSet;
use std::ops::Range;

use proptest::prelude::*;
use skylog_core::filter::{Filtered, Matches, Role, combine, combine_after};
use skylog_core::marks::Marks;
use skylog_core::source::{LineSource, SyntheticLog};
use skylog_core::ticks::{Lines, nearest, ticks};

const BILLION: u64 = 1_000_000_000;
/// Ticks that are nearer to each other than this may as well be one.
const TOUCHING: f64 = 1.234e-3;

fn marked(lines: impl IntoIterator<Item = u64>) -> Marks {
    let mut marks = Marks::default();
    for line in lines {
        marks.toggle(line);
    }
    marks
}

fn all(marks: &Marks) -> Lines<'_> {
    Lines::Marked { marks, shown: None }
}

/// The part of the track for a line, as the spec has it.
fn part(line: u64, count: u64, height: f64) -> Range<f64> {
    let place = |line: f64| line * height / count as f64;
    let (top, bottom) = (place(line as f64), place(line as f64 + 1.0));
    if bottom - top >= 2.0 {
        return top..bottom;
    }
    let top = (place(line as f64 + 0.5) - 1.0).clamp(0.0, height - 2.0);
    top..top + 2.0
}

/// Parts in order, with those that touch put together.
fn joined(parts: impl IntoIterator<Item = Range<f64>>) -> Vec<Range<f64>> {
    let mut joined: Vec<Range<f64>> = Vec::new();
    for part in parts {
        match joined.last_mut() {
            Some(last) if part.start <= last.end + TOUCHING => last.end = last.end.max(part.end),
            _ => joined.push(part),
        }
    }
    joined
}

fn assert_stand_for(found: &[Range<f32>], lines: &BTreeSet<u64>, count: u64, height: f32) {
    assert!(found.windows(2).all(|two| two[0].end <= two[1].start));
    assert!(found.len() as f32 <= height);
    let found = joined(
        found
            .iter()
            .map(|tick| f64::from(tick.start)..f64::from(tick.end)),
    );
    let expected = joined(
        lines
            .iter()
            .map(|&line| part(line, count, f64::from(height))),
    );
    let near = |a: f64, b: f64| (a - b).abs() < TOUCHING;
    let same = found.len() == expected.len()
        && found
            .iter()
            .zip(&expected)
            .all(|(a, b)| near(a.start, b.start) && near(a.end, b.end));
    assert!(same, "{found:?} for {lines:?}, not {expected:?}");
}

/// The line nearest to `y`, and the earlier of two.
fn nearest_of(lines: &BTreeSet<u64>, count: u64, height: f32, y: f32) -> Option<u64> {
    let at = f64::from(y) * count as f64 / f64::from(height);
    let away = |line: u64| (line as f64 + 0.5 - at).abs();
    lines
        .iter()
        .copied()
        .min_by(|&a, &b| away(a).total_cmp(&away(b)))
}

#[test]
fn a_billion_marked_lines_are_one_tick() {
    let mut marks = Marks::default();
    marks.toggle_all(0..BILLION, None);
    assert_eq!(ticks(all(&marks), BILLION, 700.0), [0.0..700.0]);
    let shown = combine(&[], BILLION);
    let lines = Lines::Marked {
        marks: &marks,
        shown: Some(&shown),
    };
    assert_eq!(ticks(lines, BILLION, 700.0), [0.0..700.0]);
    assert_eq!(ticks(Lines::Passing(&shown), BILLION, 700.0), [0.0..700.0]);
}

#[test]
fn no_lines_or_no_track_have_no_ticks() {
    let (none, one) = (Marks::default(), marked([0]));
    assert!(ticks(all(&none), 10, 100.0).is_empty());
    assert!(ticks(all(&one), 0, 100.0).is_empty());
    assert!(ticks(all(&one), 10, 0.0).is_empty());
    assert_eq!(nearest(all(&none), 10, 100.0, 5.0), None);
    assert_eq!(nearest(all(&one), 0, 100.0, 5.0), None);
    // All of a track that is lower than a tick.
    assert_eq!(ticks(all(&one), 10, 1.5), [0.0..1.5]);
}

#[test]
fn a_log_of_any_length() {
    let marks = marked([0, u64::MAX - 1]);
    let found = ticks(all(&marks), u64::MAX, 700.0);
    assert_eq!(found, [0.0..2.0, 698.0..700.0]);
    let lines = Matches::new([0, u64::MAX - 1], u64::MAX);
    assert_eq!(ticks(Lines::Passing(&lines), u64::MAX, 700.0), found);
    // As a scan that is at its start.
    let lines = Matches::new([0, 7], 100);
    assert_eq!(ticks(Lines::Passing(&lines), u64::MAX, 700.0), [0.0..2.0]);
    assert_eq!(
        nearest(all(&marks), u64::MAX, 700.0, 699.0),
        Some(u64::MAX - 1)
    );
    assert_eq!(nearest(all(&marks), u64::MAX, 700.0, 1.0), Some(0));
}

#[test]
fn lines_past_the_last_one_have_no_tick() {
    let lines = Matches::new([10, 500], 1_000);
    let found = ticks(Lines::Passing(&lines), 100, 700.0);
    assert_eq!(found, [70.0..77.0]);
    assert_eq!(nearest(Lines::Passing(&lines), 100, 700.0, 699.0), Some(10));
}

#[test]
fn a_filtered_log_tells_the_lines_it_shows() {
    let log = SyntheticLog::new(100);
    assert!(log.shown().is_none());
    let matches = Matches::new([3, 50], 100);
    let filtered = std::rc::Rc::new(Filtered::new(log, matches.clone()));
    assert_eq!(LineSource::shown(&filtered), Some(&matches));
}

#[test]
fn a_set_is_the_same_until_a_line_is_found() {
    let first = Matches::new([3, 50], 100);
    let sets = [(Role::Include, &first)];
    let earlier = combine(&sets, 60);
    assert!(earlier.is_same(&earlier.clone()));
    let nothing_new = combine_after(&sets, 100, &earlier);
    assert!(nothing_new.is_same(&earlier));
    let more = Matches::new([3, 50, 80], 100);
    let grown = combine_after(&[(Role::Include, &more)], 100, &earlier);
    assert!(!grown.is_same(&earlier));
    // Made apart.
    assert!(!combine(&sets, 60).is_same(&earlier));
}

proptest! {
    #[test]
    fn ticks_stand_for_their_lines(
        count in 1u64..5_000,
        height in 2.0f32..900.0,
        marks in prop::collection::btree_set(0u64..5_000, 0..60),
        runs in prop::collection::vec((0u64..5_000, 1u64..400), 0..4),
        hidden in prop::collection::btree_set(0u64..5_000, 0..60),
        every in 1u64..4,
        step in 0u64..5_000,
        at in 0.0f32..1.0,
    ) {
        let mut lines = marks;
        for (start, len) in runs {
            lines.extend(start..start + len);
        }
        lines.retain(|&line| line < count);
        let y = at * height;
        let marks = marked(lines.iter().copied());
        assert_stand_for(&ticks(all(&marks), count, height), &lines, count, height);
        let expected = nearest_of(&lines, count, height, y);
        prop_assert_eq!(nearest(all(&marks), count, height, y), expected);

        let passing = Matches::new(lines.iter().copied(), count);
        let sets = [(Role::Include, &passing)];
        let grown = combine_after(&sets, count, &combine(&sets, step.min(count)));
        for passing in [&passing, &grown] {
            let passing = Lines::Passing(passing);
            assert_stand_for(&ticks(passing, count, height), &lines, count, height);
            prop_assert_eq!(nearest(passing, count, height, y), expected);
        }

        // Marks among some of the lines.
        let numbers: Vec<u64> = (0..count)
            .filter(|line| line % every == 0 && !hidden.contains(line))
            .collect();
        let among: BTreeSet<u64> = (0..)
            .zip(&numbers)
            .filter(|(_, number)| lines.contains(number))
            .map(|(place, _)| place)
            .collect();
        let shown = Matches::new(numbers.iter().copied(), count);
        let sets = [(Role::Include, &shown)];
        let grown = combine_after(&sets, count, &combine(&sets, step.min(count)));
        let count = numbers.len() as u64;
        for shown in [&shown, &grown] {
            let lines = Lines::Marked { marks: &marks, shown: Some(shown) };
            if count == 0 {
                prop_assert!(ticks(lines, count, height).is_empty());
                continue;
            }
            assert_stand_for(&ticks(lines, count, height), &among, count, height);
            let expected = nearest_of(&among, count, height, y);
            prop_assert_eq!(nearest(lines, count, height, y), expected);
        }
    }
}
