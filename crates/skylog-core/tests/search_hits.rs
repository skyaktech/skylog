//! Which hit a search finds, its columns, and long lines. Spec M4-1, AC-1 to
//! AC-7 and AC-9 to AC-13.

mod search_support;

use std::fs::File;
use std::io::{Seek, SeekFrom, Write};
use std::ops::Range;

use search_support::*;
use skylog_core::filter::LINE_LIMIT;
use skylog_core::search::{Direction, Hit};
use skylog_core::source::{LineSource, SyntheticLog};

use Direction::{Backward, Forward};

/// Small chunk sizes, and the default.
const CHUNKS: [Option<usize>; 5] = [Some(1), Some(3), Some(7), Some(16), None];

const MAX: u64 = u64::MAX;

fn hit(line: u64, start: u64, end: u64, wrapped: bool) -> Option<Hit> {
    Some(Hit {
        line,
        columns: start..end,
        wrapped,
    })
}

/// Places, as line and column, and the hit found from each of them.
type Row<'a> = (&'a [(u64, u64)], Option<Hit>);

#[track_caller]
fn check_rows(lines: &[&str], what: What, direction: Direction, rows: &[Row]) {
    let dir = temp_dir();
    let pattern = what.pattern();
    for log in every_log(&dir, lines, &CHUNKS) {
        for (places, expected) in rows {
            for &(line, column) in *places {
                assert_eq!(
                    log.find(&pattern, at(line, column), direction, None),
                    *expected,
                    "{what:?}, {direction:?} from {line}:{column} in {}",
                    log.name()
                );
            }
        }
    }
}

#[test]
fn the_naive_search_follows_the_tables() {
    let hits = hits_of_lines(&TABLE, any_case("error"));
    assert_eq!(hits, [(1, 0..5), (3, 10..15), (4, 5..10)]);
    assert_eq!(rule(&hits, at(4, 6), Forward), hit(1, 0, 5, true));
    assert_eq!(rule(&hits, at(4, 5), Forward), hit(4, 5, 10, false));
    assert_eq!(rule(&hits, at(4, 9), Backward), hit(3, 10, 15, false));
    assert_eq!(rule(&hits, at(1, 4), Backward), hit(4, 5, 10, true));
    assert_eq!(hits_of_lines(&TABLE, text("slow")), [(3, 5..9)]);
    assert_eq!(hits_of_lines(&TABLE, regex("^$|z*")), []);
    assert_eq!(
        hits_of_lines(&["aaaaa"], text("aa")),
        [(0, 0..2), (0, 2..4)]
    );
    assert_eq!(hits_of_lines(&["a\tb"], text("\t")), [(0, 1..8)]);
    assert_eq!(hits_of_lines(&["a\u{200B}b"], text("\u{200B}")), []);
    assert_eq!(
        hits_of_file(b"x\n\xFFb\r\n", regex(r"(?-u)\xFF")),
        [(1, 0..1)]
    );
    assert_eq!(
        hits_of_lines(&["日"], regex(r"(?-u)[\x80-\xBF]")),
        [(0, 0..2)]
    );
}

// AC-1

#[test]
fn ac1_forward_finds_the_first_hit_at_or_after_the_place() {
    check_rows(
        &TABLE,
        any_case("error"),
        Forward,
        &[
            (&[(0, 0), (1, 0)], hit(1, 0, 5, false)),
            (&[(1, 1), (1, 5), (2, 0)], hit(3, 10, 15, false)),
            (&[(4, 5)], hit(4, 5, 10, false)),
            (&[(4, 6), (4, 10), (5, 0)], hit(1, 0, 5, true)),
        ],
    );
}

// AC-2

#[test]
fn ac2_backward_finds_the_last_hit_that_ends_at_or_before_the_place() {
    check_rows(
        &TABLE,
        any_case("error"),
        Backward,
        &[
            (&[(5, 0), (4, 10)], hit(4, 5, 10, false)),
            (&[(4, 9), (4, 5), (3, 15)], hit(3, 10, 15, false)),
            (&[(3, 12), (1, 5)], hit(1, 0, 5, false)),
            (&[(1, 4), (0, 0)], hit(4, 5, 10, true)),
        ],
    );
}

// AC-3

#[test]
fn ac3_the_only_hit_from_the_places_named() {
    let (near, over) = (hit(3, 5, 9, false), hit(3, 5, 9, true));
    check_rows(
        &TABLE,
        text("slow"),
        Forward,
        &[(&[(3, 6), (3, 9)], over.clone()), (&[(3, 5)], near.clone())],
    );
    check_rows(
        &TABLE,
        text("slow"),
        Backward,
        &[(&[(3, 8), (3, 5)], over), (&[(3, 9)], near)],
    );
}

#[test]
fn ac3_the_only_hit_from_every_place() {
    let dir = temp_dir();
    for log in every_log(&dir, &TABLE, &[Some(7), None]) {
        check(&log, text("slow"), &[(3, 5..9)], &every_place(&TABLE));
    }
}

// AC-4

#[test]
fn ac4_places_past_the_end_of_a_line_and_of_the_log() {
    check_rows(
        &TABLE,
        any_case("error"),
        Forward,
        &[
            (&[(3, MAX)], hit(4, 5, 10, false)),
            (&[(6, 0), (MAX, MAX)], hit(1, 0, 5, true)),
        ],
    );
    check_rows(
        &TABLE,
        any_case("error"),
        Backward,
        &[
            (&[(3, MAX)], hit(3, 10, 15, false)),
            (&[(6, 0), (MAX, MAX)], hit(4, 5, 10, false)),
        ],
    );
}

// AC-5

#[test]
fn ac5_a_log_without_a_hit() {
    let dir = temp_dir();
    let places = [at(0, 0), at(2, 3), at(5, MAX), at(6, 0), at(9, 9)];
    for log in every_log(&dir, &TABLE, &CHUNKS) {
        for what in [text("no such text"), regex("^$"), regex("z*")] {
            check(&log, what, &[], &places);
        }
    }
}

#[test]
fn ac5_patterns_that_match_only_empty_places_in_empty_lines() {
    let dir = temp_dir();
    let lines = ["", "a", ""];
    for log in every_log(&dir, &lines, &CHUNKS) {
        for what in [regex("^$"), regex("z*")] {
            check(&log, what, &[], &every_place(&lines));
        }
    }
}

#[test]
fn ac5_a_log_without_lines() {
    let dir = temp_dir();
    let path = write_file(&dir, "empty.log", b"");
    let logs = [
        Log::File(open(&path, None)),
        Log::File(open(&path, Some(1))),
        Log::lines(SyntheticLog::new(0)),
    ];
    let places = [at(0, 0), at(0, 5), at(1, 0), at(MAX, MAX)];
    for log in logs {
        for what in [text("a"), regex("^$"), regex("a*")] {
            check(&log, what, &[], &places);
        }
    }
}

// AC-6

#[test]
fn ac6_several_hits_in_one_line() {
    let patterns = [
        text("aa"),
        any_case("aa"),
        any_case("AA"),
        regex("aa"),
        regex("a{2}"),
    ];
    for what in patterns {
        check_rows(
            &["aaaaa"],
            what,
            Forward,
            &[
                (&[(0, 0)], hit(0, 0, 2, false)),
                (&[(0, 1), (0, 2)], hit(0, 2, 4, false)),
            ],
        );
        check_rows(
            &["aaaaa"],
            what,
            Backward,
            &[
                (&[(0, 4)], hit(0, 2, 4, false)),
                (&[(0, 3), (0, 2)], hit(0, 0, 2, false)),
            ],
        );
    }
}

// AC-7

/// Goes from hit to hit through the whole log and over its end once.
#[track_caller]
fn check_walk(log: &Log, what: What, hits: &[Found], line_count: u64) {
    let pattern = what.pattern();
    for direction in BOTH {
        let mut expected: Vec<Hit> = hits
            .iter()
            .map(|(line, columns)| Hit {
                line: *line,
                columns: columns.clone(),
                wrapped: false,
            })
            .collect();
        let mut from = at(0, 0);
        if direction == Backward {
            expected.reverse();
            from = at(line_count, 0);
        }
        expected.push(Hit {
            wrapped: true,
            ..expected[0].clone()
        });
        for (step, expected) in expected.into_iter().enumerate() {
            let found = log.find(&pattern, from, direction, None);
            assert_eq!(
                found.as_ref(),
                Some(&expected),
                "step {step} {direction:?}, from {from:?} in {}",
                log.name()
            );
            from = match direction {
                Forward => at(expected.line, expected.columns.end),
                Backward => at(expected.line, expected.columns.start),
            };
        }
    }
}

#[test]
fn ac7_from_hit_to_hit_through_the_table() {
    let dir = temp_dir();
    let hits = [(1, 0..5), (3, 10..15), (4, 5..10)];
    for log in every_log(&dir, &TABLE, &CHUNKS) {
        check_walk(&log, any_case("error"), &hits, 6);
    }
}

#[test]
fn ac7_from_hit_to_hit_through_1000_lines() {
    let bytes = content(1_000);
    let what = text("ERROR");
    let hits = hits_of_file(&bytes, what);
    let mut per_line = [0; 1_000];
    for (line, _) in &hits {
        per_line[*line as usize] += 1;
    }
    for count in 0..=3 {
        assert!(
            per_line.iter().filter(|&&n| n == count).count() > 100,
            "too few lines with {count} hits"
        );
    }

    let dir = temp_dir();
    let path = write_file(&dir, "a.log", &bytes);
    let lines: Vec<String> = split_lines(&bytes)
        .into_iter()
        .map(|line| String::from_utf8(line.to_vec()).expect("the content is UTF-8"))
        .collect();
    let logs = [
        Log::File(open(&path, Some(64))),
        Log::File(open(&path, None)),
        Log::lines(Lines(lines)),
    ];
    for log in logs {
        check_walk(&log, what, &hits, 1_000);
    }
}

// AC-9

/// Checks a file, from every place in it, against hits written out.
#[track_caller]
fn check_file(bytes: &[u8], what: What, hits: &[Found]) {
    let dir = temp_dir();
    let path = write_file(&dir, "a.log", bytes);
    let places = every_place(&split_lines(bytes));
    for chunk_size in CHUNKS {
        check(&Log::File(open(&path, chunk_size)), what, hits, &places);
    }
}

/// Like `check_file` for a file of one line, and the same through
/// `Search::lines`.
#[track_caller]
fn check_line(line: &str, what: What, hits: &[Found]) {
    check_file(&joined(&[line]), what, hits);
    let log = Log::lines(Lines::new(&[line]));
    check(&log, what, hits, &every_place(&[line]));
}

#[test]
fn ac9_a_tab_takes_all_its_columns() {
    check_line("a\tb", text("b"), &[(0, 8..9)]);
    check_line("a\tb", text("\t"), &[(0, 1..8)]);
}

#[test]
fn ac9_characters_two_columns_wide() {
    check_line("日本x", text("本"), &[(0, 2..4)]);
    check_line("日本x", text("x"), &[(0, 4..5)]);
}

#[test]
fn ac9_bytes_that_are_not_utf8() {
    check_file(b"\xFFb\n", text("b"), &[(0, 1..2)]);
    check_file(b"\xFFb\n", regex(r"(?-u)\xFF"), &[(0, 0..1)]);
}

#[test]
fn ac9_a_match_without_columns_is_no_hit() {
    check_line("a\u{200B}b", text("\u{200B}"), &[]);
    check_line("a\u{200B}b", text("b"), &[(0, 1..2)]);
}

#[test]
fn ac9_matches_with_a_column_in_common_are_one_hit() {
    let one_byte = regex(r"(?-u)[\x80-\xBF]");
    check_line("日", one_byte, &[(0, 0..2)]);
    // Two characters: their hits touch, and stay two.
    check_line("日本", one_byte, &[(0, 0..2), (0, 2..4)]);
    // 日 is E6 97 A5: each match has a part of it and one character more.
    check_line("a日b", regex(r"(?-u)a\xE6|\x97\xA5b"), &[(0, 0..4)]);
}

// AC-10

#[test]
fn ac10_three_hits_far_apart_in_a_long_line() {
    let mut line = "x".repeat(3_000_000);
    let starts: [u64; 3] = [10, 1_500_000, 2_999_994];
    for start in starts.map(|start| start as usize) {
        line.replace_range(start..start + 6, "needle");
    }
    assert_eq!(line.len(), 3_000_000);
    let hits = starts.map(|start| (1, start..start + 6));
    // From other lines, from the ends of the line, on both edges of each hit
    // and inside it, and between the hits.
    let mut places = vec![at(0, 0), at(2, 0), at(3, 0), at(1, 0), at(1, MAX)];
    for start in starts {
        places.extend([start, start + 3, start + 6].map(|column| at(1, column)));
    }
    places.extend([at(1, 700_000), at(1, 2_000_000)]);
    let dir = temp_dir();
    for log in every_log(&dir, &["before", &line, "after"], &[Some(4_096), None]) {
        check(&log, text("needle"), &hits, &places);
    }
}

#[test]
fn ac10_one_hit_as_long_as_its_line() {
    let line = "0123456789".repeat(10_000);
    let places = [
        at(0, 0),
        at(0, 1),
        at(0, 50_000),
        at(0, 99_999),
        at(0, 100_000),
        at(0, MAX),
        at(1, 0),
    ];
    let dir = temp_dir();
    for log in every_log(&dir, &[&line], &[Some(64), Some(4_096), None]) {
        check(&log, regex(r"^\d+"), &[(0, 0..100_000)], &places);
    }
}

// AC-11

const LIMIT: u64 = LINE_LIMIT as u64;

/// Checks a long line alone, as the first of two lines, and after short
/// ones. `found` is where its hit is, if it has one. Of the lines around it,
/// only the last has one: `end`, after `end `.
fn check_long_line(line: &str, what: What, found: Option<Range<u64>>, end: &str) {
    let last = format!("end {end}");
    let cases: [(u64, Vec<&str>); 3] = [
        (0, vec![line]),
        (0, vec![line, &last]),
        (3, vec!["short", "lines", "before", line, &last]),
    ];
    for (index, lines) in cases {
        let mut hits: Vec<Found> = Vec::new();
        if let Some(columns) = &found {
            hits.push((index, columns.clone()));
        }
        if lines.len() > 1 {
            hits.push((index + 1, 4..last.len() as u64));
        }
        let places = [at(0, 0), at(index, LIMIT), at(index, MAX), at(9, 0)];
        let dir = temp_dir();
        for log in every_log(&dir, &lines, &[Some(64 * 1024), None]) {
            check(&log, what, &hits, &places);
        }
    }
}

#[test]
fn ac11_a_text_that_ends_at_the_limit_is_found() {
    let line = format!("{}needle", "a".repeat(LINE_LIMIT - 6));
    let columns = LIMIT - 6..LIMIT;
    check_long_line(&line, text("needle"), Some(columns.clone()), "needle");
    let line = format!("{line}{}", "b".repeat(1_000));
    check_long_line(&line, text("needle"), Some(columns), "needle");
}

#[test]
fn ac11_a_text_one_byte_later_is_not_found() {
    let line = format!("{}needle", "a".repeat(LINE_LIMIT - 5));
    check_long_line(&line, text("needle"), None, "needle");
    let line = format!("{line}{}", "b".repeat(1_000));
    check_long_line(&line, text("needle"), None, "needle");
}

#[test]
fn ac11_the_end_of_the_line_is_at_the_limit() {
    let line = format!("{}x", "a".repeat(LINE_LIMIT - 1));
    check_long_line(&line, regex("x$"), Some(LIMIT - 1..LIMIT), "x");
    let line = format!("{line}y");
    check_long_line(&line, regex("x$"), Some(LIMIT - 1..LIMIT), "x");
    // An `x` at the end of the line itself is past the limit.
    let line = format!("{}yx", "a".repeat(LINE_LIMIT - 1));
    check_long_line(&line, regex("x$"), None, "x");
}

// AC-12

#[test]
fn ac12_lines_more_than_4_gib_into_the_file() {
    let dir = temp_dir();
    let path = dir.path().join("sparse.log");
    let mut file = File::create(&path).expect("create the sparse file");
    file.write_all(b"first\n").unwrap();
    file.seek(SeekFrom::Current(5 * GIB as i64)).unwrap();
    file.write_all(b"\n").unwrap();
    let mut tail = Vec::new();
    for i in 0..300 {
        tail.extend_from_slice(format!("line {i}\n").as_bytes());
    }
    file.write_all(&tail).unwrap();
    drop(file);

    // `line 2`, `line 20` to `line 29` and `line 200` to `line 299` come
    // after the first line and the gap.
    let mut hits = vec![(0, 0..5)];
    let twos = [2].into_iter().chain(20..30).chain(200..300);
    hits.extend(twos.map(|i| (i + 2, 0..6)));
    let log = Log::File(open(&path, None));
    let places = [
        // Before the 4 GiB.
        at(0, 0),
        at(0, 5),
        at(1, 0),
        // After them.
        at(4, 0),
        at(22, 6),
        at(150, 3),
        at(301, 6),
        at(302, 0),
    ];
    check(&log, regex("first|line 2"), &hits, &places);
}

// AC-13

#[test]
fn ac13_a_generated_log_against_the_naive_search() {
    const COUNT: u64 = 100_000;
    let source = SyntheticLog::new(COUNT);
    let what = text("ERROR");
    let lines = (0..COUNT).map(|line| (line, source.line(line).expect("the line exists")));
    let hits = hits_of(lines, what);
    assert!(hits.len() > 10_000);
    let mut state = 5;
    let mut places = vec![at(0, 0), at(COUNT - 1, MAX), at(COUNT, 0)];
    for _ in 0..120 {
        places.push(at(mix(&mut state) % COUNT, mix(&mut state) % 120));
    }
    check(&Log::lines(source), what, &hits, &places);
}

#[test]
fn ac13_a_file_with_the_same_lines_gives_the_same() {
    const COUNT: u64 = 5_000;
    let source = SyntheticLog::new(COUNT);
    let lines: Vec<String> = (0..COUNT)
        .map(|line| source.line(line).expect("the line exists"))
        .collect();
    let dir = temp_dir();
    let path = write_file(&dir, "a.log", &joined(&lines));
    let logs = [Log::File(open(&path, Some(1_024))), Log::lines(source)];
    let mut state = 6;
    for what in [
        text("ERROR"),
        any_case("info"),
        regex(r"worker-0\d.*user=7"),
    ] {
        let hits = hits_of_lines(&lines, what);
        assert!(!hits.is_empty(), "{what:?} has no hit");
        let places: Vec<_> = (0..40)
            .map(|_| at(mix(&mut state) % COUNT, mix(&mut state) % 120))
            .collect();
        for log in &logs {
            check(log, what, &hits, &places);
        }
    }
}
