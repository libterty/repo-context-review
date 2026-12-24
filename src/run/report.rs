//! The report: snapshot, review base and changed paths, areas and listings, then the later stages.

use std::ffi::{OsStr, OsString};

use std::collections::{HashMap, HashSet};

use crate::blobs::Source;
use crate::callgraph::{self, Definitions};
use crate::cli::{Inspect, Mode, Plan, Scope};
use crate::context::{self, Entry};
use crate::git::Git;
use crate::output::{Counter, Report, Shown, TicketsReport};
use crate::paths::RepoPath;
use crate::profile_rules;
use crate::rules::{self, Focus};
use crate::security;
use crate::terms::TermBuilder;
use crate::tickets;

use super::Failure;
use super::changes::Reading;
use super::search::{search, shown_by_name, shown_edges};

/// Directories listed under `areas`.
const AREAS: usize = 20;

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

pub(super) fn build_report(git: &Git, inspect: &Inspect) -> Result<Report, Failure> {
    let review = inspect.mode == Mode::Review;
    let head = git.rev(inspect.head.as_deref().unwrap_or(OsStr::new("HEAD")))?;
    let snapshot = match &inspect.scope {
        Scope::Staged => Snapshot::Index,
        Scope::Worktree => Snapshot::Worktree,
        _ if !review && inspect.head.is_none() => Snapshot::Worktree,
        _ => Snapshot::Commit(head.clone()),
    };
    let mut report = Report::new(snapshot.label().to_owned(), head.clone(), git.is_shallow()?);
    if inspect.plan != Plan::Basic {
        report.plan = Some(inspect.plan);
    }
    if snapshot == Snapshot::Worktree {
        report.untracked_count = Some(git.untracked_count()?);
    }
    let Located { old, diff, changed } = if review {
        locate_changes(git, inspect, &head, &mut report)?
    } else {
        Located {
            old: head.clone(),
            diff: Vec::new(),
            changed: Vec::new(),
        }
    };
    if review && changed.is_empty() {
        return Ok(report);
    }
    let inventory = git.inventory(snapshot.commit())?;
    let before = if changed.is_empty() {
        Vec::new()
    } else {
        git.inventory(Some(&old))?
    };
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
    if review {
        report.profile_rules = Some(profile_rules::profile_rules(
            git,
            inspect.profile.as_deref(),
            &changed,
        )?);
    }
    if !changed.is_empty() {
        report.security_review = Some(security::security_review(&changed, inspect.limit));
    }
    report.areas = Some(areas(&allowed));
    report.entry_candidates = Some(listed(&allowed, rules::is_entry, inspect.limit));
    report.documents = Some(listed(&allowed, rules::is_doc, inspect.limit));
    let mut terms = TermBuilder::new(inspect.terms.clone());
    if !changed.is_empty() {
        let read = Reading {
            git,
            diff: &diff,
            old: &old,
            source: &source,
            inventory: &inventory,
            before: &before,
            focus: &focus,
            limit: inspect.limit,
            plan: inspect.plan,
        };
        let seen = read.changes(&changed, &mut coverage, &mut terms)?;
        report.hunks_old_new = Some(seen.hunks);
        report.before_scan = Some(seen.before_scan);
        report.after_scan = Some(seen.after_scan);
        report.prior_commits_for_changed_paths = seen.prior_commits;
        report.prior_reverts_for_changed_paths = seen.prior_reverts;
    }
    let terms = terms.finish();
    coverage.set("omitted_terms", terms.omitted);
    if terms.long_skipped > 0 {
        coverage.set("long_terms_skipped", terms.long_skipped);
    }
    if !terms.items.is_empty() {
        let found = search(
            &source,
            &allowed,
            &changed,
            &focus,
            &terms.items,
            &mut coverage,
        )?;
        let limit = inspect.limit;
        report.other_file_hits = Some(Shown::new(found.other, limit));
        report.tests_or_docs = Some(Shown::new(found.tests_or_docs, limit));
        report.changed_file_hits = Some(Shown::new(found.changed, limit));
        let defs = Definitions {
            changed: terms.definitions.iter().cloned().collect(),
            all: found.defined,
        };
        let expansion = callgraph::expand(&found.edges, &terms.items, &defs);
        let [first, second] = &expansion.hops;
        let by_name = |hop| shown_by_name(hop, &expansion.by_name, limit);
        report.call_candidates_hop_1 = Some(shown_edges(first, limit));
        report.call_candidates_hop_2 = Some(shown_edges(second, limit));
        report.call_candidates_hop_1_name_matched = Some(by_name(first));
        report.call_candidates_hop_2_name_matched = Some(by_name(second));
    }
    report.terms = Some(terms.items);
    report.coverage = Some(coverage);
    Ok(report)
}

/// What a review compares: the base commit, the arguments that select the diff, the changed paths.
struct Located {
    old: String,
    diff: Vec<OsString>,
    changed: Vec<RepoPath>,
}

/// Resolves the review's base and lists the changed paths, reporting them (and the tickets)
/// as it goes. Two or no merge bases is a usage error.
fn locate_changes(
    git: &Git,
    inspect: &Inspect,
    head: &str,
    report: &mut Report,
) -> Result<Located, Failure> {
    let mut old = head.to_owned();
    let diff: Vec<OsString> = match &inspect.scope {
        Scope::Base(base) => {
            let tip = git.rev(base)?;
            let bases = git.merge_bases(&tip, head)?;
            let [only] = bases.as_slice() else {
                return Err(Failure::Usage(
                    "Need one merge base. Check refs and shallow history.".to_owned(),
                ));
            };
            old = only.clone();
            report.base_tip = Some(tip);
            vec![old.clone().into(), head.into()]
        }
        Scope::Staged => vec!["--cached".into(), head.into()],
        _ => vec![head.into()],
    };
    let changed = git.changed(&diff)?;
    report.old = Some(old.clone());
    report.changed = Some(Shown::new(changed.clone(), inspect.limit.max(50)));
    report.tickets = inspect.tickets.as_ref().map(|items| TicketsReport {
        status: "review_required",
        source: "browser",
        checks: tickets::CHECKS,
        items: items.clone(),
    });
    Ok(Located { old, diff, changed })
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
