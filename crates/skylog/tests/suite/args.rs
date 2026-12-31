use std::{ffi::OsString, os::unix::ffi::OsStringExt as _, path::PathBuf, time::Duration};

use skylog::{
    app::{self, Os},
    args::{Command, Options, Start, USAGE, parse},
};

use crate::linux_paths::vars;

fn parse_line(line: &str) -> Result<Command, String> {
    parse(line.split_whitespace().map(String::from))
}

fn run(start: Start, bench: Option<u64>) -> Result<Command, String> {
    Ok(Command::Run(Options {
        start,
        bench: bench.map(Duration::from_secs),
        session: true,
    }))
}

#[test]
fn ac1_no_arguments_means_no_file() {
    assert_eq!(parse_line(""), run(Start::Empty, None));
    assert_eq!(
        Options::default(),
        Options {
            start: Start::Empty,
            bench: None,
            session: true
        }
    );
}

#[test]
fn ac1_a_file_is_opened_at_the_start() {
    assert_eq!(
        parse_line("server.log"),
        run(Start::File(PathBuf::from("server.log")), None)
    );
}

#[test]
fn ac1_lines_alone_generate_a_log() {
    assert_eq!(
        parse_line("--lines 42"),
        run(Start::Generated { lines: 42 }, None)
    );
}

#[test]
fn ac1_bench_alone_generates_a_billion_lines() {
    assert_eq!(
        parse_line("--bench 3"),
        run(
            Start::Generated {
                lines: 1_000_000_000
            },
            Some(3)
        )
    );
}

#[test]
fn ac1_lines_and_bench_combine_in_any_order() {
    let expected = run(Start::Generated { lines: 42 }, Some(3));
    assert_eq!(parse_line("--lines 42 --bench 3"), expected);
    assert_eq!(parse_line("--bench 3 --lines 42"), expected);
}

#[test]
fn ac1_help_wins_when_it_comes_before_a_mistake() {
    for line in [
        "--help",
        "-h",
        "--lines 5 --help",
        "server.log --help",
        "server.log -h",
        "--bench 3 -h",
        "--help --follow",
        "-h a.log b.log",
    ] {
        assert_eq!(parse_line(line), Ok(Command::Help), "for '{line}'");
    }
}

#[test]
fn ac1_a_mistake_before_help_is_explained() {
    for (line, message) in [
        ("--follow --help", "unknown argument '--follow'"),
        (
            "--lines many --help",
            "--lines needs a whole number, not 'many'",
        ),
    ] {
        assert_eq!(parse_line(line), Err(message.to_string()), "for '{line}'");
    }
}

#[test]
fn ac2_new_mistakes_are_explained() {
    for (line, message) in [
        ("a.log --lines 5", "--lines cannot be used with a file"),
        ("--lines 5 a.log", "--lines cannot be used with a file"),
        ("a.log --bench 3", "--bench cannot be used with a file"),
        ("--bench 3 a.log", "--bench cannot be used with a file"),
        ("--follow", "unknown argument '--follow'"),
        ("-x", "unknown argument '-x'"),
        ("a.log --follow", "unknown argument '--follow'"),
    ] {
        assert_eq!(parse_line(line), Err(message.to_string()), "for '{line}'");
    }
}

#[test]
fn ac2_mistakes_of_today_are_explained_as_today() {
    for (line, message) in [
        ("--lines", "--lines needs a number"),
        ("--lines many", "--lines needs a whole number, not 'many'"),
        ("--lines -5", "--lines needs a whole number, not '-5'"),
        ("--bench", "--bench needs a number"),
        ("--bench 0", "--bench needs at least 1 second"),
        ("--bench 1.5", "--bench needs a whole number, not '1.5'"),
    ] {
        assert_eq!(parse_line(line), Err(message.to_string()), "for '{line}'");
    }
}

/// More than the system can wait for: the bench would end at once, or crash.
#[test]
fn a_bench_of_too_many_seconds_is_a_mistake() {
    let most = 1_000_000_000;
    let lines = 1_000_000_000;
    assert_eq!(
        parse_line(&format!("--bench {most}")),
        run(Start::Generated { lines }, Some(most))
    );
    for seconds in [most + 1, 10_000_000_000, u64::MAX - 3, u64::MAX] {
        assert_eq!(
            parse_line(&format!("--bench {seconds}")),
            Err("--bench needs at most 1000000000 seconds".to_string()),
            "for {seconds}"
        );
    }
}

#[test]
fn ac3_the_usage_names_every_argument() {
    for name in ["FILE", "--lines", "--bench", "--help"] {
        assert!(USAGE.contains(name), "the usage does not name {name}");
    }
}

/// As a file system that is not of a Mac may have it.
#[test]
fn a_file_whose_name_is_not_text() {
    let not_text = || OsString::from_vec(b"\xff.log".to_vec());
    let parse_all = |args: &[OsString]| parse(args.iter().cloned());
    let file = || Start::File(not_text().into());
    assert_eq!(parse_all(&[not_text()]), run(file(), None));
    assert_eq!(parse_all(&["--".into(), not_text()]), run(file(), None));
    let three = Start::Files(vec!["a.log".into(), not_text().into(), "b.log".into()]);
    let args = ["a.log".into(), not_text(), "b.log".into()];
    assert_eq!(parse_all(&args), run(three, None));
}

#[test]
fn an_option_that_is_not_text_is_a_mistake() {
    let not_text = |start: &[u8]| OsString::from_vec([start, b"\xff"].concat());
    for (args, message) in [
        (vec![not_text(b"--x")], "unknown argument '--x\u{fffd}'"),
        (vec![not_text(b"-")], "unknown argument '-\u{fffd}'"),
        (
            vec!["--lines".into(), not_text(b"5")],
            "--lines needs a whole number, not '5\u{fffd}'",
        ),
    ] {
        assert_eq!(
            parse(args.clone()),
            Err(message.to_string()),
            "for {args:?}"
        );
    }
}

// Spec M7-2, AC-26.

fn without_session(start: Start) -> Result<Command, String> {
    Ok(Command::Run(Options {
        start,
        bench: None,
        session: false,
    }))
}

#[test]
fn m7_2_ac26_no_session_is_an_option_of_its_own() {
    let file = || Start::File(PathBuf::from("server.log"));
    for (line, start) in [
        ("--no-session", Start::Empty),
        ("--no-session server.log", file()),
        ("server.log --no-session", file()),
        ("--no-session --lines 42", Start::Generated { lines: 42 }),
        ("--lines 42 --no-session", Start::Generated { lines: 42 }),
    ] {
        assert_eq!(parse_line(line), without_session(start), "for '{line}'");
    }
}

#[test]
fn m7_2_ac26_without_it_there_is_a_session() {
    for line in ["", "server.log", "--lines 42", "--bench 3"] {
        let Ok(Command::Run(options)) = parse_line(line) else {
            panic!("'{line}' does not run the app");
        };
        assert!(options.session, "for '{line}'");
    }
    assert!(Options::default().session, "by default");
}

#[test]
fn m7_2_ac26_the_usage_tells_of_no_session() {
    let expected = "--no-session      start without the tabs of last time, and keep none";
    assert!(
        USAGE.lines().any(|line| line.trim() == expected),
        "no line '{expected}' in {USAGE}"
    );
}

// Spec M7-3, AC-1 to AC-4.

fn files(paths: &[&str]) -> Start {
    Start::Files(paths.iter().map(PathBuf::from).collect())
}

#[test]
fn m7_3_ac1_several_files_in_the_order_given() {
    for paths in [
        &["b.log", "a.log"][..],
        &["e.log", "a.log", "d.log", "b.log", "c.log"],
        &["a.log", "a.log"],
        &["a.log", "b.log", "a.log"],
    ] {
        let line = paths.join(" ");
        assert_eq!(parse_line(&line), run(files(paths), None), "for '{line}'");
    }
}

#[test]
fn m7_3_ac1_options_stand_before_between_and_after_the_files() {
    let paths = ["a.log", "b.log", "c.log"];
    for line in [
        "--no-session a.log b.log c.log",
        "a.log --no-session b.log c.log",
        "a.log b.log --no-session c.log",
        "a.log b.log c.log --no-session",
    ] {
        assert_eq!(
            parse_line(line),
            without_session(files(&paths)),
            "for '{line}'"
        );
    }
    assert_eq!(
        parse_line("a.log --no-session b.log"),
        without_session(files(&["a.log", "b.log"]))
    );
}

#[test]
fn m7_3_ac2_after_two_dashes_every_argument_is_a_file() {
    for (line, paths) in [
        (
            "-- -x.log --help --no-session",
            &["-x.log", "--help", "--no-session"][..],
        ),
        ("a.log -- -b.log", &["a.log", "-b.log"]),
        ("-- --lines 5", &["--lines", "5"]),
        ("-- --bench -h", &["--bench", "-h"]),
        // Only the first one tells that files follow.
        ("-- a.log --", &["a.log", "--"]),
    ] {
        assert_eq!(parse_line(line), run(files(paths), None), "for '{line}'");
    }
    assert_eq!(
        parse_line("--no-session -- -x.log --no-session"),
        without_session(files(&["-x.log", "--no-session"]))
    );
    assert_eq!(
        parse_line("-- -x.log"),
        run(Start::File(PathBuf::from("-x.log")), None)
    );
}

#[test]
fn m7_3_ac2_two_dashes_with_nothing_after_them_change_nothing() {
    assert_eq!(parse_line("--"), run(Start::Empty, None));
    assert_eq!(
        parse_line("a.log --"),
        run(Start::File(PathBuf::from("a.log")), None)
    );
    assert_eq!(
        parse_line("a.log b.log --"),
        run(files(&["a.log", "b.log"]), None)
    );
    assert_eq!(
        parse_line("--lines 42 --"),
        run(Start::Generated { lines: 42 }, None)
    );
}

#[test]
fn m7_3_ac3_a_generated_log_with_any_number_of_files_fails() {
    let lines = "--lines cannot be used with a file";
    let bench = "--bench cannot be used with a file";
    for (line, message) in [
        ("a.log b.log --lines 5", lines),
        ("a.log --lines 5 b.log", lines),
        ("--lines 5 a.log b.log c.log", lines),
        ("--lines 5 -- a.log b.log", lines),
        ("--lines 5 -- a.log", lines),
        ("--bench 3 a.log b.log", bench),
        ("a.log b.log --bench 3", bench),
        ("--bench 3 -- a.log", bench),
    ] {
        assert_eq!(parse_line(line), Err(message.to_string()), "for '{line}'");
    }
}

#[test]
fn m7_3_ac3_other_mistakes_with_several_files_are_explained_as_today() {
    for (line, message) in [
        ("--follow a.log b.log", "unknown argument '--follow'"),
        ("a.log b.log -x", "unknown argument '-x'"),
        ("-x -- a.log", "unknown argument '-x'"),
        ("a.log b.log --lines", "--lines needs a number"),
        (
            "a.log b.log --lines many",
            "--lines needs a whole number, not 'many'",
        ),
        ("a.log b.log --bench 0", "--bench needs at least 1 second"),
    ] {
        assert_eq!(parse_line(line), Err(message.to_string()), "for '{line}'");
    }
}

/// The text of the criterion.
pub const M7_3_USAGE: &str = "\
Usage: skylog [--no-session] [--] [FILE...]
       skylog [--lines N] [--bench SECONDS]

  FILE              a log file to open, each in a tab of its own
  --lines N         show a generated log of N lines (default 1000000000)
  --bench SECONDS   scroll a generated log by itself, print frame times, then quit
  --no-session      start without the tabs of last time, and keep none
  --                what follows is a file, also if it starts with '-'
  --help            show this text";

#[test]
fn m7_3_ac4_the_usage() {
    assert_eq!(USAGE.trim_end(), M7_3_USAGE);
}

// Spec M7-4, AC-22.

/// The options of a start with these arguments.
#[track_caller]
fn options(line: &str) -> Options {
    match parse_line(line) {
        Ok(Command::Run(options)) => options,
        other => panic!("'{line}' does not run the app: {other:?}"),
    }
}

#[test]
fn m7_4_ac22_a_start_claims_the_folder_of_the_session() {
    let home = vars(&[("HOME", "/Users/someone")]);
    let folder = PathBuf::from("/Users/someone/Library/Application Support/skylog");
    for line in ["", "a.log", "a.log b.log", "-- -x.log"] {
        let options = options(line);
        let found = app::instance_folder(&options, Os::MacOs, &home);
        assert_eq!(found.as_ref(), Some(&folder), "for '{line}'");
        let session = app::session_path(&options, Os::MacOs, &home).expect("a session");
        assert_eq!(found.as_deref(), session.parent(), "for '{line}'");
    }
}

#[test]
fn m7_4_ac22_a_start_that_claims_nothing() {
    let home = vars(&[("HOME", "/Users/someone")]);
    for line in [
        "--no-session",
        "--no-session a.log",
        "a.log b.log --no-session",
        "--lines 42",
        "--bench 3",
        "--lines 42 --bench 3",
    ] {
        let found = app::instance_folder(&options(line), Os::MacOs, &home);
        assert_eq!(found, None, "for '{line}'");
    }
    let bench = Options {
        bench: Some(Duration::from_secs(3)),
        ..Options::default()
    };
    assert_eq!(app::instance_folder(&bench, Os::MacOs, &home), None);
    for line in ["", "a.log", "a.log b.log"] {
        let found = app::instance_folder(&options(line), Os::MacOs, &vars(&[]));
        assert_eq!(found, None, "for '{line}' without a home folder");
    }
}
