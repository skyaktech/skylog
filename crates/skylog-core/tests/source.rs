use proptest::prelude::*;
use skylog_core::source::{LineSource, SyntheticLog};

const BILLION: u64 = 1_000_000_000;

#[test]
fn lines_exist_only_below_the_count() {
    let log = SyntheticLog::new(BILLION);
    assert_eq!(log.line_count(), BILLION);
    assert!(log.line(0).is_some());
    assert!(log.line(BILLION - 1).is_some());
    assert_eq!(log.line(BILLION), None);
    assert_eq!(log.line(u64::MAX), None);
}

#[test]
fn an_empty_log_has_no_lines() {
    let log = SyntheticLog::new(0);
    assert_eq!(log.line_count(), 0);
    assert_eq!(log.line(0), None);
}

#[test]
fn every_level_shows_up() {
    let log = SyntheticLog::new(1_000);
    for level in ["INFO", "DEBUG", "TRACE", "WARN", "ERROR"] {
        assert!(
            (0..1_000).any(|index| log.line(index).unwrap().contains(level)),
            "no {level} line"
        );
    }
}

proptest! {
    #[test]
    fn a_line_is_stable_and_is_one_line(index in 0..BILLION) {
        let log = SyntheticLog::new(BILLION);
        let line = log.line(index).unwrap();
        prop_assert!(!line.contains(['\n', '\r']));
        prop_assert_eq!(Some(line), log.line(index));
    }

    #[test]
    fn neighbours_differ_and_time_moves_forward(index in 0..BILLION - 1) {
        let log = SyntheticLog::new(BILLION);
        let (line, next) = (log.line(index).unwrap(), log.line(index + 1).unwrap());
        prop_assert_ne!(&line, &next);
        prop_assert!(line[..14] < next[..14], "{} then {}", line, next);
    }
}
