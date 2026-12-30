//! The commands of README.md that give the command `skylog`. Spec M8-4, AC-8.

#[cfg(target_os = "macos")]
use std::{
    env,
    ffi::OsString,
    fs,
    path::Path,
    process::{Command, Stdio},
};

#[cfg(target_os = "macos")]
use skylog::args::USAGE;

use crate::readme_parts::{commands, part, readme, section};
#[cfg(target_os = "macos")]
use crate::{
    bundle_app::Made, cli::command, files::temp_dir, readme_parts::blocks,
    release_stand_ins::StandIns,
};

/// The part of a section that is for the Mac.
const MAC: &str = "On a Mac";
const BIN: &str = "/usr/local/bin";
#[cfg(target_os = "macos")]
const APPLICATIONS: &str = "/Applications";

#[cfg(target_os = "macos")]
#[test]
fn m8_4_ac8_the_commands_of_the_download_give_skylog() {
    // Homebrew would install Skylog on this Mac.
    let script: String = blocks(&part(&section(&readme(), "Download it"), MAC))
        .into_iter()
        .filter(|block| !block.contains("brew install"))
        .collect();
    assert!(script.contains(BIN), "nothing for {BIN}: {script}");

    let made = Made::with(Path::new(env!("CARGO_BIN_EXE_skylog")));
    let applications = made.path.parent().unwrap();
    let home = temp_dir();
    let bin = home.path().join("bin");
    fs::create_dir(&bin).unwrap();
    let script = script
        .replace(BIN, bin.to_str().unwrap())
        .replace(APPLICATIONS, applications.to_str().unwrap());

    // It takes the place of `sudo`, and only runs what it is given.
    let stand_ins = StandIns::new();
    stand_ins.add("sudo", "exec \"$@\"");
    stand_ins.add("brew", "exit 1");
    let mut path = OsString::from(stand_ins.bin());
    path.push(":");
    path.push(env::var_os("PATH").expect("a PATH"));

    let output = Command::new("/bin/sh")
        .args(["-e", "-c", &script])
        .env("PATH", path)
        .env("HOME", home.path())
        .current_dir(home.path())
        .stdin(Stdio::null())
        .output()
        .expect("start a shell");
    assert_eq!(output.status.code(), Some(0), "{script}\n{output:?}");

    let skylog = bin.join("skylog");
    let output = command(&skylog, home.path())
        .arg("--help")
        .output()
        .unwrap_or_else(|error| panic!("{skylog:?} does not start: {error}"));
    assert_eq!(output.status.code(), Some(0), "{output:?}");
    assert_eq!(String::from_utf8_lossy(&output.stdout).trim_end(), USAGE);
}

#[test]
fn m8_4_ac8_sudo_is_only_for_the_folder_of_the_command() {
    let readme = readme();
    let of_the_mac = |name| commands(&part(&section(&readme, name), MAC));
    let commands = [of_the_mac("Download it"), of_the_mac("Build it")].concat();
    let mut count = 0;
    for command in &commands {
        let writes = command.contains(BIN);
        assert_eq!(command.starts_with("sudo "), writes, "{command}");
        count += usize::from(writes);
    }
    assert!(count > 0, "nothing for {BIN} in {commands:#?}");
}
