//! The script that puts a version into the tap. Spec M8-5, AC-7 to AC-10. It
//! runs only against a tap of the test, with stand-ins for `gh` and `curl`,
//! and with a git that can reach nothing but files: never against GitHub.

#![cfg(target_os = "macos")]

use std::{
    fs,
    path::{Path, PathBuf},
    process::{Command, Output, Stdio},
};

use tempfile::TempDir;

use crate::{
    brew_cask::cask_of,
    bundle_app::repository,
    files::temp_dir,
    release_stand_ins::{Call, StandIns, has, is, only, option},
};

const START: [&str; 3] = ["gh", "workflow", "run"];
const CASK: &str = "main:Casks/skylog.rb";

/// As `gh` does it, with the tap of the test in place of that on GitHub. When
/// CI is started, it notes which commit the tap has.
const GH: &str = r#"
case "$1 ${2:-}" in
  "repo clone")
    case "${3:-}" in
      *skyaktech/homebrew-tap*) ;;
      *) echo "another repository: ${3:-}" >&2; exit 1 ;;
    esac
    shift 3
    folder=homebrew-tap
    case "${1:--}" in -*) ;; *) folder="$1"; shift ;; esac
    [ "${1:-}" != -- ] || shift
    git clone -q "$@" "$HOME/origin.git" "$folder" || exit 1
    ;;
  "workflow run") git -C "$HOME/origin.git" rev-parse main >>"$HOME/started" ;;
esac
exit 0
"#;

/// As `curl` does it: what it gets goes to `-o` or stdout, and a page that is
/// not there is an error only with `--fail`. Only releases of `there` are.
fn curl(there: &str) -> String {
    let body = r#"
address= to= fails=
while [ $# -gt 0 ]; do
  case "$1" in
    --output) to="$2"; shift ;;
    --fail*) fails=yes ;;
    --*) ;;
    -*)
      case "$1" in *f*) fails=yes ;; esac
      case "$1" in *o) to="$2"; shift ;; esac
      ;;
    http*) address="$1" ;;
  esac
  shift
done
found=
for version in THERE; do
  [ "$address" != "https://github.com/skyaktech/skylog/releases/download/v$version/Skylog-$version.zip" ] || found=yes
done
text="zip of $address"
if [ -z "$found" ]; then
  [ -z "$fails" ] || { echo "curl: (22) error: 404" >&2; exit 22; }
  text="Not Found"
fi
if [ -n "$to" ]; then echo "$text" >"$to"; else echo "$text"; fi
"#;
    body.replace("THERE", there)
}

/// What the stand-in for `curl` gets for a version.
fn zip(version: &str) -> String {
    format!(
        "zip of https://github.com/skyaktech/skylog/releases/download/v{version}/Skylog-{version}.zip\n"
    )
}

/// A tap with one commit, which has the cask of Skyed.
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
        trial.stand_ins.add("gh", GH);
        trial.stand_ins.add("curl", &curl("0.0.0 1.2.3 1.2.4"));
        let home = trial.home.path();
        let identity = "[user]\n\tname = Test\n\temail = test@example.com\n";
        fs::write(home.join(".gitconfig"), identity).unwrap();
        fs::create_dir(home.join("tmp")).unwrap();

        let first = home.join("first");
        fs::create_dir_all(first.join("Casks")).unwrap();
        fs::write(first.join("README.md"), "The tap\n").unwrap();
        fs::write(first.join("Casks/skyed.rb"), "cask \"skyed\" do\nend\n").unwrap();
        let origin = trial.origin();
        let origin = origin.to_str().unwrap();
        trial.git_in(home, &["init", "-q", "--bare", "-b", "main", origin]);
        trial.git_in(&first, &["init", "-q", "-b", "main"]);
        trial.git_in(&first, &["add", "."]);
        trial.git_in(&first, &["commit", "-q", "-m", "skyed 1.0.0"]);
        trial.git_in(&first, &["push", "-q", origin, "main"]);
        trial
    }

    /// Like `new`, with only these versions published.
    #[track_caller]
    fn with_versions(versions: &[&str]) -> Self {
        let trial = Self::new();
        trial.stand_ins.add("curl", &curl(&versions.join(" ")));
        trial
    }

    /// Like `new`, with a `gh` that fails for `call`, such as `repo clone`.
    #[track_caller]
    fn with_failing(call: &str) -> Self {
        let trial = Self::new();
        let fails =
            format!(r#"[ "$1 ${{2:-}}" != "{call}" ] || {{ echo "HTTP 404" >&2; exit 1; }}"#);
        trial.stand_ins.add("gh", &format!("{fails}\n{GH}"));
        trial
    }

    fn origin(&self) -> PathBuf {
        self.home.path().join("origin.git")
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
            .env("TMPDIR", self.home.path().join("tmp"))
            // The keychain of this Mac could let it into the real tap.
            .env("GIT_ALLOW_PROTOCOL", "file")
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
        String::from_utf8(output.stdout).unwrap()
    }

    /// What git tells of the tap.
    #[track_caller]
    fn tap(&self, args: &[&str]) -> String {
        self.git_in(&self.origin(), args)
    }

    /// The newest commit of `main` of the tap.
    #[track_caller]
    fn newest(&self) -> String {
        self.tap(&["rev-parse", "main"])
    }

    /// All commits of `main` of the tap, the newest one first.
    #[track_caller]
    fn commits(&self) -> Vec<String> {
        let list = self.tap(&["rev-list", "main"]);
        list.lines().map(str::to_owned).collect()
    }

    /// Every file of the tap with its mode and the hash of its bytes, but for
    /// the cask of Skylog.
    #[track_caller]
    fn others(&self) -> Vec<String> {
        let list = self.tap(&["ls-tree", "-r", "main"]);
        list.lines()
            .filter(|line| !line.ends_with("\tCasks/skylog.rb"))
            .map(str::to_owned)
            .collect()
    }

    fn update(&self, args: &[&str]) -> Output {
        let script = repository().join("scripts/update-tap.sh");
        self.command(&script, self.home.path())
            .args(args)
            .output()
            .unwrap_or_else(|error| panic!("{script:?} does not start: {error}"))
    }

    fn starts(&self) -> Vec<Call> {
        let calls = self.stand_ins.calls().into_iter();
        calls.filter(|call| is(call, &START)).collect()
    }

    /// Asserts that the script refuses `args` with a message that has `text`,
    /// and leaves the tap and CI alone.
    #[track_caller]
    fn assert_refuses(&self, args: &[&str], text: &str) {
        let refs = self.tap(&["for-each-ref"]);
        let output = self.update(args);
        assert!(!output.status.success(), "{args:?}: {output:?}");
        let message = message(&output);
        assert!(message.contains(text), "{args:?}: no {text}: {message}");
        assert_eq!(self.tap(&["for-each-ref"]), refs, "{args:?}: the tap");
        assert_eq!(self.starts(), Vec::<Call>::new(), "{args:?}");
    }

    /// Asserts that the newest commit of the tap is that of `version`, right
    /// after the commit `before`, and changes only the cask of Skylog.
    #[track_caller]
    fn assert_has(&self, version: &str, before: &str, others: &[String]) {
        assert_eq!(self.tap(&["rev-parse", "main^"]), before, "not one commit");
        let message = self.tap(&["log", "-1", "--format=%B", "main"]);
        assert_eq!(message.trim(), format!("skylog {version}"));
        let expected = cask_of(version, zip(version).as_bytes(), None);
        assert_eq!(self.tap(&["show", CASK]), expected);
        assert_eq!(self.others(), others);
    }
}

/// All that the script printed, without its own name: that has `tap` in it.
fn message(output: &Output) -> String {
    let all = [&output.stdout[..], &output.stderr[..]].concat();
    String::from_utf8_lossy(&all).replace("update-tap.sh", "")
}

#[track_caller]
fn assert_starts(call: &Call, version: &str) {
    assert!(has(call, "try-homebrew.yml"), "{call:?}");
    assert_eq!(option(call, "--ref"), Some("main"), "{call:?}");
    let repository = option(call, "--repo");
    assert_eq!(repository, Some("skyaktech/skylog"), "{call:?}");
    let version = format!("version={version}");
    assert_eq!(option(call, "-f"), Some(version.as_str()), "{call:?}");
}

// AC-7

#[test]
fn m8_5_ac7_an_argument_that_is_no_version() {
    for args in [&["v1.2.3"][..], &["1.2"], &[]] {
        Trial::new().assert_refuses(args, "three numbers");
    }
}

#[test]
fn m8_5_ac7_the_version_of_a_trial() {
    Trial::new().assert_refuses(&["0.0.0"], "0.0.0");
}

#[test]
fn m8_5_ac7_github_without_a_login() {
    Trial::with_failing("auth status").assert_refuses(&["1.2.3"], "gh auth login");
}

#[test]
fn m8_5_ac7_a_zip_that_nobody_can_download() {
    let trial = Trial::new();
    trial.stand_ins.add("curl", &curl("1.2.4"));
    trial.assert_refuses(&["1.2.3"], "published");
}

#[test]
fn m8_5_ac7_a_tap_that_cannot_be_cloned() {
    Trial::with_failing("repo clone").assert_refuses(&["1.2.3"], "CONTRIBUTING.md");
}

// AC-8

#[test]
fn m8_5_ac8_the_tap_gets_the_cask_in_one_commit() {
    let trial = Trial::new();
    let (before, others) = (trial.newest(), trial.others());
    assert_eq!(others.len(), 2, "{others:?}");
    let output = trial.update(&["1.2.3"]);
    assert_eq!(output.status.code(), Some(0), "{output:?}");
    trial.assert_has("1.2.3", &before, &others);
}

#[test]
fn m8_5_ac8_then_ci_installs_it() {
    let trial = Trial::new();
    let before = trial.newest();
    let output = trial.update(&["1.2.3"]);
    assert_eq!(output.status.code(), Some(0), "{output:?}");
    let calls = trial.stand_ins.calls();
    assert_starts(&calls[only(&calls, &START)], "1.2.3");
    // The tap had the version by then.
    let started = fs::read_to_string(trial.home.path().join("started")).unwrap();
    assert_ne!(started, before);
    assert_eq!(started, trial.newest());
    let message = message(&output);
    let place = "https://github.com/skyaktech/skylog/actions";
    assert!(message.contains(place), "not told where: {message}");
}

// AC-9

#[test]
fn m8_5_ac9_a_later_version_replaces_the_cask() {
    let trial = Trial::new();
    let (first, others) = (trial.newest(), trial.others());
    for version in ["1.2.3", "1.2.4"] {
        let before = trial.newest();
        let output = trial.update(&[version]);
        assert_eq!(output.status.code(), Some(0), "{version}: {output:?}");
        trial.assert_has(version, &before, &others);
    }
    let commits = trial.commits();
    assert_eq!(commits.len(), 3, "{commits:?}");
    assert_eq!(commits[2], first.trim());
}

#[test]
fn m8_5_ac9_the_same_version_again_only_starts_ci() {
    let trial = Trial::new();
    let output = trial.update(&["1.2.4"]);
    assert_eq!(output.status.code(), Some(0), "{output:?}");
    let refs = trial.tap(&["for-each-ref"]);

    let output = trial.update(&["1.2.4"]);
    assert_eq!(output.status.code(), Some(0), "{output:?}");
    assert_eq!(trial.tap(&["for-each-ref"]), refs, "another commit");
    let message = message(&output);
    assert!(message.contains("already"), "{message}");
    let starts = trial.starts();
    assert_eq!(starts.len(), 2, "{starts:?}");
    for call in &starts {
        assert_starts(call, "1.2.4");
    }
}

/// `brew upgrade` takes any other version, and would put everybody back.
#[test]
fn an_older_version_does_not_replace_a_newer_one() {
    // As text, the last one would be the newer.
    for (newer, older) in [("1.2.4", "1.2.3"), ("2.0.0", "1.9.9"), ("1.10.0", "1.9.0")] {
        let trial = Trial::with_versions(&[newer, older]);
        let output = trial.update(&[newer]);
        assert_eq!(output.status.code(), Some(0), "{newer}: {output:?}");
        let refs = trial.tap(&["for-each-ref"]);

        let output = trial.update(&[older]);
        assert_eq!(output.status.code(), Some(1), "{older}: {output:?}");
        let message = message(&output);
        for text in [newer, &format!("--back {older}")] {
            assert!(message.contains(text), "no {text}: {message}");
        }
        assert_eq!(trial.tap(&["for-each-ref"]), refs, "{older}: the tap");
        assert_eq!(trial.starts().len(), 1, "{older}: CI was started");
    }
}

#[test]
fn with_back_an_older_version_replaces_a_newer_one() {
    let trial = Trial::new();
    let others = trial.others();
    let output = trial.update(&["1.2.4"]);
    assert_eq!(output.status.code(), Some(0), "{output:?}");
    let before = trial.newest();
    let output = trial.update(&["--back", "1.2.3"]);
    assert_eq!(output.status.code(), Some(0), "{output:?}");
    trial.assert_has("1.2.3", &before, &others);
    let starts = trial.starts();
    assert_eq!(starts.len(), 2, "{starts:?}");
    assert_starts(&starts[1], "1.2.3");
}

#[test]
fn versions_are_compared_as_numbers() {
    for (first, later) in [
        ("1.9.0", "1.10.0"),
        ("1.2.9", "1.2.10"),
        ("9.9.9", "10.0.0"),
    ] {
        let trial = Trial::with_versions(&[first, later]);
        let others = trial.others();
        let output = trial.update(&[first]);
        assert_eq!(output.status.code(), Some(0), "{first}: {output:?}");
        let before = trial.newest();
        let output = trial.update(&[later]);
        assert_eq!(output.status.code(), Some(0), "{later}: {output:?}");
        trial.assert_has(later, &before, &others);
    }
}

#[test]
fn a_cask_without_a_version_to_compare_with_stays() {
    let trial = Trial::new();
    let first = trial.home.path().join("first");
    fs::write(first.join("Casks/skylog.rb"), "cask \"skylog\" do\nend\n").unwrap();
    trial.git_in(&first, &["add", "."]);
    trial.git_in(&first, &["commit", "-q", "-m", "another cask"]);
    let origin = trial.origin();
    trial.git_in(&first, &["push", "-q", origin.to_str().unwrap(), "main"]);
    trial.assert_refuses(&["1.2.3"], "no version");
}

#[test]
fn another_option_or_back_without_a_version_is_refused() {
    for args in [&["--back"][..], &["--force", "1.2.3"]] {
        Trial::new().assert_refuses(args, "--back");
    }
}

// AC-10

#[test]
fn m8_5_ac10_ci_that_does_not_start() {
    let trial = Trial::with_failing("workflow run");
    let (before, others) = (trial.newest(), trial.others());
    let output = trial.update(&["1.2.3"]);
    assert!(!output.status.success(), "{output:?}");
    let message = message(&output);
    assert!(message.contains("tap"), "{message}");
    trial.assert_has("1.2.3", &before, &others);
    assert_eq!(trial.starts().len(), 1);
}
