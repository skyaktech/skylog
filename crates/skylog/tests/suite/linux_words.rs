//! What a developer reads about the tests on Linux. Spec M9-1, AC-19.

use crate::readme_parts::{items, one_line, section, section_names, text_of};

#[test]
fn m9_1_ac19_the_rules_for_tests() {
    let rules = items(&section(&text_of("AGENTS.md"), "Tests"));
    let has_rule = |words: &[&str]| {
        let mut rules = rules.iter();
        rules.any(|rule| words.iter().all(|word| rule.contains(word)))
    };
    for words in [
        &["`secondary-`", "`cmd-`"][..],
        &["#[cfg(target_os = \"macos\")]"],
    ] {
        assert!(has_rule(words), "no rule with {words:?} in {rules:#?}");
    }
}

/// Asserts that one section of CONTRIBUTING.md has all of these words.
#[track_caller]
fn assert_section_with(expected: &[&str]) {
    let page = text_of("CONTRIBUTING.md");
    let found = section_names(&page).into_iter().any(|name| {
        let text = one_line(&section(&page, &name));
        let words: Vec<&str> = text
            .split(|c: char| !(c.is_alphanumeric() || c == '-'))
            .collect();
        expected.iter().all(|word| match word.split_once(' ') {
            Some(_) => text.contains(word),
            None => words.contains(word),
        })
    });
    assert!(found, "no section has all of {expected:?}");
}

#[test]
fn m9_1_ac19_what_ubuntu_needs_to_build() {
    assert_section_with(&[
        "Ubuntu",
        "pkg-config",
        "libfontconfig-dev",
        "libxcb1-dev",
        "libxkbcommon-dev",
        "libxkbcommon-x11-dev",
    ]);
}

#[test]
fn m9_1_ac19_what_the_tests_on_linux_need() {
    assert_section_with(&["Linux", "TMPDIR", "16 TiB", "tmpfs", "ext4", "root"]);
}
