//! A text in any case is a valid pattern however long it is. Spec 23-1,
//! AC-8.

use std::fmt::Write as _;

use skylog_core::filter::{Case, Pattern, PatternError};

/// A text of at least `len` bytes, with characters that mean something in a
/// regex. No part of it comes twice.
fn long_text(len: usize) -> String {
    let mut text = String::with_capacity(len + 32);
    let mut n = 0;
    while text.len() < len {
        write!(text, "Request {n} (a.b) é ").expect("writing to a String cannot fail");
        n += 1;
    }
    text
}

/// The first text, each twice as long as the one before, that is refused as
/// a regex for its size.
fn refused_text() -> String {
    // Up to 16 MB: more than the 10 MB that a regex may take.
    for doubled in 0..=14 {
        let text = long_text(1024 << doubled);
        match Pattern::regex(&regex::escape(&text), Case::Insensitive) {
            Ok(_) => {}
            Err(PatternError::Invalid(reason)) => {
                assert!(
                    reason.contains("size limit"),
                    "refused for another reason: {reason}"
                );
                return text;
            }
            Err(error) => panic!("refused for another reason: {error}"),
        }
    }
    panic!("no text was refused as a regex");
}

#[test]
fn ac8_a_text_too_long_for_a_regex_matches_in_any_case() {
    let text = refused_text();
    let pattern = Pattern::text(&text, Case::Insensitive)
        .unwrap_or_else(|error| panic!("a text of {} bytes: {error}", text.len()));

    for other in [text.clone(), text.to_uppercase(), text.to_lowercase()] {
        assert_eq!(other.len(), text.len());
        let line = format!("INFO {other} end");
        assert!(pattern.is_match(line.as_bytes()));
        let found = pattern.find(line.as_bytes());
        assert_eq!(found.len(), 1, "matches: {found:?}");
        assert_eq!(found[0], 5..5 + text.len());
    }

    // One character of it is different.
    let line = text.to_uppercase().replacen("REQUEST 7 ", "REQUEST # ", 1);
    assert_eq!(line.len(), text.len());
    assert_ne!(line, text.to_uppercase());
    assert!(!pattern.is_match(line.as_bytes()));
    assert!(pattern.find(line.as_bytes()).is_empty());
}
