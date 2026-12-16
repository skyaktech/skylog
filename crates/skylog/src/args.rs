//! Command line arguments.

use std::time::Duration;

pub const USAGE: &str = "\
Usage: skylog [--lines N] [--bench SECONDS]

  --lines N         length of the generated log (default 1000000000)
  --bench SECONDS   scroll by itself, print frame times, then quit
  --help            show this text";

#[derive(Clone, Debug, PartialEq)]
pub enum Command {
    Run(Options),
    Help,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Options {
    /// Length of the generated log.
    pub lines: u64,
    /// Measure scrolling for this long instead of waiting for input.
    pub bench: Option<Duration>,
}

impl Default for Options {
    fn default() -> Self {
        Self {
            lines: 1_000_000_000,
            bench: None,
        }
    }
}

/// Parses the arguments that follow the program name.
pub fn parse(args: impl IntoIterator<Item = String>) -> Result<Command, String> {
    let mut options = Options::default();
    let mut args = args.into_iter();
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--help" | "-h" => return Ok(Command::Help),
            "--lines" => options.lines = number(&arg, args.next())?,
            "--bench" => match number(&arg, args.next())? {
                0 => return Err("--bench needs at least 1 second".into()),
                seconds => options.bench = Some(Duration::from_secs(seconds)),
            },
            _ => return Err(format!("unknown argument '{arg}'")),
        }
    }
    Ok(Command::Run(options))
}

fn number(name: &str, value: Option<String>) -> Result<u64, String> {
    let value = value.ok_or_else(|| format!("{name} needs a number"))?;
    value
        .parse()
        .map_err(|_| format!("{name} needs a whole number, not '{value}'"))
}
