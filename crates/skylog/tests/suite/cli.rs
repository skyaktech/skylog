//! The real binary. Only runs that end before a window opens.

use std::{
    ffi::OsStr,
    fs,
    os::unix::ffi::OsStrExt as _,
    path::{Path, PathBuf},
    process::{Command, Output, Stdio},
    sync::mpsc::{self, Receiver},
    thread,
    time::{Duration, Instant},
};

use skylog::{
    app::{self, Os},
    args::{Options, USAGE},
};
use skylog_core::instance::{Claim, Listening, Request, claim};
use tempfile::TempDir;

use crate::args::M7_3_USAGE;
use crate::files::{GUARD, temp_dir};
use crate::instance_ui::{no_files, request};
use crate::linux_paths::vars;

/// The real `skylog` at `program`, not yet started, which cannot reach the
/// files of the person who runs the tests.
pub fn command(program: impl AsRef<OsStr>, home: &Path) -> Command {
    let mut command = Command::new(program);
    command
        .env("HOME", home)
        .env_remove("XDG_CONFIG_HOME")
        .env_remove("XDG_STATE_HOME");
    command
}

fn skylog(args: &[&str]) -> Output {
    let home = temp_dir();
    command(env!("CARGO_BIN_EXE_skylog"), home.path())
        .args(args)
        .output()
        .unwrap()
}

#[test]
fn help_goes_to_stdout() {
    let output = skylog(&["--help"]);
    assert!(output.status.success());
    assert_eq!(String::from_utf8_lossy(&output.stdout).trim_end(), USAGE);
    assert!(output.stderr.is_empty());
}

#[test]
fn a_mistake_fails_and_says_why() {
    let output = skylog(&["--lines", "many"]);
    assert_eq!(output.status.code(), Some(1));
    assert!(output.stdout.is_empty());
    let message = String::from_utf8_lossy(&output.stderr);
    assert!(message.starts_with("skylog: --lines needs a whole number, not 'many'"));
    assert!(message.contains(USAGE));
}

/// As in `skylog --help | head -1`.
#[test]
fn a_reader_that_is_gone_is_no_panic() {
    let gone = || {
        let (reader, writer) = std::io::pipe().expect("a pipe");
        drop(reader);
        writer
    };
    let home = temp_dir();
    let skylog = || command(env!("CARGO_BIN_EXE_skylog"), home.path());
    let output = skylog().arg("--help").stdout(gone()).output().unwrap();
    assert_eq!(output.status.code(), Some(0), "{output:?}");
    assert!(output.stderr.is_empty(), "{output:?}");
    let output = skylog().arg("--follow").stderr(gone()).output().unwrap();
    assert_eq!(output.status.code(), Some(1), "{output:?}");
}

/// As a file system that is not of a Mac may have it.
#[test]
fn an_argument_that_is_not_text_is_no_panic() {
    let home = temp_dir();
    let not_text = OsStr::from_bytes(b"\xff.log");
    let run = |args: &[&OsStr]| {
        let output = command(env!("CARGO_BIN_EXE_skylog"), home.path())
            .args(args)
            .output()
            .unwrap();
        assert_eq!(output.status.code(), Some(1), "{args:?}: {output:?}");
        String::from_utf8(output.stderr).expect("the message is text")
    };
    let message = run(&[not_text, "--lines".as_ref(), "many".as_ref()]);
    assert!(
        message.starts_with("skylog: --lines needs a whole number, not 'many'"),
        "{message}"
    );
    let message = run(&[OsStr::from_bytes(b"--\xff")]);
    assert!(
        message.starts_with("skylog: unknown argument '--\u{fffd}'"),
        "{message}"
    );
}

// Spec M7-3, AC-3 and AC-4.

#[test]
fn m7_3_ac3_a_mistake_before_several_files_fails_and_says_why() {
    let output = skylog(&["--follow", "a.log", "b.log"]);
    assert_eq!(output.status.code(), Some(1));
    assert!(output.stdout.is_empty());
    let message = String::from_utf8_lossy(&output.stderr);
    assert!(
        message.starts_with("skylog: unknown argument '--follow'"),
        "{message}"
    );
    assert!(message.contains(USAGE), "{message}");
}

#[test]
fn m7_3_ac4_help_prints_the_usage() {
    let output = skylog(&["--help"]);
    assert!(output.status.success());
    let printed = String::from_utf8_lossy(&output.stdout);
    assert_eq!(printed.trim_end(), M7_3_USAGE);
}

// Spec M7-4, AC-23 and AC-24.

/// Runs a `skylog` to its end. One that does not end is killed.
#[track_caller]
fn run_to_end(mut command: Command) -> Output {
    let mut child = command
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("start skylog");
    let start = Instant::now();
    while child.try_wait().expect("wait for skylog").is_none() {
        if start.elapsed() > GUARD {
            child.kill().expect("kill skylog");
            let output = child.wait_with_output().expect("wait for skylog");
            panic!("{command:?} did not end: {output:?}");
        }
        thread::sleep(Duration::from_millis(5));
    }
    child.wait_with_output().expect("read what skylog wrote")
}

/// Another skylog that has the folder of a home of its own and listens.
struct Other {
    home: TempDir,
    /// Where the second one is started.
    work: PathBuf,
    /// Its `XDG_STATE_HOME`, if that is set.
    state: Option<PathBuf>,
    folder: PathBuf,
    taken: Receiver<Request>,
    _listening: Listening,
}

impl Other {
    /// With the folder that a home gives on this system.
    fn new() -> Self {
        Self::with_state(None)
    }

    /// With the folder that `XDG_STATE_HOME` gives, as this folder in the home.
    fn with_state(state: Option<&str>) -> Self {
        // The usual place is too long for a socket under `Library`.
        let home = tempfile::Builder::new().prefix("skylog").tempdir_in("/tmp");
        let home = home.expect("make a home folder");
        let work = home.path().join("work");
        fs::create_dir_all(work.join("sub")).unwrap();
        // `/tmp` is a link, and a program is told where it leads.
        let work = fs::canonicalize(work).unwrap();
        for name in ["a.log", "sub/b.log", "-x.log"] {
            fs::write(work.join(name), "one line\n").unwrap();
        }
        let state = state.map(|name| home.path().join(name));
        let folder = match &state {
            Some(state) => state.join("skylog"),
            None => {
                let vars = vars(&[("HOME", home.path().to_str().unwrap())]);
                let folder = app::instance_folder(&Options::default(), Os::HERE, &vars);
                folder.expect("a folder for this home")
            }
        };
        let Claim::First(listener) = claim(&folder, &no_files(), GUARD) else {
            panic!("the test does not get the folder");
        };
        let (send, taken) = mpsc::channel();
        let listening = listener.listen(move |request| {
            let _ = send.send(request);
        });
        Self {
            home,
            work,
            state,
            folder,
            taken,
            _listening: listening,
        }
    }

    /// Runs the real binary in `work` to its end. One that does not end is
    /// killed: it has opened a window.
    fn run(&self, args: &[&str]) -> Output {
        self.run_as(args, |_| {})
    }

    /// As [`Self::run`], with a command that `change` has changed.
    fn run_as(&self, args: &[&str], change: impl FnOnce(&mut Command)) -> Output {
        let mut command = command(env!("CARGO_BIN_EXE_skylog"), self.home.path());
        if let Some(state) = &self.state {
            command.env("XDG_STATE_HOME", state);
        }
        command.args(args).current_dir(&self.work);
        change(&mut command);
        run_to_end(command)
    }

    /// All requests that came. Sends one more to tell that they are all.
    fn all_taken(&self) -> Vec<Request> {
        let last = request(&["/the last one"]);
        assert!(matches!(claim(&self.folder, &last, GUARD), Claim::Sent));
        let mut requests = Vec::new();
        loop {
            let next = self.taken.recv_timeout(GUARD).expect("the last request");
            if next == last {
                return requests;
            }
            requests.push(next);
        }
    }
}

/// Asserts that a start with `args` hands over `files`, those that do not
/// begin at the root in the folder it was started in, and says nothing.
#[track_caller]
fn assert_hands_over(args: &[&str], files: &[&str]) {
    assert_hands_over_to(&Other::new(), args, files);
}

#[track_caller]
fn assert_hands_over_to(other: &Other, args: &[&str], files: &[&str]) {
    let output = other.run(args);
    let expected: Vec<PathBuf> = files.iter().map(|file| other.work.join(file)).collect();
    assert!(expected.iter().all(|path| Path::is_absolute(path)));
    assert_eq!(output.status.code(), Some(0), "{args:?}: {output:?}");
    assert_eq!(String::from_utf8_lossy(&output.stdout), "", "{args:?}");
    assert_eq!(String::from_utf8_lossy(&output.stderr), "", "{args:?}");
    assert_eq!(other.all_taken(), [request(&expected)], "{args:?}");
}

#[test]
fn m7_4_ac23_a_start_without_files() {
    assert_hands_over(&[], &[]);
}

#[test]
fn m7_4_ac23_files_in_the_order_given() {
    let files = ["a.log", "sub/b.log", "/tmp/c.log", "a.log"];
    assert_hands_over(&files, &files);
}

#[test]
fn m7_4_ac23_a_file_that_starts_with_a_dash() {
    assert_hands_over(&["--", "-x.log"], &["-x.log"]);
}

#[test]
fn m7_4_ac23_a_file_that_is_not_there() {
    assert_hands_over(&["nothere.log"], &["nothere.log"]);
}

#[test]
fn m7_4_ac24_help_and_a_mistake_send_nothing() {
    let other = Other::new();
    let output = other.run(&["--help"]);
    assert_eq!(output.status.code(), Some(0));
    assert_eq!(String::from_utf8_lossy(&output.stdout).trim_end(), USAGE);
    for args in [&["--lines", "many"][..], &["a.log", "--follow"]] {
        let output = other.run(args);
        assert_eq!(output.status.code(), Some(1), "{args:?}");
        assert!(!output.stderr.is_empty(), "{args:?}: no message");
    }
    assert_eq!(other.all_taken(), []);
}

// Spec M9-1, AC-9. The tests of AC-23 above are for the folder in the home.

#[cfg(target_os = "linux")]
#[test]
fn m9_1_ac9_a_start_with_a_state_folder_of_its_own() {
    let files = ["a.log", "sub/b.log"];
    assert_hands_over_to(&Other::with_state(Some("state")), &files, &files);
}

// Spec M9-2, AC-14.

/// What a start can find in `WAYLAND_DISPLAY` and `DISPLAY` that names no
/// display: nothing, or an empty text.
#[cfg(target_os = "linux")]
const NO_DISPLAY: [[Option<&str>; 2]; 4] = [
    [None, None],
    [Some(""), Some("")],
    [None, Some("")],
    [Some(""), None],
];

#[cfg(target_os = "linux")]
fn set_display(command: &mut Command, values: [Option<&str>; 2]) {
    for (name, value) in ["WAYLAND_DISPLAY", "DISPLAY"].into_iter().zip(values) {
        match value {
            None => command.env_remove(name),
            Some(value) => command.env(name, value),
        };
    }
}

#[cfg(target_os = "linux")]
#[track_caller]
fn assert_ends_without_a_display(values: [Option<&str>; 2]) {
    let home = temp_dir();
    let log = home.path().join("a.log");
    fs::write(&log, "one line\n").unwrap();
    let mut command = command(env!("CARGO_BIN_EXE_skylog"), home.path());
    command.arg(&log);
    set_display(&mut command, values);
    let output = run_to_end(command);
    assert_eq!(output.status.code(), Some(1), "{values:?}: {output:?}");
    assert!(output.stdout.is_empty(), "{values:?}: {output:?}");
    let message = String::from_utf8_lossy(&output.stderr);
    assert_eq!(message.lines().count(), 1, "{values:?}: {message}");
    // `DISPLAY` is in the name of the other one, too.
    let rest = message.replace("WAYLAND_DISPLAY", "");
    assert!(rest.len() < message.len(), "{values:?}: {message}");
    assert!(rest.contains("DISPLAY"), "{values:?}: {message}");
}

#[cfg(target_os = "linux")]
#[test]
fn m9_2_ac14_a_start_without_a_display_says_so_and_ends() {
    assert_ends_without_a_display(NO_DISPLAY[0]);
}

#[cfg(target_os = "linux")]
#[test]
fn m9_2_ac14_an_empty_variable_is_no_display() {
    for values in &NO_DISPLAY[1..] {
        assert_ends_without_a_display(*values);
    }
}

#[cfg(target_os = "linux")]
#[test]
fn m9_2_ac14_help_needs_no_display() {
    let home = temp_dir();
    for values in NO_DISPLAY {
        let mut command = command(env!("CARGO_BIN_EXE_skylog"), home.path());
        command.arg("--help");
        set_display(&mut command, values);
        let output = run_to_end(command);
        assert_eq!(output.status.code(), Some(0), "{values:?}: {output:?}");
        let printed = String::from_utf8_lossy(&output.stdout);
        assert_eq!(printed.trim_end(), USAGE, "{values:?}");
        assert!(output.stderr.is_empty(), "{values:?}: {output:?}");
    }
}

#[cfg(target_os = "linux")]
#[test]
fn m9_2_ac14_files_are_handed_over_without_a_display() {
    for values in NO_DISPLAY {
        let other = Other::new();
        let output = other.run_as(&["a.log"], |command| set_display(command, values));
        assert_eq!(output.status.code(), Some(0), "{values:?}: {output:?}");
        assert!(output.stderr.is_empty(), "{values:?}: {output:?}");
        let file = other.work.join("a.log");
        assert_eq!(other.all_taken(), [request(&[file])], "{values:?}");
    }
}
