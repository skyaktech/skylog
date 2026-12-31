use std::{
    io::{self, Write as _},
    process::ExitCode,
};

use skylog::{app, args};

// Whoever reads what is printed may be gone, as `head` is once it has enough.
// That is no mistake, so the app never prints with `println!`, which panics.
fn main() -> ExitCode {
    match args::parse(std::env::args_os().skip(1)) {
        Ok(args::Command::Run(options)) => app::run(options),
        Ok(args::Command::Help) => {
            let _ = writeln!(io::stdout(), "{}", args::USAGE);
            ExitCode::SUCCESS
        }
        Err(message) => {
            let _ = writeln!(io::stderr(), "skylog: {message}\n\n{}", args::USAGE);
            ExitCode::FAILURE
        }
    }
}
