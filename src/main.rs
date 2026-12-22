#![forbid(unsafe_code)]

use std::process::ExitCode;

fn main() -> ExitCode {
    repo_context_review::run::main_with(std::env::args_os())
}
