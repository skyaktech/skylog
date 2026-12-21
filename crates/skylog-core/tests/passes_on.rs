//! What `Filtered` and an `Rc` pass on to the source behind them. Spec 23-3,
//! AC-1 to AC-3.
//!
//! The source here has every method of `LineSource` for itself. It gives
//! answers that no default would give, and writes down each call.

use std::cell::RefCell;
use std::ops::Range;
use std::rc::Rc;

use skylog_core::filter::{Case, Filtered, Matches, Pattern};
use skylog_core::source::{Character, LinePart, LineSource};

/// The texts of the patterns, each found in no other.
const NAMES: [&str; 8] = ["p0", "p1", "p2", "p3", "p4", "p5", "p6", "p7"];
/// Lines of the source.
const LINES: u64 = 100;

/// A call of a method, with what it was asked for. Patterns are told by
/// their names.
#[derive(Clone, Debug, PartialEq)]
enum Call {
    LineCount,
    Line(u64),
    Part(u64, Range<u64>),
    Characters(u64, Range<u64>),
    Matched(u64, String, Range<u64>),
    MatchedEach(u64, Vec<String>, Range<u64>),
    Number(u64),
    NumberCount,
}

type Calls = Rc<RefCell<Vec<Call>>>;

/// A counting source.
struct Counting {
    calls: Calls,
}

impl Counting {
    fn new() -> (Self, Calls) {
        let calls = Calls::default();
        let source = Self {
            calls: calls.clone(),
        };
        (source, calls)
    }

    fn call(&self, call: Call) {
        self.calls.borrow_mut().push(call);
    }
}

/// The calls since the last time.
fn take(calls: &Calls) -> Vec<Call> {
    calls.take()
}

fn patterns() -> Vec<Pattern> {
    NAMES
        .iter()
        .map(|name| Pattern::text(name, Case::Sensitive).expect("a text is a pattern"))
        .collect()
}

/// The name of one of `patterns`.
fn name(pattern: &Pattern) -> String {
    let found: Vec<&str> = NAMES
        .into_iter()
        .filter(|name| pattern.is_match(name.as_bytes()))
        .collect();
    assert_eq!(found.len(), 1, "not one of the patterns: {found:?}");
    found[0].to_owned()
}

fn names(patterns: &[&Pattern]) -> Vec<String> {
    patterns.iter().map(|pattern| name(pattern)).collect()
}

fn line_of(index: u64) -> Option<String> {
    (index < LINES).then(|| format!("line {index}"))
}

fn part_of(index: u64, columns: &Range<u64>) -> Option<LinePart> {
    (index < LINES).then(|| LinePart {
        column: columns.start + 1,
        text: format!("part {index}"),
        line_columns: 5_000 + index,
    })
}

fn characters_of(index: u64, columns: &Range<u64>) -> Option<Vec<Character>> {
    (index < LINES).then(|| {
        vec![Character {
            char: 'c',
            column: columns.end + index,
            width: 7,
        }]
    })
}

/// Not the columns that `matched_each` gives for the pattern.
fn matched_of(index: u64, columns: &Range<u64>) -> Option<Vec<Range<u64>>> {
    (index < LINES).then(|| {
        let start = 10_000 + index;
        std::iter::once(start..start + columns.end).collect()
    })
}

/// Columns that tell the line, the place of the pattern and the range.
fn matched_each_of(
    index: u64,
    patterns: usize,
    columns: &Range<u64>,
) -> Option<Vec<Vec<Range<u64>>>> {
    (index < LINES).then(|| {
        (0..patterns as u64)
            .map(|place| {
                let start = 1_000 * index + 10 * place + columns.start;
                vec![start..start + 1, start + 2..start + 2 + columns.end]
            })
            .collect()
    })
}

fn number_of(index: u64) -> u64 {
    3 * index + 11
}

const NUMBER_COUNT: u64 = 777;

impl LineSource for Counting {
    fn line_count(&self) -> u64 {
        self.call(Call::LineCount);
        LINES
    }

    fn line(&self, index: u64) -> Option<String> {
        self.call(Call::Line(index));
        line_of(index)
    }

    fn part(&self, index: u64, columns: Range<u64>) -> Option<LinePart> {
        self.call(Call::Part(index, columns.clone()));
        part_of(index, &columns)
    }

    fn characters(&self, index: u64, columns: Range<u64>) -> Option<Vec<Character>> {
        self.call(Call::Characters(index, columns.clone()));
        characters_of(index, &columns)
    }

    fn matched(
        &self,
        index: u64,
        pattern: &Pattern,
        columns: Range<u64>,
    ) -> Option<Vec<Range<u64>>> {
        self.call(Call::Matched(index, name(pattern), columns.clone()));
        matched_of(index, &columns)
    }

    fn matched_each(
        &self,
        index: u64,
        patterns: &[&Pattern],
        columns: Range<u64>,
    ) -> Option<Vec<Vec<Range<u64>>>> {
        self.call(Call::MatchedEach(index, names(patterns), columns.clone()));
        matched_each_of(index, patterns.len(), &columns)
    }

    fn number(&self, index: u64) -> u64 {
        self.call(Call::Number(index));
        number_of(index)
    }

    fn number_count(&self) -> u64 {
        self.call(Call::NumberCount);
        NUMBER_COUNT
    }
}

/// The lines that pass: line `n` of them is not line `n` of the source.
const PASSING: [u64; 4] = [3, 17, 18, 99];

fn passing() -> Matches {
    Matches::new(PASSING, LINES)
}

// AC-1

#[test]
fn ac1_filtered_asks_its_source_once_for_the_line_that_passes() {
    let patterns = patterns();
    // Not in their order, and one twice.
    let asked = [&patterns[2], &patterns[0], &patterns[5], &patterns[0]];
    let (source, calls) = Counting::new();
    let filtered = Filtered::new(source, passing());
    for (index, line) in (0..).zip(PASSING) {
        for columns in [0..80, 40..41, 7..7] {
            take(&calls);
            let found = filtered.matched_each(index, &asked, columns.clone());
            assert_eq!(
                take(&calls),
                [Call::MatchedEach(line, names(&asked), columns.clone())],
                "the calls for line {index}, {columns:?}"
            );
            assert_eq!(
                found,
                matched_each_of(line, asked.len(), &columns),
                "what it gave for line {index}, {columns:?}"
            );
        }
    }
}

#[test]
fn ac1_filtered_asks_nothing_past_its_last_line() {
    let patterns = patterns();
    let asked: Vec<&Pattern> = patterns.iter().collect();
    let (source, calls) = Counting::new();
    let filtered = Filtered::new(source, passing());
    take(&calls);
    for index in [4, 5, 99, u64::MAX] {
        assert_eq!(filtered.matched_each(index, &asked, 0..80), None);
        assert_eq!(take(&calls), [], "the calls for line {index}");
    }
}

#[test]
fn ac1_filtered_gives_nothing_if_its_source_gives_nothing() {
    let patterns = patterns();
    let (source, calls) = Counting::new();
    // A match that the source does not have.
    let filtered = Filtered::new(source, Matches::new([3, 150], 200));
    take(&calls);
    assert_eq!(filtered.matched_each(1, &[&patterns[1]], 0..80), None);
    let call = Call::MatchedEach(150, vec!["p1".to_owned()], 0..80);
    assert_eq!(take(&calls), [call]);
}

// AC-2

/// Asks `source` through its own `LineSource`, not through what it points
/// to.
fn assert_passes_each_method_on<S: LineSource>(source: S, calls: &Calls) {
    let patterns = patterns();
    let asked: Vec<&Pattern> = patterns.iter().rev().collect();
    take(calls);

    assert_eq!(source.line_count(), LINES);
    assert_eq!(take(calls), [Call::LineCount]);

    assert_eq!(source.number_count(), NUMBER_COUNT);
    assert_eq!(take(calls), [Call::NumberCount]);

    // A line it has, and one it does not have.
    for index in [42, LINES] {
        let columns = 5..60;

        assert_eq!(source.line(index), line_of(index));
        assert_eq!(take(calls), [Call::Line(index)]);

        assert_eq!(
            source.part(index, columns.clone()),
            part_of(index, &columns)
        );
        assert_eq!(take(calls), [Call::Part(index, columns.clone())]);

        assert_eq!(
            source.characters(index, columns.clone()),
            characters_of(index, &columns)
        );
        assert_eq!(take(calls), [Call::Characters(index, columns.clone())]);

        assert_eq!(
            source.matched(index, &patterns[6], columns.clone()),
            matched_of(index, &columns)
        );
        let call = Call::Matched(index, "p6".to_owned(), columns.clone());
        assert_eq!(take(calls), [call]);

        assert_eq!(
            source.matched_each(index, &asked, columns.clone()),
            matched_each_of(index, asked.len(), &columns)
        );
        let call = Call::MatchedEach(index, names(&asked), columns.clone());
        assert_eq!(take(calls), [call]);

        assert_eq!(source.number(index), number_of(index));
        assert_eq!(take(calls), [Call::Number(index)]);
    }
}

#[test]
fn ac2_an_rc_passes_each_method_on() {
    let (source, calls) = Counting::new();
    assert_passes_each_method_on::<Rc<Counting>>(Rc::new(source), &calls);
}

#[test]
fn ac2_an_rc_of_any_source_passes_each_method_on() {
    let (source, calls) = Counting::new();
    assert_passes_each_method_on::<Rc<dyn LineSource>>(Rc::new(source), &calls);
}

// AC-3

#[test]
fn ac3_filtered_over_an_rc_asks_the_source_once_for_eight_patterns() {
    let patterns = patterns();
    let asked: Vec<&Pattern> = patterns.iter().collect();
    let (source, calls) = Counting::new();
    let source: Rc<dyn LineSource> = Rc::new(source);
    // As the app shows the lines that pass.
    let filtered: Rc<dyn LineSource> = Rc::new(Filtered::new(source, passing()));
    take(&calls);
    let found = filtered.matched_each(1, &asked, 0..200);
    let made = take(&calls);
    let count = |is: fn(&Call) -> bool| made.iter().filter(|call| is(call)).count();
    assert_eq!(count(|call| matches!(call, Call::Line(_))), 0, "line");
    assert_eq!(
        count(|call| matches!(call, Call::Matched(..))),
        0,
        "matched"
    );
    assert_eq!(
        count(|call| matches!(call, Call::MatchedEach(..))),
        1,
        "matched_each"
    );
    assert_eq!(made, [Call::MatchedEach(17, names(&asked), 0..200)]);
    assert_eq!(found, matched_each_of(17, 8, &(0..200)));
}
