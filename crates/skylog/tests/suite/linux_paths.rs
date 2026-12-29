//! Where the app keeps its files on each system. Spec M9-1, AC-4 to AC-8.

use std::{ffi::OsString, path::PathBuf, time::Duration};

use skylog::{
    app::{self, Os},
    args::{Command, Options, parse},
};

const CONFIG: &str = "XDG_CONFIG_HOME";
const STATE: &str = "XDG_STATE_HOME";
const HOME: (&str, &str) = ("HOME", "/home/someone");

/// What is no absolute path.
const NOT_ABSOLUTE: [&str; 4] = ["", "state", "./state", "~/state"];

/// An environment with only these variables.
pub fn vars(pairs: &[(&str, &str)]) -> impl Fn(&str) -> Option<OsString> + use<> {
    let pairs: Vec<(String, OsString)> = pairs
        .iter()
        .map(|(name, value)| (name.to_string(), value.into()))
        .collect();
    move |name| {
        let found = pairs.iter().find(|(known, _)| known == name);
        found.map(|(_, value)| value.clone())
    }
}

/// Asserts where the highlighters and the session of a plain start are.
#[track_caller]
fn assert_paths(os: Os, pairs: &[(&str, &str)], highlighters: Option<&str>, session: Option<&str>) {
    let vars = vars(pairs);
    let found = app::highlighters_path(os, &vars);
    let expected = highlighters.map(PathBuf::from);
    assert_eq!(found, expected, "{os:?}, {pairs:?}: the highlighters");
    let found = app::session_path(&Options::default(), os, &vars);
    let expected = session.map(PathBuf::from);
    assert_eq!(found, expected, "{os:?}, {pairs:?}: the session");
}

// AC-4

#[test]
fn m9_1_ac4_macos_keeps_both_in_library() {
    let highlighters = "/home/someone/Library/Application Support/skylog/highlighters.json";
    let session = "/home/someone/Library/Application Support/skylog/session.json";
    for pairs in [
        &[HOME][..],
        &[HOME, (CONFIG, "/x/config"), (STATE, "/x/state")],
    ] {
        assert_paths(Os::MacOs, pairs, Some(highlighters), Some(session));
    }
}

#[test]
fn m9_1_ac4_macos_without_a_home() {
    let xdg = [(CONFIG, "/x/config"), (STATE, "/x/state")];
    assert_paths(Os::MacOs, &[], None, None);
    assert_paths(Os::MacOs, &xdg, None, None);
    assert_paths(Os::MacOs, &[("HOME", ""), xdg[0], xdg[1]], None, None);
}

// AC-5 to AC-7

const HIGHLIGHTERS: &str = "/home/someone/.config/skylog/highlighters.json";
const SESSION: &str = "/home/someone/.local/state/skylog/session.json";
const X_HIGHLIGHTERS: &str = "/x/config/skylog/highlighters.json";
const X_SESSION: &str = "/x/state/skylog/session.json";

#[test]
fn m9_1_ac5_linux_keeps_the_highlighters_with_the_configuration() {
    for (pairs, expected) in [
        (&[HOME, (CONFIG, "/x/config")][..], X_HIGHLIGHTERS),
        (&[HOME], HIGHLIGHTERS),
    ] {
        let found = app::highlighters_path(Os::Linux, &vars(pairs));
        assert_eq!(found, Some(PathBuf::from(expected)), "{pairs:?}");
    }
}

#[test]
fn m9_1_ac6_linux_keeps_the_session_with_the_state() {
    for (pairs, expected) in [
        (&[HOME, (STATE, "/x/state")][..], X_SESSION),
        (&[HOME], SESSION),
    ] {
        let found = app::session_path(&Options::default(), Os::Linux, &vars(pairs));
        assert_eq!(found, Some(PathBuf::from(expected)), "{pairs:?}");
    }
}

#[test]
fn m9_1_ac7_a_variable_that_is_no_absolute_path_counts_as_not_there() {
    for value in NOT_ABSOLUTE {
        let xdg = [(CONFIG, value), (STATE, value)];
        let pairs = [HOME, xdg[0], xdg[1]];
        assert_paths(Os::Linux, &pairs, Some(HIGHLIGHTERS), Some(SESSION));
        assert_paths(Os::Linux, &xdg, None, None);
    }
    assert_paths(Os::Linux, &[], None, None);
}

#[test]
fn m9_1_ac7_an_absolute_path_needs_no_home() {
    let xdg = [(CONFIG, "/x/config"), (STATE, "/x/state")];
    assert_paths(Os::Linux, &xdg, Some(X_HIGHLIGHTERS), Some(X_SESSION));
}

#[test]
fn m9_1_ac7_each_file_goes_by_its_own_variable() {
    let config = (CONFIG, "/x/config");
    let state = (STATE, "/x/state");
    let highlighters = Some(X_HIGHLIGHTERS);
    let session = Some(X_SESSION);
    assert_paths(Os::Linux, &[HOME, config], highlighters, Some(SESSION));
    assert_paths(Os::Linux, &[config], highlighters, None);
    assert_paths(Os::Linux, &[HOME, state], Some(HIGHLIGHTERS), session);
    assert_paths(Os::Linux, &[state], None, session);
}

// AC-8

const SYSTEMS: [(Os, &str); 2] = [
    (
        Os::MacOs,
        "/home/someone/Library/Application Support/skylog",
    ),
    (Os::Linux, "/home/someone/.local/state/skylog"),
];

#[track_caller]
fn options(line: &str) -> Options {
    match parse(line.split_whitespace().map(String::from)) {
        Ok(Command::Run(options)) => options,
        other => panic!("'{line}' does not run the app: {other:?}"),
    }
}

/// Asserts the path of the session, and that its folder is the one claimed.
#[track_caller]
fn assert_folder(options: &Options, os: Os, pairs: &[(&str, &str)], folder: Option<&str>) {
    let vars = vars(pairs);
    let folder = folder.map(PathBuf::from);
    let what = format!("{os:?}, {pairs:?}, {options:?}");
    let session = folder.as_ref().map(|folder| folder.join("session.json"));
    let found = app::session_path(options, os, &vars);
    assert_eq!(found, session, "{what}: the session");
    let found = app::instance_folder(options, os, &vars);
    assert_eq!(found, folder, "{what}: the folder");
}

#[test]
fn m9_1_ac8_a_start_that_keeps_its_session() {
    for line in ["", "a.log", "server.log", "a.log b.log", "-- -x.log"] {
        let options = options(line);
        for (os, folder) in SYSTEMS {
            assert_folder(&options, os, &[HOME], Some(folder));
            assert_folder(&options, os, &[], None);
        }
        let state = [HOME, (STATE, "/x/state")];
        assert_folder(&options, Os::Linux, &state, Some("/x/state/skylog"));
    }
}

#[test]
fn m9_1_ac8_a_start_that_keeps_none() {
    let bench = Options {
        bench: Some(Duration::from_secs(3)),
        ..Options::default()
    };
    let lines = [
        "--no-session",
        "--no-session a.log",
        "a.log b.log --no-session",
        "--lines 42",
        "--bench 3",
        "--lines 42 --bench 3",
    ];
    for options in lines.map(options).into_iter().chain([bench]) {
        for (os, _) in SYSTEMS {
            let pairs = [HOME, (STATE, "/x/state")];
            assert_folder(&options, os, &pairs, None);
        }
    }
}
