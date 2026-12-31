//! A search among some lines of a log. Spec M4-1, AC-14 and AC-15. AC-14 for
//! any set is in `search_any.rs`.

mod search_support;

use std::sync::{Arc, Mutex};

use search_support::*;
use skylog_core::filter::Matches;
use skylog_core::search::{Direction, Hit};
use skylog_core::selection::TextPosition;
use skylog_core::source::{LineSource, SyntheticLog};

use Direction::{Backward, Forward};

/// Small chunk sizes, and the default.
const CHUNKS: [Option<usize>; 5] = [Some(1), Some(3), Some(7), Some(16), None];

// AC-14

#[test]
fn ac14_only_hits_in_the_lines_of_the_set_count() {
    let hit = |line, start: u64, wrapped| Hit {
        line,
        columns: start..start + 5,
        wrapped,
    };
    let rows: [(&[u64], u64, TextPosition, Direction, Hit); 5] = [
        (&[0, 3, 5], 6, at(0, 0), Forward, hit(3, 10, false)),
        (&[0, 3, 5], 6, at(4, 0), Forward, hit(3, 10, true)),
        (&[1, 4], 6, at(2, 3), Forward, hit(4, 5, false)),
        (&[1, 4], 6, at(4, 0), Backward, hit(1, 0, false)),
        (&[1], 4, at(2, 0), Forward, hit(1, 0, true)),
    ];
    let dir = temp_dir();
    let pattern = any_case("error").pattern();
    for log in every_log(&dir, &TABLE, &CHUNKS) {
        for (lines, covered, from, direction, expected) in &rows {
            let among = Matches::new(lines.iter().copied(), *covered);
            assert_eq!(
                log.find(&pattern, *from, *direction, Some(&among)).as_ref(),
                Some(expected),
                "among {lines:?} of {covered}, {direction:?} from {from:?} in {}",
                log.name()
            );
        }
    }
}

#[test]
fn ac14_sets_without_a_hit() {
    let dir = temp_dir();
    let sets = [
        Matches::new([0, 2], 6),
        Matches::new([], 6),
        Matches::new([], 0),
    ];
    let places = every_place(&TABLE);
    for log in every_log(&dir, &TABLE, &[Some(7), None]) {
        for among in &sets {
            check_among(&log, any_case("error"), &[], &places, Some(among));
        }
    }
}

#[test]
fn ac14_lines_that_the_log_does_not_have_change_nothing() {
    let dir = temp_dir();
    let among = Matches::new([1, 4, 6, 7, 1_000, u64::MAX - 1], u64::MAX);
    let only_past = Matches::new([6, 7, 1_000], 2_000);
    let places = [at(0, 0), at(2, 3), at(4, 6), at(6, 0), at(7, 1), at(999, 0)];
    let hits = [(1, 0..5), (4, 5..10)];
    for log in every_log(&dir, &TABLE, &CHUNKS) {
        check_among(&log, any_case("error"), &hits, &places, Some(&among));
        check_among(&log, any_case("error"), &[], &places, Some(&only_past));
    }
}

#[test]
fn ac14_lines_around_multiples_of_2_to_the_32() {
    // Sets are kept in blocks of so many lines, and a search looks at
    // stretches of them that begin and end anywhere.
    const BLOCK: u64 = 1 << 32;
    let count = 2 * BLOCK + 1_000;
    let sets: [Vec<u64>; 7] = [
        // The last lines before a border, and the first from it on.
        (BLOCK - 5..BLOCK).collect(),
        (BLOCK..BLOCK + 5).collect(),
        // Both sides of one border.
        vec![BLOCK - 1, BLOCK],
        (BLOCK - 5..BLOCK + 5).collect(),
        // More lines than a search looks at in one go.
        (BLOCK - 100..BLOCK + 100).collect(),
        // Three blocks, with and without lines in the one between.
        vec![3, BLOCK - 1, BLOCK, BLOCK + 7, 2 * BLOCK - 1, 2 * BLOCK],
        vec![3, BLOCK - 1, 2 * BLOCK, 2 * BLOCK + 9],
    ];
    let what = text("request");
    let source = SyntheticLog::new(count);
    let log = Log::lines(SyntheticLog::new(count));
    for lines in sets {
        let among = Matches::new(lines.iter().copied(), count);
        let texts = lines
            .iter()
            .map(|&line| (line, source.line(line).expect("the line is there")));
        let hits = hits_of(texts, what);
        assert_eq!(hits.len(), lines.len(), "one hit in each line");
        let borders = [0, BLOCK, 2 * BLOCK, count].map(|line| at(line, 0));
        let places: Vec<TextPosition> = hits
            .iter()
            .flat_map(|(line, columns)| [at(*line, columns.start), at(*line, columns.end)])
            .chain(borders)
            .collect();
        check_among(&log, what, &hits, &places, Some(&among));
    }
}

// AC-15

/// Notes the lines asked for that are not in `allowed`.
struct Noting {
    source: SyntheticLog,
    allowed: Matches,
    others: Arc<Mutex<Vec<u64>>>,
}

impl LineSource for Noting {
    fn line_count(&self) -> u64 {
        self.source.line_count()
    }

    fn line(&self, index: u64) -> Option<String> {
        if !self.allowed.contains(index) {
            let mut others = self.others.lock().expect("no thread panicked");
            // A search of the endless log may ask for any number of them.
            if others.len() < 10 {
                others.push(index);
            }
        }
        self.source.line(index)
    }
}

/// Searches `source` among `among`, and fails if it was asked for another
/// line.
#[track_caller]
fn check_noted(source: SyntheticLog, among: &Matches, what: What, places: &[TextPosition]) {
    let others = Arc::new(Mutex::new(Vec::new()));
    let noting = Noting {
        source,
        allowed: among.clone(),
        others: Arc::clone(&others),
    };
    let lines = (0..among.len())
        .map(|n| among.nth(n).expect("nth below len"))
        .filter_map(|line| Some((line, source.line(line)?)));
    let hits = hits_of(lines, what);
    check_among(&Log::lines(noting), what, &hits, places, Some(among));
    let others = others.lock().expect("no thread panicked");
    assert!(
        others.is_empty(),
        "asked for {others:?}, which are not in the set"
    );
}

#[test]
fn ac15_no_other_line_is_asked_for() {
    let source = SyntheticLog::new(2_000);
    let sets = [
        Matches::new((0..2_000).step_by(7), 2_000),
        Matches::new((500..520).chain([1_999]), 2_000),
        Matches::new([3], 10),
        Matches::new([], 2_000),
    ];
    let places = [
        at(0, 0),
        at(500, 0),
        at(505, 30),
        at(1_000, 7),
        at(1_999, u64::MAX),
        at(2_000, 0),
    ];
    for among in &sets {
        for what in [text("INFO"), text("no such text")] {
            check_noted(source, among, what, &places);
        }
    }
}

#[test]
fn ac15_100_lines_spread_over_the_endless_log() {
    let source = SyntheticLog::new(u64::MAX);
    let step = u64::MAX / 100;
    let among = Matches::new((0..100).map(|n| n * step + 17), u64::MAX);
    assert_eq!(among.len(), 100);
    let places = [
        at(0, 0),
        at(17, 3),
        at(50 * step, 0),
        at(u64::MAX - 1, u64::MAX),
        at(u64::MAX, 0),
    ];
    for what in [text("no such text"), text("INFO")] {
        check_noted(source, &among, what, &places);
    }
}
