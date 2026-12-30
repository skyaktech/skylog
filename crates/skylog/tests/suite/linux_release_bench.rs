//! What the script for the benches on Linux refuses. Spec M9-4, AC-8. No test
//! runs a bench or starts a container.

use std::{
    env,
    ffi::{OsStr, OsString},
    path::Path,
    process::{Command, Output, Stdio},
};

use crate::{
    bundle_app::{repository, tool},
    files::{temp_dir, write_file},
    linux_look::programs_without,
    release_stand_ins::{StandIns, has, is},
};

const SCRIPT: &str = "scripts/bench-linux.sh";

/// Asserts that the script refuses with a message that has `text`, and writes
/// nothing that git sees.
#[track_caller]
fn assert_refused(path: &OsStr, dri: &Path, text: &str) {
    let status = || -> Vec<u8> {
        let root = repository();
        let root = root.to_str().unwrap();
        tool(
            "git",
            ["--no-optional-locks", "-C", root, "status", "--porcelain"],
        )
        .stdout
    };
    let before = status();
    let start = temp_dir();
    let output: Output = Command::new(repository().join(SCRIPT))
        .args(["-p", "skylog"])
        .env("PATH", path)
        .env("DRI_FOLDER", dri)
        .current_dir(start.path())
        .stdin(Stdio::null())
        .output()
        .unwrap_or_else(|error| panic!("{SCRIPT} does not start: {error}"));
    assert_eq!(output.status.code(), Some(1), "{output:?}");
    let message = String::from_utf8_lossy(&output.stderr);
    assert!(message.contains(text), "no '{text}': {message}");
    assert_eq!(status(), before, "git sees a change");
}

#[test]
fn m9_4_ac8_a_machine_without_docker() {
    let dri = temp_dir();
    write_file(&dri, "renderD128", b"");
    let programs = programs_without("docker");
    assert_refused(programs.path().as_os_str(), dri.path(), "docker");
}

#[test]
fn m9_4_ac8_a_machine_without_a_gpu() {
    let empty = temp_dir();
    // A screen, but nothing that draws.
    let only_a_card = temp_dir();
    write_file(&only_a_card, "card0", b"");
    let missing = empty.path().join("not there");
    for dri in [empty.path(), only_a_card.path(), &missing] {
        let stand_ins = StandIns::new();
        stand_ins.add("docker", "exit 0");
        stand_ins.add("cargo", "exit 0");
        let mut path = OsString::from(stand_ins.bin());
        path.push(":");
        path.push(env::var_os("PATH").expect("a PATH"));
        assert_refused(&path, dri, "GPU");
        for call in stand_ins.calls() {
            let runs = is(&call, &["cargo"]) || has(&call, "run") || has(&call, "exec");
            assert!(!runs, "{call:?}");
        }
    }
}
