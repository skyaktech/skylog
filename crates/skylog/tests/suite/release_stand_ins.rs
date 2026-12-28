//! Stand-ins for the tools that sign, and that talk to Apple and GitHub. Each
//! notes how it was called. Spec M8-3.

#![cfg(target_os = "macos")]

use std::{fs, os::unix::fs::PermissionsExt, path::PathBuf};

use tempfile::TempDir;

use crate::files::temp_dir;

/// The name of a tool, then its arguments.
pub type Call = Vec<String>;

/// A folder of stand-ins, and one file with all their calls in order.
pub struct StandIns {
    dir: TempDir,
}

impl StandIns {
    pub fn new() -> Self {
        let dir = temp_dir();
        fs::create_dir(dir.path().join("bin")).expect("make a folder");
        Self { dir }
    }

    /// The folder to put first in `PATH`.
    pub fn bin(&self) -> PathBuf {
        self.dir.path().join("bin")
    }

    /// A place for a file that a stand-in keeps.
    pub fn file(&self, name: &str) -> PathBuf {
        self.dir.path().join(name)
    }

    /// The text of a stand-in that notes `name` and the words of `noted`, as
    /// bash writes them, and then does `body`.
    pub fn script(&self, name: &str, noted: &str, body: &str) -> String {
        let calls = self.file("calls");
        let calls = calls.display();
        format!(
            "#!/bin/bash\n{{ printf '%s' {name}; printf '\\t%s' {noted}; echo; }} >>'{calls}'\n{body}\n"
        )
    }

    /// Puts a stand-in for the tool `name` into the folder.
    pub fn add(&self, name: &str, body: &str) {
        let path = self.bin().join(name);
        fs::write(&path, self.script(name, "\"$@\"", body)).expect("write a stand-in");
        let mode = fs::Permissions::from_mode(0o755);
        fs::set_permissions(&path, mode).expect("make it a program");
    }

    /// All calls so far, the first one first.
    pub fn calls(&self) -> Vec<Call> {
        let noted = fs::read_to_string(self.file("calls")).unwrap_or_default();
        noted
            .lines()
            .map(|line| line.split('\t').map(str::to_owned).collect())
            .collect()
    }
}

/// Whether the call starts with these words.
pub fn is(call: &[String], words: &[&str]) -> bool {
    call.len() >= words.len() && call.iter().zip(words).all(|(found, word)| found == word)
}

/// Whether one of the arguments is `word`.
pub fn has(call: &[String], word: &str) -> bool {
    call.iter().any(|found| found == word)
}

/// The value of an option, given as `--name value` or `--name=value`.
pub fn option<'a>(call: &'a [String], name: &str) -> Option<&'a str> {
    call.iter().enumerate().find_map(|(at, word)| {
        if word == name {
            call.get(at + 1).map(String::as_str)
        } else {
            word.strip_prefix(name)?.strip_prefix('=')
        }
    })
}

/// Where the one call that starts with these words is.
#[track_caller]
pub fn only(calls: &[Call], words: &[&str]) -> usize {
    let found: Vec<_> = (0..calls.len())
        .filter(|&at| is(&calls[at], words))
        .collect();
    assert_eq!(found.len(), 1, "calls of {words:?} in {calls:#?}");
    found[0]
}
