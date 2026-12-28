//! The script that makes the download. Spec M8-3, AC-1 to AC-6. No test here
//! may run it without `SKYLOG_BINARY`: it would build a release. None may give
//! it `SIGN_AS` without the stand-ins of `release_signed.rs`: it would sign,
//! and send the app to Apple.

#![cfg(target_os = "macos")]

use std::{
    ffi::OsStr,
    fs,
    path::{Path, PathBuf},
    process::{Command, Output, Stdio},
};

use tempfile::TempDir;

use crate::{
    bundle_app::{files_under, repository, tool},
    files::temp_dir,
};

const NAME: &str = "Skylog.app";
/// Never the version of `Cargo.toml`.
pub const VERSION: &str = "12.34.56";

/// What the app has without an answer of Apple, sorted.
pub const FILES: [&str; 7] = [
    "Contents/Info.plist",
    "Contents/MacOS/skylog",
    "Contents/Resources/Assets.car",
    "Contents/Resources/LICENSE",
    "Contents/Resources/Skylog.icns",
    "Contents/Resources/THIRD-PARTY-LICENSES.txt",
    "Contents/_CodeSignature/CodeResources",
];

/// Runs `scripts/make-download.sh` with a small program as the given binary,
/// without a certificate, and with what `change` adds to the call.
pub fn make_download(change: impl FnOnce(&mut Command)) -> Output {
    let given = temp_dir();
    let binary = given.path().join("given");
    fs::copy("/usr/bin/true", &binary).expect("copy a small program");
    let mut command = Command::new(repository().join("scripts/make-download.sh"));
    command
        .env("SKYLOG_BINARY", &binary)
        .env_remove("SIGN_AS")
        .env_remove("NOTARY_PROFILE")
        .stdin(Stdio::null());
    change(&mut command);
    command
        .output()
        .unwrap_or_else(|error| panic!("{command:?} does not start: {error}"))
}

/// Asserts that the script succeeded, that the app and the zip are in
/// `folder`, and that the last line on stdout is the full path of the zip.
#[track_caller]
pub fn assert_made(output: &Output, folder: &Path, version: &str) -> PathBuf {
    assert_eq!(output.status.code(), Some(0), "{output:?}");
    let zip = folder.join(format!("Skylog-{version}.zip"));
    assert!(zip.is_file(), "no {zip:?}");
    assert!(folder.join(NAME).is_dir(), "no {NAME} in {folder:?}");
    let stdout = String::from_utf8_lossy(&output.stdout);
    let last = Path::new(stdout.lines().last().expect("nothing on stdout"));
    assert!(last.is_absolute(), "not a full path: {last:?}");
    // The folder for temporary files is reached through a link.
    let told = fs::canonicalize(last).unwrap_or_else(|error| panic!("{last:?}: {error}"));
    assert_eq!(told, fs::canonicalize(&zip).unwrap());
    zip
}

/// What a zip gives when it is unpacked.
pub struct Unpacked {
    dir: TempDir,
}

impl Unpacked {
    #[track_caller]
    pub fn with_ditto(zip: &Path) -> Self {
        let dir = temp_dir();
        let args = ["-x", "-k"].map(OsStr::new);
        let paths = [zip.as_os_str(), dir.path().as_os_str()];
        tool("ditto", args.into_iter().chain(paths));
        Self { dir }
    }

    #[track_caller]
    fn with_unzip(zip: &Path) -> Self {
        let dir = temp_dir();
        let to = [OsStr::new("-d"), dir.path().as_os_str()];
        let args = [OsStr::new("-q"), zip.as_os_str()];
        tool("unzip", args.into_iter().chain(to));
        Self { dir }
    }

    pub fn app(&self) -> PathBuf {
        self.dir.path().join(NAME)
    }

    /// Asserts that it is the app and nothing else.
    #[track_caller]
    fn assert_only_the_app(&self) {
        let names: Vec<_> = fs::read_dir(self.dir.path())
            .expect("read a folder")
            .map(|entry| entry.expect("read a folder").file_name())
            .collect();
        assert_eq!(names, [NAME]);
        let files = files_under(self.dir.path());
        let extra: Vec<_> = files
            .iter()
            .filter(|path| path.split('/').any(|name| name.starts_with("._")))
            .collect();
        assert!(extra.is_empty(), "{extra:?}");
    }
}

/// The app in the zip of a download without a certificate.
#[track_caller]
fn unsigned() -> Unpacked {
    let dir = temp_dir();
    let output = make_download(|command| {
        command.arg(VERSION).arg(dir.path());
    });
    Unpacked::with_ditto(&assert_made(&output, dir.path(), VERSION))
}

/// Asserts that the signature is whole, for Skylog, and with the hardened
/// runtime.
#[track_caller]
pub fn assert_hardened(app: &Path) {
    let args = ["--verify", "--deep", "--strict"].map(OsStr::new);
    tool("codesign", args.into_iter().chain([app.as_os_str()]));
    let output = tool("codesign", [OsStr::new("-dv"), app.as_os_str()]);
    let told = String::from_utf8_lossy(&output.stderr);
    let identifier = "Identifier=tech.skyak.skylog";
    assert!(told.lines().any(|line| line == identifier), "{told}");
    // As in `flags=0x10002(adhoc,runtime) hashes=2+3`.
    let flags = told
        .split_once("flags=")
        .and_then(|(_, rest)| rest.split_whitespace().next())
        .and_then(|flags| flags.split_once('('))
        .map(|(_, names)| names.trim_end_matches(')'))
        .unwrap_or_else(|| panic!("no flags: {told}"));
    assert!(flags.split(',').any(|flag| flag == "runtime"), "{told}");
}

// AC-1

/// Asserts that the script does not take `version`, says so, and makes
/// nothing.
#[track_caller]
fn assert_no_version(version: Option<&str>) {
    let dir = temp_dir();
    let output = make_download(|command| {
        command.current_dir(dir.path());
        if let Some(version) = version {
            command.arg(version).arg(dir.path().join("out"));
        }
    });
    assert_eq!(output.status.code(), Some(2), "{version:?}: {output:?}");
    let message = String::from_utf8_lossy(&output.stderr);
    assert!(message.contains("three numbers"), "{version:?}: {message}");
    let made = fs::read_dir(dir.path()).expect("read a folder").count();
    assert_eq!(made, 0, "{version:?}: something was made");
}

#[test]
fn m8_3_ac1_a_first_argument_that_is_no_version() {
    for version in ["v1.2.3", "1.2", "1.2.3-beta", "1.2.3.4", "1.2.3/x", ""] {
        assert_no_version(Some(version));
    }
}

#[test]
fn m8_3_ac1_no_argument() {
    assert_no_version(None);
    let made = repository().join("target/download/Skylog-.zip");
    assert!(!made.exists(), "a zip without a version was made");
}

// AC-2

#[test]
fn m8_3_ac2_the_app_and_the_zip_in_a_folder_that_is_not_there() {
    let dir = temp_dir();
    let folder = dir.path().join("not there/nor this");
    let output = make_download(|command| {
        command.arg(VERSION).arg(&folder);
    });
    assert_made(&output, &folder, VERSION);
    let message = String::from_utf8_lossy(&output.stderr);
    let told = ["not signed", "isn't signed", "unsigned"];
    assert!(
        told.iter().any(|text| message.contains(text)),
        "not told that it is not signed: {message}"
    );
}

#[test]
fn m8_3_ac2_the_full_path_is_told_for_a_folder_given_from_where_one_is() {
    let dir = temp_dir();
    let output = make_download(|command| {
        command.args([VERSION, "out"]).current_dir(dir.path());
    });
    assert_made(&output, &dir.path().join("out"), VERSION);
}

// AC-3

#[test]
fn m8_3_ac3_the_zip_has_the_app_and_nothing_beside_it() {
    let dir = temp_dir();
    let output = make_download(|command| {
        command.arg(VERSION).arg(dir.path());
    });
    let zip = assert_made(&output, dir.path(), VERSION);
    Unpacked::with_ditto(&zip).assert_only_the_app();
    Unpacked::with_unzip(&zip).assert_only_the_app();
}

// AC-4

#[test]
fn m8_3_ac4_the_app_has_the_version_of_the_command_and_the_rest_of_the_bundle() {
    let unpacked = unsigned();
    assert_eq!(files_under(&unpacked.app()), FILES);
    let plist = unpacked.app().join("Contents/Info.plist");
    tool("plutil", [OsStr::new("-lint"), plist.as_os_str()]);
    let expected = [
        ("CFBundleShortVersionString", VERSION),
        ("CFBundleVersion", VERSION),
        ("CFBundleIdentifier", "tech.skyak.skylog"),
        ("LSMinimumSystemVersion", "14.0"),
        ("CFBundleIconName", "Skylog"),
        // Of an array, `plutil` tells how many it has.
        ("CFBundleDocumentTypes", "3"),
        (
            "CFBundleDocumentTypes.0.LSItemContentTypes.0",
            "com.apple.log",
        ),
    ];
    for (key, expected) in expected {
        let args = ["-extract", key, "raw"].map(OsStr::new);
        let output = tool("plutil", args.into_iter().chain([plist.as_os_str()]));
        let value = String::from_utf8_lossy(&output.stdout);
        assert_eq!(value.trim_end(), expected, "{key}");
    }
}

// AC-5

#[test]
fn m8_3_ac5_the_app_has_the_hardened_runtime_without_a_certificate() {
    assert_hardened(&unsigned().app());
}

// AC-6

fn git_status() -> String {
    // It must not take the lock of someone who commits meanwhile.
    let root = repository();
    let args = ["--no-optional-locks", "-C", root.to_str().unwrap()];
    let output = tool("git", args.into_iter().chain(["status", "--porcelain"]));
    String::from_utf8(output.stdout).expect("text of git")
}

#[test]
fn m8_3_ac6_git_sees_no_change_for_a_folder_outside() {
    let before = git_status();
    let _unpacked = unsigned();
    assert_eq!(git_status(), before);
}

/// The app in `target/download`, if there is one, is out of the way until this
/// is dropped: it may be of a release.
struct Aside {
    folder: PathBuf,
    kept: PathBuf,
    zip: PathBuf,
}

impl Aside {
    fn new(version: &str) -> Self {
        let target = repository().join("target");
        let folder = target.join("download");
        let aside = Self {
            kept: target.join("Skylog.app.kept-by-download-test"),
            zip: folder.join(format!("Skylog-{version}.zip")),
            folder,
        };
        // One that is kept already is of a run that was killed.
        let app = aside.folder.join(NAME);
        if app.exists() && !aside.kept.exists() {
            fs::rename(&app, &aside.kept).expect("move the app away");
        }
        aside
    }
}

impl Drop for Aside {
    fn drop(&mut self) {
        let app = self.folder.join(NAME);
        let _ = fs::remove_file(&self.zip);
        let _ = fs::remove_dir_all(&app);
        if self.kept.exists() {
            let _ = fs::rename(&self.kept, &app);
        }
        // Stays if anything else is in it.
        let _ = fs::remove_dir(&self.folder);
    }
}

#[test]
fn m8_3_ac6_git_sees_no_change_for_the_folder_without_an_argument() {
    let version = "12.34.57";
    let aside = Aside::new(version);
    let elsewhere = temp_dir();
    let before = git_status();
    let output = make_download(|command| {
        command.arg(version).current_dir(elsewhere.path());
    });
    assert_made(&output, &aside.folder, version);
    assert_eq!(git_status(), before);
}
