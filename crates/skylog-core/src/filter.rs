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
use std::ops::{ControlFlow, Range};

use memchr::memmem::Finder;
use regex::bytes::{Regex, RegexBuilder};
use regex_automata::{Input, meta, util::syntax};

pub use filtered::Filtered;
pub use matches::{Matches, Role, combine, combine_after};
pub(crate) use matches::{first_from, last_to};
pub(crate) use scan::{JOB_TIME, LINES_PER_JOB, lock, without_return};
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

// `Finder` is large on x86_64 only. There are few patterns, so the size does
// not matter, and a scan asks the finder once per line: no `Box` on that way.
#[allow(clippy::large_enum_variant)]
#[derive(Clone, Debug)]
enum Matcher {
    /// A text with case.
    Text(Finder<'static>),
    Regex {
        regex: Regex,
        /// The same regex, for searches bounded to a span of a line.
        bounded: meta::Regex,
    },
}

impl Pattern {
    /// What a chip with `text` looks for, with its toggles `Regex` and `Match
    /// case`.
    pub fn new(text: &str, regex: bool, match_case: bool) -> Result<Self, PatternError> {
        let case = if match_case {
            Case::Sensitive
        } else {
            Case::Insensitive
        };
        if regex {
            Self::regex(text, case)
        } else {
            Self::text(text, case)
        }
    }

    /// The text as it is: no character has a special meaning.
    pub fn text(text: &str, case: Case) -> Result<Self, PatternError> {
        if text.is_empty() {
            return Err(PatternError::Empty);
        }
        let matcher = match case {
            Case::Sensitive => Matcher::Text(Finder::new(text.as_bytes()).into_owned()),
            // Without a size limit: any text that is not empty is valid.
            Case::Insensitive => regex_matcher(&regex::escape(text), case, None)?,
        };
        Ok(Self { matcher })
    }

    /// A regular expression of the crate `regex`, with its default options.
    pub fn regex(pattern: &str, case: Case) -> Result<Self, PatternError> {
        if pattern.is_empty() {
            return Err(PatternError::Empty);
        }
        Ok(Self {
            matcher: regex_matcher(pattern, case, Some(SIZE_LIMIT))?,
        })
    }

    /// Whether it matches these bytes, all of them.
    pub fn is_match(&self, text: &[u8]) -> bool {
        match &self.matcher {
            Matcher::Text(finder) => finder.find(text).is_some(),
            Matcher::Regex { regex, .. } => regex.is_match(text),
        }
    }

    /// Whether it matches in `span` of `text`, also where a match is empty.
    /// `^`, `$`, `\b` and the like see the bytes around it.
    pub(crate) fn is_match_in(&self, text: &[u8], span: Range<usize>) -> bool {
        match &self.matcher {
            Matcher::Regex { bounded, .. } if span != (0..text.len()) => {
                bounded.is_match(Input::new(text).span(span))
            }
            _ => self.is_match(&text[span]),
        }
    }

    /// Where it matches in these bytes: from left to right, none
    /// overlapping and none empty. A text is looked for again after the end
    /// of each match.
    pub fn find(&self, text: &[u8]) -> Vec<Range<usize>> {
        self.find_in(text, 0..text.len())
    }

    /// The matches that lie in `span` of `text`, looked for from its start
    /// to its end. `^`, `$`, `\b` and the like see the bytes around it.
    pub(crate) fn find_in(&self, text: &[u8], span: Range<usize>) -> Vec<Range<usize>> {
        let mut found = Vec::new();
        let _ = self.find_each(text, span, |range| {
            if !range.is_empty() {
                found.push(range);
            }
            ControlFlow::Continue(())
        });
        found
    }

    /// Calls `visit` with each match that `find_in` gives, and with the empty
    /// ones that it leaves out, until it breaks. So `visit` is called between
    /// any two looks at the text, each of which may take long.
    pub(crate) fn find_each(
        &self,
        text: &[u8],
        span: Range<usize>,
        visit: impl FnMut(Range<usize>) -> ControlFlow<()>,
    ) -> ControlFlow<()> {
        match &self.matcher {
            Matcher::Text(finder) => {
                let mut visit = visit;
                let mut at = span.start;
                while let Some(start) = finder.find(&text[at..span.end]) {
                    let start = at + start;
                    let end = start + finder.needle().len();
                    visit(start..end)?;
                    at = end;
                }
                ControlFlow::Continue(())
            }
            Matcher::Regex { regex, .. } if span == (0..text.len()) => regex
                .find_iter(text)
                .map(|found| found.range())
                .try_for_each(visit),
            Matcher::Regex { bounded, .. } => bounded
                .find_iter(Input::new(text).span(span))
                .map(|found| found.range())
                .try_for_each(visit),
        }
    }
}

/// A regular expression that matches just `text`. It has `\t` for each tab, so
/// that a field that holds no tab can hold it.
pub fn escape(text: &str) -> String {
    regex::escape(text).replace('\t', r"\t")
}

/// The size limit of `regex` by default.
const SIZE_LIMIT: usize = 10 * (1 << 20);

/// A regex, built twice: by `regex`, and by its engine with the same options,
/// which can search in a span and still look around it.
fn regex_matcher(
    pattern: &str,
    case: Case,
    size_limit: Option<usize>,
) -> Result<Matcher, PatternError> {
    let insensitive = case == Case::Insensitive;
    let regex = RegexBuilder::new(pattern)
        .case_insensitive(insensitive)
        .size_limit(size_limit.unwrap_or(usize::MAX))
        .build()
        .map_err(|error| PatternError::Invalid(one_line(&error.to_string())))?;
    // As `regex::bytes::Regex` builds it.
    let bounded = meta::Builder::new()
        .configure(
            meta::Config::new()
                .utf8_empty(false)
                .nfa_size_limit(size_limit),
        )
        .syntax(
            syntax::Config::new()
                .utf8(false)
                .case_insensitive(insensitive),
        )
        .build(pattern)
        .map_err(|error| PatternError::Invalid(one_line(&error.to_string())))?;
    Ok(Matcher::Regex { regex, bounded })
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
