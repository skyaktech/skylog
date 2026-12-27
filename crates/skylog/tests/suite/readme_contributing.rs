//! What CONTRIBUTING.md has for a developer. Spec M8-4, AC-15.

use crate::readme_parts::{rows, section, section_names, text_of};

const PAGE: &str = "CONTRIBUTING.md";

/// The section as spec M8-3 left it.
const MAKE_A_RELEASE: &str = include_str!("readme_make_a_release.md");

#[test]
fn m8_4_ac15_the_headings_in_their_order() {
    let expected = [
        "Report a bug",
        "Build and check",
        "How a change is made",
        "Rules",
        "Where things are",
        "Make a release",
    ];
    assert_eq!(section_names(&text_of(PAGE)), expected);
}

#[test]
fn m8_4_ac15_the_checks_are_those_of_agents_md() {
    let checks: Vec<String> = rows(&section(&text_of("AGENTS.md"), "Checks"))
        .into_iter()
        .filter_map(|row| Some(row.get(1)?.strip_prefix('`')?.strip_suffix('`')?.to_owned()))
        .collect();
    assert_eq!(checks.len(), 4, "{checks:#?}");
    let section = section(&text_of(PAGE), "Build and check");
    for command in checks
        .iter()
        .map(String::as_str)
        .chain([".skymill/gates.sh"])
    {
        assert!(section.contains(command), "no '{command}' in: {section}");
    }
}

#[test]
fn m8_4_ac15_how_a_release_is_made_stays() {
    let section = section(&text_of(PAGE), "Make a release");
    assert_eq!(section.trim(), MAKE_A_RELEASE.trim());
}
