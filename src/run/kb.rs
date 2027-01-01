//! `--kb-request`: prints the knowledge base request for this inspection instead of the report.
//! Reads the trusted config and Git, never the network. The revision sent is the merge base of
//! the inspected revision with the default branch of the mapped remote: the commit
//! `refs/remotes/<name>/HEAD` points to, as of the last fetch. For `review --base` it is the
//! review's own merge base of its base and head, which must be in the default branch. Local
//! refs cannot prove what a server has, so nothing else counts: not a head outside the default
//! branch, not another branch of the remote. A head that is not yet in the default branch, and
//! any name that exists only there, never leave this process; for `map`, `trace` and staged or
//! worktree reviews, a head already in it is its own merge base, so its SHA is the revision
//! sent. Git runs with replace objects off, and a `.git/info/grafts` file makes the revision
//! not synchronized, so neither can change what is an ancestor of what. Git also runs without
//! the caller's Git environment (`GIT_DIR`, `GIT_CONFIG_*` and the like), so it cannot make
//! this checkout look like another repository.

use std::collections::{HashMap, HashSet};
use std::ffi::OsStr;
use std::path::Path;

use serde_json::json;

use crate::blobs::{self, Source};
use crate::cli::{Inspect, Mode, Scope};
use crate::git::Git;
use crate::kb::config::{self, Config, Loaded, Locations, Mapping, RepoRef};
use crate::kb::request::{
    CHECKOUT_NOT_TRUSTED, Gap, Kind, MAX_OBJECTS, NOT_SYNCED, NOTHING_TO_QUERY, Object, Plan,
    Purpose, Query, REPO_AMBIGUOUS, REPO_NOT_MAPPED,
};
use crate::output::{self, Counter, Report};
use crate::paths::RepoPath;
use crate::rules;

use super::Failure;
use super::changes::tree_seeds;
use super::report::{Located, locate_changes};

/// The JSON `--kb-request` prints. The checkout's top-level folder and Git directory are found
/// from the current directory once, here; every later Git call and the trust check use that
/// resolved top-level folder.
pub(super) fn request_json(inspect: &Inspect) -> Result<String, Failure> {
    let (top, found_git_dir) = Git::isolated_location()?;
    let git = &Git::at(top).isolated();
    let encoded = match config::load(&Locations::standard(), git.dir()) {
        Loaded::Absent => output::to_json(&json!({"enabled": false})),
        Loaded::Disabled { code, detail } => {
            output::to_json(&json!({"enabled": false, "reason": code, "detail": detail}))
        }
        Loaded::Enabled(config) => output::to_json(&plan(git, &found_git_dir, inspect, &config)?),
    };
    encoded.map_err(|err| Failure::Runtime(format!("Cannot encode output: {err}")))
}

/// `found_git_dir` is the Git directory found from the current directory.
fn plan<'c>(
    git: &Git,
    found_git_dir: &Path,
    inspect: &Inspect,
    config: &'c Config,
) -> Result<Plan<'c>, Failure> {
    if git.has_grafts()? {
        return Ok(Plan::gaps_only(config, vec![NOT_SYNCED]));
    }
    let (remotes, matched) = mapped_remotes(git, config)?;
    let repo = match single_repo(&remotes) {
        Ok(repo) => repo,
        Err(gap) => return Ok(Plan::gaps_only(config, vec![gap])),
    };
    let trusted = matched.iter().all(|mapping| trusts(mapping, git.dir()));
    if !trusted || !own_checkout(git, found_git_dir) {
        return Ok(Plan::gaps_only(config, vec![CHECKOUT_NOT_TRUSTED]));
    }
    let not_synced = || Ok(Plan::gaps_only(config, vec![NOT_SYNCED]));
    let Some(default) = default_branch(git, &remotes)? else {
        return not_synced();
    };
    let head = git.rev(inspect.head.as_deref().unwrap_or(OsStr::new("HEAD")))?;
    let Some((revision, located)) = kb_revision(git, inspect, &default, &head)? else {
        return not_synced();
    };
    let (named, truncated) = named_objects(git, inspect, &revision)?;
    let objects = match &located {
        Some(located) => [review_objects(git, located)?, named].concat(),
        None => named,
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
            truncated,
        },
    ))
}

/// The revision to ask about, and for a review what changed against it. `None` when the
/// inspected revision has no commit in common with the default branch `default`.
fn kb_revision(
    git: &Git,
    inspect: &Inspect,
    default: &str,
    head: &str,
) -> Result<Option<(String, Option<Located>)>, Failure> {
    let review = inspect.mode == Mode::Review;
    if let (true, Scope::Base(_)) = (review, &inspect.scope) {
        // The merge base the review already has must itself be in the default branch.
        let mut scratch = Report::new(String::new(), head.to_owned(), false);
        let located = locate_changes(git, inspect, head, &mut scratch)?;
        if !git.is_ancestor(&located.old, default)? {
            return Ok(None);
        }
        return Ok(Some((located.old.clone(), Some(located))));
    }
    let Some(revision) = git.merge_base(default, head)? else {
        return Ok(None);
    };
    // A staged or worktree review is read against that commit, not against the head.
    let located = if review {
        let mut scratch = Report::new(String::new(), revision.clone(), false);
        Some(locate_changes(git, inspect, &revision, &mut scratch)?)
    } else {
        None
    };
    Ok(Some((revision, located)))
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
/// `pushurl` is mapped, because what it fetched came from somewhere else. Also returned: every
/// config entry that a fetch or push URL of any remote matches, each of which must trust the
/// checkout.
fn mapped_remotes<'c>(
    git: &Git,
    config: &'c Config,
) -> Result<(Vec<Mapped<'c>>, Vec<&'c Mapping>), Failure> {
    let known: HashMap<&str, &Mapping> = config
        .repos
        .iter()
        .map(|mapping| (mapping.remote.as_str(), mapping))
        .collect();
    let entries = git.remote_entries()?;
    let mut mapped = Vec::new();
    let mut matched = Vec::new();
    let mut seen = HashSet::new();
    for entry in entries.iter().filter(|entry| !entry.push) {
        if !seen.insert(entry.name.as_str()) {
            continue;
        }
        let fetch = git.resolved_urls(&entry.name, false)?;
        let push = git.resolved_urls(&entry.name, true)?;
        matched.extend(
            fetch
                .iter()
                .chain(&push)
                .filter_map(|url| known.get(url.as_str()).copied()),
        );
        let Some(mapping) = fetch
            .first()
            .and_then(|url| known.get(url.as_str()))
            .copied()
        else {
            continue;
        };
        let one_repository = fetch
            .iter()
            .chain(&push)
            .all(|url| known.get(url.as_str()).map(|m| &m.repo) == Some(&mapping.repo));
        mapped.push(Mapped {
            name: entry.name.clone(),
            repo: &mapping.repo,
            one_repository,
        });
    }
    Ok((mapped, matched))
}

/// Whether the Git directory found from the current directory, `found`, is the one `git`,
/// opened at the top-level folder, reads. A repository config can name another folder as its work tree
/// (`core.worktree`), so the top level alone would let an untrusted checkout borrow a trusted
/// folder's name. A folder whose `.git` file points into another repository keeps its own top
/// level, which the path check then compares.
fn own_checkout(git: &Git, found: &Path) -> bool {
    git.absolute_git_dir().is_ok_and(|there| there == found)
}

/// Whether the checkout at `top`, its resolved top-level folder, is one of the paths `mapping`
/// trusts. Each path is compared after resolving symlinks; a path that cannot be resolved,
/// such as one that no longer exists, trusts nothing. A linked worktree has its own top-level
/// folder.
fn trusts(mapping: &Mapping, top: &Path) -> bool {
    mapping
        .paths
        .iter()
        .filter_map(|path| path.canonicalize().ok())
        .any(|path| path == top)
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

/// The commit the default branch of a mapped remote had at the last fetch, or `None` when no
/// such commit can be trusted. Not trusted: a remote with no `remote.<name>.url`, any legacy
/// `.git/remotes` or `.git/branches` file (it may fetch anywhere), a fetch refspec (of any
/// remote) that could write the default-branch ref or the `HEAD` symref, unless it is one of
/// the two standard refspecs of the mapped remote, a missing `refs/remotes/<name>/HEAD` (run
/// `git remote set-head <name> --auto`) and a ref that does not exist.
fn default_branch(git: &Git, remotes: &[Mapped<'_>]) -> Result<Option<String>, Failure> {
    let with_url: HashSet<String> = git
        .remote_entries()?
        .into_iter()
        .filter(|entry| !entry.push)
        .map(|entry| entry.name)
        .collect();
    if git.has_legacy_remote_files()?
        || git
            .remote_names()?
            .iter()
            .any(|name| !with_url.contains(name))
    {
        return Ok(None);
    }
    let refspecs = git.fetch_refspecs()?;
    for remote in remotes.iter().filter(|remote| remote.one_repository) {
        let Some(target) = git.remote_head_target(&remote.name)? else {
            continue;
        };
        let own = format!("refs/remotes/{}/", remote.name);
        if target.len() <= own.len() || !target.starts_with(&own) {
            continue;
        }
        let head = format!("{own}HEAD");
        let default = &target[own.len()..];
        if refspecs.iter().any(|(name, spec)| {
            (may_write(spec, &target) || may_write(spec, &head))
                && !(*name == remote.name && is_standard(spec, &own, default))
        }) {
            continue;
        }
        if let Some(commit) = git.resolve_commit(&target)? {
            return Ok(Some(commit));
        }
    }
    Ok(None)
}

/// The two refspecs a mapped remote is expected to have: every branch into its own
/// `refs/remotes/<name>/` (`own`), or the default branch alone into its ref. Nothing else of
/// the remote's own is let through, so another source cannot write the default-branch ref.
fn is_standard(refspec: &str, own: &str, default: &str) -> bool {
    let spec = refspec.strip_prefix('+').unwrap_or(refspec);
    spec == format!("refs/heads/*:{own}*") || spec == format!("refs/heads/{default}:{own}{default}")
}

/// Whether fetching with `refspec` could write `reference`. The destination is matched with
/// `*` standing for any text, ASCII case-insensitively, because a case-insensitive file system
/// makes `Origin` and `origin` one ref. A destination this cannot read counts as a match.
fn may_write(refspec: &str, reference: &str) -> bool {
    let spec = refspec.trim_start_matches('+');
    if spec.starts_with('^') {
        return false;
    }
    let Some((_, dest)) = spec.split_once(':') else {
        return false;
    };
    if dest.is_empty() {
        return false;
    }
    if !dest.starts_with("refs/") || dest.contains(['?', '[', '\\']) {
        return true;
    }
    glob_matches(
        dest.to_ascii_lowercase().as_bytes(),
        reference.to_ascii_lowercase().as_bytes(),
    )
}

/// `*` matches any run of bytes, including `/` and nothing. Linear in the pattern times the
/// text at worst, so a long pattern in a hostile config cannot stall it.
fn glob_matches(pattern: &[u8], text: &[u8]) -> bool {
    let (mut p, mut t) = (0, 0);
    // Where the last `*` was, and how much text it has taken so far.
    let mut star: Option<(usize, usize)> = None;
    while t < text.len() {
        match (pattern.get(p), text.get(t)) {
            (Some(b'*'), _) => {
                star = Some((p, t));
                p += 1;
            }
            (Some(want), Some(have)) if want == have => {
                p += 1;
                t += 1;
            }
            _ => {
                let Some((at, taken)) = star else {
                    return false;
                };
                star = Some((at, taken + 1));
                p = at + 1;
                t = taken + 1;
            }
        }
    }
    pattern
        .get(p..)
        .is_some_and(|rest| rest.iter().all(|b| *b == b'*'))
}

/// The typed names, each only if a file at `revision` that the review would scan has it.
/// The supplied terms found at `revision`, and whether some terms were not searched. Each term
/// costs a search of the whole tree, so at most `MAX_OBJECTS + 1` distinct terms are searched;
/// the rest are left out and reported as truncated.
fn named_objects(
    git: &Git,
    inspect: &Inspect,
    revision: &str,
) -> Result<(Vec<Object>, bool), Failure> {
    let mut seen = HashSet::new();
    let mut found = Vec::new();
    let mut blobs: Option<HashMap<Vec<u8>, String>> = None;
    // A control character is no part of a name, and a newline would make `git grep -F` search
    // for two patterns and match the second one's files for the whole term.
    for term in inspect
        .terms
        .iter()
        .filter(|term| !term.is_empty() && !term.chars().any(char::is_control))
    {
        if seen.contains(term.as_str()) {
            continue;
        }
        if found.len() > MAX_OBJECTS || seen.len() > MAX_OBJECTS {
            return Ok((found, true));
        }
        seen.insert(term.as_str());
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
    Ok((found, false))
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
/// the merge base (the typed names are added by [`named_objects`]). Paths the review skips (`.env*`, keys) and
/// paths that are not UTF-8 are left out.
fn review_objects(git: &Git, located: &Located) -> Result<Vec<Object>, Failure> {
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
    Ok(objects)
}

#[cfg(test)]
mod tests {
    use super::*;

    const DEFAULT: &str = "refs/remotes/origin/main";

    #[test]
    fn a_destination_matches_with_a_wildcard_anywhere() {
        for hit in [
            "+refs/heads/*:refs/remotes/origin/*",
            "refs/heads/main:refs/remotes/origin/main",
            "+refs/heads/*:refs/remotes/*/main",
            "+refs/heads/*:refs/remotes/*",
            "+refs/heads/*:refs/*",
            "+refs/heads/*:refs/remotes/o*n/m*n",
            "+refs/heads/*:refs/remotes/ORIGIN/*",
            "+refs/heads/x:refs/remotes/origin/MAIN",
        ] {
            assert!(may_write(hit, DEFAULT), "{hit}");
        }
    }

    #[test]
    fn a_destination_elsewhere_or_a_non_writing_refspec_does_not_match() {
        for miss in [
            "+refs/heads/*:refs/remotes/other/*",
            "+refs/heads/*:refs/remotes/origin/fork-*",
            "+refs/heads/*:refs/heads/*",
            "refs/heads/main",
            "refs/heads/main:",
            "^refs/heads/skip",
            "+refs/heads/*:refs/remotes/origin/main2",
        ] {
            assert!(!may_write(miss, DEFAULT), "{miss}");
        }
    }

    #[test]
    fn only_the_two_standard_refspecs_are_standard() {
        let own = "refs/remotes/origin/";
        for yes in [
            "+refs/heads/*:refs/remotes/origin/*",
            "refs/heads/*:refs/remotes/origin/*",
            "+refs/heads/main:refs/remotes/origin/main",
        ] {
            assert!(is_standard(yes, own, "main"), "{yes}");
        }
        for no in [
            "+refs/heads/topic:refs/remotes/origin/main",
            "+refs/heads/topic:refs/remotes/origin/HEAD",
            "+refs/heads/*:refs/remotes/Origin/*",
            "+refs/*:refs/remotes/origin/*",
            "+refs/heads/main:refs/remotes/origin/HEAD",
        ] {
            assert!(!is_standard(no, own, "main"), "{no}");
        }
    }

    #[test]
    fn many_wildcards_do_not_stall() {
        let pattern = format!("refs/{}x", "*a".repeat(40));
        let text = "refs/".to_owned() + &"a".repeat(200);
        assert!(!may_write(&format!("+a:{pattern}"), &text));
    }

    #[test]
    fn a_destination_that_cannot_be_read_counts_as_a_match() {
        for odd in [
            "+refs/heads/*:refs/remotes/or[i]gin/*",
            "+refs/heads/*:refs/remotes/orig?n/*",
            "+refs/heads/*:refs/remotes/o\\rigin/*",
            "+refs/heads/main:origin/other",
        ] {
            assert!(may_write(odd, DEFAULT), "{odd}");
        }
    }
}
