//! Orchestration: parse, validate, choose the snapshot, report. Phase 1 reports the snapshot,
//! head, shallow flag, untracked count, base tip, old commit, changed paths and tickets.

use std::ffi::{OsStr, OsString};
use std::io::Write;
use std::process::ExitCode;

use crate::cli::{self, Command, Inspect, Mode, Scope};
use crate::git::Git;
use crate::output::{self, Report, Shown, TicketsReport};
use crate::tickets;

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

/// What the working-tree-or-commit choice resolves to.
#[derive(Debug, PartialEq, Eq)]
enum Snapshot {
    Worktree,
    Index,
    Commit(String),
}

impl Snapshot {
    fn label(&self) -> &str {
        match self {
            Snapshot::Worktree => "WORKTREE",
            Snapshot::Index => "INDEX",
            Snapshot::Commit(sha) => sha,
        }
    }

    /// Commit whose tree to list, or `None` for the index.
    fn commit(&self) -> Option<&str> {
        match self {
            Snapshot::Commit(sha) => Some(sha),
            _ => None,
        }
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
        Command::Install(_) => {
            eprintln!("not implemented in this build");
            ExitCode::from(2)
        }
        Command::Inspect(inspect) => match inspect_repository(&inspect) {
            Ok(json) => write_stdout(&format!("{json}\n"), 0),
            Err(Failure::Usage(message)) => {
                eprintln!("{}: error: {message}", cli::PROGRAM);
                ExitCode::from(2)
            }
            Err(Failure::Runtime(message)) => {
                eprintln!("{message}");
                ExitCode::from(1)
            }
        },
    }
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
    let git = Git::at(Git::toplevel()?);
    let report = build_report(&git, inspect)?;
    output::to_json(&report).map_err(|err| Failure::Runtime(format!("Cannot encode output: {err}")))
}

fn build_report(git: &Git, inspect: &Inspect) -> Result<Report, Failure> {
    let review = inspect.mode == Mode::Review;
    let head = git.rev(inspect.head.as_deref().unwrap_or(OsStr::new("HEAD")))?;
    let snapshot = match &inspect.scope {
        Scope::Staged => Snapshot::Index,
        Scope::Worktree => Snapshot::Worktree,
        _ if !review && inspect.head.is_none() => Snapshot::Worktree,
        _ => Snapshot::Commit(head.clone()),
    };
    let mut report = Report {
        snapshot: snapshot.label().to_owned(),
        head: head.clone(),
        shallow: git.is_shallow()?,
        untracked_count: None,
        base_tip: None,
        old: None,
        changed: None,
        tickets: None,
    };
    if snapshot == Snapshot::Worktree {
        report.untracked_count = Some(git.untracked_count()?);
    }
    let mut old = head.clone();
    let mut has_changes = false;
    if review {
        let diff: Vec<OsString> = match &inspect.scope {
            Scope::Base(base) => {
                let tip = git.rev(base)?;
                let bases = git.merge_bases(&tip, &head)?;
                let [only] = bases.as_slice() else {
                    return Err(Failure::Usage(
                        "Need one merge base. Check refs and shallow history.".to_owned(),
                    ));
                };
                old = only.clone();
                report.base_tip = Some(tip);
                vec![old.clone().into(), head.clone().into()]
            }
            Scope::Staged => vec!["--cached".into(), head.clone().into()],
            _ => vec![head.clone().into()],
        };
        let changed = git.changed(&diff)?;
        has_changes = !changed.is_empty();
        report.old = Some(old.clone());
        report.changed = Some(Shown::new(changed, inspect.limit.max(50)));
        report.tickets = inspect.tickets.as_ref().map(|items| TicketsReport {
            status: "review_required",
            source: "browser",
            checks: tickets::CHECKS,
            items: items.clone(),
        });
        if !has_changes {
            return Ok(report);
        }
    }
    // Phase 2 reads blobs from these listings. For now they only reject an unmerged index,
    // which scripts/repo_context.py reports at the same point.
    git.inventory(snapshot.commit())?;
    if has_changes {
        git.inventory(Some(&old))?;
    }
    Ok(report)
}
