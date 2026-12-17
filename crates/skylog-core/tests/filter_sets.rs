//! Sets of lines and how they combine. Spec M3-1, AC-30 to AC-34.

use std::collections::BTreeSet;
use std::fmt::Debug;

use proptest::prelude::*;
use skylog_core::filter::{Matches, Role, combine};

const TWO_32: u64 = 1 << 32;

/// The lines of `matches`, in rising order, through `nth`.
fn lines_of(matches: &Matches) -> Vec<u64> {
    (0..matches.len())
        .map(|n| matches.nth(n).expect("nth below len"))
        .collect()
}

/// Checks every method of `matches` against the sorted list `expected`.
fn assert_set(matches: &Matches, expected: &[u64], scanned: u64) {
    assert!(expected.is_sorted(), "the reference is sorted");
    let len = expected.len() as u64;
    assert_eq!(matches.scanned(), scanned, "scanned");
    assert_eq!(matches.len(), len, "len");
    assert_eq!(matches.is_empty(), expected.is_empty(), "is_empty");
    for (n, &line) in expected.iter().enumerate() {
        assert_eq!(matches.nth(n as u64), Some(line), "nth({n})");
        assert!(matches.contains(line), "contains({line})");
        assert_eq!(matches.rank(line), n as u64, "rank({line})");
        if line < u64::MAX {
            assert_eq!(matches.rank(line + 1), n as u64 + 1, "rank({})", line + 1);
        }
    }
    assert_eq!(matches.nth(len), None, "nth(len)");
    assert_eq!(matches.nth(u64::MAX), None, "nth(u64::MAX)");
    assert_eq!(matches.rank(0), 0, "rank(0)");
    assert_eq!(matches.rank(u64::MAX), len, "rank(u64::MAX)");
    // Neighbors of the members, and the ends.
    let mut probes: BTreeSet<u64> = [0, 1, scanned, u64::MAX - 1, u64::MAX].into();
    for &line in expected {
        probes.extend([line.saturating_sub(1), line, line.saturating_add(1)]);
    }
    if scanned > 0 {
        probes.insert(scanned - 1);
    }
    for probe in probes {
        let member = expected.binary_search(&probe).is_ok();
        assert_eq!(matches.contains(probe), member, "contains({probe})");
        let below = expected.partition_point(|&line| line < probe) as u64;
        assert_eq!(matches.rank(probe), below, "rank({probe})");
    }
}

/// `Matches::new` against the rule of AC-30: the lines below `scanned`,
/// each once, sorted.
fn check_new(lines: &[u64], scanned: u64) {
    let mut expected: Vec<u64> = lines.iter().copied().filter(|&l| l < scanned).collect();
    expected.sort_unstable();
    expected.dedup();
    let matches = Matches::new(lines.iter().copied(), scanned);
    assert_set(&matches, &expected, scanned);
}

// AC-30

#[test]
fn ac30_the_types_have_the_traits_of_the_interface() {
    fn matches<T: Clone + Debug + PartialEq + Eq + Send + Sync>() {}
    fn role<T: Clone + Copy + Debug + PartialEq + Eq>() {}
    matches::<Matches>();
    role::<Role>();
}

#[test]
fn ac30_an_empty_set() {
    check_new(&[], 0);
    check_new(&[], 10);
    check_new(&[], u64::MAX);
    let matches = Matches::new([], 10);
    assert!(matches.is_empty());
    assert_eq!(matches.nth(0), None);
}

#[test]
fn ac30_one_line() {
    check_new(&[0], 1);
    check_new(&[5], 10);
    check_new(&[9], 10);
}

#[test]
fn ac30_lines_in_falling_order() {
    check_new(&[9, 7, 4, 2, 1, 0], 10);
    let matches = Matches::new([8, 3, 1], 10);
    assert_eq!(lines_of(&matches), [1, 3, 8]);
}

#[test]
fn ac30_duplicates_count_once() {
    check_new(&[3, 3, 1, 3, 1, 7, 7], 10);
    assert_eq!(Matches::new([4, 4, 4], 10).len(), 1);
}

#[test]
fn ac30_lines_at_and_past_scanned_are_left_out() {
    check_new(&[1, 4, 5, 6, 100, u64::MAX], 5);
    let matches = Matches::new([1, 4, 5, 6], 5);
    assert_eq!(lines_of(&matches), [1, 4]);
    assert!(!matches.contains(5));
    assert!(!matches.contains(6));
    assert_eq!(Matches::new([0, 1], 0).len(), 0);
}

#[test]
fn ac30_lines_up_to_u64_max_minus_1() {
    check_new(&[u64::MAX - 1], u64::MAX);
    check_new(&[0, u64::MAX - 2, u64::MAX - 1, u64::MAX], u64::MAX);
    let matches = Matches::new([u64::MAX - 1, 3], u64::MAX);
    assert_eq!(matches.nth(1), Some(u64::MAX - 1));
    assert_eq!(matches.rank(u64::MAX - 1), 1);
    assert_eq!(matches.rank(u64::MAX), 2);
}

#[test]
fn ac30_lines_on_both_sides_of_2_pow_32() {
    check_new(
        &[
            TWO_32 + 1,
            5,
            TWO_32 - 1,
            TWO_32,
            2 * TWO_32,
            TWO_32 - 2,
            3 * TWO_32 + 7,
        ],
        4 * TWO_32,
    );
    // Covering lines up to just above 2^32 only.
    check_new(&[TWO_32 - 1, TWO_32, TWO_32 + 1], TWO_32 + 1);
}

proptest! {
    #[test]
    fn ac30_any_lines_match_a_sorted_list(
        lines in prop::collection::vec(
            prop_oneof![0..300u64, (TWO_32 - 50)..(TWO_32 + 50), Just(u64::MAX - 1)],
            0..60,
        ),
        scanned in prop_oneof![0..320u64, Just(TWO_32), Just(TWO_32 + 20), Just(u64::MAX)],
    ) {
        check_new(&lines, scanned);
    }
}

// AC-31

#[test]
fn ac31_equal_when_the_same_lines_cover_the_same_lines() {
    assert_eq!(Matches::new([1, 2], 5), Matches::new([2, 1, 2, 7], 5));
    assert_eq!(Matches::new([], 5), Matches::new([5, 6], 5));
    assert_ne!(Matches::new([1, 2], 5), Matches::new([1, 2], 6));
    assert_ne!(Matches::new([], 5), Matches::new([], 6));
    assert_ne!(Matches::new([1, 2], 5), Matches::new([1], 5));
    assert_ne!(Matches::new([1, 2], 5), Matches::new([1, 3], 5));
    let matches = Matches::new([1, TWO_32], u64::MAX);
    assert_eq!(matches.clone(), matches);
}

// AC-32

fn set(lines: &[u64]) -> Matches {
    Matches::new(lines.iter().copied(), 10)
}

#[test]
fn ac32_includes_add_up_and_excludes_take_away() {
    let a = set(&[1, 2, 3]);
    let b = set(&[3, 4]);
    let c = set(&[2]);
    let d = set(&[4, 9]);
    use Role::{Exclude, Include};
    type Sets<'a> = Vec<(Role, &'a Matches)>;
    let rows: [(Sets, Vec<u64>); 5] = [
        (vec![(Include, &a)], vec![1, 2, 3]),
        (vec![(Include, &a), (Include, &b)], vec![1, 2, 3, 4]),
        (
            vec![(Include, &a), (Include, &b), (Exclude, &c), (Exclude, &d)],
            vec![1, 3],
        ),
        (
            vec![(Exclude, &c), (Exclude, &d)],
            vec![0, 1, 3, 5, 6, 7, 8],
        ),
        (vec![], (0..10).collect()),
    ];
    for (sets, expected) in rows {
        let result = combine(&sets, 10);
        assert_eq!(
            result,
            Matches::new(expected.iter().copied(), 10),
            "{sets:?}"
        );
        assert_set(&result, &expected, 10);
    }
    // The order of the sets does not matter.
    let result = combine(
        &[(Exclude, &d), (Include, &b), (Exclude, &c), (Include, &a)],
        10,
    );
    assert_eq!(result, set(&[1, 3]));
}

// AC-33

#[test]
fn ac33_the_result_covers_what_every_set_covers() {
    use Role::{Exclude, Include};
    let four = Matches::new([1, 3], 4);
    let seven = Matches::new([1, 5, 6], 7);
    let ten = Matches::new([2, 8, 9], 10);

    let includes = combine(&[(Include, &ten), (Include, &four), (Include, &seven)], 10);
    assert_set(&includes, &[1, 2, 3], 4);

    let excludes = combine(&[(Exclude, &seven), (Exclude, &ten), (Exclude, &four)], 10);
    assert_set(&excludes, &[0], 4);

    let both = combine(&[(Include, &seven), (Include, &ten), (Exclude, &four)], 10);
    assert_set(&both, &[2], 4);

    let without_four = combine(&[(Include, &seven), (Include, &ten), (Exclude, &ten)], 10);
    assert_set(&without_four, &[1, 5, 6], 7);

    let excluded_ten = combine(&[(Exclude, &ten)], 10);
    assert_set(&excluded_ten, &[0, 1, 3, 4, 5, 6, 7], 10);
}

#[test]
fn ac33_lines_smaller_than_every_set() {
    use Role::{Exclude, Include};
    let four = Matches::new([1, 3], 4);
    let seven = Matches::new([1, 5, 6], 7);
    let ten = Matches::new([0, 2, 8, 9], 10);

    assert_set(
        &combine(&[(Include, &four), (Include, &ten)], 3),
        &[0, 1, 2],
        3,
    );
    assert_set(&combine(&[(Exclude, &seven), (Exclude, &ten)], 3), &[], 3);
    assert_set(&combine(&[(Exclude, &four)], 2), &[0], 2);
    assert_set(&combine(&[(Include, &ten), (Exclude, &seven)], 0), &[], 0);
}

#[test]
fn ac33_without_any_set_every_line_below_lines() {
    assert_set(&combine(&[], 0), &[], 0);
    assert_set(&combine(&[], 1), &[0], 1);
    let all: Vec<u64> = (0..300).collect();
    assert_set(&combine(&[], 300), &all, 300);
}

// AC-34

/// The rule of AC-32 and AC-33, line by line.
fn combine_by_line(sets: &[(Role, &Matches)], lines: u64) -> Matches {
    let scanned = sets
        .iter()
        .map(|(_, set)| set.scanned())
        .fold(lines, u64::min);
    let any_include = sets.iter().any(|(role, _)| *role == Role::Include);
    let kept = (0..scanned).filter(|&line| {
        let included = !any_include
            || sets
                .iter()
                .any(|(role, set)| *role == Role::Include && set.contains(line));
        let excluded = sets
            .iter()
            .any(|(role, set)| *role == Role::Exclude && set.contains(line));
        included && !excluded
    });
    Matches::new(kept.collect::<Vec<_>>(), scanned)
}

fn some_set() -> impl Strategy<Value = Matches> {
    (prop::collection::vec(0..400u64, 0..200), 0..420u64)
        .prop_map(|(lines, scanned)| Matches::new(lines, scanned))
}

proptest! {
    #[test]
    fn ac34_combine_is_the_rule_applied_line_by_line(
        includes in prop::collection::vec(some_set(), 0..=4),
        excludes in prop::collection::vec(some_set(), 0..=4),
        lines in 0..440u64,
        order in any::<u64>(),
    ) {
        let mut sets: Vec<(Role, &Matches)> = includes
            .iter()
            .map(|set| (Role::Include, set))
            .chain(excludes.iter().map(|set| (Role::Exclude, set)))
            .collect();
        if !sets.is_empty() {
            let len = sets.len();
            sets.rotate_left((order % len as u64) as usize);
        }
        let result = combine(&sets, lines);
        let expected = combine_by_line(&sets, lines);
        prop_assert_eq!(result.scanned(), expected.scanned());
        prop_assert_eq!(lines_of(&result), lines_of(&expected));
        prop_assert_eq!(result, expected);
    }
}

#[test]
fn ac34_two_pow_33_lines_without_any_set() {
    let lines = 2 * TWO_32;
    let result = combine(&[], lines);
    assert_eq!(result.scanned(), lines);
    assert_eq!(result.len(), lines);
    assert_eq!(result.nth(TWO_32 + 5), Some(TWO_32 + 5));
    assert_eq!(result.nth(0), Some(0));
    assert_eq!(result.nth(lines - 1), Some(lines - 1));
    assert_eq!(result.nth(lines), None);
    assert!(result.contains(lines - 1));
    assert!(!result.contains(lines));
    assert_eq!(result.rank(TWO_32 + 5), TWO_32 + 5);
}
