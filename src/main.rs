#![forbid(unsafe_code)]

use std::process::ExitCode;

const HELP: &str = "\
Usage: repo-context-review [--version | --help]

This build only reports its version; the review commands are not ported yet.
";

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.as_slice() {
        [flag] if flag == "--version" => {
            println!("repo-context-review {}", env!("CARGO_PKG_VERSION"));
            ExitCode::SUCCESS
        }
        [flag] if flag == "--help" => {
            print!("{HELP}");
            ExitCode::SUCCESS
        }
        _ => {
            eprintln!("not implemented in this build");
            ExitCode::from(2)
        }
    }
}
