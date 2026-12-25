//! The marked lines of a log. Spec M6-1, against a plain set of numbers.

use std::collections::BTreeSet;
use std::ops::Range;
use std::sync::Arc;

use proptest::prelude::*;
use skylog_core::filter::{Case, Matches, Pattern, Role, Scan, combine, combine_after};
use skylog_core::marks::Marks;
use skylog_core::source::SyntheticLog;

const BILLION: u64 = 1_000_000_000;

/// Asserts that `marks` has exactly the lines `expected`.
fn assert_marked(marks: &Marks, expected: &BTreeSet<u64>) {
    assert_eq!(marks.len(), expected.len() as u64);
    assert_eq!(marks.is_empty(), expected.is_empty());
    let mut from = 0;
    for &line in expected {
        assert!(marks.contains(line), "line {line}");
        assert_eq!(marks.next(from, None), Some(line), "from {from}");
        from = line + 1;
    }
}

/// What `Marks::toggle_all` does.
fn toggle_all(expected: &mut BTreeSet<u64>, lines: &BTreeSet<u64>) {
    if lines.is_subset(expected) {
        expected.retain(|line| !lines.contains(line));
    } else {
        expected.extend(lines);
    }
}

fn first(lines: &BTreeSet<u64>, from: u64) -> Option<u64> {
    lines.range(from..).chain(lines).next().copied()
}

fn last(lines: &BTreeSet<u64>, before: u64) -> Option<u64> {
    let below = lines.range(..before).next_back();
    below.or_else(|| lines.last()).copied()
}

/// The lines in each way they come: as one set, and combined in two steps.
fn shown(lines: &BTreeSet<u64>, step: u64, count: u64) -> [Matches; 2] {
    let whole = Matches::new(lines.iter().copied(), count);
    let earlier = combine(&[(Role::Include, &whole.first(step))], count);
    let sets = [(Role::Include, &whole)];
    let grown = combine_after(&sets, count, &earlier);
    [whole, grown]
}

#[test]
fn a_line_is_marked_and_no_longer() {
    let mut marks = Marks::default();
    assert_marked(&marks, &[].into());
    marks.toggle(4);
    marks.toggle(1 << 33);
    assert_marked(&marks, &[4, 1 << 33].into());
    marks.toggle(4);
    assert_marked(&marks, &[1 << 33].into());
    marks.clear();
    assert_marked(&marks, &[].into());
    assert_eq!(marks.next(0, None), None);
    assert_eq!(marks.previous(9, None), None);
}

#[test]
fn all_lines_of_a_huge_log() {
    let mut marks = Marks::default();
    marks.toggle_all(0..BILLION, None);
    assert_eq!(marks.len(), BILLION);
    marks.toggle(BILLION / 2);
    assert_eq!(marks.len(), BILLION - 1);
    marks.toggle_all(0..BILLION, None);
    assert_eq!(marks.len(), BILLION);
    marks.toggle_all(0..BILLION, None);
    assert!(marks.is_empty());
}

/// A pane that shows other lines than those marked, over many of the steps a
/// jump takes.
#[test]
fn a_jump_among_marks_that_are_far_apart() {
    let mut marks = Marks::default();
    let odd = Matches::new((0..10_000).map(|n| n * 100_000 + 1), BILLION);
    marks.toggle_all(0..BILLION, Some(&odd));
    assert_eq!(marks.len(), 10_000);
    let even = Matches::new((0..10_000).map(|n| n * 100_000), BILLION);
    assert_eq!(marks.next(5, Some(&even)), None);
    assert_eq!(marks.previous(5, Some(&even)), None);
    marks.toggle(900_000_000);
    for line in [0, 900_000_000, 900_000_001] {
        assert_eq!(marks.next(line, Some(&even)), Some(900_000_000));
        assert_eq!(marks.previous(line, Some(&even)), Some(900_000_000));
    }
}

/// A result of a scan, not combined, keeps its lines in another way.
#[test]
fn lines_right_from_a_scan() {
    let log = Arc::new(SyntheticLog::new(300_000));
    let pattern = Pattern::text("ERROR", Case::Sensitive).expect("a pattern");
    let earlier = Scan::lines(log.clone(), &pattern).wait().expect("a scan");
    let scan = Scan::lines_after(log, &pattern, &earlier.first(70_001));
    let found = scan.wait().expect("a scan");
    let lines: BTreeSet<u64> = (0..found.len()).filter_map(|n| found.nth(n)).collect();
    let mut marks = Marks::default();
    marks.toggle_all(1_000..200_000, Some(&found));
    let marked: BTreeSet<u64> = lines.range(1_000..200_000).copied().collect();
    assert_marked(&marks, &marked);
    assert_eq!(marks.next(0, Some(&found)), first(&marked, 0));
}

fn some_lines() -> impl Strategy<Value = BTreeSet<u64>> {
    // Around the limits of the containers of a bitmap, and of what a jump
    // looks at.
    let near = prop_oneof![Just(0u64), Just(1 << 16), Just(1 << 20), Just(3 << 20)];
    prop::collection::btree_set((near, 0..40u64).prop_map(|(at, by)| at + by), 0..60)
}

fn some_range() -> impl Strategy<Value = Range<u64>> {
    let place = || prop_oneof![0..50u64, 65_530..65_580u64, Just(1 << 20), Just(4u64 << 20)];
    (place(), place()).prop_map(|(a, b)| a.min(b)..a.max(b))
}

proptest! {
    #[test]
    fn it_is_as_a_plain_set(
        steps in prop::collection::vec((some_range(), prop::option::of(some_lines())), 1..5),
        looked in some_lines(),
        step in 0..(4u64 << 20),
        from in prop_oneof![0..50u64, 65_530..65_580u64, 1_048_570..1_048_620u64],
    ) {
        const COUNT: u64 = 5 << 20;
        for way in 0..2 {
            let mut marks = Marks::default();
            let mut expected = BTreeSet::new();
            for (range, among) in &steps {
                // All lines only where they are few.
                match among {
                    Some(lines) => {
                        let among = &shown(lines, step, COUNT)[way];
                        marks.toggle_all(range.clone(), Some(among));
                        let lines = lines.range(range.clone()).copied().collect();
                        toggle_all(&mut expected, &lines);
                    }
                    None => {
                        let range = range.start..range.end.min(range.start + 100);
                        marks.toggle_all(range.clone(), None);
                        toggle_all(&mut expected, &range.collect());
                    }
                }
                assert_marked(&marks, &expected);
            }
            prop_assert_eq!(marks.next(from, None), first(&expected, from));
            prop_assert_eq!(marks.previous(from, None), last(&expected, from));
            let both = expected.intersection(&looked).copied().collect();
            let among = &shown(&looked, step, COUNT)[way];
            prop_assert_eq!(marks.next(from, Some(among)), first(&both, from));
            prop_assert_eq!(marks.previous(from, Some(among)), last(&both, from));
        }
    }
}
