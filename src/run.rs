//! Orchestration: parse, validate, choose the snapshot, report. So far the report has the
//! snapshot, head, shallow flag, untracked count, base tip, old commit, changed paths, tickets,
//! project context, security review, areas, entry points, documents and coverage.

use std::ffi::{OsStr, OsString};
use std::io::Write;
use std::process::ExitCode;

use std::collections::{HashMap, HashSet};

use crate::blobs::Source;
use crate::cli::{self, Command, Inspect, Mode, Scope};
use crate::context::{self, Entry};
use crate::git::Git;
use crate::output::{self, Counter, Report, Shown, TicketsReport};
use crate::paths::RepoPath;
use crate::rules::{self, Focus};
use crate::security;
use crate::tickets;

/// Directories listed under `areas`.
const AREAS: usize = 20;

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
        project_context: None,
        security_review: None,
        areas: None,
        entry_candidates: None,
        documents: None,
        coverage: None,
    };
    if snapshot == Snapshot::Worktree {
        report.untracked_count = Some(git.untracked_count()?);
    }
    let mut old = head.clone();
    let mut changed: Vec<RepoPath> = Vec::new();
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
        changed = git.changed(&diff)?;
        report.old = Some(old.clone());
        report.changed = Some(Shown::new(changed.clone(), inspect.limit.max(50)));
        report.tickets = inspect.tickets.as_ref().map(|items| TicketsReport {
            status: "review_required",
            source: "browser",
            checks: tickets::CHECKS,
            items: items.clone(),
        });
        if changed.is_empty() {
            return Ok(report);
        }
    }
    let inventory = git.inventory(snapshot.commit())?;
    if !changed.is_empty() {
        // Read for the hunks of a later phase; until then it only rejects an unmerged index.
        git.inventory(Some(&old))?;
    }
    let focus = Focus::parse(&inspect.focus);
    let mut allowed: Vec<&Entry> = inventory
        .iter()
        .filter(|(path, _)| !rules::is_skipped(path.as_bytes()))
        .collect();
    // Files under the focus first, then by path bytes (which orders valid UTF-8 like Python's str).
    allowed.sort_by(|(a, _), (b, _)| {
        let key = |path: &RepoPath| (!focus.contains(path.as_bytes()), path.as_bytes().to_vec());
        key(a).cmp(&key(b))
    });
    let mut coverage = Counter::new();
    coverage.set("regular_files", inventory.len());
    coverage.set("filtered", inventory.len() - allowed.len());
    let non_utf8: HashSet<&[u8]> = inventory
        .iter()
        .map(|(path, _)| path)
        .chain(&changed)
        .filter(|path| !path.is_utf8())
        .map(RepoPath::as_bytes)
        .collect();
    if !non_utf8.is_empty() {
        coverage.set("non_utf8_paths", non_utf8.len());
    }
    let source = match snapshot {
        Snapshot::Worktree => Source::Worktree(git.dir()),
        _ => Source::Objects(git),
    };
    report.project_context = Some(context::project_context(
        &source,
        &allowed,
        &changed,
        &focus,
        inspect.limit,
    )?);
    if !changed.is_empty() {
        report.security_review = Some(security::security_review(&changed, inspect.limit));
    }
    report.areas = Some(areas(&allowed));
    report.entry_candidates = Some(listed(&allowed, rules::is_entry, inspect.limit));
    report.documents = Some(listed(&allowed, rules::is_doc, inspect.limit));
    report.coverage = Some(coverage);
    Ok(report)
}

fn listed(allowed: &[&Entry], rule: fn(&[u8]) -> bool, limit: usize) -> Shown<RepoPath> {
    let paths = allowed
        .iter()
        .filter(|(path, _)| rule(path.as_bytes()))
        .map(|(path, _)| path.clone())
        .collect();
    Shown::new(paths, limit)
}

/// Top-level directory per file (`.` for files in the root), most files first.
fn areas(allowed: &[&Entry]) -> Vec<(RepoPath, usize)> {
    let mut order: Vec<(RepoPath, usize)> = Vec::new();
    let mut position: HashMap<&[u8], usize> = HashMap::new();
    for (path, _) in allowed {
        let bytes = path.as_bytes();
        let area = match bytes.iter().position(|b| *b == b'/') {
            Some(slash) => bytes.get(..slash).unwrap_or_default(),
            None => b".",
        };
        match position.get(area).and_then(|at| order.get_mut(*at)) {
            Some((_, count)) => *count += 1,
            None => {
                position.insert(area, order.len());
                order.push((RepoPath::from_bytes(area), 1));
            }
        }
    }
    // Stable, so equal counts keep the order in which the directories first appeared.
    order.sort_by_key(|(_, count)| std::cmp::Reverse(*count));
    order.truncate(AREAS);
    order
}
