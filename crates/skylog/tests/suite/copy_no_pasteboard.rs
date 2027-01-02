//! The change count of the clipboard in a process that macOS gives no general
//! pasteboard. Spec 95, AC-1 to AC-4.
//!
//! Nothing here reads or writes the clipboard of the system: it is asked only
//! if there is a pasteboard, and for its count.

use std::{
    env,
    ffi::OsStr,
    process::{Command, Output},
};

use skylog::app;

/// What tells if a process has a general pasteboard, without Skylog.
const PROBE: [&str; 5] = [
    "/usr/bin/osascript",
    "-l",
    "JavaScript",
    "-e",
    r#"ObjC.import("AppKit"); $.NSPasteboard.generalPasteboard.isNil()"#,
];
/// What hides the pasteboard from a command and from all that it starts.
const PROFILE: &str =
    r#"(version 1)(allow default)(deny mach-lookup (global-name "com.apple.pasteboard.1"))"#;
/// What `objc2-app-kit` writes when it panics for the missing pasteboard.
const MESSAGE: &str = "unexpected NULL returned from +[NSPasteboard generalPasteboard]";
/// The test that runs again in the sandbox.
const PLAIN_TEST: &str =
    "copy_no_pasteboard::ac1_ac2_the_count_is_known_only_where_a_pasteboard_is_there";

/// Starts `program` in the sandbox and waits for its end.
#[track_caller]
fn in_sandbox(program: impl AsRef<OsStr>, arguments: &[&str]) -> Output {
    Command::new("/usr/bin/sandbox-exec")
        .args(["-p", PROFILE])
        .arg(program)
        .args(arguments)
        .output()
        .expect("start sandbox-exec")
}

/// All that a command told.
fn told(output: &Output) -> String {
    format!(
        "{}\nstdout:\n{}\nstderr:\n{}",
        output.status,
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    )
}

/// Whether the probe that gave `output` found a pasteboard.
#[track_caller]
fn has_pasteboard(output: &Output) -> bool {
    // It prints whether the pasteboard is missing.
    match (output.status.success(), &output.stdout[..]) {
        (true, b"false\n") => true,
        (true, b"true\n") => false,
        _ => panic!("the probe does not tell: {}", told(output)),
    }
}

#[test]
fn ac1_ac2_the_count_is_known_only_where_a_pasteboard_is_there() {
    let output = Command::new(PROBE[0])
        .args(&PROBE[1..])
        .output()
        .expect("start the probe");
    let there = has_pasteboard(&output);
    for call in ["first", "second"] {
        let count = app::clipboard_count();
        assert_eq!(
            count.is_some(),
            there,
            "the {call} call gave {count:?}, a pasteboard is there: {there}"
        );
    }
}

#[test]
fn ac3_ac4_without_a_pasteboard_the_count_is_none_and_the_message_comes_at_most_once() {
    let output = in_sandbox("/usr/bin/true", &[]);
    if !output.status.success() {
        let nested = String::from_utf8_lossy(&output.stderr).contains("sandbox_apply");
        assert!(nested, "sandbox-exec fails: {}", told(&output));
        println!("skipped: no sandbox in a sandbox");
        return;
    }

    let output = in_sandbox(PROBE[0], &PROBE[1..]);
    assert!(
        !has_pasteboard(&output),
        "the sandbox no longer hides the pasteboard: {}",
        told(&output)
    );

    let tests = env::current_exe().expect("the binary of the tests");
    let output = in_sandbox(tests, &["--exact", PLAIN_TEST, "--nocapture"]);
    let passed = String::from_utf8_lossy(&output.stdout).contains("1 passed");
    assert!(
        output.status.success() && passed,
        "AC-3, {PLAIN_TEST} in the sandbox: {}",
        told(&output)
    );

    let messages = String::from_utf8_lossy(&output.stderr)
        .matches(MESSAGE)
        .count();
    assert!(
        messages <= 1,
        "AC-4, the message came {messages} times: {}",
        told(&output)
    );
}
