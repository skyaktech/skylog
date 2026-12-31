//! The script that makes `Skylog.app`, and the files of the bundle. Spec M8-2,
//! AC-1 to AC-7. No test here may run the script of this repository without
//! `SKYLOG_BINARY`: it would build a release.

#[cfg(target_os = "macos")]
use std::process::Stdio;
use std::{
    ffi::OsStr,
    fs,
    path::{Path, PathBuf},
    process::{Command, Output},
};

#[cfg(target_os = "macos")]
use skylog::args::USAGE;
#[cfg(target_os = "macos")]
use tempfile::TempDir;

#[cfg(target_os = "macos")]
use crate::{cli::command, files::temp_dir};

#[cfg(target_os = "macos")]
const NAME: &str = "Skylog.app";
#[cfg(target_os = "macos")]
const BINARY: &str = "SKYLOG_BINARY";

/// What the bundle has, sorted.
#[cfg(target_os = "macos")]
const FILES: [&str; 7] = [
    "Contents/Info.plist",
    "Contents/MacOS/skylog",
    "Contents/Resources/Assets.car",
    "Contents/Resources/LICENSE",
    "Contents/Resources/Skylog.icns",
    "Contents/Resources/THIRD-PARTY-LICENSES.txt",
    "Contents/_CodeSignature/CodeResources",
];

/// The folder of the repository.
pub fn repository() -> PathBuf {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    fs::canonicalize(root).expect("the repository")
}

/// A small program to give to the script, in `dir`.
#[cfg(target_os = "macos")]
fn small_program(dir: &TempDir) -> PathBuf {
    let path = dir.path().join("given");
    fs::copy("/usr/bin/true", &path).expect("copy a small program");
    path
}

/// The script with `binary` as the given binary, not yet started.
#[cfg(target_os = "macos")]
fn script(binary: &Path) -> Command {
    let mut command = Command::new(repository().join("scripts/make-app.sh"));
    command.env(BINARY, binary).stdin(Stdio::null());
    command
}

fn run(command: &mut Command) -> Output {
    command
        .output()
        .unwrap_or_else(|error| panic!("{command:?} does not start: {error}"))
}

/// Runs a tool of macOS. Asserts that it succeeds.
#[track_caller]
pub fn tool<S: AsRef<OsStr>>(program: &str, args: impl IntoIterator<Item = S>) -> Output {
    let mut command = Command::new(program);
    let output = run(command.args(args));
    assert!(output.status.success(), "{command:?}: {output:?}");
    output
}

/// Asserts that the script succeeded and that its last line on stdout is the
/// full path of the bundle in `folder`.
#[cfg(target_os = "macos")]
#[track_caller]
fn assert_made(output: &Output, folder: &Path) {
    assert_eq!(output.status.code(), Some(0), "{output:?}");
    let stdout = String::from_utf8_lossy(&output.stdout);
    let last = Path::new(stdout.lines().last().expect("nothing on stdout"));
    assert!(last.is_absolute(), "not a full path: {last:?}");
    assert_eq!(last.file_name(), Some(OsStr::new(NAME)));
    assert!(last.is_dir(), "no folder {last:?}");
    // The folder for temporary files is reached through a link.
    let expected = fs::canonicalize(folder.join(NAME)).expect("no bundle in the folder");
    assert_eq!(fs::canonicalize(last).unwrap(), expected);
}

/// A bundle in a folder of its own.
#[cfg(target_os = "macos")]
pub struct Made {
    _dir: TempDir,
    pub path: PathBuf,
}

#[cfg(target_os = "macos")]
impl Made {
    /// With a small program as its binary.
    #[track_caller]
    pub fn new() -> Self {
        let given = temp_dir();
        Self::with(&small_program(&given))
    }

    #[track_caller]
    pub fn with(binary: &Path) -> Self {
        let dir = temp_dir();
        let output = run(script(binary).arg(dir.path()));
        assert_made(&output, dir.path());
        let path = dir.path().join(NAME);
        Self { _dir: dir, path }
    }

    pub fn file(&self, name: &str) -> PathBuf {
        self.path.join(name)
    }
}

/// Every file under `folder`, with its path from there, sorted. A link is one.
pub fn files_under(folder: &Path) -> Vec<String> {
    fn add(folder: &Path, root: &Path, found: &mut Vec<String>) {
        for entry in fs::read_dir(folder).expect("read a folder") {
            let entry = entry.expect("read a folder");
            let path = entry.path();
            if entry.file_type().expect("the type of a file").is_dir() {
                add(&path, root, found);
            } else {
                let path = path.strip_prefix(root).unwrap();
                found.push(path.to_str().expect("a name in UTF-8").to_owned());
            }
        }
    }
    let mut found = Vec::new();
    add(folder, folder, &mut found);
    found.sort();
    found
}

// AC-1

#[cfg(target_os = "macos")]
#[test]
fn m8_2_ac1_the_bundle_is_made_in_a_folder_that_is_not_there() {
    let dir = temp_dir();
    let folder = dir.path().join("not there/nor this");
    let output = run(script(&small_program(&dir)).arg(&folder));
    assert_made(&output, &folder);
}

#[cfg(target_os = "macos")]
#[test]
fn m8_2_ac1_the_full_path_is_told_for_a_folder_given_from_where_one_is() {
    let dir = temp_dir();
    let binary = small_program(&dir);
    let output = run(script(&binary).arg("out").current_dir(dir.path()));
    assert_made(&output, &dir.path().join("out"));
}

// AC-2

#[cfg(target_os = "macos")]
#[test]
fn m8_2_ac2_no_rust_is_needed_and_the_given_binary_stays() {
    let dir = temp_dir();
    let binary = small_program(&dir);
    let before = fs::read(&binary).unwrap();
    let folder = dir.path().join("out");
    let home = std::env::var_os("HOME").expect("a home folder");
    let mut command = script(&binary);
    command
        .env_clear()
        .env("PATH", "/usr/bin:/bin")
        .env("HOME", home)
        .env(BINARY, &binary)
        .arg(&folder);
    assert_made(&run(&mut command), &folder);
    assert!(
        fs::read(&binary).unwrap() == before,
        "the given binary has changed"
    );
}

// AC-3

#[cfg(target_os = "macos")]
#[test]
fn m8_2_ac3_the_bundle_has_these_files_and_no_others() {
    assert_eq!(files_under(&Made::new().path), FILES);
}

// AC-4

#[cfg(target_os = "macos")]
#[test]
fn m8_2_ac4_the_binary_in_the_bundle_is_the_given_one() {
    let made = Made::with(Path::new(env!("CARGO_BIN_EXE_skylog")));
    let home = temp_dir();
    let output = run(command(made.file("Contents/MacOS/skylog"), home.path()).arg("--help"));
    assert_eq!(output.status.code(), Some(0), "{output:?}");
    assert_eq!(String::from_utf8_lossy(&output.stdout).trim_end(), USAGE);
}

// AC-5

#[cfg(target_os = "macos")]
#[test]
fn m8_2_ac5_a_second_run_makes_the_bundle_anew_and_leaves_the_rest() {
    let made = Made::new();
    let folder = made.path.parent().unwrap();
    let old = made.file("Contents/Resources/old.txt");
    let keep = folder.join("keep.txt");
    fs::write(&old, "old").unwrap();
    fs::write(&keep, "keep").unwrap();

    let given = temp_dir();
    let output = run(script(&small_program(&given)).arg(folder));
    assert_made(&output, folder);
    assert!(!old.exists(), "a file of the first bundle is still there");
    assert_eq!(files_under(&made.path), FILES);
    assert_eq!(fs::read_to_string(&keep).expect("keep.txt"), "keep");
}

// AC-6

/// Asserts that the script fails for `binary`, tells its path and makes no
/// bundle.
#[cfg(target_os = "macos")]
#[track_caller]
fn assert_no_binary(binary: &Path) {
    let dir = temp_dir();
    let output = run(script(binary).arg(dir.path()));
    assert_eq!(output.status.code(), Some(1), "{output:?}");
    let message = String::from_utf8_lossy(&output.stderr);
    assert!(message.contains(binary.to_str().unwrap()), "{message}");
    assert!(!dir.path().join(NAME).exists(), "a bundle was made");
}

#[cfg(target_os = "macos")]
#[test]
fn m8_2_ac6_a_binary_that_is_not_there() {
    let dir = temp_dir();
    assert_no_binary(&dir.path().join("nothing-here"));
}

#[cfg(target_os = "macos")]
#[test]
fn m8_2_ac6_a_folder_as_the_binary() {
    let dir = temp_dir();
    let folder = dir.path().join("a-folder");
    fs::create_dir(&folder).unwrap();
    assert_no_binary(&folder);
}

// What cargo builds

/// A small repository with the script and what it needs, whose `skylog` only
/// prints its version.
#[cfg(target_os = "macos")]
fn small_repository() -> TempDir {
    let dir = temp_dir();
    let write = |name: &str, bytes: &[u8]| {
        let path = dir.path().join(name);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, bytes).unwrap();
    };
    let mut names: Vec<String> = files_under(&repository().join("assets/Skylog.icon"))
        .into_iter()
        .map(|name| format!("assets/Skylog.icon/{name}"))
        .collect();
    names.extend(["assets/Info.plist", "LICENSE", "THIRD-PARTY-LICENSES.txt"].map(str::to_owned));
    for name in names {
        write(&name, &fs::read(repository().join(&name)).unwrap());
    }
    // Copied, as it has to stay a program.
    let script = "scripts/make-app.sh";
    fs::create_dir(dir.path().join("scripts")).unwrap();
    fs::copy(repository().join(script), dir.path().join(script)).unwrap();
    write(
        "skylog/Cargo.toml",
        b"[package]\nname = \"skylog\"\nversion.workspace = true\nedition = \"2024\"\n",
    );
    write(
        "skylog/src/main.rs",
        b"fn main() { println!(\"{}\", env!(\"CARGO_PKG_VERSION\")) }\n",
    );
    dir
}

/// Builds `version` in a small repository with the real cargo, for `target` if
/// one is set, and gives what the program in the bundle prints.
#[cfg(target_os = "macos")]
#[track_caller]
fn build(repo: &TempDir, version: &str, target: Option<&str>) -> String {
    let root = repo.path();
    let manifest = format!(
        "[workspace]\nmembers = [\"skylog\"]\nresolver = \"3\"\n\n[workspace.package]\nversion = \"{version}\"\n"
    );
    fs::write(root.join("Cargo.toml"), manifest).unwrap();
    let lock = format!("version = 4\n\n[[package]]\nname = \"skylog\"\nversion = \"{version}\"\n");
    fs::write(root.join("Cargo.lock"), lock).unwrap();

    let mut command = Command::new(root.join("scripts/make-app.sh"));
    command
        .env_remove(BINARY)
        .env_remove("CARGO_BUILD_TARGET")
        .stdin(Stdio::null());
    if let Some(target) = target {
        command.env("CARGO_BUILD_TARGET", target);
    }
    let folder = root.join("out");
    assert_made(&run(command.arg(&folder)), &folder);
    let program = folder.join(NAME).join("Contents/MacOS/skylog");
    let output = tool(program.to_str().unwrap(), [] as [&str; 0]);
    let told = String::from_utf8(output.stdout).expect("a version");
    told.trim().to_owned()
}

/// With a target in the settings of cargo, the binary gets to another folder.
/// The one of an earlier build is still where it was.
#[cfg(target_os = "macos")]
#[test]
fn the_bundle_has_what_was_just_built() {
    let repo = small_repository();
    assert_eq!(build(&repo, "1.2.3", None), "1.2.3");
    let target = format!("{}-apple-darwin", std::env::consts::ARCH);
    assert_eq!(build(&repo, "1.2.4", Some(&target)), "1.2.4");
}

/// Asserts that the script does not take `args`, tells how it is called and
/// makes nothing where it was started.
#[cfg(target_os = "macos")]
#[track_caller]
fn assert_wrong_call(args: &[&str]) {
    let given = temp_dir();
    let dir = temp_dir();
    for folder in ["one", "two"] {
        fs::create_dir(dir.path().join(folder)).unwrap();
    }
    let output = run(script(&small_program(&given))
        .args(args)
        .current_dir(dir.path()));
    assert_eq!(output.status.code(), Some(2), "{args:?}: {output:?}");
    let message = String::from_utf8_lossy(&output.stderr);
    assert!(
        message.contains("make-app.sh [FOLDER]"),
        "{args:?}: not how it is called: {message}"
    );
    let made = files_under(dir.path());
    assert!(made.is_empty(), "{args:?}: made {made:?}");
}

#[cfg(target_os = "macos")]
#[test]
fn m8_2_ac6_a_second_argument() {
    assert_wrong_call(&["one", "two"]);
}

#[cfg(target_os = "macos")]
#[test]
fn m8_2_ac6_an_argument_that_starts_with_a_dash() {
    assert_wrong_call(&["--fast"]);
    assert_wrong_call(&["-f"]);
}

// AC-7

#[cfg(target_os = "macos")]
fn git_status() -> String {
    // It must not take the lock of someone who commits meanwhile.
    let root = repository();
    let args = ["--no-optional-locks", "-C", root.to_str().unwrap()];
    let output = tool("git", args.into_iter().chain(["status", "--porcelain"]));
    String::from_utf8(output.stdout).expect("text of git")
}

#[cfg(target_os = "macos")]
#[test]
fn m8_2_ac7_git_sees_no_change_for_a_folder_outside() {
    let before = git_status();
    let _made = Made::new();
    assert_eq!(git_status(), before);
}

/// The bundle in `target/app`, if there is one, is out of the way until this
/// is dropped: someone may have built it to use it.
#[cfg(target_os = "macos")]
struct Aside {
    bundle: PathBuf,
    kept: PathBuf,
}

#[cfg(target_os = "macos")]
impl Aside {
    fn new() -> Self {
        let target = repository().join("target");
        let aside = Self {
            bundle: target.join("app").join(NAME),
            kept: target.join("Skylog.app.kept-by-test"),
        };
        // One that is kept already is of a run that was killed.
        if aside.bundle.exists() && !aside.kept.exists() {
            fs::rename(&aside.bundle, &aside.kept).expect("move the bundle away");
        }
        aside
    }
}

#[cfg(target_os = "macos")]
impl Drop for Aside {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.bundle);
        if self.kept.exists() {
            let _ = fs::rename(&self.kept, &self.bundle);
        }
    }
}

#[cfg(target_os = "macos")]
#[test]
fn m8_2_ac7_git_sees_no_change_for_the_folder_without_an_argument() {
    let aside = Aside::new();
    let elsewhere = temp_dir();
    let before = git_status();
    let output = run(script(&small_program(&elsewhere)).current_dir(elsewhere.path()));
    assert_made(&output, aside.bundle.parent().unwrap());
    assert_eq!(git_status(), before);
}
