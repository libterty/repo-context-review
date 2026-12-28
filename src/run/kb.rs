//! `--kb-request`: prints the knowledge base request for this inspection instead of the report.
//! Reads the trusted config and Git, never the network. The revision sent is a commit the
//! knowledge base can know: the merge base of a review, or the head of `map` and `trace`, and
//! only when a remote-tracking ref of a mapped remote already contains it. The head of a
//! review, and any name that exists only there, never leave this process.

use std::collections::{HashMap, HashSet};
use std::ffi::OsStr;

use serde_json::json;

use crate::blobs::{self, Source};
use crate::cli::{Inspect, Mode};
use crate::git::Git;
use crate::kb::config::{self, Config, Loaded, Locations, RepoRef};
use crate::kb::request::{
    Gap, Kind, MAX_OBJECTS, NOT_SYNCED, NOTHING_TO_QUERY, Object, Plan, Purpose, Query,
    REPO_AMBIGUOUS, REPO_NOT_MAPPED,
};
use crate::output::{self, Counter, Report};
use crate::paths::RepoPath;
use crate::rules;

use super::Failure;
use super::changes::tree_seeds;
use super::report::{Located, locate_changes};

/// The JSON `--kb-request` prints.
pub(super) fn request_json(git: &Git, inspect: &Inspect) -> Result<String, Failure> {
    let encoded = match config::load(&Locations::standard(), git.dir()) {
        Loaded::Absent => output::to_json(&json!({"enabled": false})),
        Loaded::Disabled { code, detail } => {
            output::to_json(&json!({"enabled": false, "reason": code, "detail": detail}))
        }
        Loaded::Enabled(config) => output::to_json(&plan(git, inspect, &config)?),
    };
    encoded.map_err(|err| Failure::Runtime(format!("Cannot encode output: {err}")))
}

fn plan<'c>(git: &Git, inspect: &Inspect, config: &'c Config) -> Result<Plan<'c>, Failure> {
    let remotes = mapped_remotes(git, config)?;
    let repo = match single_repo(&remotes) {
        Ok(repo) => repo,
        Err(gap) => return Ok(Plan::gaps_only(config, vec![gap])),
    };
    let head = git.rev(inspect.head.as_deref().unwrap_or(OsStr::new("HEAD")))?;
    let (revision, located) = if inspect.mode == Mode::Review {
        let mut scratch = Report::new(String::new(), head.clone(), false);
        let located = locate_changes(git, inspect, &head, &mut scratch)?;
        (located.old.clone(), Some(located))
    } else {
        (head, None)
    };
    let names: Vec<&str> = remotes
        .iter()
        .filter(|remote| remote.one_repository)
        .map(|remote| remote.name.as_str())
        .collect();
    if !git.in_remote_tracking(&revision, &names)? {
        return Ok(Plan::gaps_only(config, vec![NOT_SYNCED]));
    }
    let objects = match &located {
        Some(located) => review_objects(git, inspect, located)?,
        None => named_objects(git, inspect, &revision)?,
    };
    if objects.is_empty() && inspect.mode != Mode::Map {
        return Ok(Plan::gaps_only(config, vec![NOTHING_TO_QUERY]));
    }
    let purpose = match inspect.mode {
        Mode::Map => Purpose::Onboarding,
        Mode::Trace => Purpose::Trace,
        _ => Purpose::Review,
    };
    Ok(Plan::build(
        config,
        repo,
        Query {
            purpose,
            revision,
            objects,
        },
    ))
}

/// A remote whose fetch URL the config maps.
struct Mapped<'c> {
    name: String,
    repo: &'c RepoRef,
    /// Every push URL is that same repository. A push URL elsewhere makes the remote's
    /// tracking refs say nothing about what the knowledge base's repository has: a push
    /// updates them even though the commit went to the other repository.
    one_repository: bool,
}

/// The remotes whose fetch URL the config maps. The URLs compared are the ones Git would use,
/// with `url.<base>.insteadOf` and `pushInsteadOf` applied, so a rewrite cannot send a fetch
/// or a push to another repository unnoticed. A remote with no `url` is left out, even when its
/// `pushurl` is mapped, because what it fetched came from somewhere else.
fn mapped_remotes<'c>(git: &Git, config: &'c Config) -> Result<Vec<Mapped<'c>>, Failure> {
    let known: HashMap<&str, &RepoRef> = config
        .repos
        .iter()
        .map(|(url, repo)| (url.as_str(), repo))
        .collect();
    let entries = git.remote_entries()?;
    let mut mapped = Vec::new();
    let mut seen = HashSet::new();
    for entry in entries.iter().filter(|entry| !entry.push) {
        if !seen.insert(entry.name.as_str()) {
            continue;
        }
        let fetch = git.resolved_urls(&entry.name, false)?;
        let Some(repo) = fetch
            .first()
            .and_then(|url| known.get(url.as_str()))
            .copied()
        else {
            continue;
        };
        let push = git.resolved_urls(&entry.name, true)?;
        let one_repository = fetch
            .iter()
            .chain(&push)
            .all(|url| known.get(url.as_str()) == Some(&repo));
        mapped.push(Mapped {
            name: entry.name.clone(),
            repo,
            one_repository,
        });
    }
    Ok(mapped)
}

/// The one repository the mapped remotes stand for.
fn single_repo<'c>(remotes: &[Mapped<'c>]) -> Result<&'c RepoRef, Gap> {
    let mut found = remotes.iter().map(|remote| remote.repo);
    let first = found.next().ok_or(REPO_NOT_MAPPED)?;
    if found.any(|repo| repo != first) {
        return Err(REPO_AMBIGUOUS);
    }
    Ok(first)
}

/// The typed names, each only if a file at `revision` that the review would scan has it.
fn named_objects(git: &Git, inspect: &Inspect, revision: &str) -> Result<Vec<Object>, Failure> {
    let mut seen = HashSet::new();
    let mut found = Vec::new();
    let mut blobs: Option<HashMap<Vec<u8>, String>> = None;
    for term in inspect.terms.iter().filter(|term| !term.is_empty()) {
        if found.len() > MAX_OBJECTS {
            break;
        }
        if !seen.insert(term.as_str()) {
            continue;
        }
        let files: Vec<RepoPath> = git
            .grep_files(revision, term)?
            .into_iter()
            .filter(|path| !rules::is_skipped(path.as_bytes()))
            .collect();
        if files.is_empty() {
            continue;
        }
        let ids = match &blobs {
            Some(ids) => ids,
            None => blobs.insert(
                git.inventory(Some(revision))?
                    .into_iter()
                    .map(|(path, id)| (path.as_bytes().to_vec(), id))
                    .collect(),
            ),
        };
        if has_scannable_file(git, &files, ids)? {
            found.push(Object {
                kind: Kind::Symbol,
                native_id: term.clone(),
            });
        }
    }
    Ok(found)
}

/// Whether one of `files` is a file the review reads: not binary and not over the size limit,
/// by the same rules as [`blobs::scan`], which decides here. A match only in a file the review
/// skips does not count, so a name taken from there is never sent.
fn has_scannable_file(
    git: &Git,
    files: &[RepoPath],
    ids: &HashMap<Vec<u8>, String>,
) -> Result<bool, Failure> {
    let mut stats = Counter::new();
    let mut readable = false;
    blobs::scan(
        &Source::Objects(git),
        files
            .iter()
            .filter_map(|path| Some((path, ids.get(path.as_bytes())?.as_str()))),
        &mut stats,
        |_, _, _| readable = true,
    )?;
    Ok(readable)
}

/// The changed files that exist at the merge base, the declarations on their changed lines at
/// the merge base, and the typed names found there. Paths the review skips (`.env*`, keys) and
/// paths that are not UTF-8 are left out.
fn review_objects(git: &Git, inspect: &Inspect, located: &Located) -> Result<Vec<Object>, Failure> {
    let before = git.inventory(Some(&located.old))?;
    let ids: HashMap<&[u8], &str> = before
        .iter()
        .map(|(path, id)| (path.as_bytes(), id.as_str()))
        .collect();
    let present: Vec<(&RepoPath, &str)> = located
        .changed
        .iter()
        .filter(|path| path.is_utf8() && !rules::is_skipped(path.as_bytes()))
        .filter_map(|path| Some((path, *ids.get(path.as_bytes())?)))
        // One more than a request holds, so `Plan::build` sees the overflow and says so.
        .take(MAX_OBJECTS + 1)
        .collect();
    let mut regions = HashMap::new();
    for (path, _) in &present {
        regions.insert(path.as_bytes(), git.edits(&located.diff, path)?.old);
    }
    let mut objects: Vec<Object> = present
        .iter()
        .map(|(path, _)| Object {
            kind: Kind::File,
            native_id: path.display().into_owned(),
        })
        .collect();
    let mut stats = Counter::new();
    let mut symbols = Vec::new();
    blobs::scan(
        &Source::Objects(git),
        present.iter().map(|(path, id)| (*path, *id)),
        &mut stats,
        |path, text, stats| {
            let spans = regions.get(path.as_bytes()).map_or(&[][..], Vec::as_slice);
            symbols.extend(
                tree_seeds(path, text, spans, stats)
                    .into_iter()
                    .map(|span| span.qualified),
            );
        },
    )?;
    let mut seen = HashSet::new();
    objects.extend(
        symbols
            .into_iter()
            .filter(|name| seen.insert(name.clone()))
            .map(|native_id| Object {
                kind: Kind::Symbol,
                native_id,
            }),
    );
    objects.extend(named_objects(git, inspect, &located.old)?);
    Ok(objects)
}
