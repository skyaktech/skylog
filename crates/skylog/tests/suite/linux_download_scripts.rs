//! The scripts that get the tools for an AppImage, and that try the downloads
//! for Linux. Spec M9-3, AC-14 and AC-15. They run only with stand-ins for
//! `curl` and `docker`: nothing is fetched, and no container is started.

use std::collections::BTreeSet;
#[cfg(target_os = "linux")]
use std::{
    env,
    ffi::{OsStr, OsString},
    path::Path,
    process::{Command, Output, Stdio},
};

use crate::release_files::{lines, read};
#[cfg(target_os = "linux")]
use crate::{
    bundle_app::repository,
    files::{temp_dir, write_file},
    linux_look::programs_without,
    release_stand_ins::StandIns,
};

const GET: &str = "scripts/get-appimage-tools.sh";
#[cfg(target_os = "linux")]
const TRY: &str = "scripts/try-linux.sh";

/// Runs a script of the repository to its end, from an empty folder.
#[cfg(target_os = "linux")]
#[track_caller]
fn run<S: AsRef<OsStr>>(script: &str, path: &OsStr, args: &[S]) -> Output {
    let start = temp_dir();
    let output = Command::new(repository().join(script))
        .args(args)
        .env("PATH", path)
        .current_dir(start.path())
        .stdin(Stdio::null())
        .output();
    output.unwrap_or_else(|error| panic!("{script} does not start: {error}"))
}

/// `PATH` with the stand-ins first.
#[cfg(target_os = "linux")]
fn path_with(stand_ins: &StandIns) -> OsString {
    let mut path = OsString::from(stand_ins.bin());
    path.push(":");
    path.push(env::var_os("PATH").expect("a PATH"));
    path
}

// AC-14

/// Writes a few bytes wherever `curl` is asked to: to each file of `-o`, to a
/// file with the name of the URL for `-O`, or else to stdout.
#[cfg(target_os = "linux")]
const CURL: &str = r#"
give() { echo 'other bytes' >"$1"; }
url='' named='' written=''
while [ $# -gt 0 ]; do
  case "$1" in
    --output) give "$2"; written=1; shift ;;
    --output=*) give "${1#*=}"; written=1 ;;
    --remote-name) named=1 ;;
    --*) ;;
    -*o) give "$2"; written=1; shift ;;
    -*O*) named=1 ;;
    http*) url="$1" ;;
  esac
  shift
done
[ -z "$named" ] || { give "${url##*/}"; written=1; }
[ -n "$written" ] || echo 'other bytes'
"#;

/// Stand-ins for `curl` and, with another architecture, for `uname`.
#[cfg(target_os = "linux")]
fn stand_ins_for_get(arch: &str) -> StandIns {
    let stand_ins = StandIns::new();
    stand_ins.add("curl", CURL);
    stand_ins.add("wget", "exit 1");
    stand_ins.add("uname", &format!("echo {arch}"));
    stand_ins
}

#[cfg(target_os = "linux")]
#[track_caller]
fn assert_other_bytes_refused(arch: &str, folder: &Path) {
    let stand_ins = stand_ins_for_get(arch);
    let output = run(GET, &path_with(&stand_ins), &[folder]);
    let code = output.status.code();
    assert!(code.is_some_and(|code| code != 0), "{output:?}");
    let message = String::from_utf8_lossy(&output.stderr);
    assert!(message.contains("SHA-256"), "no 'SHA-256': {message}");
    for name in ["appimagetool", "runtime"] {
        assert!(!folder.join(name).exists(), "{name} is still there");
    }

    let calls = stand_ins.calls();
    let urls: Vec<&String> = calls
        .iter()
        .filter(|call| call[0] == "curl")
        .flatten()
        .filter(|word| word.starts_with("http"))
        .collect();
    assert!(!urls.is_empty(), "nothing was asked of curl: {calls:?}");
    for url in urls {
        assert!(url.contains(arch), "not for {arch}: {url}");
    }
}

#[cfg(target_os = "linux")]
#[test]
fn m9_3_ac14_a_file_with_another_sum() {
    for arch in ["x86_64", "aarch64"] {
        let dir = temp_dir();
        assert_other_bytes_refused(arch, dir.path());
        assert_other_bytes_refused(arch, &dir.path().join("not there"));
    }
}

#[cfg(target_os = "linux")]
#[test]
fn m9_3_ac14_no_argument() {
    let stand_ins = stand_ins_for_get("x86_64");
    let output = run::<&str>(GET, &path_with(&stand_ins), &[]);
    assert_eq!(output.status.code(), Some(2), "{output:?}");
    let message = String::from_utf8_lossy(&output.stderr);
    let usage = "get-appimage-tools.sh FOLDER";
    assert!(message.contains(usage), "no '{usage}': {message}");
    let calls = stand_ins.calls();
    assert!(!calls.iter().any(|call| call[0] == "curl"), "{calls:?}");
}

#[test]
fn m9_3_ac14_the_versions_and_the_four_sums() {
    let text = read(GET);
    let lines = lines(&text);
    for word in [
        "curl",
        "appimagetool",
        "1.9.1",
        "type2-runtime",
        "20251108",
        "x86_64",
        "aarch64",
    ] {
        let has_word = lines.iter().any(|line| line.contains(word));
        assert!(has_word, "{GET} has no '{word}'");
    }
    let sums: BTreeSet<&str> = lines
        .iter()
        .flat_map(|line| line.split(|c: char| !c.is_ascii_alphanumeric()))
        .filter(|word| word.len() == 64 && word.chars().all(|c| c.is_ascii_hexdigit()))
        .collect();
    assert_eq!(sums.len(), 4, "{sums:?}");
}

// AC-15

/// Asserts that the script refuses `args` with `code` and a message that has
/// `text`, and asks nothing of docker.
#[cfg(target_os = "linux")]
#[track_caller]
fn assert_not_tried(args: &[&str], code: i32, text: &str) {
    let stand_ins = StandIns::new();
    stand_ins.add("docker", "exit 0");
    let output = run(TRY, &path_with(&stand_ins), args);
    assert_eq!(output.status.code(), Some(code), "{args:?}: {output:?}");
    let message = String::from_utf8_lossy(&output.stderr);
    assert!(message.contains(text), "{args:?}: no '{text}': {message}");
    let calls = stand_ins.calls();
    assert!(calls.is_empty(), "{args:?}: {calls:?}");
}

#[cfg(target_os = "linux")]
const USAGE: &str = "try-linux.sh IMAGE FOLDER_FOR_SCREENSHOTS FILE...";

#[cfg(target_os = "linux")]
#[test]
fn m9_3_ac15_fewer_than_three_arguments() {
    let dir = temp_dir();
    let folder = dir.path().to_str().unwrap();
    for args in [&[][..], &["ubuntu:24.04"], &["ubuntu:24.04", folder]] {
        assert_not_tried(args, 2, USAGE);
    }
}

#[cfg(target_os = "linux")]
#[test]
fn m9_3_ac15_a_file_of_another_kind() {
    let dir = temp_dir();
    let folder = dir.path().to_str().unwrap();
    let good = write_file(&dir, "Skylog-1.2.3-linux-x86_64.tar.gz", b"some bytes");
    let good = good.to_str().unwrap();
    for name in ["Skylog-1.2.3.zip", "Skylog.tar", "Skylog.AppImage.txt"] {
        let bad = write_file(&dir, name, b"some bytes");
        let bad = bad.to_str().unwrap();
        assert_not_tried(&["ubuntu:24.04", folder, bad], 2, USAGE);
        // Nor is the one before it.
        assert_not_tried(&["ubuntu:24.04", folder, good, bad], 2, USAGE);
    }
}

#[cfg(target_os = "linux")]
#[test]
fn m9_3_ac15_a_file_that_is_not_there() {
    let dir = temp_dir();
    let folder = dir.path().to_str().unwrap();
    let good = write_file(&dir, "Skylog-1.2.3-linux-x86_64.tar.gz", b"some bytes");
    let good = good.to_str().unwrap();
    for name in ["nothing-here.tar.gz", "nothing-here.AppImage"] {
        let missing = dir.path().join(name);
        let missing = missing.to_str().unwrap();
        assert_not_tried(&["ubuntu:24.04", folder, missing], 1, missing);
        assert_not_tried(&["ubuntu:24.04", folder, good, missing], 1, missing);
    }
}

#[cfg(target_os = "linux")]
#[test]
fn m9_3_ac15_a_machine_without_docker() {
    let dir = temp_dir();
    let file = write_file(&dir, "Skylog-1.2.3-linux-x86_64.tar.gz", b"some bytes");
    let folder = dir.path().join("screenshots");
    let programs = programs_without("docker");
    let args = [OsStr::new("ubuntu:24.04"), folder.as_ref(), file.as_ref()];
    let output = run(TRY, programs.path().as_os_str(), &args);
    let code = output.status.code();
    assert!(code.is_some_and(|code| code != 0), "{output:?}");
    let message = String::from_utf8_lossy(&output.stderr);
    assert!(message.contains("docker"), "no 'docker': {message}");
}
