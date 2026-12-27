use std::process::ExitCode;

use skylog::{app, args};

fn main() -> ExitCode {
    match args::parse(std::env::args_os().skip(1)) {
        Ok(args::Command::Run(options)) => {
            app::run(options);
            ExitCode::SUCCESS
        }
        Ok(args::Command::Help) => {
            println!("{}", args::USAGE);
            ExitCode::SUCCESS
        }
        Err(message) => {
            eprintln!("skylog: {message}\n\n{}", args::USAGE);
            ExitCode::FAILURE
        }
    }
}
