//! The clean Mac of CI that installs Skylog with Homebrew, read as files: only
//! a run of the workflow shows that it works. Spec M8-5, AC-11 to AC-13.

#[cfg(target_os = "macos")]
use std::process::{Command, Stdio};

use crate::{
    bundle_app::repository,
    readme_parts::readme,
    release_files::{below, entries, lines, read, trimmed, unquoted},
};
#[cfg(target_os = "macos")]
use crate::{
    files::temp_dir,
    release_stand_ins::{StandIns, is},
};

const WORKFLOW: &str = ".github/workflows/try-homebrew.yml";
const DOWNLOAD: &str = ".github/workflows/try-download.yml";
const SCRIPT: &str = "scripts/try-homebrew.sh";
const CASK: &str = "scripts/make-cask.sh";

/// The name of a job, and its lines.
type Job<'a> = (&'a str, Vec<&'a str>);

#[track_caller]
fn jobs(text: &str) -> Vec<Job<'_>> {
    let jobs = entries(&below(&lines(text), "jobs")).into_iter();
    jobs.map(|(name, _, job)| (name, job)).collect()
}

/// The one job that has each of `words` in its lines.
#[track_caller]
fn job_with<'a, 'b>(jobs: &'b [Job<'a>], words: &[&str]) -> &'b Job<'a> {
    let has = |job: &[&str], word: &str| job.iter().any(|line| line.contains(word));
    let found: Vec<_> = jobs
        .iter()
        .filter(|(_, job)| words.iter().all(|word| has(job, word)))
        .collect();
    assert_eq!(found.len(), 1, "jobs with {words:?} in {jobs:#?}");
    found[0]
}

/// What a job has for a key: the rest of its line, and the lines below.
fn value(job: &[&str], key: &str) -> String {
    entries(job)
        .into_iter()
        .filter(|(name, ..)| *name == key)
        .map(|(_, value, below)| format!("{value} {}", trimmed(&below).join(" ")))
        .collect()
}

// AC-11

#[cfg(target_os = "macos")]
#[test]
fn m8_5_ac11_the_script_for_ci_does_nothing_on_another_mac() {
    for value in [None, Some("false")] {
        // If the script went on, these would keep it from doing harm.
        let stand_ins = StandIns::new();
        for tool in ["brew", "open", "osascript", "screencapture", "pkill", "git"] {
            stand_ins.add(tool, "exit 1");
        }
        let home = temp_dir();
        let script = repository().join(SCRIPT);
        let mut command = Command::new(&script);
        command
            .arg(home.path().join("screenshots"))
            .arg("1.2.3")
            .env(
                "PATH",
                format!("{}:/usr/bin:/bin", stand_ins.bin().display()),
            )
            .env("HOME", home.path())
            .env_remove("GITHUB_ACTIONS")
            .current_dir(home.path())
            .stdin(Stdio::null());
        if let Some(value) = value {
            command.env("GITHUB_ACTIONS", value);
        }
        let output = command
            .output()
            .unwrap_or_else(|error| panic!("{script:?} does not start: {error}"));
        assert_eq!(output.status.code(), Some(1), "{value:?}: {output:?}");
        let message = String::from_utf8_lossy(&output.stderr);
        assert!(message.contains("GitHub Actions"), "{value:?}: {message}");
        let calls = stand_ins.calls();
        let runs_brew = calls.iter().any(|call| is(call, &["brew"]));
        assert!(!runs_brew, "{value:?}: {calls:?}");
    }
}

// AC-12

#[test]
fn m8_5_ac12_the_workflow_starts_by_hand_with_a_version() {
    let text = read(WORKFLOW);
    let on = below(&lines(&text), "on");
    let inputs = below(&below(&on, "workflow_dispatch"), "inputs");
    below(&inputs, "version");
}

#[test]
fn m8_5_ac12_the_workflow_installs_that_version_on_a_mac() {
    let text = read(WORKFLOW);
    let jobs = jobs(&text);
    let (name, job) = job_with(&jobs, &[SCRIPT, "inputs.version"]);
    assert_eq!(value(job, "runs-on").trim(), "xcode-27", "{name}");
}

#[test]
fn m8_5_ac12_the_draft_is_tried_with_homebrew_too() {
    let text = read(DOWNLOAD);
    let jobs = jobs(&text);
    assert_eq!(jobs.len(), 4, "not two jobs more: {jobs:#?}");
    let (style, _) = job_with(&jobs, &["brew style", CASK]);
    let (install, job) = job_with(&jobs, &[SCRIPT]);
    let (open, _) = job_with(&jobs, &["scripts/try-download.sh"]);
    let (get, _) = job_with(&jobs, &["gh release download"]);
    assert!(style != install, "one job does both");
    for old in [open, get] {
        assert!(old != style && old != install, "{old} is no new job");
    }

    // The zip is that of the job that gets the draft.
    let needs = value(job, "needs");
    let needs: Vec<&str> = needs
        .split(|c: char| !(c.is_alphanumeric() || "-_".contains(c)))
        .collect();
    assert!(needs.contains(get), "{install} needs {needs:?}");
    let runs: Vec<_> = job.iter().filter(|line| line.contains(SCRIPT)).collect();
    assert!(runs.iter().all(|line| line.contains(".zip")), "{runs:?}");
    let on = value(job, "runs-on");
    let is_mac = ["xcode-", "macos-"].iter().any(|mac| on.starts_with(mac));
    assert!(is_mac, "{install} runs on {on}");
}

#[test]
fn m8_5_ac12_a_change_of_the_two_scripts_is_tried() {
    let text = read(DOWNLOAD);
    let on = below(&lines(&text), "on");
    let paths = below(&below(&on, "pull_request"), "paths");
    let paths: Vec<&str> = trimmed(&paths)
        .into_iter()
        .map(|line| unquoted(line.trim_start_matches("- ").trim()))
        .collect();
    for script in [CASK, SCRIPT] {
        assert!(paths.contains(&script), "{script} is not in {paths:?}");
        assert!(repository().join(script).is_file(), "no file {script}");
    }
}

/// The tests of AC-15 of spec M8-3 read every workflow for secrets and for
/// the commits of actions. What they ask only of `try-download.yml` is here.
#[test]
fn m8_5_ac12_the_new_workflow_may_only_read() {
    let text = read(WORKFLOW);
    let all = lines(&text);
    assert_eq!(trimmed(&below(&all, "permissions")), ["contents: read"]);
    for (name, job) in jobs(&text) {
        let permissions = value(&job, "permissions");
        assert!(!permissions.contains("write"), "{name}: {permissions}");
    }
    assert!(!text.contains("secrets."), "it has a secret");
}

// AC-13

/// Whether a shell would run what stands after `before` on a line.
fn is_command(before: &str) -> bool {
    let before = before.trim_end();
    let last = before.split_whitespace().last().unwrap_or_default();
    ["", "if", "then", "else", "do", "!", "&&", "||"].contains(&last)
        || before.ends_with([';', '(', '|', '&'])
}

#[test]
fn m8_5_ac13_ci_runs_the_line_of_the_readme() {
    let command = "brew install skyaktech/tap/skylog";
    let readme = readme();
    let line = readme
        .lines()
        .find(|line| line.starts_with("brew install "));
    assert_eq!(line, Some(command), "the line of README.md");

    let text = read(SCRIPT);
    let lines = lines(&text);
    for word in ["README.md", "brew install "] {
        let has_word = lines.iter().any(|line| line.contains(word));
        assert!(has_word, "{SCRIPT} has no '{word}'");
    }
    for line in lines {
        for (at, _) in line.match_indices("brew install") {
            let (before, after) = line.split_at(at);
            let written_out = is_command(before) || after.contains("skyaktech/tap");
            assert!(!written_out, "a command of its own: {line}");
        }
    }
}

#[test]
fn m8_5_ac13_the_script_takes_no_way_around_macos() {
    let text = read(SCRIPT);
    for detour in ["xattr -d", "xattr -c", "spctl --add", "--master-disable"] {
        assert!(!text.contains(detour), "{SCRIPT} has {detour}");
    }
    // The same with other options before it, as in `xattr -r -d`.
    for (at, _) in text.match_indices("xattr ") {
        let flags = text[at..].split_whitespace().skip(1);
        for flag in flags.take_while(|word| word.starts_with('-')) {
            assert!(!flag.contains(['d', 'c']), "{SCRIPT} has xattr {flag}");
        }
    }
}
