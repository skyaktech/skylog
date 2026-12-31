//! The script that uploads a draft. Spec M8-3, AC-9 to AC-12, and
//! spec M9-4, AC-5 and AC-6. It runs only in
//! a small repository of the test, never in this one, and only with stand-ins
//! for `gh`, `xcrun` and the script that makes the download.

#![cfg(target_os = "macos")]

use std::{
    fs,
    path::{Path, PathBuf},
    process::{Command, Output, Stdio},
};

use tempfile::TempDir;

use crate::{
    bundle_app::repository,
    files::temp_dir,
    linux_release_gh::{self, answers, give_artifacts, inputs, linux_files, set},
    release_stand_ins::{Call, StandIns, has, is, only, option},
};

const CREATE: [&str; 3] = ["gh", "release", "create"];
const START: [&str; 3] = ["gh", "workflow", "run"];
const TRY: [&str; 4] = ["gh", "workflow", "run", "try-download.yml"];
const BUILD: [&str; 1] = ["make-download"];
const GET_LINUX: [&str; 1] = ["get-linux-downloads"];
const NOTES: &str = ".github/release-notes.md";

/// As `gh` does it: a release that is not there, and files that have to be.
const GH: &str = r#"
case "$1 ${2:-}" in
  "release view") echo "release not found" >&2; exit 1 ;;
  "release create")
    for arg; do
      case "$arg" in *.zip | *.md | *.tar.gz | *.AppImage) [ -f "$arg" ] || { echo "no file $arg" >&2; exit 1; } ;; esac
    done
    ;;
  "repo view") echo "https://github.com/skyaktech/skylog" ;;
esac
exit 0
"#;

/// Makes a file in place of the zip.
const MAKE_DOWNLOAD: &str = r#"
folder="$(cd "$(dirname "$0")/.." && pwd)/target/download"
mkdir -p "$folder"
echo zip >"$folder/Skylog-$1.zip"
echo "$folder/Skylog-$1.zip"
"#;

const MANIFEST: &str = r#"[workspace]
members = []
resolver = "3"

[workspace.package]
version = "1.2.3"
edition = "2024"

[workspace.dependencies]
notify = { version = "9" }
"#;

/// A repository with one commit on `main`, which its `origin` has, too.
struct Trial {
    home: TempDir,
    stand_ins: StandIns,
}

impl Trial {
    #[track_caller]
    fn new() -> Self {
        let trial = Self {
            home: temp_dir(),
            stand_ins: StandIns::new(),
        };
        trial.gh("");
        trial.stand_ins.add("xcrun", "exit 0");
        let home = trial.home.path();
        let identity = "[user]\n\tname = Test\n\temail = test@example.com\n";
        fs::write(home.join(".gitconfig"), identity).unwrap();

        let real = repository().join("scripts/draft-release.sh");
        fs::create_dir_all(trial.repo().join("scripts")).unwrap();
        fs::create_dir(trial.repo().join(".github")).unwrap();
        let script = trial.repo().join("scripts/draft-release.sh");
        fs::copy(&real, &script).unwrap_or_else(|error| panic!("{real:?}: {error}"));
        let make = trial.repo().join("scripts/make-download.sh");
        fs::copy(&script, &make).expect("a program of the same mode");
        fs::write(&make, trial.make_download("")).unwrap();
        // The script for the Linux files is the real one. It is only noted.
        let real = repository().join("scripts/get-linux-downloads.sh");
        let itself = trial.repo().join("scripts/itself.sh");
        fs::copy(&real, &itself).unwrap_or_else(|error| panic!("{real:?}: {error}"));
        let get = trial.repo().join("scripts/get-linux-downloads.sh");
        fs::copy(&script, &get).expect("a program of the same mode");
        let body = r#"exec "$(dirname "$0")/itself.sh" "$@""#;
        let noted = trial.stand_ins.script(GET_LINUX[0], "\"$@\"", body);
        fs::write(&get, noted).unwrap();
        for (name, text) in [
            ("Cargo.toml", MANIFEST),
            (".gitignore", "/target/\n"),
            (".github/release-notes.md", "Notes\n"),
        ] {
            fs::write(trial.repo().join(name), text).unwrap();
        }

        let origin = home.join("origin.git");
        let origin = origin.to_str().unwrap();
        trial.git(&["init", "-q", "--bare", "-b", "main", origin]);
        trial.git(&["init", "-q", "-b", "main"]);
        trial.git(&["remote", "add", "origin", origin]);
        trial.git(&["add", "."]);
        trial.git(&["commit", "-q", "-m", "first"]);
        trial.git(&["push", "-q", "-u", "origin", "main"]);
        trial
    }

    fn repo(&self) -> PathBuf {
        self.home.path().join("repo")
    }

    /// Puts in a `gh` that does `first` before all else.
    fn gh(&self, first: &str) {
        let answers = answers(&self.stand_ins);
        let body = format!("{first}\n{answers}\n{GH}");
        self.stand_ins.add("gh", &body);
    }

    /// The stand-in for the script that makes the download, which does `then`
    /// at its end. `SIGN_AS` is noted before the arguments.
    fn make_download(&self, then: &str) -> String {
        let body = format!("{MAKE_DOWNLOAD}{then}");
        self.stand_ins
            .script(BUILD[0], "\"${SIGN_AS-}\" \"$@\"", &body)
    }

    /// Like `new`, with a script for the download that does `then` at its end.
    #[track_caller]
    fn with_build(then: &str) -> Self {
        let trial = Self::new();
        let make = trial.repo().join("scripts/make-download.sh");
        fs::write(make, trial.make_download(then)).unwrap();
        trial.git(&["commit", "-q", "-a", "-m", "another build"]);
        trial.git(&["push", "-q"]);
        trial
    }

    /// A program with only the stand-ins and the tools of macOS.
    fn command(&self, program: impl AsRef<Path>, folder: &Path) -> Command {
        let mut command = Command::new(program.as_ref());
        command
            .env_clear()
            .env(
                "PATH",
                format!("{}:/usr/bin:/bin", self.stand_ins.bin().display()),
            )
            .env("HOME", self.home.path())
            .env("POLL_SECONDS", "0")
            .current_dir(folder)
            .stdin(Stdio::null());
        command
    }

    #[track_caller]
    fn git_in(&self, folder: &Path, args: &[&str]) -> String {
        let output = self
            .command("/usr/bin/git", folder)
            .args(args)
            .output()
            .expect("start git");
        assert!(output.status.success(), "git {args:?}: {output:?}");
        String::from_utf8(output.stdout).unwrap().trim().to_owned()
    }

    #[track_caller]
    fn git(&self, args: &[&str]) -> String {
        self.git_in(&self.repo(), args)
    }

    #[track_caller]
    fn commit(&self, message: &str) {
        self.git(&["commit", "-q", "--allow-empty", "-m", message]);
    }

    fn draft(&self, version: &str) -> Output {
        self.draft_with(version, None)
    }

    fn draft_with(&self, version: &str, profile: Option<&str>) -> Output {
        give_artifacts(&self.stand_ins, version, None);
        let mut command = self.command(
            self.repo().join("scripts/draft-release.sh"),
            self.home.path(),
        );
        if let Some(profile) = profile {
            command.env("NOTARY_PROFILE", profile);
        }
        command.arg(version).output().expect("start the script")
    }

    fn has_call(&self, words: &[&str]) -> bool {
        self.stand_ins.calls().iter().any(|call| is(call, words))
    }

    /// Asserts that the script failed with a message that has `text`, and that
    /// nothing was uploaded.
    #[track_caller]
    fn assert_refused(&self, output: &Output, text: &str) {
        assert!(!output.status.success(), "{text}: {output:?}");
        let message = message(output);
        assert!(!message.trim().is_empty(), "no message");
        assert!(message.contains(text), "no {text}: {message}");
        assert!(!self.has_call(&CREATE), "{text}: a draft was made");
        assert!(!self.has_call(&START), "{text}: CI was started");
    }

    /// Asserts that it also did not build anything.
    #[track_caller]
    fn assert_refused_at_once(&self, output: &Output, text: &str) {
        self.assert_refused(output, text);
        assert!(!self.has_call(&BUILD), "{text}: it was built");
    }

    /// Asserts that a draft of `version` was made from `HEAD`, and that CI was
    /// started for it after that.
    #[track_caller]
    fn assert_drafted(&self, output: &Output, version: &str) {
        assert_eq!(output.status.code(), Some(0), "{output:?}");
        let calls = self.stand_ins.calls();
        let build = only(&calls, &BUILD);
        let create = only(&calls, &CREATE);
        let start = only(&calls, &TRY);
        assert!(build < create && create < start, "{calls:#?}");
        let expected = ["make-download", "Developer ID Application", version];
        assert_eq!(calls[build], expected);
        self.assert_create(&calls[create], version);

        let start = &calls[start];
        assert_eq!(option(start, "--ref"), Some("main"), "{start:?}");
        let tag = format!("tag=v{version}");
        assert_eq!(option(start, "-f"), Some(tag.as_str()), "{start:?}");
    }

    #[track_caller]
    fn assert_create(&self, call: &Call, version: &str) {
        assert!(has(call, &format!("v{version}")), "{call:?}");
        let mut files: Vec<&str> = call
            .iter()
            .filter_map(|arg| Path::new(arg).file_name()?.to_str())
            .filter(|name| name.starts_with("Skylog-"))
            .collect();
        files.sort_unstable();
        let mut expected = linux_files(version);
        expected.push(format!("Skylog-{version}.zip"));
        assert_eq!(files, expected, "{call:?}");
        for flag in ["--draft", "--generate-notes"] {
            assert!(has(call, flag), "no {flag}: {call:?}");
        }
        let head = self.git(&["rev-parse", "HEAD"]);
        assert_eq!(option(call, "--target"), Some(head.as_str()), "{call:?}");
        let title = format!("Skylog {version}");
        assert_eq!(option(call, "--title"), Some(title.as_str()), "{call:?}");
        let notes = option(call, "--notes-file");
        assert_eq!(notes, Some(".github/release-notes.md"), "{call:?}");
    }

    /// Asserts that a draft was made, and that no call could publish one.
    #[track_caller]
    fn assert_only_drafts(&self) {
        let calls = self.stand_ins.calls();
        only(&calls, &CREATE);
        for call in calls.iter().filter(|call| is(call, &["gh", "release"])) {
            let looks = is(call, &["gh", "release", "view"]);
            let drafts = is(call, &CREATE) && has(call, "--draft");
            assert!(looks || drafts, "{call:?}");
        }
    }
}

/// All that the script printed, without its own name: bash puts that before
/// its errors.
fn message(output: &Output) -> String {
    let all = [&output.stdout[..], &output.stderr[..]].concat();
    String::from_utf8_lossy(&all).replace("draft-release.sh", "")
}

// AC-9

#[test]
fn m8_3_ac9_a_change_that_is_not_committed() {
    let trial = Trial::new();
    let manifest = trial.repo().join("Cargo.toml");
    fs::write(&manifest, format!("{MANIFEST}# changed\n")).unwrap();
    trial.assert_refused_at_once(&trial.draft("1.2.3"), "commit");
}

#[test]
fn m8_3_ac9_a_new_file_that_is_not_committed() {
    let trial = Trial::new();
    fs::write(trial.repo().join("new.txt"), "new").unwrap();
    trial.assert_refused_at_once(&trial.draft("1.2.3"), "commit");
}

/// Git can be set not to show new files, but cargo takes a `build.rs` all the
/// same.
#[test]
fn a_new_file_that_git_is_set_not_to_show_stops_the_release() {
    let new_file = r#"touch "$(dirname "$0")/../build.rs""#;
    let trial = Trial::with_build(new_file);
    trial.git(&["config", "--global", "status.showUntrackedFiles", "no"]);
    trial.assert_refused(&trial.draft("1.2.3"), "during the build");
    // It is there from the start now.
    assert!(trial.repo().join("build.rs").exists());
    let builds = |trial: &Trial| {
        let calls = trial.stand_ins.calls();
        calls.iter().filter(|call| is(call, &BUILD)).count()
    };
    assert_eq!(builds(&trial), 1);
    trial.assert_refused(&trial.draft("1.2.3"), "commit");
    assert_eq!(builds(&trial), 1, "it was built");
}

#[test]
fn m8_3_ac9_a_commit_that_main_does_not_have() {
    let trial = Trial::new();
    trial.commit("not pushed");
    trial.assert_refused_at_once(&trial.draft("1.2.3"), "main");
}

#[test]
fn m8_3_ac9_a_main_that_has_gone_on() {
    let trial = Trial::new();
    // Someone else pushes. This repository has not heard of it yet.
    let home = trial.home.path();
    trial.git_in(home, &["clone", "-q", "origin.git", "other"]);
    let other = home.join("other");
    trial.git_in(&other, &["commit", "-q", "--allow-empty", "-m", "newer"]);
    trial.git_in(&other, &["push", "-q", "origin", "main"]);
    trial.assert_refused_at_once(&trial.draft("1.2.3"), "main");
}

#[test]
fn m8_3_ac9_a_version_that_is_not_that_of_the_manifest() {
    for version in ["1.2.4", "11.2.3"] {
        let trial = Trial::new();
        trial.assert_refused_at_once(&trial.draft(version), "Cargo.toml");
    }
}

#[test]
fn m8_3_ac9_github_without_a_login() {
    let trial = Trial::new();
    let no_login = r#"[ "$1 ${2:-}" != "auth status" ] || exit 1"#;
    trial.gh(no_login);
    trial.assert_refused_at_once(&trial.draft("1.2.3"), "gh auth login");
}

#[test]
fn m8_3_ac9_a_release_that_is_on_github() {
    let trial = Trial::new();
    let there = r#"case "$*" in "release view"*v1.2.3*) echo v1.2.3; exit 0 ;; esac"#;
    trial.gh(there);
    trial.assert_refused_at_once(&trial.draft("1.2.3"), "already");
}

#[test]
fn m8_3_ac9_a_tag_that_origin_has() {
    let trial = Trial::new();
    trial.git(&["tag", "v1.2.3"]);
    trial.git(&["push", "-q", "origin", "v1.2.3"]);
    // Only origin has it, as when someone else made it.
    trial.git(&["tag", "-d", "v1.2.3"]);
    trial.assert_refused_at_once(&trial.draft("1.2.3"), "already");
}

#[test]
fn m8_3_ac9_no_password_for_apple() {
    for profile in [None, Some("other")] {
        let trial = Trial::new();
        // Only the profile that counts has none.
        let name = profile.unwrap_or("skyed");
        let fails = format!(
            r#"case "$*" in "notarytool history"*"--keychain-profile"?"{name}"*) exit 1 ;; esac"#
        );
        trial.stand_ins.add("xcrun", &fails);
        let output = trial.draft_with("1.2.3", profile);
        trial.assert_refused_at_once(&output, "CONTRIBUTING.md");
    }
}

#[test]
fn m8_3_ac9_a_build_that_fails() {
    // At its very end, with a zip that is there and told.
    let trial = Trial::with_build("echo 'it went wrong' >&2; exit 1");
    trial.assert_refused(&trial.draft("1.2.3"), "");
    assert!(trial.has_call(&BUILD), "it was not built");
}

#[test]
fn m8_3_ac9_a_change_during_the_build() {
    let trial = Trial::with_build(r#"echo changed >>"$(dirname "$0")/../Cargo.toml""#);
    trial.assert_refused(&trial.draft("1.2.3"), "during the build");
}

#[test]
fn m8_3_ac9_a_commit_during_the_build() {
    let commit = r#"git -C "$(dirname "$0")/.." commit -q --allow-empty -m meanwhile"#;
    let trial = Trial::with_build(commit);
    trial.assert_refused(&trial.draft("1.2.3"), "during the build");
}

// AC-10

#[test]
fn m8_3_ac10_a_draft_is_made_and_then_tried() {
    let trial = Trial::new();
    let output = trial.draft("1.2.3");
    trial.assert_drafted(&output, "1.2.3");
    let message = message(&output);
    let place = "https://github.com/skyaktech/skylog/actions";
    assert!(message.contains(place), "not told where: {message}");
}

/// A repository whose `gh` cannot start CI to try the draft.
#[track_caller]
fn without_ci() -> Trial {
    let trial = Trial::new();
    let fails = r#"[ "$1 ${2:-} ${3:-}" != "workflow run try-download.yml" ] || { echo "HTTP 404" >&2; exit 1; }"#;
    trial.gh(fails);
    trial
}

#[test]
fn m8_3_ac10_ci_that_does_not_start() {
    let trial = without_ci();
    let output = trial.draft("1.2.3");
    assert!(!output.status.success(), "{output:?}");
    let message = message(&output);
    assert!(message.contains("draft"), "{message}");
    let calls = trial.stand_ins.calls();
    let create = only(&calls, &CREATE);
    let start = only(&calls, &TRY);
    assert!(create < start, "{calls:#?}");
    trial.assert_create(&calls[create], "1.2.3");
}

/// A repository in which `then` is done while CI builds the files for Linux,
/// which takes half an hour. The commit before the last has other notes.
#[track_caller]
fn while_ci_builds(then: &str) -> Trial {
    let trial = Trial::new();
    let get = trial.repo().join("scripts/get-linux-downloads.sh");
    let text = fs::read_to_string(&get).unwrap().replace("exec ", "");
    let folder = r#"cd "$(dirname "$0")/..""#;
    fs::write(&get, format!("{text}{folder}\n{then}\n")).unwrap();
    fs::write(trial.repo().join(NOTES), "New notes\n").unwrap();
    trial.git(&["commit", "-q", "-a", "-m", "second"]);
    trial.git(&["push", "-q"]);
    trial
}

#[test]
fn a_draft_never_has_the_notes_of_another_commit() {
    for then in [
        "git switch -q --detach HEAD~1",
        "echo more >>.github/release-notes.md",
        "rm .github/release-notes.md",
    ] {
        let trial = while_ci_builds(then);
        let output = trial.draft("1.2.3");
        assert!(!output.status.success(), "{then}: {output:?}");
        let message = message(&output);
        assert!(message.contains(NOTES), "{then}: {message}");
        assert!(trial.has_call(&GET_LINUX), "{then}: refused before that");
        for words in [&CREATE[..], &TRY] {
            assert!(!trial.has_call(words), "{then}: {words:?}");
        }
    }
}

/// The draft has nothing else of the checkout by then.
#[test]
fn other_work_while_ci_builds_does_not_stop_the_draft() {
    let trial = while_ci_builds("echo '# changed' >>Cargo.toml");
    trial.assert_drafted(&trial.draft("1.2.3"), "1.2.3");
}

// AC-11

/// A repository on a branch with a commit that `origin` does not have.
#[track_caller]
fn on_a_branch() -> Trial {
    let trial = Trial::new();
    trial.git(&["switch", "-q", "-c", "trial"]);
    trial.commit("on a branch");
    trial
}

#[test]
fn m8_3_ac11_a_trial_from_a_commit_that_is_not_pushed() {
    let trial = on_a_branch();
    trial.assert_refused_at_once(&trial.draft("0.0.0"), "push");
}

#[test]
fn m8_3_ac11_a_trial_from_a_branch_that_is_pushed() {
    let trial = on_a_branch();
    trial.git(&["push", "-q", "origin", "trial"]);
    trial.assert_drafted(&trial.draft("0.0.0"), "0.0.0");
}

// AC-12

#[test]
fn m8_3_ac12_nothing_is_published() {
    let release = Trial::new();
    release.draft("1.2.3");
    release.assert_only_drafts();

    let no_ci = without_ci();
    no_ci.draft("1.2.3");
    no_ci.assert_only_drafts();

    let branch = on_a_branch();
    branch.git(&["push", "-q", "origin", "trial"]);
    branch.draft("0.0.0");
    branch.assert_only_drafts();
}

// Spec M9-4, AC-5

/// Asserts that the Linux files were got for `version` and `HEAD`, after the
/// build and before the draft.
#[track_caller]
fn assert_got_linux(trial: &Trial, version: &str) {
    let calls = trial.stand_ins.calls();
    let head = trial.git(&["rev-parse", "HEAD"]);
    let get = only(&calls, &GET_LINUX);
    assert_eq!(calls[get].len(), 4, "{:?}", calls[get]);
    assert_eq!(calls[get][1..3], [version, head.as_str()]);
    let run = only(&calls, &linux_release_gh::START);
    let expected = [format!("commit={head}"), format!("version={version}")];
    assert_eq!(inputs(&calls[run]), expected);
    let build = only(&calls, &BUILD);
    let create = only(&calls, &CREATE);
    assert!(build < get && get < run && run < create, "{calls:#?}");
}

#[test]
fn m9_4_ac5_the_draft_has_the_linux_files_of_its_commit() {
    let trial = Trial::new();
    trial.assert_drafted(&trial.draft("1.2.3"), "1.2.3");
    assert_got_linux(&trial, "1.2.3");
}

#[test]
fn m9_4_ac5_a_trial_has_them_too() {
    let trial = on_a_branch();
    trial.git(&["push", "-q", "origin", "trial"]);
    trial.assert_drafted(&trial.draft("0.0.0"), "0.0.0");
    assert_got_linux(&trial, "0.0.0");
}

// Spec M9-4, AC-6

#[test]
fn m9_4_ac6_no_draft_without_the_linux_files() {
    for (version, wrong) in [
        ("1.2.3", "run-fails"),
        ("1.2.3", "no-start"),
        ("0.0.0", "no-download"),
    ] {
        let trial = Trial::new();
        set(&trial.stand_ins, wrong, "");
        let output = trial.draft(version);
        assert!(!output.status.success(), "{wrong}: {output:?}");
        let message = message(&output);
        assert!(message.contains("Linux"), "{wrong}: {message}");
        assert!(
            trial.has_call(&GET_LINUX),
            "{wrong}: they were not asked for"
        );
        for words in [&CREATE[..], &TRY] {
            assert!(!trial.has_call(words), "{wrong}: {words:?}");
        }
    }
}
