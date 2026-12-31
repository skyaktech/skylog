//! Patterns of a filter: text and regex, case, and patterns that are refused.
//! Spec M3-1, AC-1 to AC-3 and AC-6.

use std::error::Error;
use std::fmt::{Debug, Display};

use skylog_core::filter::{Case, Pattern, PatternError, escape};

const BOTH: [Case; 2] = [Case::Sensitive, Case::Insensitive];

fn text(text: &str, case: Case) -> Pattern {
    Pattern::text(text, case).unwrap_or_else(|error| panic!("text {text:?}: {error}"))
}

fn regex(pattern: &str, case: Case) -> Pattern {
    Pattern::regex(pattern, case).unwrap_or_else(|error| panic!("regex {pattern:?}: {error}"))
}

/// A pattern with the inputs it matches and those it does not.
type Row<'a> = (&'a str, &'a [&'a [u8]], &'a [&'a [u8]]);

fn assert_match(pattern: &Pattern, what: &str, bytes: &[u8], expected: bool) {
    assert_eq!(
        pattern.is_match(bytes),
        expected,
        "{what} on {:?}",
        String::from_utf8_lossy(bytes)
    );
}

#[test]
fn the_types_have_the_traits_of_the_interface() {
    fn pattern<T: Clone + Debug + Send + Sync>() {}
    fn case<T: Clone + Copy + Debug + PartialEq + Eq>() {}
    fn error<T: Clone + Debug + PartialEq + Eq + Display + Error>() {}
    pattern::<Pattern>();
    case::<Case>();
    error::<PatternError>();
    assert_eq!(skylog_core::filter::LINE_LIMIT, 4 * 1024 * 1024);
}

// AC-1

#[test]
fn ac1_a_text_pattern_matches_the_text_as_it_is_in_both_cases() {
    let rows: [(&str, &[u8], &[u8]); 5] = [
        ("a.b", b"xa.by", b"axb"),
        (r"\d+", br"a\d+b", b"123"),
        ("(x", b"f(x)", b"x"),
        (" a", b"b a", b"ba"),
        ("é", "café".as_bytes(), b"cafe"),
    ];
    for case in BOTH {
        for (source, matching, other) in rows {
            let pattern = text(source, case);
            let what = format!("text {source:?}, {case:?}");
            assert_match(&pattern, &what, matching, true);
            assert_match(&pattern, &what, other, false);
        }
    }
}

// AC-2

#[test]
fn ac2_a_regex_pattern_matches_as_the_regex_crate_does() {
    let rows: [Row; 10] = [
        ("^ab", &[b"abc"], &[b"cab"]),
        ("ab$", &[b"cab"], &[b"abc"]),
        (r"ab\z", &[b"cab"], &[b"abc"]),
        (r"\Aab", &[b"abc"], &[b"cab"]),
        ("a.c", &[b"abc", b"a\rc"], &[b"ac"]),
        (r"took \d{4}ms", &[b"took 1234ms"], &[b"took 123ms"]),
        ("colou?r", &[b"color", b"colour"], &[b"colr"]),
        ("[ab]x", &[b"bx"], &[b"cx"]),
        ("^$", &[b""], &[b"a"]),
        ("a*", &[b"", b"a", b"xyz", b"\xFF"], &[]),
    ];
    for case in BOTH {
        for (source, matching, other) in rows {
            let pattern = regex(source, case);
            let what = format!("regex {source:?}, {case:?}");
            for bytes in matching {
                assert_match(&pattern, &what, bytes, true);
            }
            for bytes in other {
                assert_match(&pattern, &what, bytes, false);
            }
        }
    }
}

#[test]
fn ac2_start_and_end_match_every_line() {
    for case in BOTH {
        for source in ["^", "$"] {
            let pattern = regex(source, case);
            for bytes in [&b""[..], b"a", b"abc def", b"\xFF\xFE", b"a\rb"] {
                assert_match(&pattern, &format!("regex {source:?}"), bytes, true);
            }
        }
    }
}

// AC-3

#[test]
fn ac3_insensitive_matches_letters_in_any_case_as_text_and_regex() {
    let rows: [(&str, &[&str], &[&str]); 3] = [
        ("error", &["ERROR", "Error", "error"], &["eror"]),
        ("straße", &["STRA\u{1E9E}E", "straße"], &["STRASSE"]),
        ("k", &["K", "k", "\u{212A}"], &["c"]),
    ];
    for (source, matching, other) in rows {
        for (kind, pattern) in [
            ("text", text(source, Case::Insensitive)),
            ("regex", regex(source, Case::Insensitive)),
        ] {
            let what = format!("{kind} {source:?}, insensitive");
            for line in matching {
                assert_match(&pattern, &what, line.as_bytes(), true);
            }
            for line in other {
                assert_match(&pattern, &what, line.as_bytes(), false);
            }
        }
    }
}

#[test]
fn ac3_sensitive_matches_letters_only_in_their_own_case() {
    let rows: [(&str, &[&str], &[&str]); 3] = [
        ("error", &["error"], &["ERROR", "Error", "eror"]),
        ("straße", &["straße"], &["STRA\u{1E9E}E", "STRASSE"]),
        ("k", &["k"], &["K", "\u{212A}", "c"]),
    ];
    for (source, matching, other) in rows {
        for (kind, pattern) in [
            ("text", text(source, Case::Sensitive)),
            ("regex", regex(source, Case::Sensitive)),
        ] {
            let what = format!("{kind} {source:?}, sensitive");
            for line in matching {
                assert_match(&pattern, &what, line.as_bytes(), true);
            }
            for line in other {
                assert_match(&pattern, &what, line.as_bytes(), false);
            }
        }
    }
}

// AC-6

fn assert_one_line(error: &PatternError, what: &str) {
    let shown = error.to_string();
    assert!(!shown.is_empty(), "{what}: no message");
    assert!(
        !shown.contains('\n'),
        "{what}: message {shown:?} has a line break"
    );
}

#[test]
fn ac6_the_empty_pattern_is_refused_as_text_and_regex() {
    for case in BOTH {
        for (kind, result) in [
            ("text", Pattern::text("", case)),
            ("regex", Pattern::regex("", case)),
        ] {
            let error = result.expect_err("the empty pattern is refused");
            assert_eq!(error, PatternError::Empty, "{kind}, {case:?}");
            assert_one_line(&error, kind);
        }
    }
}

#[test]
fn ac6_regexes_that_cannot_be_used_are_refused_with_a_reason_of_one_line() {
    let rows = [
        ("(", "unclosed group"),
        // The crate repeats the pattern in its message: a pattern that looks
        // like the reason must not be taken for it.
        ("error: (", "unclosed group"),
        ("(?=a)", "look-around"),
        (r"(a)\1", "backreferences"),
        ("a{1000}{1000}", "size limit"),
    ];
    for case in BOTH {
        for (source, reason) in rows {
            let what = format!("regex {source:?}, {case:?}");
            match Pattern::regex(source, case) {
                Err(ref error @ PatternError::Invalid(ref message)) => {
                    assert!(
                        message.contains(reason),
                        "{what}: {message:?} does not contain {reason:?}"
                    );
                    assert!(
                        !message.contains('\n'),
                        "{what}: {message:?} has a line break"
                    );
                    assert_one_line(error, &what);
                }
                other => panic!("{what}: expected PatternError::Invalid, got {other:?}"),
            }
        }
    }
}

#[test]
fn ac6_any_other_text_is_a_valid_text_pattern() {
    for case in BOTH {
        for source in [
            " ",
            "   ",
            "(",
            "(?=a)",
            r"(a)\1",
            "a{1000}{1000}",
            "[",
            "\\",
            "\n",
        ] {
            assert!(
                Pattern::text(source, case).is_ok(),
                "text {source:?}, {case:?} is refused"
            );
        }
    }
    let spaces = text("   ", Case::Sensitive);
    assert!(spaces.is_match(b"a   b"));
    assert!(!spaces.is_match(b"a  b"));
}

#[test]
fn an_escaped_text_is_a_regex_that_matches_just_the_text() {
    let ascii: String = (1..128u8).map(char::from).collect();
    for source in [ascii.as_str(), "a\tb", "\t", "\\\t", r"\t", "é.\u{20ac}\t"] {
        let escaped = escape(source);
        assert!(!escaped.contains('\t'), "{escaped:?} has a tab");
        let pattern = regex(&escaped, Case::Sensitive);
        let line = format!("x{source}y");
        let found = pattern.find(line.as_bytes());
        assert_eq!(found, vec![1..1 + source.len()], "{source:?}");
    }
    assert_eq!(escape("a.b\tc"), r"a\.b\tc");
    let pattern = regex(&escape("a.b"), Case::Sensitive);
    assert!(!pattern.is_match(b"axb"));
}
