//! Finding the lines of a log that match a pattern, combining the results of
//! several patterns, and reading the result as a log of its own.
//!
//! A line is matched as bytes, line by line, without its line ending and
//! only in its first `LINE_LIMIT` bytes. Matches are kept compressed, and
//! come in file order.

mod filtered;
mod matches;
mod scan;

use std::fmt;

use memchr::memmem::Finder;
use regex::bytes::{Regex, RegexBuilder};

pub use filtered::Filtered;
pub use matches::{Matches, Role, combine, combine_after};
pub use scan::{Scan, ScanError};

/// Bytes of a line that a scan looks at.
pub const LINE_LIMIT: usize = 4 * 1024 * 1024;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Case {
    Sensitive,
    Insensitive,
}

/// What to look for in a line.
#[derive(Clone, Debug)]
pub struct Pattern {
    matcher: Matcher,
}

#[derive(Clone, Debug)]
enum Matcher {
    /// A text with case.
    Text(Finder<'static>),
    Regex(Regex),
}

impl Pattern {
    /// The text as it is: no character has a special meaning.
    pub fn text(text: &str, case: Case) -> Result<Self, PatternError> {
        if text.is_empty() {
            return Err(PatternError::Empty);
        }
        let matcher = match case {
            Case::Sensitive => Matcher::Text(Finder::new(text.as_bytes()).into_owned()),
            // Without a size limit: any text that is not empty is valid.
            Case::Insensitive => Matcher::Regex(
                RegexBuilder::new(&regex::escape(text))
                    .case_insensitive(true)
                    .size_limit(usize::MAX)
                    .build()
                    .map_err(|error| PatternError::Invalid(one_line(&error.to_string())))?,
            ),
        };
        Ok(Self { matcher })
    }

    /// A regular expression of the crate `regex`, with its default options.
    pub fn regex(pattern: &str, case: Case) -> Result<Self, PatternError> {
        if pattern.is_empty() {
            return Err(PatternError::Empty);
        }
        Ok(Self {
            matcher: Matcher::Regex(build(pattern, case)?),
        })
    }

    /// Whether it matches these bytes, all of them.
    pub fn is_match(&self, text: &[u8]) -> bool {
        match &self.matcher {
            Matcher::Text(finder) => finder.find(text).is_some(),
            Matcher::Regex(regex) => regex.is_match(text),
        }
    }
}

fn build(pattern: &str, case: Case) -> Result<Regex, PatternError> {
    RegexBuilder::new(pattern)
        .case_insensitive(case == Case::Insensitive)
        .build()
        .map_err(|error| PatternError::Invalid(one_line(&error.to_string())))
}

/// The reason in an error message of the crate `regex`, which shows the
/// pattern over several lines, indented, with the reason in a last line
/// `error: ...`. The pattern may hold `error: ` too, so the search starts
/// from the end and does not trim.
fn one_line(message: &str) -> String {
    message
        .lines()
        .rev()
        .find_map(|line| line.strip_prefix("error: "))
        .map(str::to_owned)
        .unwrap_or_else(|| message.split_whitespace().collect::<Vec<_>>().join(" "))
}

/// Why a pattern cannot be used.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PatternError {
    Empty,
    /// With the reason, in one line.
    Invalid(String),
}

impl fmt::Display for PatternError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Empty => f.write_str("the pattern is empty"),
            Self::Invalid(reason) => write!(f, "invalid pattern: {reason}"),
        }
    }
}

impl std::error::Error for PatternError {}
