//! The workflow that builds the downloads for Linux and tries them, read as a
//! file: only a run shows that it works. Spec M9-3, AC-17 to AC-19.

use crate::{
    bundle_app::repository,
    release_files::{below, entries, lines, read, trimmed, unquoted},
};

const WORKFLOW: &str = ".github/workflows/linux-downloads.yml";
const TOOLS: &str = "scripts/get-appimage-tools.sh";
const MAKE: &str = "scripts/make-linux.sh";
const TRY: &str = "scripts/try-linux.sh";

/// Whether `word` stands in these lines as a whole word, and not as a part of
/// a longer one, as `ubuntu-24.04` does in `ubuntu-24.04-arm`.
fn has_word(lines: &[&str], word: &str) -> bool {
    lines
        .iter()
        .flat_map(|line| line.split(|c: char| !(c.is_alphanumeric() || "-_.:/".contains(c))))
        .any(|found| found == word)
}

/// The names of the jobs that have `text` in their lines, with those lines.
fn jobs_with<'a>(jobs: &[&'a str], text: &str) -> Vec<(&'a str, Vec<&'a str>)> {
    entries(jobs)
        .into_iter()
        .filter(|(.., job)| job.iter().any(|line| line.contains(text)))
        .map(|(name, _, job)| (name, job))
        .collect()
}

// AC-17

#[test]
fn m9_3_ac17_the_workflow_starts_by_hand_and_for_a_pull_request() {
    let text = read(WORKFLOW);
    let on = below(&lines(&text), "on");
    let mut triggers: Vec<&str> = entries(&on).into_iter().map(|(name, ..)| name).collect();
    triggers.sort_unstable();
    assert_eq!(triggers, ["pull_request", "workflow_dispatch"]);
}

#[test]
fn m9_3_ac17_the_version_is_an_input_or_that_of_the_repository() {
    let text = read(WORKFLOW);
    let all = lines(&text);
    let on = below(&all, "on");
    let inputs = below(&below(&on, "workflow_dispatch"), "inputs");
    let version = trimmed(&below(&inputs, "version"));
    assert!(!version.contains(&"required: true"), "{version:?}");

    let jobs = below(&all, "jobs");
    for text in ["inputs.version", "Cargo.toml"] {
        let used = jobs.iter().any(|line| line.contains(text));
        assert!(used, "no job has {text}");
    }
}

#[test]
fn m9_3_ac17_it_starts_for_a_change_of_what_it_runs() {
    let text = read(WORKFLOW);
    let on = below(&lines(&text), "on");
    let listed = below(&below(&on, "pull_request"), "paths");
    let paths: Vec<&str> = trimmed(&listed)
        .into_iter()
        .map(|line| line.strip_prefix("- ").expect("a list of paths"))
        .map(|path| unquoted(path.trim()))
        .collect();
    for wanted in [WORKFLOW, TOOLS, MAKE, TRY, "assets/linux/**"] {
        assert!(paths.contains(&wanted), "{wanted} is not in {paths:?}");
    }
    for path in paths {
        let place = repository().join(path.trim_end_matches("/**"));
        assert!(place.exists(), "nothing is at {path}");
    }
}

// AC-18

#[test]
fn m9_3_ac18_it_builds_for_both_architectures() {
    let text = read(WORKFLOW);
    let jobs = below(&lines(&text), "jobs");
    for runner in ["ubuntu-24.04", "ubuntu-24.04-arm"] {
        assert!(has_word(&jobs, runner), "nothing runs on {runner}");
    }
    let builds = jobs_with(&jobs, MAKE);
    assert!(!builds.is_empty(), "no job runs {MAKE}");
    for (name, job) in builds {
        let first = |script: &str| job.iter().position(|line| line.contains(script));
        let tools = first(TOOLS).unwrap_or_else(|| panic!("{name} does not run {TOOLS}"));
        assert!(tools <= first(MAKE).unwrap(), "{name}: {MAKE} comes first");
    }
    assert!(!text.contains("SKYLOG_BINARY"), "it gives a binary");
}

#[test]
fn m9_3_ac18_the_artifacts_have_the_names_of_the_architectures() {
    let text = read(WORKFLOW);
    let jobs = below(&lines(&text), "jobs");
    // The name may be put together, as `linux-${{ matrix.arch }}`.
    let together = jobs.iter().any(|line| line.contains("linux-${{"));
    for arch in ["x86_64", "aarch64"] {
        let named = has_word(&jobs, &format!("linux-{arch}"));
        assert!(
            named || together && has_word(&jobs, arch),
            "no artifact linux-{arch}"
        );
    }
}

#[test]
fn m9_3_ac18_each_system_tries_them() {
    let text = read(WORKFLOW);
    let jobs = below(&lines(&text), "jobs");
    let tries = jobs_with(&jobs, TRY);
    assert!(!tries.is_empty(), "no job runs {TRY}");
    for image in [
        "ubuntu:24.04",
        "ubuntu:26.04",
        "debian:13",
        "fedora:latest",
        "archlinux:latest",
    ] {
        let tried = tries.iter().any(|(_, job)| has_word(job, image));
        assert!(tried, "no job tries {image}");
    }
    for (name, job) in tries {
        let keeps = job.iter().any(|line| line.contains("upload-artifact@"));
        assert!(keeps, "{name} does not keep the screenshots");
    }
}

// AC-19

#[test]
fn m9_3_ac19_it_may_only_read_and_has_no_secret() {
    let text = read(WORKFLOW);
    let all = lines(&text);
    assert!(!text.contains("secrets."), "it has a secret");
    assert_eq!(trimmed(&below(&all, "permissions")), ["contents: read"]);
    for (name, _, job) in entries(&below(&all, "jobs")) {
        for (key, value, below) in entries(&job) {
            if key == "permissions" {
                assert_eq!(value, "", "{name}");
                assert_eq!(trimmed(&below), ["contents: read"], "{name}");
            }
        }
    }
}

#[test]
fn m9_3_ac19_every_action_is_at_a_commit() {
    let text = read(WORKFLOW);
    let mut count = 0;
    for line in lines(&text) {
        let line = line.trim().trim_start_matches("- ");
        let Some(action) = line.strip_prefix("uses:") else {
            continue;
        };
        count += 1;
        let commit = unquoted(action.trim()).split_once('@');
        let commit = commit.map_or("", |(_, commit)| commit);
        let is_hash = commit.len() == 40 && commit.chars().all(|c| c.is_ascii_hexdigit());
        assert!(is_hash, "{line}");
    }
    assert!(count > 0, "no action");
}

#[test]
fn m9_3_ac19_it_runs_neither_the_gates_nor_the_tests() {
    let text = read(WORKFLOW);
    for command in ["gates.sh", "cargo test"] {
        assert!(!text.contains(command), "it has {command}");
    }
}
