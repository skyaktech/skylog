//! The places in a text that a pattern matches. Spec M3-5, AC-1.

use std::ops::Range;

use regex::bytes::RegexBuilder;
use skylog_core::filter::{Case, Pattern};

const BOTH: [Case; 2] = [Case::Sensitive, Case::Insensitive];
/// No places.
const NONE: [Range<usize>; 0] = [];

/// Ranges from pairs of start and end.
fn ranges(pairs: &[(usize, usize)]) -> Vec<Range<usize>> {
    pairs.iter().map(|&(start, end)| start..end).collect()
}

fn text(text: &str, case: Case) -> Pattern {
    Pattern::text(text, case).unwrap_or_else(|error| panic!("text {text:?}: {error}"))
}

fn regex(pattern: &str, case: Case) -> Pattern {
    Pattern::regex(pattern, case).unwrap_or_else(|error| panic!("regex {pattern:?}: {error}"))
}

/// `Pattern::find`, checked to be from left to right, none overlapping and
/// none empty, each within `haystack`.
#[track_caller]
fn find(pattern: &Pattern, haystack: &[u8]) -> Vec<Range<usize>> {
    let found = pattern.find(haystack);
    let mut end = 0;
    for range in &found {
        assert!(
            range.start < range.end,
            "an empty range {range:?} in {found:?} for {:?}",
            String::from_utf8_lossy(haystack)
        );
        assert!(
            range.start >= end,
            "{range:?} overlaps or comes before the one before it in {found:?}"
        );
        assert!(
            range.end <= haystack.len(),
            "{range:?} ends after the text of {} bytes",
            haystack.len()
        );
        end = range.end;
    }
    found
}

/// What `find_iter` of the crate `regex` gives, without the empty matches.
fn find_iter(pattern: &str, case: Case, haystack: &[u8]) -> Vec<Range<usize>> {
    RegexBuilder::new(pattern)
        .case_insensitive(case == Case::Insensitive)
        .build()
        .expect("a valid regex")
        .find_iter(haystack)
        .map(|found| found.range())
        .filter(|range| !range.is_empty())
        .collect()
}

#[test]
fn ac1_a_text_with_case() {
    let pattern = text("ab", Case::Sensitive);
    assert_eq!(find(&pattern, b"xabyab"), ranges(&[(1, 3), (4, 6)]));
    assert_eq!(find(&pattern, b"xAbyaB"), NONE, "other case");
    assert_eq!(find(&pattern, b"ab"), ranges(&[(0, 2)]), "the whole text");
    assert_eq!(find(&pattern, b""), NONE, "an empty text");
    assert_eq!(find(&pattern, b"a"), NONE, "a shorter text");
}

#[test]
fn ac1_a_text_in_any_case() {
    let pattern = text("Ab", Case::Insensitive);
    assert_eq!(find(&pattern, b"xaBYab"), ranges(&[(1, 3), (4, 6)]));
    assert_eq!(find(&pattern, b"AB"), ranges(&[(0, 2)]));
    let pattern = text("error", Case::Insensitive);
    assert_eq!(
        find(&pattern, b"INFO error disk ERROR"),
        ranges(&[(5, 10), (16, 21)])
    );
}

#[test]
fn ac1_a_text_goes_on_after_the_end_of_each_match() {
    for case in BOTH {
        let pattern = text("aa", case);
        assert_eq!(
            find(&pattern, b"aaaaa"),
            ranges(&[(0, 2), (2, 4)]),
            "{case:?}"
        );
        assert_eq!(
            find(&pattern, b"aaaa"),
            ranges(&[(0, 2), (2, 4)]),
            "{case:?}"
        );
        let pattern = text("aba", case);
        assert_eq!(find(&pattern, b"ababa"), ranges(&[(0, 3)]), "{case:?}");
    }
}

#[test]
fn ac1_a_text_with_special_characters_is_a_text() {
    for case in BOTH {
        let pattern = text("a.b", case);
        assert_eq!(find(&pattern, b"axb a.b"), ranges(&[(4, 7)]), "{case:?}");
        let pattern = text("(x)*", case);
        assert_eq!(
            find(&pattern, b"xx (x)* (x)*"),
            ranges(&[(3, 7), (8, 12)]),
            "{case:?}"
        );
    }
}

#[test]
fn ac1_a_text_that_is_not_ascii() {
    for case in BOTH {
        let pattern = text("日本", case);
        assert_eq!(
            find(&pattern, "x日本y日本".as_bytes()),
            ranges(&[(1, 7), (8, 14)]),
            "{case:?}"
        );
    }
    let pattern = text("é", Case::Insensitive);
    assert_eq!(find(&pattern, "éÉ".as_bytes()), ranges(&[(0, 2), (2, 4)]));
}

#[test]
fn ac1_a_regex_with_alternatives() {
    let pattern = regex("a|ab", Case::Sensitive);
    assert_eq!(
        find(&pattern, b"abab"),
        find_iter("a|ab", Case::Sensitive, b"abab")
    );
    assert_eq!(find(&pattern, b"abab"), ranges(&[(0, 1), (2, 3)]));
    let pattern = regex("disk|error", Case::Insensitive);
    assert_eq!(
        find(&pattern, b"ERROR disk a.b"),
        ranges(&[(0, 5), (6, 10)])
    );
}

#[test]
fn ac1_a_regex_that_can_match_nothing_gives_no_empty_range() {
    let pattern = regex("x*", Case::Sensitive);
    assert_eq!(find(&pattern, b"axxb"), ranges(&[(1, 3)]));
    assert_eq!(find(&pattern, b"abc"), NONE);
    assert_eq!(find(&pattern, b"xx"), ranges(&[(0, 2)]));
    let pattern = regex(r"\b", Case::Sensitive);
    assert_eq!(find(&pattern, b"one two"), NONE);
    let pattern = regex("^", Case::Sensitive);
    assert_eq!(find(&pattern, b"one"), NONE);
    let pattern = regex("$", Case::Sensitive);
    assert_eq!(find(&pattern, b"one"), NONE);
}

#[test]
fn ac1_as_find_iter_of_regex_for_some_regexes() {
    let haystacks: [&[u8]; 6] = [
        b"",
        b"INFO start",
        b"ERROR disk a.b",
        b"WARN slow ERROR error Error",
        b"aaa bbb aaa x1 y22 z333 xx yy",
        "日本語 テキスト und Ärger, ärger".as_bytes(),
    ];
    let patterns = [
        "error", "a.b", "^error", r"\w+", r"\d*", r"\bx", "a|aa|aaa", "(a|b)+", "x*|y+", r"\s",
        "ä", ".", "$", "[a-z]+$",
    ];
    for pattern in patterns {
        for case in BOTH {
            let built = regex(pattern, case);
            for haystack in haystacks {
                assert_eq!(
                    find(&built, haystack),
                    find_iter(pattern, case, haystack),
                    "{pattern:?} {case:?} in {:?}",
                    String::from_utf8_lossy(haystack)
                );
            }
        }
    }
}

#[test]
fn ac1_bytes_that_are_not_utf8() {
    let haystack: &[u8] = b"a\xFFb\xFEab\xFF";
    let pattern = regex(r"(?-u)\xFF", Case::Sensitive);
    assert_eq!(find(&pattern, haystack), ranges(&[(1, 2), (6, 7)]));
    for case in BOTH {
        let pattern = text("ab", case);
        assert_eq!(find(&pattern, haystack), ranges(&[(4, 6)]), "{case:?}");
        let pattern = text("b", case);
        assert_eq!(
            find(&pattern, haystack),
            ranges(&[(2, 3), (5, 6)]),
            "{case:?}"
        );
    }
    for pattern in [".", r"\w+", r"(?-u)[\x80-\xFF]+", "b|a"] {
        for case in BOTH {
            let built = regex(pattern, case);
            assert_eq!(
                find(&built, haystack),
                find_iter(pattern, case, haystack),
                "{pattern:?} {case:?}"
            );
        }
    }
}

#[test]
fn ac1_a_match_is_what_is_match_finds() {
    // Each place matches on its own, and the pattern matches where it finds
    // nothing only if find finds something.
    let lines: [&[u8]; 4] = [
        b"INFO start",
        b"ERROR disk a.b",
        b"DEBUG axb",
        b"DEBUG idle",
    ];
    for (pattern, case) in [("a.b", false), ("error", true), ("d", true), ("zzz", true)] {
        let built = if case {
            text(pattern, Case::Insensitive)
        } else {
            regex(pattern, Case::Sensitive)
        };
        for line in lines {
            let found = find(&built, line);
            assert_eq!(!found.is_empty(), built.is_match(line), "{pattern:?}");
            for range in found {
                assert!(
                    built.is_match(&line[range.clone()]),
                    "{pattern:?} at {range:?}"
                );
            }
        }
    }
}
