use std::time::Duration;

use skylog::args::{Command, Options, USAGE, parse};

fn parse_line(line: &str) -> Result<Command, String> {
    parse(line.split_whitespace().map(String::from))
}

#[test]
fn no_arguments_means_a_billion_lines() {
    assert_eq!(
        parse_line(""),
        Ok(Command::Run(Options {
            lines: 1_000_000_000,
            bench: None
        }))
    );
}

#[test]
fn options_combine_in_any_order() {
    let expected = Ok(Command::Run(Options {
        lines: 42,
        bench: Some(Duration::from_secs(3)),
    }));
    assert_eq!(parse_line("--lines 42 --bench 3"), expected);
    assert_eq!(parse_line("--bench 3 --lines 42"), expected);
}

#[test]
fn help_wins_over_the_rest() {
    assert_eq!(parse_line("--lines 5 --help"), Ok(Command::Help));
    assert_eq!(parse_line("-h"), Ok(Command::Help));
    for option in ["--lines", "--bench", "--help"] {
        assert!(USAGE.contains(option));
    }
}

#[test]
fn mistakes_are_explained() {
    for (line, message) in [
        ("--lines", "--lines needs a number"),
        ("--lines many", "--lines needs a whole number, not 'many'"),
        ("--lines -5", "--lines needs a whole number, not '-5'"),
        ("--bench 0", "--bench needs at least 1 second"),
        ("--bench 1.5", "--bench needs a whole number, not '1.5'"),
        ("server.log", "unknown argument 'server.log'"),
    ] {
        assert_eq!(parse_line(line), Err(message.to_string()), "for '{line}'");
    }
}
