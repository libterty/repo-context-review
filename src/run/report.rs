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

    /// Where to read the snapshot's files: the disk for the working tree, objects otherwise.
    fn source<'g>(&self, git: &'g Git) -> Source<'g> {
        match self {
            Snapshot::Worktree => Source::Worktree(git.dir()),
            _ => Source::Objects(git),
        }
    }
}

pub(super) fn build_report(git: &Git, inspect: &Inspect) -> Result<Report, Failure> {
    let review = inspect.mode == Mode::Review;
    let head = git.rev(inspect.head.as_deref().unwrap_or(OsStr::new("HEAD")))?;
    let snapshot = snapshot_of(inspect, review, &head);
    let mut report = start_report(git, inspect, &snapshot, &head)?;
    let Located { old, diff, changed } = if review {
        locate_changes(git, inspect, &head, &mut report)?
    } else {
        Located::nothing_changed(head)
    };
    if review && changed.is_empty() {
        return Ok(report);
    }
    let (inventory, before) = inventories(git, &snapshot, &old, &changed)?;
    let focus = Focus::parse(&inspect.focus);
    let allowed = allowed_entries(&inventory, &focus);
    let mut coverage = start_coverage(&inventory, allowed.len(), &changed);
    let source = snapshot.source(git);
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
    add_listings(&mut report, &read, inspect, &allowed, &changed)?;
    let mut terms = TermBuilder::new(inspect.terms.clone());
    add_changes(&mut report, &read, &changed, &mut coverage, &mut terms)?;
    add_search(&mut report, &read, &allowed, &changed, terms, &mut coverage)?;
    report.coverage = Some(coverage);
    Ok(report)
}

/// The working tree for `--worktree` and for an inspection of the working tree, the index for
/// `--staged`, otherwise the head commit.
fn snapshot_of(inspect: &Inspect, review: bool, head: &str) -> Snapshot {
    match &inspect.scope {
        Scope::Staged => Snapshot::Index,
        Scope::Worktree => Snapshot::Worktree,
        _ if !review && inspect.head.is_none() => Snapshot::Worktree,
        _ => Snapshot::Commit(head.to_owned()),
    }
}

/// The report's header: snapshot, head, shallow flag, plan and, for the working tree, the
/// untracked count. Asks git whether the history is shallow, then for the untracked count.
fn start_report(
    git: &Git,
    inspect: &Inspect,
    snapshot: &Snapshot,
    head: &str,
) -> Result<Report, Failure> {
    let mut report = Report::new(
        snapshot.label().to_owned(),
        head.to_owned(),
        git.is_shallow()?,
    );
    if inspect.plan != Plan::Basic {
        report.plan = Some(inspect.plan);
    }
    if *snapshot == Snapshot::Worktree {
        report.untracked_count = Some(git.untracked_count()?);
    }
    Ok(report)
}

/// The snapshot's files, then the base's files when something changed.
fn inventories(
    git: &Git,
    snapshot: &Snapshot,
    old: &str,
    changed: &[RepoPath],
) -> Result<(Vec<Entry>, Vec<Entry>), String> {
    let inventory = git.inventory(snapshot.commit())?;
    let before = if changed.is_empty() {
        Vec::new()
    } else {
        git.inventory(Some(old))?
    };
    Ok((inventory, before))
}

/// The files that are not skipped: under the focus first, then by path bytes (which orders
/// valid UTF-8 like Python's str).
fn allowed_entries<'e>(inventory: &'e [Entry], focus: &Focus) -> Vec<&'e Entry> {
    let mut allowed: Vec<&Entry> = inventory
        .iter()
        .filter(|(path, _)| !rules::is_skipped(path.as_bytes()))
        .collect();
    allowed.sort_by(|(a, _), (b, _)| {
        let key = |path: &RepoPath| (!focus.contains(path.as_bytes()), path.as_bytes().to_vec());
        key(a).cmp(&key(b))
    });
    allowed
}

/// Starts the coverage with `regular_files`, `filtered` and, if any, `non_utf8_paths`, in
/// that order.
fn start_coverage(inventory: &[Entry], allowed: usize, changed: &[RepoPath]) -> Counter {
    let mut coverage = Counter::new();
    coverage.set("regular_files", inventory.len());
    coverage.set("filtered", inventory.len() - allowed);
    let non_utf8: HashSet<&[u8]> = inventory
        .iter()
        .map(|(path, _)| path)
        .chain(changed)
        .filter(|path| !path.is_utf8())
        .map(RepoPath::as_bytes)
        .collect();
    if !non_utf8.is_empty() {
        coverage.set("non_utf8_paths", non_utf8.len());
    }
    coverage
}

/// Adds the project context, the profile rules of a review, the security review of the
/// changed paths, the areas, the entry candidates and the documents.
fn add_listings(
    report: &mut Report,
    read: &Reading<'_>,
    inspect: &Inspect,
    allowed: &[&Entry],
    changed: &[RepoPath],
) -> Result<(), String> {
    report.project_context = Some(context::project_context(
        read.source,
        allowed,
        changed,
        read.focus,
        inspect.limit,
    )?);
    if inspect.mode == Mode::Review {
        report.profile_rules = Some(profile_rules::profile_rules(
            read.git,
            inspect.profile.as_deref(),
            changed,
            &read.select(changed),
            &inspect.terms,
        )?);
    }
    if !changed.is_empty() {
        report.security_review = Some(security::security_review(changed, inspect.limit));
    }
    report.areas = Some(areas(allowed));
    report.entry_candidates = Some(listed(allowed, rules::is_entry, inspect.limit));
    report.documents = Some(listed(allowed, rules::is_doc, inspect.limit));
    Ok(())
}

/// Reads the changed files, if any, and adds their hunks, scans and history.
fn add_changes(
    report: &mut Report,
    read: &Reading<'_>,
    changed: &[RepoPath],
    coverage: &mut Counter,
    terms: &mut TermBuilder,
) -> Result<(), String> {
    if changed.is_empty() {
        return Ok(());
    }
    let seen = read.changes(changed, coverage, terms)?;
    report.hunks_old_new = Some(seen.hunks);
    report.before_scan = Some(seen.before_scan);
    report.after_scan = Some(seen.after_scan);
    report.prior_commits_for_changed_paths = seen.prior_commits;
    report.prior_reverts_for_changed_paths = seen.prior_reverts;
    Ok(())
}

/// Finishes the terms, counting `omitted_terms` and then `long_terms_skipped`. If there are
/// terms, searches for them and adds the hits and the call candidates. Adds the terms.
fn add_search(
    report: &mut Report,
    read: &Reading<'_>,
    allowed: &[&Entry],
    changed: &[RepoPath],
    terms: TermBuilder,
    coverage: &mut Counter,
) -> Result<(), String> {
    let terms = terms.finish();
    coverage.set("omitted_terms", terms.omitted);
    if terms.long_skipped > 0 {
        coverage.set("long_terms_skipped", terms.long_skipped);
    }
    if !terms.items.is_empty() {
        let found = search(
            read.source,
            allowed,
            changed,
            read.focus,
            &terms.items,
            coverage,
        )?;
        let limit = read.limit;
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
    Ok(())
}

/// What a review compares: the base commit, the arguments that select the diff, the changed paths.
pub(super) struct Located {
    pub(super) old: String,
    pub(super) diff: Vec<OsString>,
    pub(super) changed: Vec<RepoPath>,
}

impl Located {
    /// Outside a review: the head against itself, nothing changed.
    fn nothing_changed(head: String) -> Self {
        Located {
            old: head,
            diff: Vec::new(),
            changed: Vec::new(),
        }
    }
}

/// Resolves the review's base and lists the changed paths, reporting them (and the tickets)
/// as it goes. Two or no merge bases is a usage error.
pub(super) fn locate_changes(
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
