//! Combining sets of lines from an earlier result on. Spec 23-1, AC-9 and
//! AC-10.
//!
//! `Matches::new` gives a set of one part. A result of `combine_after` has
//! one part more than its `earlier`, and a snapshot of a running scan has
//! many.

use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};

use proptest::prelude::*;
use skylog_core::filter::{Case, Matches, Pattern, Role, Scan, combine, combine_after};
use skylog_core::source::{LineSource, SyntheticLog};

use Role::{Exclude, Include};

/// A guard against a hang, not a speed limit.
const GUARD: Duration = Duration::from_secs(60);

const LINES: u64 = 10_000;

/// Checks everything `found` tells against `expected`: `nth` for every match,
/// `rank` and `contains` for every line, and all three past the end.
#[track_caller]
fn assert_same(found: &Matches, expected: &Matches, what: &str) {
    assert_eq!(found.scanned(), expected.scanned(), "{what}: scanned");
    assert_eq!(found.len(), expected.len(), "{what}: len");
    assert!(found == expected, "{what}: not equal");
    assert!(expected == found, "{what}: not equal the other way");
    for n in (0..found.len() + 2).chain([u64::MAX]) {
        assert_eq!(found.nth(n), expected.nth(n), "{what}: nth({n})");
    }
    for line in (0..found.scanned().saturating_add(2)).chain([u64::MAX]) {
        assert_eq!(
            found.rank(line),
            expected.rank(line),
            "{what}: rank({line})"
        );
        assert_eq!(
            found.contains(line),
            expected.contains(line),
            "{what}: contains({line})"
        );
    }
}

/// `sets` with their roles, as `combine` takes them.
fn with_roles<'a>(roles: &[Role], sets: &'a [Matches]) -> Vec<(Role, &'a Matches)> {
    roles.iter().copied().zip(sets).collect()
}

/// `lines` up to `scanned`, in one part more than `earlier`, which has the
/// same lines up to fewer.
fn grown(earlier: &Matches, lines: &[u64], scanned: u64) -> Matches {
    let all = Matches::new(lines.iter().copied(), scanned);
    combine_after(&[(Include, &all)], scanned, earlier)
}

/// The lines from `first` on, every `step`-th, below `LINES`.
fn every(first: u64, step: usize) -> Vec<u64> {
    (first..LINES).step_by(step).collect()
}

// AC-9

#[test]
fn ac9_sets_that_grow_in_steps() {
    // The third is dense enough for a bitmap, the last has lines only in a
    // few places.
    let lines = [
        every(0, 3),
        every(1, 7),
        (0..LINES).filter(|line| line % 5 != 0).collect::<Vec<_>>(),
        vec![0, 999, 1_000, 1_001, 4_999, 5_000, 9_999],
    ];
    let some: [&[Role]; 7] = [
        &[Include],
        &[Exclude],
        &[Include, Include],
        &[Exclude, Exclude],
        &[Include, Exclude],
        &[Include, Include, Exclude, Exclude],
        &[Exclude, Include, Exclude, Include],
    ];
    for roles in some {
        let mut earlier = combine(&[], 0);
        let mut parts = vec![Matches::new([], 0); roles.len()];
        for scanned in [1, 1_000, 1_001, 5_000, LINES] {
            let flat: Vec<Matches> = lines[..roles.len()]
                .iter()
                .map(|lines| Matches::new(lines.iter().copied(), scanned))
                .collect();
            for (set, lines) in parts.iter_mut().zip(&lines) {
                *set = grown(set, lines, scanned);
            }
            let what = format!("{roles:?} up to {scanned}");
            let expected = combine(&with_roles(roles, &flat), LINES);
            assert_same(
                &combine(&with_roles(roles, &parts), LINES),
                &expected,
                &format!("combine of parts, {what}"),
            );
            assert_same(
                &combine_after(&with_roles(roles, &flat), LINES, &earlier),
                &expected,
                &what,
            );
            earlier = combine_after(&with_roles(roles, &parts), LINES, &earlier);
            assert_same(&earlier, &expected, &format!("sets of parts, {what}"));
        }
    }
}

#[test]
fn ac9_more_lines_with_the_same_sets() {
    let include = Matches::new(every(0, 3), LINES);
    let exclude = Matches::new(every(0, 2), LINES);
    let some: [&[(Role, &Matches)]; 4] = [
        &[],
        &[(Include, &include)],
        &[(Exclude, &exclude)],
        &[(Include, &include), (Exclude, &exclude)],
    ];
    for sets in some {
        let mut earlier = combine(sets, 0);
        for lines in [0, 1, 777, 778, 6_000, LINES] {
            earlier = combine_after(sets, lines, &earlier);
            let what = format!("{sets:?}, {lines} lines");
            assert_same(&earlier, &combine(sets, lines), &what);
        }
    }
}

#[test]
fn ac9_the_earlier_result_ends_within_a_part_of_a_set() {
    // Parts of 0..100, 100..200 and so on. Every place where the earlier
    // result can end, among them right before, at and after each start.
    let lines: Vec<u64> = (0..500).filter(|line| line % 4 != 1).collect();
    let mut set = Matches::new([], 0);
    for scanned in [100, 200, 300, 400, 500] {
        set = grown(&set, &lines, scanned);
    }
    let others = Matches::new((0..500).step_by(6), 500);
    let some: [&[(Role, &Matches)]; 4] = [
        &[(Include, &set)],
        &[(Exclude, &set)],
        &[(Include, &set), (Exclude, &others)],
        &[(Include, &others), (Exclude, &set)],
    ];
    for sets in some {
        let expected = combine(sets, 500);
        for from in 0..=500 {
            let earlier = combine(sets, from);
            let found = combine_after(sets, 500, &earlier);
            assert_same(&found, &expected, &format!("{sets:?} from {from}"));
        }
    }
}

#[test]
fn ac9_steps_that_find_nothing() {
    let include = [2_000, 2_001, 8_000];
    let mut earlier = combine(&[(Include, &Matches::new([], 0))], LINES);
    let mut set = Matches::new([], 0);
    for scanned in [500, 1_500, 2_001, 5_000, 7_000, LINES] {
        set = grown(&set, &include, scanned);
        let sets = [(Include, &set)];
        earlier = combine_after(&sets, LINES, &earlier);
        let what = format!("up to {scanned}");
        assert_same(&earlier, &combine(&sets, LINES), &what);
        let expected = Matches::new(include, scanned);
        assert_same(&earlier, &expected, &what);
    }
}

/// A log without an end whose lines take a while to read, so that a scan of
/// it is always running and does not get far.
struct Slow(SyntheticLog);

impl LineSource for Slow {
    fn line_count(&self) -> u64 {
        self.0.line_count()
    }

    fn line(&self, index: u64) -> Option<String> {
        thread::sleep(Duration::from_micros(50));
        self.0.line(index)
    }
}

#[test]
fn ac9_snapshots_of_a_running_scan() {
    let source = Slow(SyntheticLog::new(u64::MAX));
    let pattern = Pattern::text("INFO", Case::Sensitive).expect("a valid text");
    let scan = Scan::lines(Arc::new(source), &pattern);
    let mut snapshots = vec![Matches::new([], 0)];
    let start = Instant::now();
    while snapshots.len() < 5 {
        assert!(start.elapsed() < GUARD, "waited {GUARD:?} for the scan");
        let snapshot = scan.matches();
        if snapshot.scanned() > snapshots[snapshots.len() - 1].scanned() {
            snapshots.push(snapshot);
        }
        thread::sleep(Duration::from_millis(1));
    }
    assert!(!scan.is_finished(), "the scan is not running");
    drop(scan);

    let covered = snapshots[4].scanned();
    let log = SyntheticLog::new(covered);
    let info: Vec<u64> = (0..covered)
        .filter(|&line| log.line(line).expect("the line exists").contains("INFO"))
        .collect();
    let other = Matches::new((0..covered).step_by(3), covered);
    let some: [&[Role]; 5] = [
        &[Include],
        &[Exclude],
        &[Include, Include],
        &[Include, Exclude],
        &[Exclude, Include],
    ];
    for roles in some {
        let sets = |scan: &Matches| [scan.clone(), other.clone()];
        let mut earlier = combine(&with_roles(roles, &sets(&snapshots[0])), u64::MAX);
        for snapshot in &snapshots[1..] {
            let flat = Matches::new(info.iter().copied(), snapshot.scanned());
            let expected = combine(&with_roles(roles, &sets(&flat)), u64::MAX);
            let sets = sets(snapshot);
            let sets = with_roles(roles, &sets);
            let what = format!("{roles:?} up to {}", snapshot.scanned());
            earlier = combine_after(&sets, u64::MAX, &earlier);
            assert_same(&earlier, &expected, &what);
            assert_same(&combine(&sets, u64::MAX), &expected, &what);
        }
    }
}

/// A set as it grows: its lines, and how many it covers in each of 5 steps.
#[derive(Clone, Debug)]
struct Growing {
    role: Role,
    lines: Vec<u64>,
    scanned: Vec<u64>,
    /// In a part for each step, or in one.
    in_parts: bool,
}

/// Five numbers of lines that never fall.
fn steps() -> impl Strategy<Value = Vec<u64>> {
    prop::collection::vec(0..=LINES, 5).prop_map(|mut steps| {
        steps.sort_unstable();
        steps
    })
}

fn growing(role: Role) -> impl Strategy<Value = Growing> {
    let lines = prop_oneof![
        prop::collection::vec(0..LINES, 0..300),
        // Runs of lines, up to nearly all.
        prop::collection::vec((0..LINES, 1..3_000u64), 0..6).prop_map(|runs| {
            runs.into_iter()
                .flat_map(|(from, len)| from..(from + len).min(LINES))
                .collect()
        }),
        (0..50u64, 1..50usize).prop_map(|(first, step)| every(first, step)),
    ];
    (lines, steps(), any::<bool>()).prop_map(move |(lines, scanned, in_parts)| Growing {
        role,
        lines,
        scanned,
        in_parts,
    })
}

/// Up to four sets of each role, in any order.
fn some_sets() -> impl Strategy<Value = Vec<Growing>> {
    (
        prop::collection::vec(growing(Include), 0..=4),
        prop::collection::vec(growing(Exclude), 0..=4),
    )
        .prop_map(|(includes, excludes)| [includes, excludes].concat())
        .prop_shuffle()
}

/// The sets of `growing` in each step.
fn sets_by_step(growing: &[Growing]) -> Vec<Vec<Matches>> {
    let mut sets = vec![Matches::new([], 0); growing.len()];
    (0..5)
        .map(|step| {
            for (set, growing) in sets.iter_mut().zip(growing) {
                let scanned = growing.scanned[step];
                *set = if growing.in_parts {
                    grown(set, &growing.lines, scanned)
                } else {
                    Matches::new(growing.lines.iter().copied(), scanned)
                };
            }
            sets.clone()
        })
        .collect()
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(64))]

    #[test]
    fn ac9_any_sets_in_up_to_five_steps(
        growing in some_sets(),
        lines in steps(),
        count in 1..=5usize,
    ) {
        let roles: Vec<Role> = growing.iter().map(|set| set.role).collect();
        let mut earlier = combine(&with_roles(&roles, &vec![Matches::new([], 0); roles.len()]), 0);
        for (step, sets) in sets_by_step(&growing).iter().enumerate().skip(5 - count) {
            let sets = with_roles(&roles, sets);
            earlier = combine_after(&sets, lines[step], &earlier);
            let expected = combine(&sets, lines[step]);
            assert_same(&earlier, &expected, &format!("step {step}"));
        }
    }

    #[test]
    fn ac10_any_sets_that_cover_fewer_lines_than_before(
        growing in some_sets(),
        lines in steps(),
        fewer in 0..=4usize,
    ) {
        let roles: Vec<Role> = growing.iter().map(|set| set.role).collect();
        let steps = sets_by_step(&growing);
        let mut earlier = combine(&with_roles(&roles, &steps[0]), lines[0]);
        for (sets, &lines) in steps.iter().zip(&lines).skip(1) {
            earlier = combine_after(&with_roles(&roles, sets), lines, &earlier);
        }
        let sets = with_roles(&roles, &steps[fewer]);
        let found = combine_after(&sets, lines[fewer], &earlier);
        assert_same(&found, &combine(&sets, lines[fewer]), &format!("step {fewer}"));
    }
}

// AC-10

/// Lines 10 to 29, 50, 51 and 99. The tests take them in parts from 0, 20,
/// 40 and 60 on.
fn cut_lines() -> Vec<u64> {
    (10..30).chain([50, 51, 99]).collect()
}

#[test]
fn ac10_lines_below_what_the_earlier_result_covers() {
    let set = Matches::new(cut_lines(), 120);
    let some: [&[(Role, &Matches)]; 3] = [&[], &[(Include, &set)], &[(Exclude, &set)]];
    for sets in some {
        let mut earlier = combine(sets, 20);
        for lines in [40, 60, 120] {
            earlier = combine_after(sets, lines, &earlier);
        }
        for lines in 0..=120 {
            let found = combine_after(sets, lines, &earlier);
            let what = format!("{sets:?}, {lines} lines");
            assert_same(&found, &combine(sets, lines), &what);
        }
    }
}

#[test]
fn ac10_a_set_that_covers_fewer_lines_than_the_earlier_result() {
    let set = Matches::new(cut_lines(), 120);
    let others = Matches::new((0..120).step_by(3), 120);
    for roles in [[Include, Include], [Include, Exclude], [Exclude, Exclude]] {
        let both = [others.clone(), set.clone()];
        let both = with_roles(&roles, &both);
        let mut earlier = combine(&both, 20);
        for lines in [40, 60, 120] {
            earlier = combine_after(&both, lines, &earlier);
        }
        for scanned in 0..=120 {
            let fewer = [others.clone(), Matches::new(cut_lines(), scanned)];
            let fewer = with_roles(&roles, &fewer);
            let found = combine_after(&fewer, 120, &earlier);
            let what = format!("{roles:?}, a set up to {scanned}");
            assert_same(&found, &combine(&fewer, 120), &what);
        }
    }
}

#[test]
fn ac10_growing_again_after_covering_fewer_lines() {
    let set = Matches::new(cut_lines(), 120);
    let sets = [(Include, &set)];
    let earlier = combine_after(&sets, 120, &combine(&sets, 40));
    for lines in [0, 5, 15, 40, 45, 100] {
        let fewer = combine_after(&sets, lines, &earlier);
        let found = combine_after(&sets, 120, &fewer);
        assert_same(&found, &combine(&sets, 120), &format!("from {lines}"));
    }
}
