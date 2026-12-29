//! What a developer reads about the tests on Linux, and about the script that
//! confirms the gates. Spec M9-1, AC-19.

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
        expected.iter().all(|word| match word.contains([' ', '/']) {
            true => text.contains(word),
            false => words.contains(word),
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

#[test]
fn m9_1_ac19_how_a_pull_request_is_confirmed() {
    assert_section_with(&[
        "scripts/confirm-gates.sh",
        "Mac",
        "Linux",
        "gates/macos",
        "gates/linux",
        "GitHub",
    ]);
}

#[test]
fn m9_1_ac19_the_checks_of_agents_md_name_the_script() {
    let checks = one_line(&section(&text_of("AGENTS.md"), "Checks"));
    for text in ["scripts/confirm-gates.sh", "agent"] {
        assert!(checks.contains(text), "no '{text}' in: {checks}");
    }
}

#[test]
fn m9_1_ac19_no_page_names_the_workflow() {
    for page in ["AGENTS.md", "CONTRIBUTING.md"] {
        let has_workflow = text_of(page).contains("gates.yml");
        assert!(!has_workflow, "{page} has gates.yml");
    }
}
