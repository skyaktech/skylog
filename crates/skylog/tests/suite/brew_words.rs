//! What a person reads about Homebrew, and what a maintainer does for it.
//! Spec M8-5, AC-14.

use crate::readme_parts::{commands, prose, readme, section, text_of};

const INSTALL: &str = "brew install skyaktech/tap/skylog";

/// The numbered steps before the first heading, each as one line.
fn steps(section: &str) -> Vec<String> {
    let mut steps: Vec<String> = Vec::new();
    for line in prose(section).lines() {
        if line.starts_with('#') {
            break;
        }
        let number = line.split_once(". ").map_or("", |(number, _)| number);
        let is_step = !number.is_empty() && number.chars().all(|c| c.is_ascii_digit());
        if is_step {
            steps.push(line.to_owned());
        } else if let Some(step) = steps.last_mut() {
            step.push(' ');
            step.push_str(line.trim());
        }
    }
    steps
}

#[test]
fn m8_5_ac14_homebrew_comes_before_the_way_without_it() {
    let commands = commands(&section(&readme(), "Download it"));
    let install = commands.iter().position(|command| command == INSTALL);
    let install = install.unwrap_or_else(|| panic!("no '{INSTALL}' in {commands:#?}"));
    let by_hand = commands
        .iter()
        .position(|command| command.contains("/usr/local/bin"))
        .expect("no way without Homebrew");
    assert!(install < by_hand, "{commands:#?}");
}

#[test]
fn m8_5_ac14_how_to_get_new_versions() {
    let section = section(&readme(), "Download it");
    assert!(section.contains("brew upgrade"), "{section}");
}

#[test]
fn m8_5_ac14_the_notes_of_a_release_have_the_command() {
    let notes = text_of(".github/release-notes.md");
    assert!(notes.contains(INSTALL), "{notes}");
}

#[test]
fn m8_5_ac14_the_tap_is_updated_after_the_release_is_published() {
    let steps = steps(&section(&text_of("CONTRIBUTING.md"), "Make a release"));
    let publish = steps
        .iter()
        .position(|step| {
            step.split(|c: char| !c.is_alphabetic())
                .any(|word| word == "publish")
        })
        .unwrap_or_else(|| panic!("no step publishes: {steps:#?}"));
    let update = steps
        .iter()
        .position(|step| step.contains("scripts/update-tap.sh"))
        .unwrap_or_else(|| panic!("no step has scripts/update-tap.sh: {steps:#?}"));
    assert!(publish < update, "{steps:#?}");
}
