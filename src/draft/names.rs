//! Warnings for backticked names and paths that the reviewed commit does not contain.

use std::collections::HashSet;
use std::ffi::OsStr;
use std::sync::LazyLock;

use regex::Regex;

use crate::git::Git;
use crate::git::Object;
use crate::paths::RepoPath;

use super::parse::{Draft, INLINE_CODE, parse_sections, split_lines};
use super::{rx, short};

/// The most names looked up in one draft, which bounds the number of `git grep` runs. The
/// public-text check of `--kb` runs at most as many `git grep`s, at the head and base together.
pub(super) const MAX_LOOKUPS: usize = 50;
/// The largest file a multi-line quote is compared with.
const MAX_FILE_BYTES: usize = 1024 * 1024;

/// A call, line or line-range suffix after a name: `()`, `:12`, `:12-30`, `#L12-L30`.
static SUFFIX: LazyLock<Regex> = LazyLock::new(|| rx(r"(?:\(\)|:\d+(?:-\d+)?|#L\d+(?:-L\d+)?)$"));
/// Only ASCII names and paths are looked up.
static NAME: LazyLock<Regex> = LazyLock::new(|| rx(r"^[A-Za-z0-9_./:@$-]+$"));
/// A version or other number, such as `1.7.0` or `v2`.
static NUMBER: LazyLock<Regex> = LazyLock::new(|| rx(r"^v?[0-9][0-9.]*$"));
static CAMEL: LazyLock<Regex> = LazyLock::new(|| rx(r"[a-z][A-Z]"));

/// One warning line for each backticked name in `text` that the commit `head` of the
/// repository `git` returns contains nowhere, nor the commit `base` when given. `git` is called
/// only when the text has a name to look up. Empty without a repository, or when `head` is not
/// a commit there. A `base` that is not a commit there is skipped.
pub(super) fn warnings<'g>(
    text: &str,
    head: &str,
    base: Option<&str>,
    git: impl FnOnce() -> Option<&'g Git>,
) -> Vec<String> {
    let names = candidates(text);
    if names.is_empty() {
        return Vec::new();
    }
    let Some(git) = git() else {
        return Vec::new();
    };
    let Some(at_head) = Lookup::open(git, head) else {
        return Vec::new();
    };
    let missing: Vec<String> = names.into_iter().filter(|n| !at_head.finds(n)).collect();
    let at_base = match base {
        Some(base) if !missing.is_empty() => Lookup::open(git, base),
        _ => None,
    };
    let place = match &at_base {
        Some(at_base) => format!("{} or {}", short(head), short(&at_base.commit)),
        None => short(head).to_owned(),
    };
    missing
        .into_iter()
        .filter(|name| !at_base.as_ref().is_some_and(|b| b.finds(name)))
        .map(|name| format!("Warning: not found at {place}: `{name}`"))
        .collect()
}

/// The distinct names in inline code outside every Fix prompt section, at most `MAX_LOOKUPS`.
fn candidates(text: &str) -> Vec<String> {
    let (lines, _) = split_lines(text);
    let sections = parse_sections(&lines, &mut Vec::new());
    let draft = Draft { lines, sections };
    let fix_prompts: Vec<(usize, usize)> = draft
        .sections
        .iter()
        .filter(|s| s.summary == "Fix prompt")
        .map(|s| (s.start, s.end))
        .collect();
    let mut seen = HashSet::new();
    draft
        .lines
        .iter()
        .enumerate()
        .filter(|(i, l)| l.prose && !fix_prompts.iter().any(|&(a, b)| (a..=b).contains(i)))
        .flat_map(|(_, l)| INLINE_CODE.find_iter(&l.text))
        .map(|m| name_of(m.as_str()))
        .filter(|name| looks_like_name(name) && seen.insert(name.clone()))
        .take(MAX_LOOKUPS)
        .collect()
}

/// The span without its backticks, surrounding spaces and a call or line suffix.
fn name_of(span: &str) -> String {
    let inner = span.trim_matches('`').trim();
    SUFFIX.replace(inner, "").into_owned()
}

/// A name or path: it has a `/`, `.`, `_` or `::`, or is camelCase. URLs, flags, numbers,
/// commit SHAs and plain words are not.
fn looks_like_name(name: &str) -> bool {
    let shaped = name.contains(['/', '.', '_']) || name.contains("::") || CAMEL.is_match(name);
    shaped
        && name.len() >= 3
        && NAME.is_match(name)
        && name.bytes().any(|b| b.is_ascii_alphabetic())
        && !name.starts_with('-')
        && !name.contains("://")
        && !NUMBER.is_match(name)
        && !is_sha(name)
}

fn is_sha(name: &str) -> bool {
    (7..=64).contains(&name.len()) && name.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

/// What `git grep` searches for: the last segment of a `a::b` path, the name itself otherwise.
fn search_text(name: &str) -> &str {
    name.rsplit("::").find(|s| !s.is_empty()).unwrap_or(name)
}

/// A commit of the repository in the current directory, and its file paths.
pub(super) struct Lookup<'a> {
    git: &'a Git,
    commit: String,
    /// Each file's path and blob id.
    files: Vec<(RepoPath, String)>,
}

impl<'a> Lookup<'a> {
    /// `None` when `commit`, a full SHA, is not a commit of the repository.
    pub(super) fn open(git: &'a Git, commit: &str) -> Option<Lookup<'a>> {
        git.rev(OsStr::new(commit)).ok().filter(|id| id == commit)?;
        let files = git.inventory(Some(commit)).ok()?;
        Some(Lookup {
            git,
            commit: commit.to_owned(),
            files,
        })
    }

    /// Whether a path or a file at the commit holds the name. A failed search counts as found,
    /// so an error never turns into a warning.
    fn finds(&self, name: &str) -> bool {
        let text = search_text(name);
        let needle = text.as_bytes();
        self.files
            .iter()
            .any(|(path, _)| path.as_bytes().windows(needle.len()).any(|w| w == needle))
            || self.git.grep_finds(&self.commit, text).unwrap_or(true)
    }

    /// Whether a file at the commit holds `text` verbatim. Unlike `finds`, a failed search counts
    /// as not found: here a find lets text through.
    pub(super) fn contains_text(&self, text: &str) -> bool {
        !text.is_empty() && self.git.grep_finds(&self.commit, text).unwrap_or(false)
    }

    /// Whether one file at the commit has `lines`, each trimmed, one after the other. One
    /// `git grep` finds the files with the longest line; at most `max_files` of them are read.
    /// Any failure counts as not found.
    pub(super) fn contains_lines(&self, lines: &[&str], max_files: usize) -> bool {
        let want: Vec<&str> = lines.iter().map(|l| l.trim()).collect();
        let Some(longest) = want.iter().copied().max_by_key(|l| l.len()) else {
            return false;
        };
        if longest.is_empty() {
            return false;
        }
        let Ok(paths) = self.git.grep_files(&self.commit, longest) else {
            return false;
        };
        let Ok(mut stream) = self.git.object_stream() else {
            return false;
        };
        paths.iter().take(max_files).any(|path| {
            let id = self.files.iter().find(|(p, _)| p == path).map(|(_, id)| id);
            let Some(Ok(Object::Blob(data))) = id.map(|id| stream.blob(id, MAX_FILE_BYTES)) else {
                return false;
            };
            let text = String::from_utf8_lossy(&data);
            let have: Vec<&str> = text.lines().map(str::trim).collect();
            have.windows(want.len()).any(|w| w == want.as_slice())
        })
    }
}
