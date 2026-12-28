//! The cask that `scripts/make-cask.sh` prints, read as text: no test runs
//! `brew`. Spec M8-5, AC-1 to AC-6.

#![cfg(target_os = "macos")]

use std::{
    ffi::OsStr,
    fs,
    process::{Command, Output, Stdio},
};

use crate::{bundle_app::repository, files::temp_dir};

const VERSION: &str = "1.2.3";
/// The script only reads the bytes of the zip. These have a known checksum,
/// the example of the standard for SHA-256.
const ZIP: &[u8] = b"abc";
const SUM: &str = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";

fn make_cask<S: AsRef<OsStr>>(args: &[S]) -> Output {
    let script = repository().join("scripts/make-cask.sh");
    Command::new(&script)
        .args(args)
        .stdin(Stdio::null())
        .output()
        .unwrap_or_else(|error| panic!("{script:?} does not start: {error}"))
}

/// The cask for `version` and a zip of these bytes.
#[track_caller]
pub fn cask_of(version: &str, zip: &[u8], address: Option<&str>) -> String {
    let dir = temp_dir();
    let path = dir.path().join(format!("Skylog-{version}.zip"));
    fs::write(&path, zip).unwrap();
    let mut args = vec![version, path.to_str().unwrap()];
    args.extend(address);
    let output = make_cask(&args);
    assert_eq!(output.status.code(), Some(0), "{output:?}");
    String::from_utf8(output.stdout).expect("a cask in UTF-8")
}

#[track_caller]
fn cask() -> String {
    cask_of(VERSION, ZIP, None)
}

/// The lines whose first word starts with `start`, without their indent.
fn starting<'a>(cask: &'a str, start: &str) -> Vec<&'a str> {
    let lines = cask.lines().map(str::trim);
    lines.filter(|line| line.starts_with(start)).collect()
}

#[track_caller]
fn assert_lines(cask: &str, expected: &[&str]) {
    for line in expected {
        let has_line = cask.lines().any(|found| found.trim() == *line);
        assert!(has_line, "no line '{line}' in: {cask}");
    }
}

// AC-1

#[test]
fn m8_5_ac1_a_first_argument_that_is_no_version() {
    let dir = temp_dir();
    let zip = dir.path().join("Skylog-1.2.3.zip");
    fs::write(&zip, ZIP).unwrap();
    let zip = zip.to_str().unwrap();
    for args in [&["v1.2.3", zip][..], &["1.2", zip], &["1.2.3.4", zip], &[]] {
        let output = make_cask(args);
        assert_eq!(output.status.code(), Some(2), "{args:?}: {output:?}");
        let message = String::from_utf8_lossy(&output.stderr);
        assert!(message.contains("three numbers"), "{args:?}: {message}");
        assert!(output.stdout.is_empty(), "{args:?}: {output:?}");
    }
}

#[test]
fn m8_5_ac1_a_zip_that_is_not_there() {
    let dir = temp_dir();
    let zip = dir.path().join("not-there.zip");
    let output = make_cask(&[OsStr::new(VERSION), zip.as_os_str()]);
    assert_eq!(output.status.code(), Some(1), "{output:?}");
    let message = String::from_utf8_lossy(&output.stderr);
    assert!(message.contains("not-there.zip"), "{message}");
    assert!(output.stdout.is_empty(), "{output:?}");
}

// AC-2

#[test]
fn m8_5_ac2_the_cask_is_valid_ruby() {
    let dir = temp_dir();
    let path = dir.path().join("skylog.rb");
    let address = "file:///tmp/Skylog-1.2.3.zip";
    for cask in [cask(), cask_of(VERSION, ZIP, Some(address))] {
        assert!(!cask.trim().is_empty(), "nothing on stdout");
        fs::write(&path, &cask).unwrap();
        let output = Command::new("/usr/bin/ruby")
            .arg("-c")
            .arg(&path)
            .output()
            .expect("start ruby");
        assert!(output.status.success(), "{output:?}\n{cask}");
    }
}

#[test]
fn m8_5_ac2_the_cask_tells_what_it_installs() {
    let sum = format!("sha256 \"{SUM}\"");
    let expected = [
        "cask \"skylog\" do",
        "version \"1.2.3\"",
        &sum,
        "name \"Skylog\"",
        "desc \"Fast viewer for huge log files\"",
        "homepage \"https://github.com/skyaktech/skylog\"",
    ];
    assert_lines(&cask(), &expected);
}

// AC-3

#[test]
fn m8_5_ac3_the_zip_comes_from_the_release() {
    let cask = cask();
    let expected = "url \"https://github.com/skyaktech/skylog/releases/download/v#{version}/Skylog-#{version}.zip\"";
    assert_eq!(starting(&cask, "url"), [expected], "{cask}");
}

#[test]
fn m8_5_ac3_the_zip_comes_from_the_given_address() {
    let cask = cask_of(VERSION, ZIP, Some("file:///tmp/Skylog-1.2.3.zip"));
    let expected = "url \"file:///tmp/Skylog-1.2.3.zip\"";
    assert_eq!(starting(&cask, "url"), [expected], "{cask}");
}

// AC-4

#[test]
fn m8_5_ac4_what_mac_it_takes_and_the_app() {
    let expected = [
        "depends_on arch: :arm64",
        "depends_on macos: :sonoma",
        "app \"Skylog.app\"",
    ];
    assert_lines(&cask(), &expected);
}

// AC-5

#[test]
fn m8_5_ac5_the_command_is_a_script_that_starts_the_app() {
    let cask = cask();
    let start = "command_wrapper \"skylog\", content:";
    let wrappers = starting(&cask, "command_wrapper");
    assert_eq!(wrappers.len(), 1, "{cask}");
    let content = wrappers[0].strip_prefix(start);
    let content = content.unwrap_or_else(|| panic!("no '{start}' in: {cask}"));
    // The word that ends the content. In single quotes, Ruby would not fill in
    // `appdir`.
    let end = content.trim().trim_start_matches("<<~");
    assert!(!end.starts_with('\''), "{cask}");
    let end = end.trim_matches('"');

    let lines = cask.lines().map(str::trim);
    let after: Vec<&str> = lines
        .skip_while(|line| !line.starts_with(start))
        .skip(1)
        .take(3)
        .collect();
    let expected = [
        "#!/bin/sh",
        r##"exec '#{appdir}/Skylog.app/Contents/MacOS/skylog' "$@""##,
        end,
    ];
    assert_eq!(after, expected, "{cask}");
}

#[test]
fn m8_5_ac5_homebrew_writes_the_script_by_itself() {
    let cask = cask();
    assert!(!cask.trim().is_empty(), "nothing on stdout");
    for start in ["binary", "preflight", "postflight"] {
        let found = starting(&cask, start);
        assert!(found.is_empty(), "{found:?} in: {cask}");
    }
}

// AC-6

#[test]
fn m8_5_ac6_homebrew_only_asks_skylog_to_quit() {
    let cask = cask();
    let expected = "uninstall quit: \"tech.skyak.skylog\"";
    assert_eq!(starting(&cask, "uninstall"), [expected], "{cask}");
    let code: Vec<&str> = cask
        .lines()
        .filter(|line| !line.trim_start().starts_with("# "))
        .collect();
    let code = code.join("\n");
    for word in code.split(|c: char| !c.is_alphanumeric()) {
        let forces = ["signal", "script", "delete", "launchctl"].contains(&word);
        // Also `pkill` and `killall`.
        assert!(!forces && !word.contains("kill"), "{word} in: {cask}");
    }
}

#[test]
fn m8_5_ac6_zap_takes_only_what_skylog_keeps() {
    let cask = cask();
    let expected = "zap trash: \"~/Library/Application Support/skylog\"";
    assert_eq!(starting(&cask, "zap"), [expected], "{cask}");
}
