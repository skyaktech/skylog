//! The clean Mac of CI and the notes of a release, read as files: only a run
//! of the workflow shows that it works. Spec M8-3, AC-13 to AC-17.

#[cfg(target_os = "macos")]
use std::{
    env,
    ffi::OsString,
    process::{Command, Stdio},
};
use std::{
    fs,
    path::{Path, PathBuf},
};

use crate::bundle_app::repository;
#[cfg(target_os = "macos")]
use crate::{files::temp_dir, release_stand_ins::StandIns};

const WORKFLOWS: &str = ".github/workflows";
const WORKFLOW: &str = ".github/workflows/try-download.yml";
const SCRIPT: &str = "scripts/try-download.sh";
const SHARED: &str = "scripts/clean-mac.sh";

#[track_caller]
pub fn read(name: impl AsRef<Path>) -> String {
    let path = repository().join(name);
    fs::read_to_string(&path).unwrap_or_else(|error| panic!("{path:?}: {error}"))
}

/// The lines that are neither empty nor a comment, without a comment at their
/// end.
pub fn lines(text: &str) -> Vec<&str> {
    text.lines()
        .map(|line| line.split_once(" #").map_or(line, |(line, _)| line))
        .map(str::trim_end)
        .filter(|line| !line.is_empty() && !line.trim_start().starts_with('#'))
        .collect()
}

fn indent(line: &str) -> usize {
    line.len() - line.trim_start().len()
}

/// The keys right in this block of YAML, with what follows each on its line
/// and the lines below it.
pub fn entries<'a>(block: &[&'a str]) -> Vec<(&'a str, &'a str, Vec<&'a str>)> {
    let mut found: Vec<(&str, &str, Vec<&str>)> = Vec::new();
    let outer = block.first().map_or(0, |line| indent(line));
    for &line in block {
        // The items of a list may stand right below their key.
        let is_key = indent(line) == outer && !line.trim_start().starts_with("- ");
        if is_key {
            let (key, value) = line
                .trim_start()
                .split_once(':')
                .unwrap_or_else(|| panic!("no key: {line}"));
            found.push((key, value.trim(), Vec::new()));
        } else if let Some((.., below)) = found.last_mut() {
            below.push(line);
        }
    }
    found
}

/// What is below the key `name` of this block.
#[track_caller]
pub fn below<'a>(block: &[&'a str], name: &str) -> Vec<&'a str> {
    let mut entries = entries(block).into_iter();
    let entry = entries.find(|(key, ..)| *key == name);
    entry.unwrap_or_else(|| panic!("no {name} in {block:#?}")).2
}

pub fn trimmed<'a>(block: &[&'a str]) -> Vec<&'a str> {
    block.iter().map(|line| line.trim()).collect()
}

pub fn unquoted(text: &str) -> &str {
    text.trim_matches(['"', '\''])
}

/// The scripts of the repository that these lines name, as `scripts/NAME`.
fn scripts_in(lines: &[&str]) -> Vec<String> {
    lines
        .iter()
        .flat_map(|line| line.split(|c: char| !(c.is_alphanumeric() || "-_.".contains(c))))
        .filter(|word| word.ends_with(".sh"))
        .map(|word| format!("scripts/{word}"))
        .filter(|name| repository().join(name).is_file())
        .collect()
}

// AC-13

#[cfg(target_os = "macos")]
#[test]
fn m8_3_ac13_the_script_for_ci_does_nothing_on_another_mac() {
    let installed = Path::new("/Applications/Skylog.app");
    for value in [None, Some("false")] {
        let before = installed.exists();
        // If the script went on, these would keep it from doing harm.
        let stand_ins = StandIns::new();
        let tools = [
            "open",
            "osascript",
            "screencapture",
            "pkill",
            "killall",
            "mkdir",
            "mv",
            "cp",
            "rm",
            "ditto",
            "xattr",
            "spctl",
            "sudo",
        ];
        for tool in tools {
            stand_ins.add(tool, "exit 1");
        }
        let mut path = OsString::from(stand_ins.bin());
        path.push(":");
        path.push(env::var_os("PATH").expect("a PATH"));

        let home = temp_dir();
        let mut command = Command::new(repository().join(SCRIPT));
        command
            .arg(home.path().join("Skylog-1.2.3.zip"))
            .arg(home.path().join("screenshots"))
            .env("PATH", path)
            .env("HOME", home.path())
            .env_remove("GITHUB_ACTIONS")
            .current_dir(home.path())
            .stdin(Stdio::null());
        if let Some(value) = value {
            command.env("GITHUB_ACTIONS", value);
        }
        let output = command.output().expect("start the script");
        assert_eq!(output.status.code(), Some(1), "{value:?}: {output:?}");
        let message = String::from_utf8_lossy(&output.stderr);
        assert!(message.contains("GitHub Actions"), "{value:?}: {message}");
        let calls = stand_ins.calls();
        assert!(calls.is_empty(), "{value:?}: {calls:?}");
        let made = fs::read_dir(home.path()).unwrap().count();
        assert_eq!(made, 0, "{value:?}: something was made");
        assert_eq!(installed.exists(), before, "{value:?}");
    }
}

// AC-14

#[test]
fn m8_3_ac14_the_workflow_starts_by_hand_with_a_tag() {
    let text = read(WORKFLOW);
    let on = below(&lines(&text), "on");
    let inputs = below(&below(&on, "workflow_dispatch"), "inputs");
    below(&inputs, "tag");
}

#[test]
fn m8_3_ac14_the_workflow_starts_for_a_change_of_what_it_runs() {
    let text = read(WORKFLOW);
    let all = lines(&text);
    let on = below(&all, "on");
    let listed = below(&below(&on, "pull_request"), "paths");
    let paths: Vec<&str> = listed
        .iter()
        .map(|line| line.trim().strip_prefix("- ").expect("a list of paths"))
        .map(|path| unquoted(path.trim()))
        .collect();
    for path in &paths {
        assert!(repository().join(path).is_file(), "no file {path}");
    }

    let mut wanted = vec![WORKFLOW.to_owned(), SCRIPT.to_owned()];
    let mut scripts = scripts_in(&below(&all, "jobs"));
    // And those that a script takes in, or runs.
    while let Some(name) = scripts.pop() {
        if wanted.contains(&name) && name != SCRIPT {
            continue;
        }
        let text = read(&name);
        let more: Vec<&str> = lines(&text)
            .into_iter()
            .filter(|line| {
                let first = line.split_whitespace().next().unwrap_or_default();
                [".", "source", "bash"].contains(&first) || first.ends_with(".sh")
            })
            .collect();
        scripts.extend(scripts_in(&more).into_iter().filter(|new| *new != name));
        wanted.push(name);
    }
    for name in wanted {
        assert!(paths.contains(&name.as_str()), "{name} is not in {paths:?}");
    }
}

#[test]
fn m8_3_ac14_the_download_is_tried_on_a_mac() {
    let text = read(WORKFLOW);
    let jobs = below(&lines(&text), "jobs");
    let tries: Vec<_> = entries(&jobs)
        .into_iter()
        .filter(|(.., job)| job.iter().any(|line| line.contains(SCRIPT)))
        .collect();
    assert!(!tries.is_empty(), "no job runs {SCRIPT}");
    for (name, _, job) in tries {
        let on = entries(&job)
            .into_iter()
            .find(|(key, ..)| *key == "runs-on");
        assert_eq!(on.map(|(_, value, _)| value), Some("xcode-27"), "{name}");
    }
}

// AC-15

fn workflows() -> Vec<PathBuf> {
    let folder = repository().join(WORKFLOWS);
    let found: Vec<PathBuf> = fs::read_dir(&folder)
        .unwrap_or_else(|error| panic!("{folder:?}: {error}"))
        .map(|entry| entry.expect("read a folder").path())
        .collect();
    assert!(!found.is_empty(), "no workflow");
    found
}

#[test]
fn m8_3_ac15_no_workflow_has_a_secret() {
    for path in workflows() {
        assert!(!read(&path).contains("secrets."), "{path:?}");
    }
}

#[test]
fn m8_3_ac15_every_action_is_at_a_commit() {
    let mut count = 0;
    for path in workflows() {
        let text = read(&path);
        for line in lines(&text) {
            let line = line.trim().trim_start_matches("- ");
            let Some(action) = line.strip_prefix("uses:") else {
                continue;
            };
            count += 1;
            let commit = unquoted(action.trim()).split_once('@');
            let commit = commit.map_or("", |(_, commit)| commit);
            let is_hash = commit.len() == 40 && commit.chars().all(|c| c.is_ascii_hexdigit());
            assert!(is_hash, "{path:?}: {line}");
        }
    }
    assert!(count > 0, "no action in any workflow");
}

#[test]
fn m8_3_ac15_only_the_job_that_gets_the_download_may_write() {
    let text = read(WORKFLOW);
    let all = lines(&text);
    assert_eq!(trimmed(&below(&all, "permissions")), ["contents: read"]);
    let mut gets = 0;
    for (name, _, job) in entries(&below(&all, "jobs")) {
        let permissions = entries(&job)
            .into_iter()
            .find(|(key, ..)| *key == "permissions");
        if job.iter().any(|line| line.contains("gh release download")) {
            gets += 1;
            let (_, value, below) = permissions.unwrap_or_else(|| panic!("{name}: none"));
            assert_eq!(value, "", "{name}");
            assert_eq!(trimmed(&below), ["contents: write"], "{name}");
            let kept = trimmed(&job).contains(&"retention-days: 1");
            assert!(kept, "{name}: the download is kept for longer");
        } else if let Some((_, value, below)) = permissions {
            let writes = value.contains("write") || below.iter().any(|line| line.contains("write"));
            assert!(!writes, "{name} may write");
        }
    }
    assert_eq!(gets, 1, "jobs that get the download");
}

// AC-16

#[test]
fn m8_3_ac16_the_script_takes_no_way_around_macos() {
    let script = read(SCRIPT);
    let asks = lines(&script)
        .iter()
        .any(|line| line.contains("Notarized Developer ID"));
    assert!(asks, "it does not ask for the check of Apple");

    for name in [SCRIPT, SHARED] {
        let text = read(name);
        for detour in ["xattr -d", "xattr -c", "spctl --add", "--master-disable"] {
            assert!(!text.contains(detour), "{name} has {detour}");
        }
        // The same with other options before it, as in `xattr -r -d`.
        for (at, _) in text.match_indices("xattr ") {
            let flags = text[at..].split_whitespace().skip(1);
            for flag in flags.take_while(|word| word.starts_with('-')) {
                assert!(!flag.contains(['d', 'c']), "{name} has xattr {flag}");
            }
        }
    }
}

// AC-17

#[test]
fn m8_3_ac17_the_notes_say_what_is_needed_and_how_to_open_it() {
    let notes = read(".github/release-notes.md");
    for text in ["Apple silicon", "macOS 14", "zip"] {
        assert!(notes.contains(text), "no {text}: {notes}");
    }
    assert!(notes.to_lowercase().contains("open"), "{notes}");
}

#[test]
fn m8_3_ac17_nobody_is_sent_past_a_warning() {
    for name in [".github/release-notes.md", "README.md"] {
        let text = read(name).to_lowercase().replace('-', " ");
        for detour in ["system settings", "right click", "control click"] {
            assert!(!text.contains(detour), "{name} has {detour}");
        }
    }
}
