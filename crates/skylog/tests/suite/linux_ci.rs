//! The workflow that runs the gates, read as a file: only a pull request shows
//! that it works. Spec M9-1, AC-13 to AC-18. For AC-18 the tests of AC-15 of
//! spec M8-3 read it too: no secrets, and actions at a commit.

use crate::release_files::{below, entries, lines, read, trimmed, unquoted};

const WORKFLOW: &str = ".github/workflows/gates.yml";
const GATES: &str = ".skymill/gates.sh";
const JOBS: [&str; 2] = ["linux", "macos"];
const PACKAGES: [&str; 5] = [
    "pkg-config",
    "libfontconfig-dev",
    "libxcb1-dev",
    "libxkbcommon-dev",
    "libxkbcommon-x11-dev",
];

/// What stands at `key` of this block: the rest of its line, then the lines
/// below it, each trimmed.
fn value(block: &[&str], key: &str) -> Option<Vec<String>> {
    let (_, value, below) = entries(block).into_iter().find(|(name, ..)| *name == key)?;
    let first = [unquoted(value)]
        .into_iter()
        .filter(|text| !text.is_empty());
    Some(first.chain(trimmed(&below)).map(str::to_owned).collect())
}

/// The one line that stands at `key`.
#[track_caller]
fn word(block: &[&str], key: &str) -> String {
    let found = value(block, key).unwrap_or_else(|| panic!("no {key} in {block:#?}"));
    assert_eq!(found.len(), 1, "{key}: {found:?}");
    found.concat()
}

/// A step of a job, its lines without the dash of the list.
struct Step(Vec<String>);

impl Step {
    fn value(&self, key: &str) -> Option<Vec<String>> {
        let lines: Vec<&str> = self.0.iter().map(String::as_str).collect();
        value(&lines, key)
    }

    /// What stands at `key` below `outer`, such as an input below `with`.
    fn inner(&self, outer: &str, key: &str) -> Option<Vec<String>> {
        let lines: Vec<&str> = self.0.iter().map(String::as_str).collect();
        let (.., block) = entries(&lines)
            .into_iter()
            .find(|(name, ..)| *name == outer)?;
        value(&block, key)
    }

    fn uses(&self, action: &str) -> bool {
        let uses = self.value("uses").unwrap_or_default().concat();
        uses.split_once('@').is_some_and(|(name, _)| name == action)
    }

    /// The lines of its commands.
    fn run(&self) -> Vec<String> {
        self.value("run").unwrap_or_default()
    }

    fn runs_gates(&self) -> bool {
        self.run().iter().any(|line| line == GATES)
    }
}

fn steps(job: &[&str]) -> Vec<Step> {
    let mut steps: Vec<Step> = Vec::new();
    let block = below(job, "steps");
    let indent = |line: &str| line.len() - line.trim_start().len();
    let outer = block.first().map_or(0, |line| indent(line));
    for line in block {
        if indent(line) == outer {
            assert!(line.trim_start().starts_with("- "), "no step: {line}");
            steps.push(Step(vec![line.replacen('-', " ", 1)]));
        } else {
            let step = steps.last_mut().expect("a step");
            step.0.push(line.to_owned());
        }
    }
    steps
}

/// The job `name`, and its steps up to the one that runs the gates, which is
/// the last of them.
#[track_caller]
fn with_job<R>(name: &str, check: impl FnOnce(&[&str], &[Step]) -> R) -> R {
    let text = read(WORKFLOW);
    let job = below(&below(&lines(&text), "jobs"), name);
    let mut steps = steps(&job);
    let gates = steps.iter().position(Step::runs_gates);
    let gates = gates.unwrap_or_else(|| panic!("{name}: no step runs {GATES} alone: {job:#?}"));
    steps.truncate(gates + 1);
    check(&job, &steps)
}

// AC-13

#[test]
fn m9_1_ac13_every_pull_request_starts_the_workflow_and_nothing_else_does() {
    let text = read(WORKFLOW);
    let all = lines(&text);
    assert_eq!(word(&all, "name"), "Gates");
    let on = below(&all, "on");
    let events = entries(&on);
    assert_eq!(events.len(), 1, "{on:#?}");
    let (event, value, filters) = &events[0];
    assert_eq!((*event, *value), ("pull_request", ""));
    assert!(filters.is_empty(), "{filters:#?}");
}

// AC-14

#[test]
fn m9_1_ac14_the_two_jobs() {
    let text = read(WORKFLOW);
    let jobs = below(&lines(&text), "jobs");
    let mut names: Vec<&str> = entries(&jobs).into_iter().map(|(name, ..)| name).collect();
    names.sort_unstable();
    assert_eq!(names, JOBS);
    for (name, runner) in [("linux", "ubuntu-24.04"), ("macos", "xcode-27")] {
        let job = below(&jobs, name);
        assert_eq!(word(&job, "runs-on"), runner, "{name}");
        assert_eq!(word(&job, "timeout-minutes"), "60", "{name}");
    }
}

#[test]
fn m9_1_ac14_each_job_checks_out_and_runs_the_gates() {
    for name in JOBS {
        with_job(name, |_, steps| {
            let checkouts: Vec<&Step> = steps
                .iter()
                .filter(|step| step.uses("actions/checkout"))
                .collect();
            assert_eq!(checkouts.len(), 1, "{name}: checkouts before the gates");
            let persists = checkouts[0].inner("with", "persist-credentials");
            assert_eq!(persists, Some(vec!["false".to_owned()]), "{name}");
        });
    }
    // Nowhere with an argument, or with anything else on the line.
    let text = read(WORKFLOW);
    for line in lines(&text).iter().filter(|line| line.contains("gates.sh")) {
        let command = line.trim().trim_start_matches("- ");
        let command = command.trim_start_matches("run:").trim();
        assert_eq!(unquoted(command), GATES);
    }
}

#[test]
fn m9_1_ac14_nothing_is_left_out_or_forgiven() {
    let text = read(WORKFLOW);
    for line in lines(&text) {
        let key = line.trim().trim_start_matches("- ");
        assert!(!key.starts_with("if:"), "{line}");
        assert!(!key.contains("continue-on-error"), "{line}");
    }
}

// AC-15

#[test]
fn m9_1_ac15_the_job_linux_installs_what_the_build_needs() {
    with_job("linux", |_, steps| {
        let installs: Vec<String> = steps
            .iter()
            .map(|step| step.run().join(" "))
            .filter(|run| run.contains("apt-get") || run.contains("apt "))
            .collect();
        let installs = installs.join(" ");
        assert!(installs.contains(" install "), "installs: '{installs}'");
        for package in PACKAGES {
            let found = installs.split_whitespace().any(|word| word == package);
            assert!(found, "{package} is not in '{installs}'");
        }
    });
}

#[test]
fn m9_1_ac15_the_job_linux_has_its_temporary_files_on_a_tmpfs() {
    with_job("linux", |_, steps| {
        let (gates, before) = steps.split_last().expect("the gates");
        let folder = gates.inner("env", "TMPDIR").expect("TMPDIR for the gates");
        let folder = folder.concat();
        // The folder of the runner may be written in two ways, its name not.
        let name = folder.rsplit('/').next().unwrap_or_default();
        assert!(!name.is_empty(), "TMPDIR: '{folder}'");
        let mounts: Vec<String> = before
            .iter()
            .map(|step| step.run().join("\n"))
            .filter(|run| run.contains("mount -t tmpfs"))
            .collect();
        assert_eq!(mounts.len(), 1, "steps that mount: {mounts:#?}");
        assert!(mounts[0].contains(name), "no {folder} in: {}", mounts[0]);
    });
}

#[test]
fn m9_1_ac15_the_job_macos_has_none_of_it() {
    with_job("macos", |job, _| {
        for word in PACKAGES.into_iter().chain(["tmpfs", "TMPDIR"]) {
            let found = job.iter().find(|line| line.contains(word));
            assert_eq!(found, None, "{word}");
        }
    });
}

// AC-16

#[test]
fn m9_1_ac16_both_jobs_keep_what_they_built() {
    for name in JOBS {
        with_job(name, |_, steps| {
            let caches: Vec<&Step> = steps
                .iter()
                .filter(|step| step.uses("actions/cache"))
                .collect();
            assert_eq!(caches.len(), 1, "{name}: caches before the gates");
            let input = |key| {
                let found = caches[0].inner("with", key);
                found.unwrap_or_else(|| panic!("{name}: the cache has no {key}"))
            };
            let paths = input("path");
            for path in ["~/.cargo/registry", "~/.cargo/git", "target"] {
                let has_path = paths.iter().any(|line| line == path);
                assert!(has_path, "{name}: {path} is not in {paths:?}");
            }
            let key = input("key").join(" ");
            assert!(key.contains("runner.os"), "{name}: {key}");
            let hashed = key
                .split_once("hashFiles(")
                .and_then(|(_, rest)| rest.split_once(')'))
                .map_or("", |(files, _)| files);
            for file in ["Cargo.lock", "rust-toolchain.toml"] {
                assert!(hashed.contains(file), "{name}: no hash of {file}: {key}");
            }
        });
    }
}

// AC-17

#[test]
fn m9_1_ac17_a_newer_commit_cancels_the_run_of_an_older_one() {
    let text = read(WORKFLOW);
    let concurrency = below(&lines(&text), "concurrency");
    let group = word(&concurrency, "group");
    let number = "github.event.pull_request.number";
    assert!(group.contains(number), "{group}");
    assert_eq!(word(&concurrency, "cancel-in-progress"), "true");
}

// AC-18

#[test]
fn m9_1_ac18_the_workflow_may_only_read() {
    let text = read(WORKFLOW);
    let all = lines(&text);
    assert_eq!(trimmed(&below(&all, "permissions")), ["contents: read"]);
    for (name, _, job) in entries(&below(&all, "jobs")) {
        assert_eq!(value(&job, "permissions"), None, "{name}");
    }
}
