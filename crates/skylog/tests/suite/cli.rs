//! The real binary. Only runs that end before a window opens.

use std::process::{Command, Output};

use skylog::args::USAGE;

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

#[test]
fn ac2_a_second_file_fails_and_says_why() {
    let output = skylog(&["a.log", "b.log"]);
    assert_eq!(output.status.code(), Some(1));
    assert!(output.stdout.is_empty());
    let message = String::from_utf8_lossy(&output.stderr);
    assert!(message.starts_with("skylog: only one file can be opened, not also 'b.log'"));
    assert!(message.contains(USAGE));
}
