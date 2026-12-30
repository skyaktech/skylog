//! The table of measured numbers in README.md. They are read here, and not
//! measured. Spec M8-4, AC-6: the first table, which is for the Mac.

use crate::readme_parts::{one_line, readme, section, tables};

/// What was measured, and its limit.
const LIMITS: [(&str, &str); 8] = [
    (
        "Open a log of 8 GB with 64 million lines, until its first 100 lines are read",
        "100 ms",
    ),
    ("The same, until all of its lines are found", "0.5 s"),
    ("Filter it for a word that 24 million lines have", "1 s"),
    ("Filter it with a regular expression", "1 s"),
    ("Find the next match from any place in it", "8 ms"),
    ("Search all of it for what no line has", "1 s"),
    (
        "Draw one frame while scrolling, in a window of 2560 by 1440",
        "8.3 ms",
    ),
    (
        "Take in 100 lines that were added to a file of a million lines",
        "5 ms",
    ),
];

/// The milliseconds of a number, a space and `ms` or `s`.
#[track_caller]
fn milliseconds(cell: &str) -> f64 {
    let (number, unit) = cell
        .split_once(' ')
        .unwrap_or_else(|| panic!("no number and unit: '{cell}'"));
    let is_plain = number.chars().all(|c| c.is_ascii_digit() || c == '.');
    let number: f64 = match number.parse() {
        Ok(number) if is_plain => number,
        _ => panic!("no number: '{cell}'"),
    };
    match unit {
        "ms" => number,
        "s" => number * 1_000.,
        _ => panic!("neither ms nor s: '{cell}'"),
    }
}

/// What stands before the first table, and its rows.
#[track_caller]
fn of_the_mac() -> (String, Vec<Vec<String>>) {
    let tables = tables(&section(&readme(), "How fast it is"));
    tables.into_iter().next().expect("no table")
}

/// Asserts that a table has the eight rows with their limits, and no number
/// above its limit.
#[track_caller]
pub fn assert_within_limits(rows: &[Vec<String>]) {
    let (names, rows) = rows.split_first().expect("no table");
    assert_eq!(names, &["What", "Skylog", "Limit"]);
    let (line, rows) = rows.split_first().expect("no line below the names");
    let is_line = |cell: &String| cell.contains('-') && cell.trim_matches([':', '-']).is_empty();
    assert!(line.iter().all(is_line), "{line:?}");

    let found: Vec<(&str, &str)> = rows
        .iter()
        .map(|row| match &row[..] {
            [what, _, limit] => (what.as_str(), limit.as_str()),
            _ => panic!("not three cells: {row:?}"),
        })
        .collect();
    assert_eq!(found, LIMITS);
    for row in rows {
        let measured = milliseconds(&row[1]);
        assert!(measured <= milliseconds(&row[2]), "above: {row:?}");
    }
}

#[test]
fn m8_4_ac6_the_eight_numbers_are_within_their_limits() {
    assert_within_limits(&of_the_mac().1);
}

/// The words of a line, without the punctuation around them.
fn words(line: &str) -> Vec<&str> {
    line.split(' ')
        .map(|word| word.trim_matches(|c: char| !c.is_alphanumeric()))
        .collect()
}

fn is_number(word: &str) -> bool {
    !word.is_empty() && word.chars().all(|c| c.is_ascii_digit())
}

/// Whether the line has a date with its year.
pub fn has_date(line: &str) -> bool {
    let words = words(line);
    let is_year = |word: &str| word.len() == 4 && word.starts_with("20") && is_number(word);
    let months = [
        "January",
        "February",
        "March",
        "April",
        "May",
        "June",
        "July",
        "August",
        "September",
        "October",
        "November",
        "December",
    ];
    // `27 December 2026`, `December 27, 2026` or `2026-12-27`.
    words.windows(3).any(|three| {
        let has_day = three.iter().any(|word| word.len() <= 2 && is_number(word));
        let has_month = three.iter().any(|word| months.contains(word));
        has_day && has_month && is_year(three[2])
    }) || words.iter().any(|word| {
        let parts: Vec<&str> = word.split('-').collect();
        parts.len() == 3 && is_year(parts[0]) && parts.iter().all(|part| is_number(part))
    })
}

#[test]
fn m8_4_ac6_when_and_on_what_mac_it_was_measured() {
    let told = one_line(&of_the_mac().0);
    assert!(told.contains("Measured on"), "{told}");
    assert!(has_date(&told), "no date: {told}");

    let words = words(&told);
    let is_chip = |word: &str| word.strip_prefix('M').is_some_and(is_number);
    let has_mac = words
        .iter()
        .any(|word| is_chip(word) || word.starts_with("Mac"));
    assert!(has_mac, "no Mac: {told}");
    let has_version = words
        .windows(2)
        .any(|two| two[0] == "macOS" && two[1].starts_with(|c: char| c.is_ascii_digit()));
    assert!(has_version, "no version of macOS: {told}");
}
