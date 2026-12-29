//! The script that runs the gates and tells GitHub what they gave. Spec M9-1,
//! AC-20 to AC-26. It runs only in a small repository of the test, whose gates
//! are a stand-in, and with a stand-in for `gh`: never against GitHub.

#[cfg(target_os = "linux")]
use std::path::Path;
use std::{
    env,
    ffi::OsString,
    fs,
    os::unix::fs::PermissionsExt,
    path::PathBuf,
    process::{Command, Output, Stdio},
};

use tempfile::TempDir;

use crate::{
    bundle_app::repository,
    files::temp_dir,
    release_stand_ins::{Call, StandIns, has, is, only, option},
};

const SCRIPT: &str = "scripts/confirm-gates.sh";
const BRANCH: &str = "change";
const GATES: [&str; 1] = ["gates"];
const STATUS: [&str; 2] = ["gh", "api"];

/// The check of the system here.
const CONTEXT: &str = if cfg!(target_os = "macos") {
    "gates/macos"
} else {
    "gates/linux"
};

/// What the stand-in of the gates prints, on stdout and on stderr.
const PRINTED: [&str; 2] = ["a line of the gates", "another line of them"];

/// A repository with one commit on `BRANCH`, which its `origin` has, too.
struct Trial {
    home: TempDir,
    stand_ins: StandIns,
}

/// What the script must leave as it was.
#[derive(Debug, PartialEq, Eq)]
struct State {
    head: String,
    branch: String,
    status: String,
    branches: String,
    branches_of_origin: String,
}

impl Trial {
    /// With gates that do `body`, in the folder of the repository.
    #[track_caller]
    fn new(body: &str) -> Self {
        let trial = Self {
            home: temp_dir(),
            stand_ins: StandIns::new(),
        };
        trial.stand_ins.add("gh", r#"[ "$1" != api ] || echo '{}'"#);
        // The gates of this repository would run this test again. If the script
        // took them by mistake, they would end here.
        trial.stand_ins.add("cargo", "exit 1");

        let home = trial.home.path();
        let identity = "[user]\n\tname = Test\n\temail = test@example.com\n";
        fs::write(home.join(".gitconfig"), identity).unwrap();
        fs::create_dir(trial.tmp()).unwrap();
        fs::create_dir_all(trial.repo().join(".skymill")).unwrap();
        let gates = trial.repo().join(".skymill/gates.sh");
        let [out, err] = PRINTED;
        let body = format!("echo '{out}'\necho '{err}' >&2\ncd \"$(dirname \"$0\")/..\"\n{body}");
        let text = trial.stand_ins.script(GATES[0], "\"$#\"", &body);
        fs::write(&gates, text).unwrap();
        fs::set_permissions(&gates, fs::Permissions::from_mode(0o755)).unwrap();
        fs::write(trial.repo().join("README.md"), "A trial\n").unwrap();
        fs::write(trial.repo().join(".gitignore"), "/target/\n").unwrap();

        let origin = trial.origin();
        let origin = origin.to_str().unwrap();
        trial.git(&["init", "-q", "--bare", "-b", "main", origin]);
        trial.git(&["init", "-q", "-b", BRANCH]);
        trial.git(&["remote", "add", "origin", origin]);
        trial.git(&["add", "."]);
        trial.git(&["commit", "-q", "-m", "first"]);
        trial.git(&["push", "-q", "-u", "origin", BRANCH]);
        // Git ignores this one, so it is no change.
        fs::create_dir(trial.repo().join("target")).unwrap();
        fs::write(trial.repo().join("target/built"), "").unwrap();
        trial
    }

    fn repo(&self) -> PathBuf {
        self.home.path().join("repo")
    }

    fn origin(&self) -> PathBuf {
        self.home.path().join("origin.git")
    }

    /// The `TMPDIR` of the script, empty before it starts.
    fn tmp(&self) -> PathBuf {
        self.home.path().join("tmp")
    }

    /// Makes `gh` fail for the calls that start with `call`.
    fn fail_gh(&self, call: &str) {
        let body = format!(r#"case "$*" in "{call}"*) echo "HTTP 403" >&2; exit 1 ;; esac"#);
        self.stand_ins.add("gh", &body);
    }

    /// A program in the repository, with the stand-ins first in `PATH`.
    fn command(&self, program: impl Into<PathBuf>) -> Command {
        let mut path = OsString::from(self.stand_ins.bin());
        path.push(":");
        path.push(env::var_os("PATH").expect("a PATH"));
        let mut command = Command::new(program.into());
        command
            .env_clear()
            .env("PATH", path)
            .env("HOME", self.home.path())
            .env("TMPDIR", self.tmp())
            .current_dir(self.repo())
            .stdin(Stdio::null());
        command
    }

    /// What a tool prints.
    #[track_caller]
    fn output_of(&self, tool: &str, args: &[&str]) -> String {
        let output = self.command(tool).args(args).output();
        let output = output.unwrap_or_else(|error| panic!("{tool} does not start: {error}"));
        assert!(output.status.success(), "{tool} {args:?}: {output:?}");
        String::from_utf8(output.stdout).unwrap().trim().to_owned()
    }

    #[track_caller]
    fn git(&self, args: &[&str]) -> String {
        self.output_of("git", args)
    }

    #[track_caller]
    fn head(&self) -> String {
        self.git(&["rev-parse", "HEAD"])
    }

    #[track_caller]
    fn state(&self) -> State {
        let origin = self.origin();
        State {
            head: self.head(),
            branch: self.git(&["branch", "--show-current"]),
            status: self.git(&["status", "--porcelain"]),
            branches: self.git(&["for-each-ref", "refs/heads"]),
            branches_of_origin: self.git(&["-C", origin.to_str().unwrap(), "for-each-ref"]),
        }
    }

    /// Makes a commit of what is changed, which `origin` then has, too.
    #[track_caller]
    fn commit_and_push(&self) {
        self.git(&["commit", "-q", "-a", "-m", "second"]);
        self.git(&["push", "-q", "origin", BRANCH]);
        assert_eq!(self.state().status, "", "all of it is in the commit");
    }

    fn script(&self) -> Command {
        self.command(repository().join(SCRIPT))
    }

    #[track_caller]
    fn confirm(&self) -> Output {
        output(self.script())
    }

    fn has_call(&self, words: &[&str]) -> bool {
        self.stand_ins.calls().iter().any(|call| is(call, words))
    }

    /// Asserts that the script told why on stderr, and did nothing else.
    #[track_caller]
    fn assert_refused(&self, output: &Output, text: &str) {
        assert!(!output.status.success(), "{text}: {output:?}");
        let message = String::from_utf8_lossy(&output.stderr);
        assert!(message.contains(text), "no '{text}': {output:?}");
        assert!(!self.has_call(&GATES), "{text}: the gates ran");
        assert!(!self.has_call(&STATUS), "{text}: a status was given");
    }

    /// Asserts that the gates ran once, without an argument, and that one
    /// status was given, for `commit`.
    #[track_caller]
    fn assert_status(&self, commit: &str, state: &str, result: &str) {
        let calls = self.stand_ins.calls();
        assert_eq!(calls[only(&calls, &GATES)], ["gates", "0"]);
        let status = &calls[only(&calls, &STATUS)];
        assert_eq!(option(status, "--method"), Some("POST"), "{status:?}");
        let path = format!("repos/{{owner}}/{{repo}}/statuses/{commit}");
        assert!(has(status, &path), "no {path} in {status:?}");
        let arch = self.output_of("uname", &["-m"]);
        let mut expected = [
            format!("state={state}"),
            format!("context={CONTEXT}"),
            format!("description={result} on {arch} in 0 min"),
        ];
        expected.sort();
        assert_eq!(fields(status), expected, "{status:?}");
    }

    /// Asserts that the gates ran, but no status was given, as something was
    /// not as before.
    #[track_caller]
    fn assert_changed(&self, output: &Output) {
        assert!(!output.status.success(), "{output:?}");
        assert!(self.has_call(&GATES), "the gates did not run: {output:?}");
        assert!(!self.has_call(&STATUS), "a status was given");
        assert!(printed(output).contains("changed"), "{output:?}");
    }
}

#[track_caller]
fn output(mut script: Command) -> Output {
    let output = script.output();
    output.unwrap_or_else(|error| panic!("{SCRIPT} does not start: {error}"))
}

/// What is given with `-f`, sorted.
fn fields(call: &Call) -> Vec<&str> {
    let pairs = call.windows(2).filter(|pair| pair[0] == "-f");
    let mut fields: Vec<&str> = pairs.map(|pair| pair[1].as_str()).collect();
    fields.sort_unstable();
    fields
}

/// All that the script printed, on stdout and on stderr.
fn printed(output: &Output) -> String {
    let [out, err] = [&output.stdout, &output.stderr].map(|bytes| String::from_utf8_lossy(bytes));
    format!("{out}\n{err}")
}

/// Asserts that the folder has nothing in it.
#[cfg(target_os = "linux")]
#[track_caller]
fn assert_empty(folder: &Path) {
    let left: Vec<_> = fs::read_dir(folder)
        .expect("the folder")
        .map(|entry| entry.expect("a file").path())
        .collect();
    assert!(left.is_empty(), "{left:?}");
}

// AC-20

#[test]
fn m9_1_ac20_a_changed_file_is_refused() {
    let trial = Trial::new("");
    fs::write(trial.repo().join("README.md"), "Another text\n").unwrap();
    trial.assert_refused(&trial.confirm(), "commit");
}

#[test]
fn m9_1_ac20_a_new_file_is_refused() {
    let trial = Trial::new("");
    fs::write(trial.repo().join("new.txt"), "").unwrap();
    trial.assert_refused(&trial.confirm(), "commit");
}

#[test]
fn m9_1_ac20_a_commit_that_is_not_pushed_is_refused() {
    let trial = Trial::new("");
    trial.git(&["commit", "-q", "--allow-empty", "-m", "second"]);
    trial.assert_refused(&trial.confirm(), "push");
}

#[test]
fn m9_1_ac20_a_commit_that_origin_has_gone_on_from_is_refused() {
    let trial = Trial::new("");
    // From another clone, so that only a fetch tells the repository.
    let origin = trial.origin();
    let other = trial.home.path().join("other");
    let [origin, other] = [&origin, &other].map(|path| path.to_str().unwrap());
    trial.git(&["clone", "-q", "-b", BRANCH, origin, other]);
    let second = ["commit", "-q", "--allow-empty", "-m", "second"];
    trial.git(&[&["-C", other][..], &second].concat());
    trial.git(&["-C", other, "push", "-q", "origin", BRANCH]);
    trial.assert_refused(&trial.confirm(), "push");
}

#[test]
fn m9_1_ac20_without_a_login_at_github_it_refuses() {
    let trial = Trial::new("");
    trial.fail_gh("auth status");
    trial.assert_refused(&trial.confirm(), "gh auth login");
}

#[test]
fn m9_1_ac20_a_repository_without_gates_is_refused() {
    let trial = Trial::new("");
    trial.git(&["rm", "-q", ".skymill/gates.sh"]);
    trial.commit_and_push();
    trial.assert_refused(&trial.confirm(), "gates.sh");
}

#[test]
fn m9_1_ac20_gates_without_the_right_to_run_are_refused() {
    let trial = Trial::new("");
    let gates = trial.repo().join(".skymill/gates.sh");
    fs::set_permissions(&gates, fs::Permissions::from_mode(0o644)).unwrap();
    trial.commit_and_push();
    trial.assert_refused(&trial.confirm(), "gates.sh");
}

#[cfg(target_os = "linux")]
#[test]
fn m9_1_ac20_root_is_refused() {
    let trial = Trial::new("");
    trial.stand_ins.add("id", "echo 0");
    trial.assert_refused(&trial.confirm(), "root");
}

/// As `truncate` does it on ext4: the file is there, but not that long. Notes
/// the full path of the file in `made`.
#[cfg(target_os = "linux")]
fn truncate_on_ext4(trial: &Trial) -> PathBuf {
    let made = trial.stand_ins.file("made");
    let body = format!(
        r#"for file; do :; done
: >>"$file"
realpath "$file" >>'{}'
[ "$1 $2" != "-s 17T" ] || {{ echo "truncate: File too large" >&2; exit 1; }}"#,
        made.display()
    );
    trial.stand_ins.add("truncate", &body);
    made
}

#[cfg(target_os = "linux")]
#[test]
fn m9_1_ac20_a_tmpdir_that_holds_no_file_of_17_tib_is_refused() {
    let trial = Trial::new("");
    let made = truncate_on_ext4(&trial);
    trial.assert_refused(&trial.confirm(), "TMPDIR");
    let made = fs::read_to_string(made).expect("a file that was tried");
    let tmp = fs::canonicalize(trial.tmp()).unwrap();
    assert!(Path::new(made.trim()).starts_with(tmp), "{made}");
    assert_empty(&trial.tmp());
}

#[cfg(target_os = "linux")]
#[test]
fn m9_1_ac20_without_tmpdir_it_tries_tmp() {
    let trial = Trial::new("");
    let made = truncate_on_ext4(&trial);
    let mut script = trial.script();
    script.env_remove("TMPDIR");
    trial.assert_refused(&output(script), "TMPDIR");
    let made = fs::read_to_string(made).expect("a file that was tried");
    let made = Path::new(made.trim());
    let tmp = fs::canonicalize("/tmp").unwrap();
    assert_eq!(made.parent(), Some(&*tmp), "{made:?}");
    assert!(!made.exists(), "{made:?} is still there");
}

// AC-21

/// Asserts that the gates passed, and that the script told so everywhere.
#[track_caller]
fn assert_confirmed(trial: &Trial, output: &Output) {
    let commit = trial.head();
    assert_eq!(output.status.code(), Some(0), "{output:?}");
    trial.assert_status(&commit, "success", "passed");
    for line in PRINTED {
        assert!(printed(output).contains(line), "no '{line}': {output:?}");
    }
    let stdout = String::from_utf8_lossy(&output.stdout);
    let last = stdout.lines().last().expect("a last line");
    for word in [CONTEXT, "success", &commit[..7]] {
        assert!(last.contains(word), "no {word} in '{last}'");
    }
}

#[test]
fn m9_1_ac21_gates_that_pass_on_a_branch() {
    let trial = Trial::new("");
    let output = trial.confirm();
    assert_confirmed(&trial, &output);
    #[cfg(target_os = "linux")]
    assert_empty(&trial.tmp());
}

#[test]
fn m9_1_ac21_gates_that_pass_at_a_detached_head() {
    let trial = Trial::new("");
    let commit = format!("origin/{BRANCH}");
    trial.git(&["switch", "-q", "--detach", &commit]);
    let output = trial.confirm();
    assert_confirmed(&trial, &output);
}

// AC-22

#[test]
fn m9_1_ac22_gates_that_fail() {
    let trial = Trial::new("exit 1");
    let output = trial.confirm();
    assert!(!output.status.success(), "{output:?}");
    trial.assert_status(&trial.head(), "failure", "failed");
}

// AC-23

#[test]
fn m9_1_ac23_gates_that_write_a_new_file() {
    let trial = Trial::new("echo new >new.txt");
    trial.assert_changed(&trial.confirm());
}

#[test]
fn m9_1_ac23_gates_that_change_a_file() {
    let trial = Trial::new("echo more >>README.md");
    trial.assert_changed(&trial.confirm());
}

#[test]
fn m9_1_ac23_gates_that_make_a_commit() {
    let trial = Trial::new("git commit -q --allow-empty -m second");
    trial.assert_changed(&trial.confirm());
}

// AC-24

#[test]
fn m9_1_ac24_a_status_that_cannot_be_given() {
    for (gates, result) in [("exit 0", "passed"), ("exit 1", "failed")] {
        let trial = Trial::new(gates);
        trial.fail_gh("api");
        let output = trial.confirm();
        assert!(!output.status.success(), "{result}: {output:?}");
        assert!(trial.has_call(&STATUS), "{result}: no status was tried");
        let printed = printed(&output);
        for text in ["not posted", result] {
            assert!(printed.contains(text), "no '{text}': {output:?}");
        }
    }
}

// AC-25

#[test]
fn m9_1_ac25_the_repository_is_as_before() {
    for gates in ["exit 0", "exit 1"] {
        let trial = Trial::new(gates);
        let before = trial.state();
        let output = trial.confirm();
        assert!(trial.has_call(&STATUS), "{gates}: no status: {output:?}");
        assert_eq!(trial.state(), before, "{gates}");
    }
}

#[test]
fn m9_1_ac25_a_branch_that_origin_no_longer_has_stays() {
    let trial = Trial::new("");
    trial.git(&["push", "-q", "origin", &format!("{BRANCH}:old")]);
    let origin = trial.origin();
    trial.git(&["-C", origin.to_str().unwrap(), "branch", "-q", "-D", "old"]);
    let known = || trial.git(&["for-each-ref", "refs/remotes/origin/old"]);
    let before = known();
    assert!(before.starts_with(&trial.head()), "'{before}'");
    let output = trial.confirm();
    assert_confirmed(&trial, &output);
    assert_eq!(known(), before);
}

// AC-26

#[test]
fn m9_1_ac26_gates_that_a_person_stops() {
    let trial = Trial::new("kill -INT $PPID\nexit 1");
    let output = trial.confirm();
    assert!(trial.has_call(&GATES), "the gates did not run: {output:?}");
    assert_eq!(output.status.code(), Some(130), "{output:?}");
    assert!(!trial.has_call(&STATUS), "a status was given");
}
