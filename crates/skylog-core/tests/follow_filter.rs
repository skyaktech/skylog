//! Scans and searches of a file that grows. Spec M5-1, AC-24 to AC-27.

mod follow_support;

use follow_support::*;
use proptest::prelude::*;
use regex::bytes::RegexBuilder;
use skylog_core::file::{FileLog, Following};
use skylog_core::filter::{Case, LINE_LIMIT, Matches, Pattern, Role, Scan, combine, combine_after};
use skylog_core::search::{Direction, Hit, Search};
use skylog_core::selection::TextPosition;
use skylog_core::source::LineSource;

#[track_caller]
fn finish(scan: Scan) -> Matches {
    guarded("the scan", move || scan.wait()).expect("the scan completes")
}

fn text(source: &str) -> Pattern {
    Pattern::text(source, Case::Sensitive).expect("a valid text")
}

fn regex(source: &str) -> Pattern {
    Pattern::regex(source, Case::Sensitive).expect("a valid regex")
}

fn lines_of(matches: &Matches) -> Vec<u64> {
    (0..matches.len())
        .map(|n| matches.nth(n).expect("nth below len"))
        .collect()
}

// AC-24

/// Checks everything `found` tells against `expected`.
#[track_caller]
fn assert_same(found: &Matches, expected: &Matches, what: &str) {
    assert_eq!(found.scanned(), expected.scanned(), "{what}: scanned");
    assert_eq!(found.len(), expected.len(), "{what}: len");
    assert_eq!(found.is_empty(), expected.is_empty(), "{what}: is_empty");
    assert!(found == expected, "{what}: not equal");
    for n in (0..expected.len() + 2).chain([u64::MAX]) {
        assert_eq!(found.nth(n), expected.nth(n), "{what}: nth({n})");
    }
    for line in (0..expected.scanned() + 2).chain([u64::MAX]) {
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

/// `first` of every number of lines, and past the end.
fn check_first(set: &Matches) {
    let lines = lines_of(set);
    let scanned = set.scanned();
    for first in (0..=scanned + 3).chain([u64::MAX]) {
        let covered = first.min(scanned);
        let expected = Matches::new(
            lines.iter().copied().filter(|&line| line < covered),
            covered,
        );
        assert_same(&set.first(first), &expected, &format!("first({first})"));
    }
}

#[test]
fn ac24_the_examples() {
    let set = Matches::new([1, 4, 7], 10);
    assert_eq!(set.first(5), Matches::new([1, 4], 5));
    assert_eq!(set.first(10), set);
    assert_eq!(set.first(99), set);
    assert_eq!(set.first(0), Matches::new([], 0));
    check_first(&set);
    check_first(&Matches::new([], 0));
    check_first(&Matches::new([], 7));
}

#[test]
fn ac24_a_set_of_some_hundred_lines() {
    check_first(&Matches::new((0..900).filter(|line| line % 7 < 3), 900));
}

#[test]
fn ac24_a_set_in_several_parts() {
    // Each step of `combine_after` adds a part.
    let all = Matches::new((0..600).filter(|line| line % 5 != 2), 600);
    let sets = [(Role::Include, &all)];
    let mut set = combine(&sets, 0);
    for lines in [90, 91, 200, 350, 600] {
        set = combine_after(&sets, lines, &set);
    }
    check_first(&set);
}

#[test]
fn ac24_a_set_that_a_scan_of_a_file_gave() {
    // Of 200 chunks: while the scan runs, and when it is cancelled, each is
    // a part.
    let bytes: Vec<u8> = (0..800)
        .flat_map(|i| format!("{} {i}\n", if i % 3 == 0 { "yes" } else { "no" }).into_bytes())
        .collect();
    let dir = temp_dir();
    let path = write_file(&dir, "a.log", &bytes);
    let log = fresh_load(&path, Some(bytes.len() / 200));
    let pattern = text("yes");
    let yes = |scanned| Matches::new((0..scanned).step_by(3), scanned);

    let scan = Scan::file(&log, &pattern);
    poll_until("some lines to be scanned", || scan.scanned() >= 20);
    scan.cancel();
    poll_until("the scan to end", || scan.is_finished());
    let some = scan.matches();
    assert_eq!(some, yes(some.scanned()));
    check_first(&some);

    let complete = finish(Scan::file(&log, &pattern));
    assert_eq!(complete, yes(800));
    check_first(&complete);
}

// AC-25 and AC-26

/// `a\nERR`, then `OR x\nb`: the snapshots before and after the append.
fn example(size: Option<usize>) -> (FileLog, FileLog) {
    let mut file = Growing::new(b"a\nERR");
    let following = follow(&file.path, by_hand(size));
    settle(&following);
    let before = following.snapshot();
    file.append(b"OR x\nb");
    settle(&following);
    let later = following.snapshot();
    assert_eq!((before.line_count(), before.complete_lines()), (2, 1));
    assert_eq!((later.line_count(), later.complete_lines()), (3, 2));
    // The folder may go: both read through their open handle.
    (before, later)
}

fn search(log: &FileLog, pattern: &Pattern) -> Option<Hit> {
    let from = TextPosition { line: 0, column: 0 };
    let search = Search::file(log, pattern, from, Direction::Forward, None);
    guarded("the search", move || search.wait()).expect("the search ends")
}

#[test]
fn ac25_a_scan_and_a_search_take_a_snapshot_as_it_is() {
    for size in [Some(1), None] {
        let (before, later) = example(size);
        assert_eq!(
            finish(Scan::file(&before, &regex("ERR$"))),
            Matches::new([1], 2),
            "chunk size {size:?}"
        );
        let hit = Hit {
            line: 1,
            columns: 0..3,
            wrapped: false,
        };
        assert_eq!(search(&before, &text("ERR")), Some(hit));
        assert_eq!(search(&before, &text("x")), None);

        // The later one has it.
        let hit = Hit {
            line: 1,
            columns: 6..7,
            wrapped: false,
        };
        assert_eq!(search(&later, &text("x")), Some(hit));
    }
}

#[test]
fn ac26_a_scan_that_goes_on_reads_the_open_line_again() {
    // The open line matches only before the append, then only after it.
    let cases: [(Pattern, &[u64], &[u64]); 2] =
        [(regex("ERR$"), &[1], &[]), (text("ERROR"), &[], &[1])];
    for size in [Some(1), None] {
        let (before, later) = example(size);
        for (pattern, at_first, at_last) in &cases {
            let what = format!("{pattern:?}, chunk size {size:?}");
            let earlier = finish(Scan::file(&before, pattern));
            assert_eq!(earlier, Matches::new(at_first.iter().copied(), 2), "{what}");
            let cut = earlier.first(before.complete_lines());
            let expected = Matches::new(at_last.iter().copied(), 3);
            assert_eq!(
                finish(Scan::file_after(&later, pattern, &cut)),
                expected,
                "{what}"
            );
            assert_eq!(finish(Scan::file(&later, pattern)), expected, "{what}");
        }
    }
}

// AC-27

/// A pattern: a regex or a text, its source and its case.
type What = (bool, &'static str, Case);

/// The patterns of AC-7 of spec M3-1.
const TEXTS: [&str; 11] = ["a", "b", "ab", "a b", "c", "é", "É", "A", "k", "\r", " "];
const REGEXES: [&str; 16] = [
    "a.",
    "^a",
    "b$",
    "ab?",
    "[ab]+c",
    "a.*b",
    r"\s",
    r"\r",
    "^$",
    r"\Aa",
    r"b\z",
    ".",
    "(?-u:a.b)",
    r"\x{FFFD}",
    "é$",
    "^k",
];

fn some_pattern() -> impl Strategy<Value = What> {
    let source = prop_oneof![
        prop::sample::select(TEXTS.to_vec()).prop_map(|text| (false, text)),
        prop::sample::select(REGEXES.to_vec()).prop_map(|regex| (true, regex)),
    ];
    let case = prop_oneof![Just(Case::Sensitive), Just(Case::Insensitive)];
    (source, case).prop_map(|((is_regex, source), case)| (is_regex, source, case))
}

fn pattern((is_regex, source, case): What) -> Pattern {
    if is_regex {
        Pattern::regex(source, case)
    } else {
        Pattern::text(source, case)
    }
    .expect("a valid pattern")
}

/// The matching lines of a file, by the reference of AC-7 of spec M3-1.
fn expected_matches(bytes: &[u8], (is_regex, source, case): What) -> Matches {
    let source = if is_regex {
        source.to_owned()
    } else {
        regex::escape(source)
    };
    let regex = RegexBuilder::new(&source)
        .case_insensitive(case == Case::Insensitive)
        .build()
        .expect("the reference regex builds");
    let lines = split_lines(bytes);
    let found = (0..)
        .zip(&lines)
        .filter(|(_, text)| regex.is_match(&text[..text.len().min(LINE_LIMIT)]))
        .map(|(index, _)| index);
    Matches::new(found, lines.len() as u64)
}

/// Up to two includes and two excludes, one of them at least.
fn some_sets() -> impl Strategy<Value = Vec<(Role, What)>> {
    (
        prop::collection::vec(some_pattern(), 0..=2),
        prop::collection::vec(some_pattern(), 0..=2),
    )
        .prop_filter("no pattern", |(includes, excludes)| {
            !includes.is_empty() || !excludes.is_empty()
        })
        .prop_map(|(includes, excludes)| {
            let includes = includes.into_iter().map(|what| (Role::Include, what));
            let excludes = excludes.into_iter().map(|what| (Role::Exclude, what));
            includes.chain(excludes).collect()
        })
}

/// Carries a scan for each pattern, and their combination, over the
/// snapshots after each piece.
fn check_carried_on(pieces: &[Vec<u8>], size: Option<usize>, sets: &[(Role, What)]) {
    let mut file = Growing::new(&pieces[0]);
    let following: Following = follow(&file.path, by_hand(size));
    settle(&following);

    let mut before = following.snapshot();
    let mut results: Vec<Matches> = sets
        .iter()
        .map(|&(_, what)| finish(Scan::file(&before, &pattern(what))))
        .collect();
    let with_roles = |results: &[Matches]| -> Vec<(Role, Matches)> {
        let roles = sets.iter().map(|&(role, _)| role);
        roles.zip(results.iter().cloned()).collect()
    };
    fn borrowed(sets: &[(Role, Matches)]) -> Vec<(Role, &Matches)> {
        sets.iter().map(|(role, set)| (*role, set)).collect()
    }
    let mut combined = combine(&borrowed(&with_roles(&results)), before.line_count());
    for (&(_, what), result) in sets.iter().zip(&results) {
        assert_eq!(*result, expected_matches(&file.bytes, what), "{what:?}");
    }

    for (step, piece) in (1..).zip(&pieces[1..]) {
        file.append(piece);
        settle(&following);
        let later = following.snapshot();
        let lines = later.line_count();
        let complete = before.complete_lines();
        let fresh = fresh_load(&file.path, size);
        for (&(_, what), result) in sets.iter().zip(&mut results) {
            let message = format!("{what:?}, step {step}, chunk size {size:?}");
            let pattern = pattern(what);
            *result = finish(Scan::file_after(&later, &pattern, &result.first(complete)));
            assert_eq!(result.scanned(), lines, "{message}");
            let expected = expected_matches(&file.bytes, what);
            assert_eq!(lines_of(result), lines_of(&expected), "{message}");
            assert_eq!(*result, expected, "{message}");
            assert_eq!(finish(Scan::file(&fresh, &pattern)), expected, "{message}");
        }
        let with_roles = with_roles(&results);
        let with_roles = borrowed(&with_roles);
        combined = combine_after(&with_roles, lines, &combined.first(complete));
        assert_eq!(
            combined,
            combine(&with_roles, lines),
            "combined, step {step}, chunk size {size:?}"
        );
        before = later;
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(96))]

    #[test]
    fn ac27_scans_carried_on_over_any_pieces(
        (pieces, size) in pieces_and_chunk(),
        sets in some_sets(),
    ) {
        check_carried_on(&pieces, size, &sets);
    }
}

#[test]
fn ac27_scans_carried_on_byte_by_byte() {
    let bytes = "ab\r\nb\n\na b\r\r\nké\ncab É\n\nb".as_bytes();
    let pieces: Vec<_> = bytes.iter().map(|&byte| vec![byte]).collect();
    let (sensitive, insensitive) = (Case::Sensitive, Case::Insensitive);
    let some: [&[(Role, What)]; 3] = [
        &[
            (Role::Include, (true, "b$", sensitive)),
            (Role::Exclude, (true, "a.", sensitive)),
        ],
        &[
            (Role::Exclude, (true, "^$", sensitive)),
            (Role::Exclude, (false, "\r", sensitive)),
        ],
        &[
            (Role::Include, (false, "é", insensitive)),
            (Role::Include, (true, r"\x{FFFD}", sensitive)),
        ],
    ];
    for size in [Some(1), Some(3), None] {
        for sets in some {
            check_carried_on(&pieces, size, sets);
        }
    }
}
