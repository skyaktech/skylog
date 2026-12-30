//! The two tables of measured numbers in README.md. They are read here, and
//! not measured. Spec M9-4, AC-9.

use crate::{
    readme_parts::{one_line, readme, section, tables},
    readme_speed::{assert_within_limits, has_date},
};

/// The numbers of the Mac, which stay as they are.
const ON_THE_MAC: [&str; 8] = [
    "4.8 ms", "0.094 s", "0.47 s", "0.28 s", "0.032 ms", "0.11 s", "1.1 ms", "0.026 ms",
];

#[test]
fn m9_4_ac9_two_tables_with_the_numbers_of_the_mac_as_they_were() {
    let tables = tables(&section(&readme(), "How fast it is"));
    assert_eq!(tables.len(), 2, "{tables:#?}");
    let (_, rows) = &tables[0];
    let numbers: Vec<&str> = rows[2..].iter().map(|row| row[1].as_str()).collect();
    assert_eq!(numbers, ON_THE_MAC);
}

#[test]
fn m9_4_ac9_the_eight_numbers_of_linux_are_within_their_limits() {
    let tables = tables(&section(&readme(), "How fast it is"));
    let (_, rows) = tables.get(1).expect("no second table");
    assert_within_limits(rows);
}

#[test]
fn m9_4_ac9_when_and_on_what_linux_it_was_measured() {
    let tables = tables(&section(&readme(), "How fast it is"));
    let (before, _) = tables.get(1).expect("no second table");
    let told = before
        .split("\n\n")
        .map(one_line)
        .find(|part| part.contains("Measured on"));
    let told = told.unwrap_or_else(|| panic!("no 'Measured on' in: {before}"));
    assert!(has_date(&told), "no date: {told}");
    // The machine of the spec: its processor, and its graphics.
    for name in ["Linux", "Core Ultra 7 265", "Graphics"] {
        assert!(told.contains(name), "no '{name}' in: {told}");
    }
}
