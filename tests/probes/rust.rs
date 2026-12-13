// Exercise portable success/usage exit codes without a product CLI or crate.
use std::{env, process::ExitCode};

fn main() -> ExitCode {
    if env::args_os().nth(1).is_some() {
        return ExitCode::from(2);
    }
    ExitCode::SUCCESS
}
