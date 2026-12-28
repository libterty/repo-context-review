//! Reading a review's changed files: hunks, declarations on both sides, and history.

use std::ffi::OsString;

use std::collections::HashMap;

use crate::blobs::{self, Source};
use crate::callgraph::{self, FunctionSpan, Lang};
use crate::cli::Plan;
use crate::context::Entry;
use crate::git::{Edits, Git, Revert, Span};
use crate::output::{Counter, Hunks, Shown};
use crate::paths::RepoPath;
use crate::rules::{self, Focus};
use crate::terms::{self, TermBuilder};

/// Changed files that are read for hunks and seeds.
const CHANGED_FILES: usize = 60;

/// What a review reads from the diff itself.
pub(super) struct Changes {
    pub(super) hunks: Hunks,
    pub(super) before_scan: Counter,
    pub(super) after_scan: Counter,
    pub(super) prior_commits: Option<Vec<String>>,
    /// `--plan advanced` only.
    pub(super) prior_reverts: Option<Shown<Revert>>,
}

/// The snapshot, for a review also its base side, and where to read them.
pub(super) struct Reading<'a> {
    pub(super) git: &'a Git,
    pub(super) diff: &'a [OsString],
    pub(super) old: &'a str,
    /// The head side: working tree, index or commit.
    pub(super) source: &'a Source<'a>,
    pub(super) inventory: &'a [Entry],
    /// Files of the base side.
    pub(super) before: &'a [Entry],
    pub(super) focus: &'a Focus,
    pub(super) limit: usize,
    pub(super) plan: Plan,
}

impl Reading<'_> {
    /// Reads the first 60 changed files that are not skipped (under the focus first): their
    /// hunks, the declarations in them on both sides and their history. Adds the names and the
    /// file name stems to `terms`, and `changed_skipped` to `coverage`.
    pub(super) fn changes(
        &self,
        changed: &[RepoPath],
        coverage: &mut Counter,
        terms: &mut TermBuilder,
    ) -> Result<Changes, String> {
        let selected = self.select(changed);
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
        Ok(Changes {
            hunks,
            before_scan,
            after_scan,
            prior_commits: self.prior_commits(&paths)?,
            prior_reverts: self.prior_reverts(&paths)?,
        })
    }

    /// The first 60 changed files that are not skipped, under the focus first, then by path.
    pub(super) fn select<'c>(&self, changed: &'c [RepoPath]) -> Vec<&'c RepoPath> {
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
        selected
    }

    /// The earlier commits of the selected files, if any.
    fn prior_commits(&self, paths: &[RepoPath]) -> Result<Option<Vec<String>>, String> {
        if paths.is_empty() {
            return Ok(None);
        }
        Ok(Some(self.git.prior_commits(self.old, paths)?))
    }

    /// For `--plan advanced`, the earlier reverts of the selected files, if any.
    fn prior_reverts(&self, paths: &[RepoPath]) -> Result<Option<Shown<Revert>>, String> {
        if paths.is_empty() || self.plan == Plan::Basic {
            return Ok(None);
        }
        let reverts = self.git.prior_reverts(self.old, paths)?;
        Ok(Some(Shown::new(reverts, self.limit)))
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
pub(super) fn tree_seeds(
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
