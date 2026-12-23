//! A search among a set of several parts, as `combine_after` leaves it, over
//! long lines whose end is not in the index, and a failure that proptest
//! found. Spec M4-1, AC-3, AC-11 and AC-14.

mod search_support;

use search_support::*;
use skylog_core::filter::{LINE_LIMIT, Matches, Role, combine, combine_after};
use skylog_core::search::Direction;
use skylog_core::source::SyntheticLog;

#[test]
fn ac14_a_set_of_several_parts() {
    const COUNT: u64 = 2_000;
    let source = SyntheticLog::new(COUNT);
    let lines: Vec<u64> = (0..COUNT)
        .filter(|line| line % 7 == 0 || (900..950).contains(line))
        .collect();
    let covered = |scanned| Matches::new(lines.iter().copied(), scanned);
    let mut among = combine(&[(Role::Include, &covered(100))], COUNT);
    for scanned in [101, 700, 905, 1_500, COUNT] {
        among = combine_after(&[(Role::Include, &covered(scanned))], COUNT, &among);
    }
    assert_eq!(among, covered(COUNT));

    let text_of = |line| skylog_core::source::LineSource::line(&source, line).expect("it exists");
    let all: Vec<String> = (0..COUNT).map(text_of).collect();
    let dir = temp_dir();
    let logs = every_log(&dir, &all, &[Some(1_000), None]);
    let what = text("ERROR");
    let hits = hits_of(lines.iter().map(|&line| (line, text_of(line))), what);
    let places = [
        0, 99, 100, 101, 699, 700, 904, 949, 1_499, 1_500, 1_999, 2_000,
    ]
    .map(|line| at(line, 20));
    for log in &logs {
        check_among(log, what, &hits, &places, Some(&among));
        check_among(log, text("no such text"), &[], &places, Some(&among));
    }
}

#[test]
fn ac11_a_long_line_whose_end_is_not_in_the_index() {
    let long = format!("needle{}", "a".repeat(LINE_LIMIT + 1_000_000));
    let lines = ["short", "needle", &long, "after", "a needle", "last"];
    let hits = [(1, 0..6), (2, 0..6), (4, 2..8)];
    let places = [at(0, 0), at(2, 3), at(3, 0), at(4, 1), at(4, 8), at(6, 0)];
    let dir = temp_dir();
    // One chunk holds the whole file: no line in it is known but the first
    // ones.
    for log in every_log(&dir, &lines, &[Some(64 * 1024 * 1024), None]) {
        check(&log, text("needle"), &hits, &places);
    }
}

#[test]
fn ac11_a_character_that_goes_on_past_the_limit_has_all_its_columns() {
    let lead = LINE_LIMIT as u64 - 1;
    let line = format!("{}日b", "a".repeat(LINE_LIMIT - 1));
    let dir = temp_dir();
    let path = write_file(&dir, "a.log", &joined(&["x", &line, "y"]));
    for chunk_size in [Some(64 * 1024), None] {
        let log = Log::File(open(&path, chunk_size));
        let hit = log
            .find(
                &regex(r"(?-u)\xE6").pattern(),
                at(0, 0),
                Direction::Forward,
                None,
            )
            .expect("the first byte of the character is before the limit");
        assert_eq!((hit.line, hit.columns), (1, lead..lead + 2));
    }
}

#[test]
fn ac3_a_match_without_columns_does_not_hide_the_only_hit() {
    // Both directions: the zero-width match is looked at after the line of
    // the place, in the same piece.
    let lines = ["\u{FEFF}", "a", "\u{FEFF}"];
    let what = regex("a|\u{FEFF}");
    let dir = temp_dir();
    let path = write_file(&dir, "a.log", &joined(&["", lines[0], lines[1], lines[2]]));
    let log = Log::File(open(&path, None));
    check(
        &log,
        what,
        &[(2, 0..1)],
        &[at(2, 0), at(2, 1), at(2, u64::MAX)],
    );
    let log = Log::lines(Lines::new(&lines));
    check(&log, what, &[(1, 0..1)], &every_place(&lines));
}
