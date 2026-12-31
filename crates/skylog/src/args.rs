//! Command line arguments.

use std::{ffi::OsString, path::PathBuf, time::Duration};

pub const USAGE: &str = "\
Usage: skylog [--no-session] [--] [FILE...]
       skylog [--lines N] [--bench SECONDS]

  FILE              a log file to open, each in a tab of its own
  --lines N         show a generated log of N lines (default 1000000000)
  --bench SECONDS   scroll a generated log by itself, print frame times, then quit
  --no-session      start without the tabs of last time, and keep none
  --                what follows is a file, also if it starts with '-'
  --help            show this text";

const GENERATED_LINES: u64 = 1_000_000_000;
/// The system counts the time in nanoseconds, and has no room for ten times
/// more.
const MAX_BENCH_SECONDS: u64 = 1_000_000_000;

#[derive(Clone, Debug, PartialEq)]
pub enum Command {
    Run(Options),
    Help,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Options {
    /// What the window shows first.
    pub start: Start,
    /// Measure scrolling for this long instead of waiting for input.
    pub bench: Option<Duration>,
    /// Whether the tabs of last time come back, and those of this time are
    /// kept.
    pub session: bool,
}

impl Default for Options {
    fn default() -> Self {
        Self {
            start: Start::default(),
            bench: None,
            session: true,
        }
    }
}

/// What the window shows first.
#[derive(Clone, Debug, Default, PartialEq)]
pub enum Start {
    #[default]
    Empty,
    File(PathBuf),
    /// Two files or more, in the order they were given.
    Files(Vec<PathBuf>),
    Generated {
        lines: u64,
    },
}

/// Parses the arguments that follow the program name. A file may have a name
/// that is not text.
pub fn parse(args: impl IntoIterator<Item = impl Into<OsString>>) -> Result<Command, String> {
    let mut files: Vec<PathBuf> = Vec::new();
    let mut lines = None;
    let mut bench = None;
    let mut session = true;
    let mut args = args.into_iter().map(Into::into);
    while let Some(arg) = args.next() {
        match arg.to_str() {
            Some("--help" | "-h") => return Ok(Command::Help),
            Some(name @ "--lines") => lines = Some(number(name, args.next())?),
            Some(name @ "--bench") => match number(name, args.next())? {
                0 => return Err("--bench needs at least 1 second".into()),
                seconds if seconds > MAX_BENCH_SECONDS => {
                    return Err(format!("--bench needs at most {MAX_BENCH_SECONDS} seconds"));
                }
                seconds => bench = Some(Duration::from_secs(seconds)),
            },
            Some("--no-session") => session = false,
            Some("--") => files.extend(args.by_ref().map(PathBuf::from)),
            _ if arg.as_encoded_bytes().starts_with(b"-") => {
                return Err(format!("unknown argument '{}'", arg.display()));
            }
            _ => files.push(PathBuf::from(arg)),
        }
    }
    let start = match (files.len(), lines) {
        (0, Some(lines)) => Start::Generated { lines },
        (0, None) if bench.is_some() => Start::Generated {
            lines: GENERATED_LINES,
        },
        (0, None) => Start::Empty,
        (_, Some(_)) => return Err("--lines cannot be used with a file".into()),
        (_, None) if bench.is_some() => {
            return Err("--bench cannot be used with a file".into());
        }
        (1, None) => Start::File(files.remove(0)),
        (_, None) => Start::Files(files),
    };
    Ok(Command::Run(Options {
        start,
        bench,
        session,
    }))
}

fn number(name: &str, value: Option<OsString>) -> Result<u64, String> {
    let value = value.ok_or_else(|| format!("{name} needs a number"))?;
    let number = value.to_str().and_then(|value| value.parse().ok());
    number.ok_or_else(|| format!("{name} needs a whole number, not '{}'", value.display()))
}
