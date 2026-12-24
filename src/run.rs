//! Orchestration: parse, validate, choose the snapshot, report. So far the report has the
//! snapshot, head, shallow flag, untracked count, base tip, old commit, changed paths, tickets,
//! project context, security review, areas, entry points, documents, coverage, and for a
//! review the changed hunks, the scans of both sides and the history of the changed files,
//! then the search terms with the lines that hold them and the Python calls that mention them.

use std::ffi::{OsStr, OsString};
use std::io::Write;
use std::process::ExitCode;

use std::collections::{HashMap, HashSet};

use crate::blobs::{self, Source};
use crate::callgraph::{self, Definitions, Edge, FunctionSpan, Lang};
use crate::cli::{self, Command, Inspect, Mode, Plan, Scope};
use crate::context::{self, Entry};
use crate::diagram;
use crate::draft;
use crate::git::{Edits, Git, Revert, Span};
use crate::install;
use crate::output::{self, Counter, Hit, Hunks, Report, Shown, TicketsReport};
use crate::paths::{self, RepoPath};
use crate::profile_rules;
use crate::profiles;
use crate::rules::{self, Focus};
use crate::security;
use crate::terms::{self, TermBuilder, TermMatcher};
use crate::tickets;

/// Directories listed under `areas`.
const AREAS: usize = 20;
/// Changed files that are read for hunks and seeds.
const CHANGED_FILES: usize = 60;
/// Files searched for the terms, and hits kept.
const SEARCHED_FILES: usize = 5000;
const KEPT_HITS: usize = 3000;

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
        Command::Install(target) => match install::run(target) {
            Ok(paths) => {
                let lines: String = paths
                    .iter()
                    .map(|path| format!("{}\n", path.display()))
                    .collect();
                write_stdout(&lines, 0)
            }
            Err(message) => {
                eprintln!("{message}");
                ExitCode::from(1)
            }
        },
        Command::SyncProfiles(checkout) => match profiles::run(checkout) {
            Ok(paths) => {
                let lines: String = paths
                    .iter()
                    .map(|path| format!("{}\n", path.display()))
                    .collect();
                write_stdout(&lines, 0)
            }
            Err(message) => {
                eprintln!("{message}");
                ExitCode::from(1)
            }
        },
        Command::Diagram { path, ascii } => match diagram::run(path.as_deref(), ascii) {
            Ok(text) => write_stdout(&format!("{text}\n"), 0),
            Err(message) => {
                eprintln!("{message}");
                ExitCode::from(1)
            }
        },
        Command::CheckDraft { path, kind, head } => {
            match draft::run(path.as_deref(), kind, &head) {
                Ok(()) => ExitCode::SUCCESS,
                Err(message) => {
                    eprintln!("{message}");
                    ExitCode::from(1)
                }
            }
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

/// What a review reads from the diff itself.
struct Changes {
    hunks: Hunks,
    before_scan: Counter,
    after_scan: Counter,
    prior_commits: Option<Vec<String>>,
    /// `--plan advanced` only.
    prior_reverts: Option<Shown<Revert>>,
}

/// The two sides of a review and where to read them.
struct Reading<'a> {
    git: &'a Git,
    diff: &'a [OsString],
    old: &'a str,
    /// The head side: working tree, index or commit.
    source: &'a Source<'a>,
    inventory: &'a [Entry],
    /// Files of the base side.
    before: &'a [Entry],
    focus: &'a Focus,
    limit: usize,
    plan: Plan,
}

impl Reading<'_> {
    /// Reads the first 60 changed files that are not skipped (under the focus first): their
    /// hunks, the declarations in them on both sides and their history. Adds the names and the
    /// file name stems to `terms`, and `changed_skipped` to `coverage`.
    fn changes(
        &self,
        changed: &[RepoPath],
        coverage: &mut Counter,
        terms: &mut TermBuilder,
    ) -> Result<Changes, String> {
        let mut selected: Vec<&RepoPath> = changed
            .iter()
            .filter(|path| !rules::is_skipped(path.as_bytes()))
            .collect();
        selected.sort_by_cached_key(|path| {
            (
                !self.focus.contains(path.as_bytes()),
                path.as_bytes().to_vec(),
            )
        });
        selected.truncate(CHANGED_FILES);
        coverage.set("changed_skipped", changed.len() - selected.len());
        let mut edits: Vec<(&RepoPath, Edits)> = Vec::with_capacity(selected.len());
        for path in &selected {
            edits.push((path, self.git.edits(self.diff, path)?));
        }
        let (hunks, collisions) = Hunks::unique(
            edits
                .iter()
                .take(self.limit)
                .map(|(path, edits)| ((*path).clone(), edits.shown()))
                .collect(),
        );
        if collisions > 0 {
            coverage.set("hunks_name_collisions", collisions);
        }
        let base = Source::Objects(self.git);
        let before_scan = seeds_of_side(&base, self.before, &edits, |e| &e.old, terms)?;
        let after_scan = seeds_of_side(self.source, self.inventory, &edits, |e| &e.new, terms)?;
        for path in &selected {
            terms.infer_stem(path);
        }
        let paths: Vec<RepoPath> = selected.iter().map(|path| (*path).clone()).collect();
        let prior_commits = if paths.is_empty() {
            None
        } else {
            Some(self.git.prior_commits(self.old, &paths)?)
        };
        let prior_reverts = if paths.is_empty() || self.plan == Plan::Basic {
            None
        } else {
            Some(Shown::new(
                self.git.prior_reverts(self.old, &paths)?,
                self.limit,
            ))
        };
        Ok(Changes {
            hunks,
            before_scan,
            after_scan,
            prior_commits,
            prior_reverts,
        })
    }
}

/// Reads the changed files that exist on one side and adds the declarations found in their
/// changed lines to `terms`. Returns that side's read counters.
fn seeds_of_side(
    source: &Source<'_>,
    listing: &[Entry],
    edits: &[(&RepoPath, Edits)],
    side: fn(&Edits) -> &Vec<Span>,
    terms: &mut TermBuilder,
) -> Result<Counter, String> {
    let ids: HashMap<&[u8], &str> = listing
        .iter()
        .map(|(path, id)| (path.as_bytes(), id.as_str()))
        .collect();
    let regions: HashMap<&[u8], &[Span]> = edits
        .iter()
        .map(|(path, edits)| (path.as_bytes(), side(edits).as_slice()))
        .collect();
    let present = edits
        .iter()
        .filter_map(|(path, _)| Some((*path, *ids.get(path.as_bytes())?)));
    let mut stats = Counter::new();
    blobs::scan(source, present, &mut stats, |path, text, stats| {
        let spans = regions.get(path.as_bytes()).copied().unwrap_or_default();
        let tree = tree_seeds(path, text, spans, stats);
        let names = tree.iter().map(|span| span.name.clone()).collect();
        for span in tree {
            terms.define(span.qualified);
        }
        for name in terms::def_seeds(path.as_bytes(), text, spans, names) {
            terms.infer(name);
        }
    })?;
    Ok(stats)
}

/// The functions and classes of a file with a call graph that cover a changed line. A file that
/// cannot be parsed counts as a parse error in `stats` and has none.
fn tree_seeds(
    path: &RepoPath,
    text: &str,
    regions: &[Span],
    stats: &mut Counter,
) -> Vec<FunctionSpan> {
    let Some(lang) = Lang::of_path(path.as_bytes()) else {
        return Vec::new();
    };
    match callgraph::extract(lang, &path.display(), text) {
        Ok(found) => callgraph::enclosing(&found.functions, regions)
            .into_iter()
            .cloned()
            .collect(),
        Err(_) => {
            stats.parse_error(lang.name());
            Vec::new()
        }
    }
}

/// Lines that hold a term, split by where the file is, and the calls found in every file read.
struct Found {
    other: Vec<Hit>,
    tests_or_docs: Vec<Hit>,
    changed: Vec<Hit>,
    edges: Vec<Edge>,
    /// The full path of every function and class in the files read.
    defined: HashSet<String>,
}

fn shown_edges(hop: &[&Edge], limit: usize) -> Shown<Edge> {
    Shown {
        total: hop.len(),
        items: hop.iter().take(limit).map(|edge| (*edge).clone()).collect(),
    }
}

/// The edges of `hop` that are in `by_name`, in the hop's order. Every marked edge among the
/// first `limit` of the hop is then among the first `limit` here.
fn shown_by_name(hop: &[&Edge], by_name: &HashSet<&Edge>, limit: usize) -> Shown<Edge> {
    let marked: Vec<&Edge> = hop
        .iter()
        .copied()
        .filter(|edge| by_name.contains(edge))
        .collect();
    shown_edges(&marked, limit)
}

/// Searches up to 5000 files, the ones closest to the change first: the focus, the changed
/// files, files beside a changed one, tests and documents, then the rest by path. Keeps at most
/// 3000 hits, one per line, and counts every matching line in `match_lines`. Every Python file
/// read also yields its calls; one that cannot be parsed counts as a `parse_errors.python`.
fn search(
    source: &Source<'_>,
    allowed: &[&Entry],
    changed: &[RepoPath],
    focus: &Focus,
    words: &[String],
    coverage: &mut Counter,
) -> Result<Found, String> {
    let matcher = TermMatcher::new(words)?;
    let changed_set: HashSet<&[u8]> = changed.iter().map(RepoPath::as_bytes).collect();
    let changed_dirs: HashSet<Vec<u8>> = changed
        .iter()
        .map(|path| paths::parent(path.as_bytes()))
        .collect();
    let mut ordered: Vec<&Entry> = allowed.to_vec();
    ordered.sort_by_cached_key(|(path, _)| {
        let bytes = path.as_bytes();
        (
            !focus.contains(bytes),
            !changed_set.contains(bytes),
            !changed_dirs.contains(&paths::parent(bytes)),
            !(rules::is_test(bytes) || rules::is_doc(bytes)),
            bytes.to_vec(),
        )
    });
    coverage.set(
        "file_budget_skips",
        ordered.len().saturating_sub(SEARCHED_FILES),
    );
    let files = ordered
        .iter()
        .take(SEARCHED_FILES)
        .map(|(path, id)| (path, id.as_str()));
    let mut hits: Vec<Hit> = Vec::new();
    let mut edges: Vec<Edge> = Vec::new();
    let mut defined: HashSet<String> = HashSet::new();
    blobs::scan(source, files, coverage, |path, text, stats| {
        if let Some(lang) = Lang::of_path(path.as_bytes()) {
            match callgraph::extract(lang, &path.display(), text) {
                Ok(found) => {
                    edges.extend(found.edges);
                    defined.extend(found.functions.into_iter().map(|f| f.qualified));
                }
                Err(_) => stats.parse_error(lang.name()),
            }
        }
        if !matcher.has_candidate(text) {
            return;
        }
        for (index, line) in terms::lines(text).enumerate() {
            let Some(found) = matcher.find(line).and_then(|at| line.get(at)) else {
                continue;
            };
            stats.add("match_lines", 1);
            if hits.len() < KEPT_HITS {
                hits.push((path.clone(), index + 1, found.to_owned()));
            }
        }
    })?;
    coverage.set(
        "omitted_hits",
        coverage.get("match_lines").saturating_sub(hits.len()),
    );
    let mut found = Found {
        other: Vec::new(),
        tests_or_docs: Vec::new(),
        changed: Vec::new(),
        edges,
        defined,
    };
    for hit in hits {
        let bytes = hit.0.as_bytes();
        if rules::is_test(bytes) || rules::is_doc(bytes) {
            found.tests_or_docs.push(hit.clone());
        }
        if changed_set.contains(bytes) {
            found.changed.push(hit);
        } else {
            found.other.push(hit);
        }
    }
    Ok(found)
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
