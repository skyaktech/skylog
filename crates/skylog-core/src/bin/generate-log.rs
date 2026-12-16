//! Writes a log file of lines of one length, for benches and for checking
//! large files by hand. Development only, never part of the app.
//!
//! Line `i` is the text of line `i` of `SyntheticLog`, repeated with one space
//! between the copies and cut to fit, then `\n`.

use std::fs::{File, OpenOptions};
use std::io::{self, BufWriter, ErrorKind, Write};
use std::path::PathBuf;
use std::process::ExitCode;

use skylog_core::source::{LineSource, SyntheticLog};

const USAGE: &str = "\
Usage: generate-log [--lines N] [--line-bytes B] FILE

Writes the new file FILE: N lines of exactly B bytes each, the \\n included.

  --lines N         number of lines (default 64000000)
  --line-bytes B    bytes in each line, at least 1 (default 125)
  --help            show this text";

const DEFAULT_LINES: u64 = 64_000_000;
const DEFAULT_LINE_BYTES: u64 = 125;

/// Bytes collected before each write to the file.
const BUFFER_BYTES: usize = 1024 * 1024;

#[derive(Debug)]
enum Command {
    Write(Options),
    Help,
}

#[derive(Debug)]
struct Options {
    lines: u64,
    line_bytes: u64,
    file: PathBuf,
}

fn main() -> ExitCode {
    match parse(std::env::args_os().skip(1)) {
        Ok(Command::Help) => {
            println!("{USAGE}");
            ExitCode::SUCCESS
        }
        Ok(Command::Write(options)) => match write(&options) {
            Ok(()) => ExitCode::SUCCESS,
            Err(message) => {
                eprintln!("generate-log: {message}");
                ExitCode::FAILURE
            }
        },
        Err(message) => {
            eprintln!("generate-log: {message}\n\n{USAGE}");
            ExitCode::FAILURE
        }
    }
}

/// Parses the arguments that follow the program name.
fn parse(args: impl IntoIterator<Item = std::ffi::OsString>) -> Result<Command, String> {
    let mut lines = DEFAULT_LINES;
    let mut line_bytes = DEFAULT_LINE_BYTES;
    let mut file: Option<PathBuf> = None;
    let mut args = args.into_iter();
    while let Some(arg) = args.next() {
        match arg.to_str() {
            Some("--help" | "-h") => return Ok(Command::Help),
            Some("--lines") => lines = number("--lines", args.next())?,
            Some("--line-bytes") => match number("--line-bytes", args.next())? {
                0 => return Err("--line-bytes needs at least 1, for the \\n".into()),
                bytes => line_bytes = bytes,
            },
            Some(option) if option.starts_with('-') && option.len() > 1 => {
                return Err(format!("unknown option '{option}'"));
            }
            _ => match file {
                Some(_) => {
                    return Err(format!(
                        "only one FILE, not also '{}'",
                        PathBuf::from(arg).display()
                    ));
                }
                None => file = Some(PathBuf::from(arg)),
            },
        }
    }
    let file = file.ok_or("FILE is missing")?;
    if lines.checked_mul(line_bytes).is_none() {
        return Err(format!(
            "{lines} lines of {line_bytes} bytes are too large for one file"
        ));
    }
    Ok(Command::Write(Options {
        lines,
        line_bytes,
        file,
    }))
}

fn number(name: &str, value: Option<std::ffi::OsString>) -> Result<u64, String> {
    let value = value.ok_or_else(|| format!("{name} needs a number"))?;
    let value = value.to_string_lossy();
    value
        .parse()
        .map_err(|_| format!("{name} needs a whole number, not '{value}'"))
}

/// Creates the file and writes every line. Never replaces what exists.
fn write(options: &Options) -> Result<(), String> {
    let path = options.file.display();
    // `create_new` also refuses a link, even one to nothing, and never follows it.
    let file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&options.file)
        .map_err(|error| match error.kind() {
            ErrorKind::AlreadyExists => format!("'{path}' exists already"),
            _ => format!("cannot create '{path}': {error}"),
        })?;
    write_lines(file, options).map_err(|error| format!("cannot write '{path}': {error}"))
}

fn write_lines(file: File, options: &Options) -> io::Result<()> {
    let log = SyntheticLog::new(options.lines);
    let mut out = BufWriter::with_capacity(BUFFER_BYTES, file);
    for index in 0..options.lines {
        let text = log
            .line(index)
            .expect("SyntheticLog has every line below its count");
        write_line(&mut out, text.as_bytes(), options.line_bytes)?;
    }
    out.flush()
}

/// Writes `text` repeated with one space between the copies, cut to
/// `line_bytes - 1` bytes, then `\n`. Takes no memory for long lines.
fn write_line(out: &mut impl Write, text: &[u8], line_bytes: u64) -> io::Result<()> {
    let mut left = line_bytes - 1;
    let mut first = true;
    while left > 0 {
        if !first {
            out.write_all(b" ")?;
            left -= 1;
        }
        let take = left.min(text.len() as u64) as usize;
        out.write_all(&text[..take])?;
        left -= take as u64;
        first = false;
    }
    out.write_all(b"\n")
}
