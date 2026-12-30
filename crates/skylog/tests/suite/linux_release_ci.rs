//! The commit that the workflow for the downloads for Linux builds, read as a
//! file: only a run shows its title. Spec M9-4, AC-1.

use crate::release_files::{below, entries, lines, read, trimmed, unquoted};

const WORKFLOW: &str = ".github/workflows/linux-downloads.yml";
const COMMIT: &str = "ref: ${{ inputs.commit }}";

#[test]
fn m9_4_ac1_the_commit_is_an_input_that_is_not_required() {
    let text = read(WORKFLOW);
    let on = below(&lines(&text), "on");
    let inputs = below(&below(&on, "workflow_dispatch"), "inputs");
    let mut names: Vec<&str> = entries(&inputs)
        .into_iter()
        .map(|(name, ..)| name)
        .collect();
    names.sort_unstable();
    assert_eq!(names, ["commit", "version"]);
    let commit = trimmed(&below(&inputs, "commit"));
    assert!(!commit.contains(&"required: true"), "{commit:?}");
}

/// The steps of a job, each with its lines.
fn steps<'a>(job: &[&'a str]) -> Vec<Vec<&'a str>> {
    let all = below(job, "steps");
    let indent = |line: &str| line.len() - line.trim_start().len();
    let outer = indent(all.first().expect("no step"));
    let mut steps: Vec<Vec<&str>> = Vec::new();
    for line in all {
        if indent(line) == outer {
            steps.push(Vec::new());
        }
        steps.last_mut().expect("a step").push(line);
    }
    steps
}

#[test]
fn m9_4_ac1_every_checkout_takes_the_commit() {
    let text = read(WORKFLOW);
    let mut count = 0;
    for (name, _, job) in entries(&below(&lines(&text), "jobs")) {
        for step in steps(&job) {
            if !step.iter().any(|line| line.contains("actions/checkout@")) {
                continue;
            }
            count += 1;
            let step = trimmed(&step);
            let with = step.iter().position(|line| *line == "with:");
            let with = with.unwrap_or_else(|| panic!("{name}: no with: {step:#?}"));
            assert!(step[with..].contains(&COMMIT), "{name}: {step:#?}");
        }
    }
    assert!(count > 0, "no checkout");
}

#[test]
fn m9_4_ac1_the_title_of_a_run_has_the_version_and_the_commit() {
    let text = read(WORKFLOW);
    let all = lines(&text);
    let entry = entries(&all)
        .into_iter()
        .find(|(key, ..)| *key == "run-name");
    let (_, title, _) = entry.expect("no run-name");
    let title = unquoted(title);
    let place = |part: &str| {
        let found = title.find(part);
        found.unwrap_or_else(|| panic!("no '{part}' in: {title}"))
    };
    let version = place("inputs.version");
    assert!(place("Linux downloads") < version, "{title}");
    assert!(version < place("inputs.commit"), "{title}");
}
