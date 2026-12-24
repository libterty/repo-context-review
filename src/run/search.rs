//! Searching the files for the terms and collecting the calls in them.

use std::collections::HashSet;

use crate::blobs::{self, Source};
use crate::callgraph::{self, Edge, Lang};
use crate::context::Entry;
use crate::output::{Counter, Hit, Shown};
use crate::paths::{self, RepoPath};
use crate::rules::{self, Focus};
use crate::terms::{self, TermMatcher};

/// Files searched for the terms, and hits kept.
const SEARCHED_FILES: usize = 5000;
const KEPT_HITS: usize = 3000;

/// Lines that hold a term, split by where the file is, and the calls found in every file read.
pub(super) struct Found {
    pub(super) other: Vec<Hit>,
    pub(super) tests_or_docs: Vec<Hit>,
    pub(super) changed: Vec<Hit>,
    pub(super) edges: Vec<Edge>,
    /// The full path of every function and class in the files read.
    pub(super) defined: HashSet<String>,
}

pub(super) fn shown_edges(hop: &[&Edge], limit: usize) -> Shown<Edge> {
    Shown {
        total: hop.len(),
        items: hop.iter().take(limit).map(|edge| (*edge).clone()).collect(),
    }
}

/// The edges of `hop` that are in `by_name`, in the hop's order. Every marked edge among the
/// first `limit` of the hop is then among the first `limit` here.
pub(super) fn shown_by_name(hop: &[&Edge], by_name: &HashSet<&Edge>, limit: usize) -> Shown<Edge> {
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
pub(super) fn search(
    source: &Source<'_>,
    allowed: &[&Entry],
    changed: &[RepoPath],
    focus: &Focus,
    words: &[String],
    coverage: &mut Counter,
) -> Result<Found, String> {
    let matcher = TermMatcher::new(words)?;
    let changed_set: HashSet<&[u8]> = changed.iter().map(RepoPath::as_bytes).collect();
    let ordered = search_order(allowed, changed, &changed_set, focus);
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
        add_calls(path, text, stats, &mut edges, &mut defined);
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
    Ok(split_hits(hits, &changed_set, edges, defined))
}

/// The files closest to the change first: the focus, the changed files, files beside a
/// changed one, tests and documents, then the rest by path.
fn search_order<'e>(
    allowed: &[&'e Entry],
    changed: &[RepoPath],
    changed_set: &HashSet<&[u8]>,
    focus: &Focus,
) -> Vec<&'e Entry> {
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
    ordered
}

/// Adds the calls and the definitions of a file with a call graph. One that cannot be parsed
/// counts as a parse error in `stats`.
fn add_calls(
    path: &RepoPath,
    text: &str,
    stats: &mut Counter,
    edges: &mut Vec<Edge>,
    defined: &mut HashSet<String>,
) {
    let Some(lang) = Lang::of_path(path.as_bytes()) else {
        return;
    };
    match callgraph::extract(lang, &path.display(), text) {
        Ok(found) => {
            edges.extend(found.edges);
            defined.extend(found.functions.into_iter().map(|f| f.qualified));
        }
        Err(_) => stats.parse_error(lang.name()),
    }
}

/// Splits the hits into the changed files and the other files. A hit in a test or a document
/// is also kept under `tests_or_docs`.
fn split_hits(
    hits: Vec<Hit>,
    changed_set: &HashSet<&[u8]>,
    edges: Vec<Edge>,
    defined: HashSet<String>,
) -> Found {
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
    found
}
