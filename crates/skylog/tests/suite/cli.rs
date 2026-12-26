//! The real binary. Only runs that end before a window opens.

use std::process::{Command, Output};

use skylog::args::USAGE;

use crate::args::M7_3_USAGE;

fn skylog(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_skylog"))
        .args(args)
        .output()
        .unwrap()
}

#[test]
fn help_goes_to_stdout() {
    let output = skylog(&["--help"]);
    assert!(output.status.success());
    assert_eq!(String::from_utf8_lossy(&output.stdout).trim_end(), USAGE);
    assert!(output.stderr.is_empty());
}

#[test]
fn a_mistake_fails_and_says_why() {
    let output = skylog(&["--lines", "many"]);
    assert_eq!(output.status.code(), Some(1));
    assert!(output.stdout.is_empty());
    let message = String::from_utf8_lossy(&output.stderr);
    assert!(message.starts_with("skylog: --lines needs a whole number, not 'many'"));
    assert!(message.contains(USAGE));
}

// Spec M7-3, AC-3 and AC-4.

#[test]
fn m7_3_ac3_a_mistake_before_several_files_fails_and_says_why() {
    let output = skylog(&["--follow", "a.log", "b.log"]);
    assert_eq!(output.status.code(), Some(1));
    assert!(output.stdout.is_empty());
    let message = String::from_utf8_lossy(&output.stderr);
    assert!(
        message.starts_with("skylog: unknown argument '--follow'"),
        "{message}"
    );
    assert!(message.contains(USAGE), "{message}");
}

#[test]
fn m7_3_ac4_help_prints_the_usage() {
    let output = skylog(&["--help"]);
    assert!(output.status.success());
    let printed = String::from_utf8_lossy(&output.stdout);
    assert_eq!(printed.trim_end(), M7_3_USAGE);
}
