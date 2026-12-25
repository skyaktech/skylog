//! `LineSource::first_match`: which of several patterns matches first in the
//! near part of a line. Rules with `Whole line` of spec M6-2 use it.

use std::{fs, rc::Rc};

use skylog_core::{
    file::FileLog,
    filter::{Case, Filtered, Matches, Pattern},
    source::LineSource,
};

fn text(text: &str) -> Pattern {
    Pattern::text(text, Case::Sensitive).expect("a valid text")
}

fn regex(pattern: &str) -> Pattern {
    Pattern::regex(pattern, Case::Sensitive).expect("a valid regex")
}

#[test]
fn the_first_pattern_that_matches() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("short.log");
    fs::write(&path, "ERROR disk\n\nINFO\n").unwrap();
    let log = Rc::new(FileLog::open(path).unwrap());
    let (disk, error, empty) = (text("disk"), text("ERROR"), regex("^$"));
    let first = |line, columns| log.first_match(line, &[&empty, &disk, &error], columns);
    assert_eq!(first(0, 0..400), Some(1));
    // Not only among the columns asked for.
    assert_eq!(first(0, 0..2), Some(1));
    assert_eq!(first(0, 3..3), None, "no columns");
    assert_eq!(first(1, 0..400), Some(0), "an empty match");
    assert_eq!(first(2, 0..400), None);
    assert_eq!(first(3, 0..400), None, "past the last line");
    let filtered = Filtered::new(log.clone(), Matches::new([1], 3));
    assert_eq!(filtered.first_match(0, &[&disk, &empty], 0..400), Some(1));
    assert_eq!(filtered.first_match(1, &[&disk, &empty], 0..400), None);
}

/// Short enough to be read as a whole, and long.
#[test]
fn only_the_near_part_counts() {
    for len in [10_000, 2_000_000] {
        let mut line = vec![b'x'; len];
        line[..5].copy_from_slice(b"start");
        line[5_000..5_006].copy_from_slice(b"needle");
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("long.log");
        fs::write(&path, &line).unwrap();
        let log = FileLog::open(path).unwrap();
        let (start, needle, first) = (text("start"), text("needle"), regex("^."));
        let found = |columns| log.first_match(0, &[&start, &needle, &first], columns);
        assert_eq!(found(0..400), Some(0), "{len}");
        assert_eq!(found(4_000..4_400), Some(1), "{len}: after the columns");
        assert_eq!(found(6_000..6_400), Some(1), "{len}: before the columns");
        assert_eq!(found(2_000..2_400), None, "{len}: `^` sees the line");
        assert_eq!(found(7_000..7_400), None, "{len}: too far away");
    }
}
