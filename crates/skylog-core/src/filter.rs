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
use std::ops::Range;

use memchr::memmem::Finder;
use regex::bytes::{Regex, RegexBuilder};

pub use filtered::Filtered;
pub use matches::{Matches, Role, combine, combine_after};
pub use scan::{Scan, ScanError};

/// Bytes of a line that a scan looks at.
pub const LINE_LIMIT: usize = 4 * 1024 * 1024;

/// How many columns before and after the asked ones `LineSource::matched`
/// looks at.
pub const MATCH_MARGIN: u64 = 1000;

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

    /// Where it matches in these bytes: from left to right, none
    /// overlapping and none empty. A text is looked for again after the end
    /// of each match.
    pub fn find(&self, text: &[u8]) -> Vec<Range<usize>> {
        self.find_in(text, 0..text.len())
    }

    /// The matches that lie in `span` of `text`, looked for from its start.
    /// `^`, `$`, `\b` and the like see the bytes around it, but a match never
    /// goes past its end.
    pub(crate) fn find_in(&self, text: &[u8], span: Range<usize>) -> Vec<Range<usize>> {
        let mut found = Vec::new();
        match &self.matcher {
            Matcher::Text(finder) => {
                let mut at = span.start;
                while let Some(start) = finder.find(&text[at..span.end]) {
                    let start = at + start;
                    let end = start + finder.needle().len();
                    found.push(start..end);
                    at = end;
                }
            }
            Matcher::Regex(regex) if span == (0..text.len()) => {
                found.extend(
                    regex
                        .find_iter(text)
                        .map(|found| found.range())
                        .filter(|range| !range.is_empty()),
                );
            }
            Matcher::Regex(regex) => {
                // The character after the span is there for what looks at
                // it, and a match that goes into it is looked for again
                // without it.
                let around = &text[..text.len().min(span.end + 4)];
                let within = &text[..span.end];
                let mut at = span.start;
                while at < span.end {
                    let Some(next) = regex.find_at(around, at) else {
                        break;
                    };
                    if next.start() >= span.end {
                        break;
                    }
                    let range = if next.end() <= span.end {
                        next.range()
                    } else {
                        match regex.find_at(within, at) {
                            Some(next) => next.range(),
                            None => break,
                        }
                    };
                    if range.is_empty() {
                        at = range.end + 1;
                    } else {
                        at = range.end;
                        found.push(range);
                    }
                }
            }
        }
        found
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
