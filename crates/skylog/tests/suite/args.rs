use std::{path::PathBuf, time::Duration};

use skylog::args::{Command, Options, Start, USAGE, parse};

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
        (
            "a.log b.log",
            "only one file can be opened, not also 'b.log'",
        ),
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

#[test]
fn ac3_the_usage_names_every_argument() {
    for name in ["FILE", "--lines", "--bench", "--help"] {
        assert!(USAGE.contains(name), "the usage does not name {name}");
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
