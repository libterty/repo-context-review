//! `project_context`: languages, manifests and technology signals read from one snapshot.
//! Signals are leads for review, never claims about deployed software, and carry no raw
//! manifest values.

use std::collections::{HashMap, HashSet};

use serde::Serialize;

use crate::blobs::{self, Source};
use crate::output::{Counter, Shown};
use crate::paths::{self, RepoPath};
use crate::rules::{self, Focus};

mod manifest;

pub use manifest::{Hint, manifest_hints, package_names};

/// A tracked file: its path and the blob id the snapshot lists for it.
pub type Entry = (RepoPath, String);

/// At most this many manifests are read.
const PROFILE_FILES: usize = 100;

#[derive(Debug, Serialize)]
pub struct Language {
    pub name: &'static str,
    pub files: usize,
    pub example: RepoPath,
}

#[derive(Debug, Serialize)]
pub struct Signal {
    pub kind: &'static str,
    pub name: &'static str,
    pub path: RepoPath,
    pub evidence: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub line: Option<usize>,
}

#[derive(Debug, Serialize)]
pub struct ProjectContext {
    pub languages: Vec<Language>,
    pub manifests: Shown<RepoPath>,
    pub signals: Shown<Signal>,
    pub coverage: Counter,
}

/// Sort key: focus first, then files the change touches, then their directories and parents
/// (deepest first), then the path.
#[derive(PartialEq, Eq, PartialOrd, Ord)]
struct Rank {
    outside_focus: bool,
    unchanged: bool,
    other_directory: bool,
    not_ancestor: bool,
    depth: i64,
    path: Vec<u8>,
}

struct Ranker<'a> {
    focus: &'a Focus,
    changed: HashSet<&'a [u8]>,
    directories: HashSet<Vec<u8>>,
    ancestors: HashSet<Vec<u8>>,
}

impl<'a> Ranker<'a> {
    fn new(focus: &'a Focus, changed: &'a [RepoPath]) -> Self {
        let directories: HashSet<Vec<u8>> = changed
            .iter()
            .map(|path| paths::parent(path.as_bytes()))
            .collect();
        let ancestors = directories
            .iter()
            .flat_map(|folder| std::iter::once(folder.clone()).chain(paths::parents(folder)))
            .collect();
        Ranker {
            focus,
            changed: changed.iter().map(RepoPath::as_bytes).collect(),
            directories,
            ancestors,
        }
    }

    fn rank(&self, path: &RepoPath) -> Rank {
        let bytes = path.as_bytes();
        let directory = paths::parent(bytes);
        let ancestor = self.ancestors.contains(&directory);
        Rank {
            outside_focus: !self.focus.contains(bytes),
            unchanged: !self.changed.contains(bytes),
            other_directory: !self.directories.contains(&directory),
            not_ancestor: !ancestor,
            depth: if ancestor {
                -i64::try_from(paths::parts(&directory).len()).unwrap_or(i64::MAX)
            } else {
                0
            },
            path: bytes.to_vec(),
        }
    }
}

/// One signal per `(kind, name, directory)`; the best-ranked file wins, first seen on a tie.
struct Signals<'a> {
    ranker: &'a Ranker<'a>,
    items: Vec<Signal>,
    index: HashMap<(&'static str, &'static str, Vec<u8>), usize>,
}

impl<'a> Signals<'a> {
    fn new(ranker: &'a Ranker<'a>) -> Self {
        Signals {
            ranker,
            items: Vec::new(),
            index: HashMap::new(),
        }
    }

    /// A CI, container or infrastructure tool that the file name alone names.
    fn add_platform(&mut self, name: &'static str, path: &RepoPath) {
        let hint = Hint {
            kind: "infrastructure",
            name,
            evidence: "filename",
            line: None,
        };
        self.add(&hint, path);
    }

    fn add(&mut self, hint: &Hint, path: &RepoPath) {
        let key = (hint.kind, hint.name, paths::parent(path.as_bytes()));
        let signal = Signal {
            kind: hint.kind,
            name: hint.name,
            path: path.clone(),
            evidence: hint.evidence,
            line: hint.line,
        };
        match self
            .index
            .get(&key)
            .and_then(|at| Some((*at, self.items.get(*at)?)))
        {
            Some((at, old)) => {
                if self.ranker.rank(path) < self.ranker.rank(&old.path)
                    && let Some(slot) = self.items.get_mut(at)
                {
                    *slot = signal;
                }
            }
            None => {
                self.index.insert(key, self.items.len());
                self.items.push(signal);
            }
        }
    }
}

/// Reads a bounded manifest sample from the same snapshot as the source files. In the working
/// tree, files that are gone or linked are counted in `missing_or_link` and left out entirely.
pub fn project_context(
    source: &Source<'_>,
    allowed: &[&Entry],
    changed: &[RepoPath],
    focus: &Focus,
    limit: usize,
) -> Result<ProjectContext, String> {
    let ranker = Ranker::new(focus, changed);
    let mut stats = Counter::new();
    let mut languages: Vec<Language> = Vec::new();
    let mut signals = Signals::new(&ranker);
    let mut manifests: Vec<&Entry> = Vec::new();
    for entry in allowed {
        let (path, _) = entry;
        let bytes = path.as_bytes();
        let language = rules::language(bytes);
        let infrastructure = rules::platform_hint(bytes);
        let manifest = rules::is_manifest(paths::name(bytes));
        if language.is_none() && infrastructure.is_none() && !manifest {
            continue;
        }
        if let Source::Worktree(root) = source
            && !blobs::is_plain_file(root, path)
        {
            stats.add("missing_or_link", 1);
            continue;
        }
        if let Some(name) = language {
            count_language(&mut languages, name, path);
        }
        if let Some(name) = infrastructure {
            signals.add_platform(name, path);
        }
        if manifest {
            manifests.push(entry);
        }
    }
    manifests.sort_by_cached_key(|(path, _)| ranker.rank(path));
    scan_manifests(source, &manifests, &mut stats, &mut signals)?;
    let mut candidates = signals.items;
    candidates.sort_by_cached_key(|signal| ranker.rank(&signal.path));
    languages.sort_by_key(|row| std::cmp::Reverse(row.files));
    Ok(ProjectContext {
        languages,
        manifests: Shown::new(
            manifests.iter().map(|(path, _)| path.clone()).collect(),
            limit,
        ),
        signals: Shown::new(candidates, limit),
        coverage: stats,
    })
}

/// Counts a file of `name`; the first file of a language is its example.
fn count_language(languages: &mut Vec<Language>, name: &'static str, path: &RepoPath) {
    match languages.iter_mut().find(|row| row.name == name) {
        Some(row) => row.files += 1,
        None => languages.push(Language {
            name,
            files: 1,
            example: path.clone(),
        }),
    }
}

/// Reads the first `PROFILE_FILES` of the ranked `manifests` and adds their hints to `signals`.
fn scan_manifests(
    source: &Source<'_>,
    manifests: &[&Entry],
    stats: &mut Counter,
    signals: &mut Signals<'_>,
) -> Result<(), String> {
    stats.set("manifest_count", manifests.len());
    stats.set(
        "manifest_skips",
        manifests.len().saturating_sub(PROFILE_FILES),
    );
    let sample = manifests
        .iter()
        .take(PROFILE_FILES)
        .map(|(path, id)| (path, id.as_str()));
    blobs::scan(source, sample, stats, |path, text, stats| {
        for hint in manifest_hints(path.as_bytes(), text, stats) {
            signals.add(&hint, path);
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hint(line: usize) -> Hint {
        Hint {
            kind: "framework",
            name: "Flask",
            evidence: "flask",
            line: Some(line),
        }
    }

    /// `(path, line)` of every signal, in output order.
    fn added(changed: &[&str], adds: &[(&str, usize)]) -> Vec<(String, Option<usize>)> {
        let focus = Focus::default();
        let changed: Vec<RepoPath> = changed
            .iter()
            .map(|path| RepoPath::from_bytes(path.as_bytes()))
            .collect();
        let ranker = Ranker::new(&focus, &changed);
        let mut signals = Signals {
            ranker: &ranker,
            items: Vec::new(),
            index: HashMap::new(),
        };
        for (path, line) in adds {
            signals.add(&hint(*line), &RepoPath::from_bytes(path.as_bytes()));
        }
        signals
            .items
            .iter()
            .map(|signal| (signal.path.display().into_owned(), signal.line))
            .collect()
    }

    #[test]
    fn a_better_ranked_manifest_in_the_same_directory_replaces_the_first() {
        // The changed manifest ranks first, so it wins although it is seen second.
        let kept = added(
            &["svc/requirements.txt"],
            &[("svc/pyproject.toml", 1), ("svc/requirements.txt", 2)],
        );
        assert_eq!(kept, [("svc/requirements.txt".to_owned(), Some(2))]);
        // A worse-ranked manifest seen second does not replace it.
        let kept = added(
            &["svc/requirements.txt"],
            &[("svc/requirements.txt", 1), ("svc/pyproject.toml", 2)],
        );
        assert_eq!(kept, [("svc/requirements.txt".to_owned(), Some(1))]);
    }

    #[test]
    fn the_path_breaks_a_tie_and_the_first_seen_wins_an_exact_tie() {
        // Neither file is changed, so the rank comes down to the path.
        let kept = added(&[], &[("svc/setup.py", 1), ("svc/pyproject.toml", 2)]);
        assert_eq!(kept, [("svc/pyproject.toml".to_owned(), Some(2))]);
        // The same path twice ranks the same: the first one stays.
        let kept = added(&[], &[("svc/pyproject.toml", 1), ("svc/pyproject.toml", 2)]);
        assert_eq!(kept, [("svc/pyproject.toml".to_owned(), Some(1))]);
    }

    #[test]
    fn each_directory_keeps_its_own_signal_in_first_seen_order() {
        let kept = added(
            &[],
            &[
                ("web/pyproject.toml", 1),
                ("api/pyproject.toml", 2),
                ("pyproject.toml", 3),
            ],
        );
        assert_eq!(
            kept,
            [
                ("web/pyproject.toml".to_owned(), Some(1)),
                ("api/pyproject.toml".to_owned(), Some(2)),
                ("pyproject.toml".to_owned(), Some(3)),
            ]
        );
    }
}
