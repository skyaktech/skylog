//! The matching lines of a log, as a log. Spec M3-1, AC-35 and AC-36.

use std::fs::File;
use std::io::{BufWriter, Write};
use std::ops::Range;

use skylog_core::file::FileLog;
use skylog_core::filter::{Filtered, Matches};
use skylog_core::source::{LineSource, SyntheticLog};
use tempfile::TempDir;

const MIB: usize = 1024 * 1024;

fn column_ranges(columns: u64) -> Vec<Range<u64>> {
    vec![
        0..0,
        0..1,
        0..80,
        3..40,
        columns / 2..columns / 2 + 200,
        columns.saturating_sub(10)..columns + 10,
        columns + 5..columns + 50,
        0..u64::MAX,
    ]
}

/// Checks every line of `filtered` against line `matches.nth(n)` of `log`.
fn assert_lines_of<S: LineSource, L: LineSource>(
    filtered: &Filtered<S>,
    log: &L,
    matches: &Matches,
) {
    assert_eq!(filtered.line_count(), matches.len(), "line_count");
    assert_eq!(filtered.matches(), matches, "matches()");
    for n in 0..matches.len() {
        let line = matches.nth(n).expect("nth below len");
        let text = log.line(line).expect("the log has the line");
        assert_eq!(filtered.line(n), Some(text.clone()), "line({n})");
        let columns = log
            .part(line, 0..0)
            .expect("the log has the line")
            .line_columns;
        for range in column_ranges(columns) {
            assert_eq!(
                filtered.part(n, range.clone()),
                log.part(line, range.clone()),
                "part({n}, {range:?})"
            );
            assert_eq!(
                filtered.characters(n, range.clone()),
                log.characters(line, range.clone()),
                "characters({n}, {range:?})"
            );
        }
    }
}

// AC-35

#[test]
fn ac35_filtered_lines_of_a_generated_log() {
    let log = SyntheticLog::new(10_000);
    let errors: Vec<u64> = (0..10_000)
        .filter(|&line| log.line(line).unwrap().contains("ERROR"))
        .collect();
    assert!(errors.len() > 100);
    let matches = Matches::new(errors, 10_000);
    let filtered = Filtered::new(log, matches.clone());
    assert_lines_of(&filtered, &log, &matches);

    // Any set of lines, also the first and the last.
    let matches = Matches::new([9_999, 0, 17, 4_096, 5_000], 10_000);
    let filtered = Filtered::new(log, matches.clone());
    assert_lines_of(&filtered, &log, &matches);
    assert_eq!(filtered.line(0), log.line(0));
    assert_eq!(filtered.line(4), log.line(9_999));
}

#[test]
fn ac35_filtered_lines_of_a_file_with_a_line_of_1_mb() {
    let dir: TempDir = tempfile::tempdir().expect("make a temporary folder");
    let path = dir.path().join("a.log");
    {
        let mut file = BufWriter::new(File::create(&path).unwrap());
        for i in 0..200 {
            writeln!(file, "line {i} é\tx").unwrap();
        }
        // 1 MB of characters of different widths, with tabs.
        let unit = "abc€😀\tdé";
        let long = unit.repeat(MIB / unit.len() + 1);
        writeln!(file, "{long}").unwrap();
        for i in 201..400 {
            writeln!(file, "line {i}").unwrap();
        }
        file.flush().unwrap();
    }
    let log = FileLog::open(&path).expect("open the test file");
    assert_eq!(log.line_count(), 400);
    let long_columns = log.part(200, 0..0).unwrap().line_columns;
    assert!(long_columns > 1_000_000);

    let matches = Matches::new([3, 199, 200, 201, 399], 400);
    let filtered = Filtered::new(log.clone(), matches.clone());
    assert_lines_of(&filtered, &log, &matches);

    // Parts of the long line, compared with those of the `FileLog` itself.
    for range in [
        0..400,
        500_000..500_400,
        long_columns - 400..long_columns,
        long_columns - 3..long_columns + 400,
    ] {
        assert_eq!(
            filtered.part(2, range.clone()),
            log.part(200, range.clone())
        );
        assert_eq!(
            filtered.characters(2, range.clone()),
            log.characters(200, range.clone())
        );
    }
}

// AC-36

#[test]
fn ac36_nothing_from_line_count_on() {
    let log = SyntheticLog::new(100);
    let filtered = Filtered::new(log, Matches::new([2, 5, 50], 100));
    assert_eq!(filtered.line_count(), 3);
    for n in [3, 4, 100, u64::MAX] {
        assert_eq!(filtered.line(n), None, "line({n})");
        assert_eq!(filtered.part(n, 0..80), None, "part({n})");
        assert_eq!(filtered.characters(n, 0..80), None, "characters({n})");
    }
    let empty = Filtered::new(log, Matches::new([], 100));
    assert_eq!(empty.line_count(), 0);
    assert_eq!(empty.line(0), None);
    assert_eq!(empty.part(0, 0..10), None);
    assert_eq!(empty.characters(0, 0..10), None);
}

#[test]
fn ac36_nothing_for_a_match_the_log_behind_does_not_have() {
    let log = SyntheticLog::new(10);
    let filtered = Filtered::new(log, Matches::new([2, 5, 20, 29], 30));
    assert_eq!(filtered.line_count(), 4);
    assert_eq!(filtered.line(0), log.line(2));
    assert_eq!(filtered.line(1), log.line(5));
    for n in [2, 3, 4] {
        assert_eq!(filtered.line(n), None, "line({n})");
        assert_eq!(filtered.part(n, 0..80), None, "part({n})");
        assert_eq!(filtered.characters(n, 0..80), None, "characters({n})");
    }
}
