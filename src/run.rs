//! Orchestration: parse, validate, choose the snapshot, report. So far the report has the
//! snapshot, head, shallow flag, untracked count, base tip, old commit, changed paths, tickets,
//! project context, security review, areas, entry points, documents, coverage, and for a
//! review the changed hunks, the scans of both sides and the history of the changed files,
//! then the search terms with the lines that hold them and the Python calls that mention them.

use std::ffi::OsString;
use std::io::Write;
use std::path::PathBuf;
use std::process::ExitCode;

use crate::cli::{self, Command, Inspect};
use crate::diagram;
use crate::draft;
use crate::findings;
use crate::git::Git;
use crate::install;
use crate::output;
use crate::profile_rules;
use crate::profiles;

mod changes;
mod kb;
mod kb_check;
mod report;
mod search;

use report::build_report;

/// A failed run. `Usage` is exit 2 (argparse's `p.error`), `Runtime` is exit 1.
#[derive(Debug, PartialEq, Eq)]
pub enum Failure {
    Usage(String),
    Runtime(String),
}

impl From<String> for Failure {
    fn from(message: String) -> Self {
        Failure::Runtime(message)
    }
}

pub fn main_with<I, T>(args: I) -> ExitCode
where
    I: IntoIterator<Item = T>,
    T: Into<OsString> + Clone,
{
    let command = match cli::parse(args) {
        Ok(command) => command,
        Err(exit) => {
            if exit.stdout {
                return write_stdout(&exit.text, exit.code);
            }
            eprint!("{}", exit.text);
            return ExitCode::from(exit.code);
        }
    };
    match command {
        Command::Install(target) => print_paths(install::run(target)),
        Command::SyncProfiles(checkout) => print_paths(profiles::run(checkout)),
        Command::ListProfiles(dir) => print_json(profile_rules::list::run(dir.as_deref())),
        Command::Diagram { path, ascii } => match diagram::run(path.as_deref(), ascii) {
            Ok(text) => write_stdout(&format!("{text}\n"), 0),
            Err(message) => fail(&message),
        },
        Command::CheckDraft {
            path,
            kind,
            head,
            base,
            kb,
        } => match draft::run(path.as_deref(), kind, &head, base.as_deref(), kb.as_deref()) {
            Ok(checked) => report_draft(&checked),
            Err(message) => fail(&message),
        },
        Command::CheckFindings { path, kb } => match findings::run(&path, kb.as_deref()) {
            Ok(checked) => report_draft(&checked),
            Err(message) => fail(&message),
        },
        Command::KbCheck(args) => match kb_check::run(&args) {
            Ok(json) => write_stdout(&format!("{json}\n"), 0),
            Err(Failure::Usage(message)) => {
                eprintln!("{}: error: {message}", cli::PROGRAM);
                ExitCode::from(2)
            }
            Err(Failure::Runtime(message)) => fail(&message),
        },
        Command::Inspect(inspect) => match inspect_repository(&inspect) {
            Ok(json) => write_stdout(&format!("{json}\n"), 0),
            Err(Failure::Usage(message)) => {
                eprintln!("{}: error: {message}", cli::PROGRAM);
                ExitCode::from(2)
            }
            Err(Failure::Runtime(message)) => fail(&message),
        },
    }
}

/// Prints one path per line, or fails with the message.
fn print_paths(result: Result<Vec<PathBuf>, String>) -> ExitCode {
    match result {
        Ok(paths) => {
            let lines: String = paths
                .iter()
                .map(|path| format!("{}\n", path.display()))
                .collect();
            write_stdout(&lines, 0)
        }
        Err(message) => fail(&message),
    }
}

/// Prints the value as JSON, or fails with the message.
fn print_json<T: serde::Serialize>(result: Result<T, String>) -> ExitCode {
    match result.and_then(|value| {
        output::to_json(&value).map_err(|err| format!("Cannot encode output: {err}"))
    }) {
        Ok(json) => write_stdout(&format!("{json}\n"), 0),
        Err(message) => fail(&message),
    }
}

/// Prints the problems, then the warnings, one per line on stderr. Only problems fail.
fn report_draft(checked: &draft::Checked) -> ExitCode {
    for line in checked.problems.iter().chain(&checked.warnings) {
        eprintln!("{line}");
    }
    if checked.problems.is_empty() {
        ExitCode::SUCCESS
    } else {
        ExitCode::from(1)
    }
}

/// Prints the message to stderr: exit 1.
fn fail(message: &str) -> ExitCode {
    eprintln!("{message}");
    ExitCode::from(1)
}

fn write_stdout(text: &str, code: u8) -> ExitCode {
    let mut stdout = std::io::stdout().lock();
    match stdout
        .write_all(text.as_bytes())
        .and_then(|()| stdout.flush())
    {
        Ok(()) => ExitCode::from(code),
        Err(err) => {
            eprintln!("Cannot write output: {err}");
            ExitCode::from(1)
        }
    }
}

fn inspect_repository(inspect: &Inspect) -> Result<String, Failure> {
    if inspect.kb_request {
        return kb::request_json(&Git::at(Git::isolated_toplevel()?).isolated(), inspect);
    }
    let git = Git::at(Git::toplevel()?);
    let report = build_report(&git, inspect)?;
    output::to_json(&report).map_err(|err| Failure::Runtime(format!("Cannot encode output: {err}")))
}
