//! What the script to look at the window on Linux refuses, and what a
//! developer reads about it. Spec M9-2, AC-20 and AC-21. The script runs only
//! with a stand-in for `docker`, or without one.

use std::{
    env,
    ffi::{OsStr, OsString},
    fs,
    os::unix::fs::symlink,
    process::{Command, Output, Stdio},
};

use tempfile::TempDir;

use crate::{
    bundle_app::repository,
    files::temp_dir,
    readme_parts::{items, one_line, section, text_of},
    release_stand_ins::StandIns,
};

const SCRIPT: &str = "scripts/look-linux.sh";

// AC-20

/// Runs the script with this `PATH` to its end, with nothing to read.
#[track_caller]
fn look(path: &OsStr, args: &[&str]) -> Output {
    let home = temp_dir();
    let output = Command::new(repository().join(SCRIPT))
        .args(args)
        .env_clear()
        .env("PATH", path)
        .env("HOME", home.path())
        .current_dir(home.path())
        .stdin(Stdio::null())
        .output();
    output.unwrap_or_else(|error| panic!("{SCRIPT} does not start: {error}"))
}

/// Asserts that the script tells how it is used, and starts no container.
#[track_caller]
fn assert_wrong_use(args: &[&str], culprit: &str) {
    let stand_ins = StandIns::new();
    stand_ins.add("docker", "exit 0");
    let mut path = OsString::from(stand_ins.bin());
    path.push(":");
    path.push(env::var_os("PATH").expect("a PATH"));
    let output = look(&path, args);
    assert_eq!(output.status.code(), Some(2), "{args:?}: {output:?}");
    let message = String::from_utf8_lossy(&output.stderr);
    for text in [
        culprit,
        "look-linux.sh",
        "--display",
        "--no-fonts",
        "--home",
    ] {
        assert!(message.contains(text), "{args:?}: no '{text}': {message}");
    }
    assert!(stand_ins.calls().is_empty(), "{:?}", stand_ins.calls());
}

#[test]
fn m9_2_ac20_an_option_it_does_not_know() {
    assert_wrong_use(&["--nonsense"], "--nonsense");
    assert_wrong_use(&["--no-fonts", "--nonsense"], "--nonsense");
}

#[test]
fn m9_2_ac20_a_display_that_is_neither() {
    assert_wrong_use(&["--display", "mir"], "mir");
}

/// All programs of the system but `missing`, in one folder.
pub fn programs_without(missing: &str) -> TempDir {
    let dir = temp_dir();
    for folder in ["/usr/bin", "/bin"] {
        for entry in fs::read_dir(folder).expect("list the programs") {
            let entry = entry.expect("a program");
            let place = dir.path().join(entry.file_name());
            if entry.file_name() != missing && !place.is_symlink() {
                symlink(entry.path(), place).expect("make a link");
            }
        }
    }
    dir
}

#[test]
fn m9_2_ac20_a_machine_without_docker() {
    let programs = programs_without("docker");
    let output = look(programs.path().as_os_str(), &[]);
    let code = output.status.code();
    assert!(code.is_some_and(|code| code != 0), "{output:?}");
    let message = String::from_utf8_lossy(&output.stderr);
    assert!(message.contains("docker"), "no 'docker': {message}");
}

// AC-21

#[test]
fn m9_2_ac21_how_to_look_at_the_app_on_linux() {
    let text = one_line(&section(&text_of("AGENTS.md"), "Look at the running app"));
    for expected in [
        "Linux",
        "scripts/look-linux.sh",
        "--display",
        "--no-fonts",
        "--home",
        "Docker",
        "screenshot",
    ] {
        assert!(text.contains(expected), "no '{expected}' in: {text}");
    }
}

#[test]
fn m9_2_ac21_the_rules_for_tests_of_the_title_bar() {
    let rules = items(&section(&text_of("AGENTS.md"), "Tests"));
    for words in [
        &["simulate_window_decorations_change", "title bar"][..],
        &["title bar", "mouse button", "free part"],
    ] {
        let mut rules = rules.iter();
        let found = rules.any(|rule| words.iter().all(|word| rule.contains(word)));
        assert!(found, "no rule with {words:?}");
    }
}
