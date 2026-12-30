//! `check-findings`: check the findings export an agent writes after a commit review, when the
//! user asks for it. The file is local JSON in the `repo-context-review.findings/v1` format; its
//! field names are the ones of the knowledge platform's baseline. A later adapter maps the gap
//! codes by meaning and rejects paths outside the baseline's path pattern.
//!
//! It reads one file and the objects of the repository in the current directory, prints no JSON
//! and writes nothing. Every struct refuses unknown keys, so the format has no excerpt field.
//! Text is checked only with `--kb FILE` (repeatable, one per saved knowledge base output): the
//! free text fields must hold no markup that hides text and no text copied from an output
//! (copying, not paraphrase), and every evidence citation must name an item of an output, with
//! that item's locator. A file inside a Git work tree is refused: the export can hold evidence
//! IDs the repository must never contain. The repository is read without the caller's Git
//! environment or replace objects, and a `GIT_DIR` or `GIT_WORK_TREE` in it is refused, since
//! either can name another repository or hide a work tree. A `.git/info/grafts` file can fake
//! history, so with one the ancestry of `old` is reported as unchecked. An `objects/info/alternates` file
//! lets another repository's objects stand in, so with one nothing is checked against the
//! repository.

use std::collections::{HashMap, HashSet};
use std::ffi::OsStr;
use std::io::Read;
use std::path::{Path, PathBuf};

use serde::Deserialize;
use serde_json::Value;

use crate::draft::{self, Checked, Kb};
use crate::git::{Git, Object, ObjectStream};
use crate::kb::check::is_gap_code;

const ALTERNATES: &str = "the repository has an objects/info/alternates file, which lets another repository's commits and files stand in, so nothing is checked against the repository; check the export in a clone that does not borrow objects.";
const SCHEMA: &str = "repo-context-review.findings/v1";
const MAX_FILE_BYTES: u64 = 1024 * 1024;
const MAX_ITEMS: usize = 200;
/// The largest file whose lines are counted: the blob is read whole, so a citation in a bigger
/// file cannot be checked.
const MAX_BLOB_BYTES: usize = 16 * 1024 * 1024;
const SEVERITIES: [&str; 3] = ["P0", "P1", "P2"];

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Findings {
    schema: String,
    head: String,
    old: String,
    findings: Vec<Finding>,
    withdrawn: Vec<Withdrawn>,
    open_questions: Vec<String>,
    gaps: Vec<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Finding {
    /// Checked by hand, so the problem names the finding.
    severity: Value,
    title: String,
    anchor: Anchor,
    citations: Vec<Citation>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Withdrawn {
    concern: String,
    anchor: Anchor,
    reason: String,
    citations: Vec<Citation>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Anchor {
    path: String,
    rev: String,
    /// Checked by hand, so the problem names the anchor.
    line: Value,
}

#[derive(Deserialize)]
#[serde(tag = "kind", rename_all = "lowercase", deny_unknown_fields)]
enum Citation {
    Code {
        rev: String,
        path: String,
        line: Value,
    },
    Evidence {
        evidence_id: String,
        /// Present means text: `null` is not a locator.
        #[serde(default, deserialize_with = "present_text")]
        locator: Option<String>,
    },
}

fn present_text<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Option<String>, D::Error> {
    String::deserialize(d).map(Some)
}

/// Check the findings file at `path` against the repository in the current directory, and with
/// `kbs`, the saved outputs of `repo-context-review-kb`, its free text and evidence citations
/// against what the knowledge base returned. The error is a file that cannot be read or parsed,
/// a `kbs` file that is not that output, or a repository that cannot be opened; everything else
/// is a problem line.
pub fn run(path: &Path, kbs: &[PathBuf]) -> Result<Checked, String> {
    refuse_git_environment()?;
    refuse_work_tree(path)?;
    let bytes = read_limited(path)?;
    let file: Findings = serde_json::from_slice(&bytes)
        .map_err(|err| shown(&format!("Invalid findings file: {err}")))?;
    let kbs = kbs
        .iter()
        .map(|kb| draft::load_kb(kb))
        .collect::<Result<Vec<Kb>, String>>()?;
    let mut problems = shape_problems(&file);
    let top =
        Git::isolated_toplevel().map_err(|err| format!("Cannot open the repository: {err}"))?;
    let git = Git::at(top).isolated();
    if git
        .has_alternates()
        .map_err(|err| format!("Cannot open the repository: {err}"))?
    {
        problems.push(ALTERNATES.to_owned());
        return Ok(Checked {
            problems: problems.iter().map(|p| shown(p)).collect(),
            warnings: Vec::new(),
        });
    }
    let grafts = git
        .has_grafts()
        .map_err(|err| format!("Cannot open the repository: {err}"))?;
    let mut lookup = Lookup::new(&git);
    let commits = commit_problems(&file, &mut lookup, grafts);
    problems.extend(commits.1);
    problems.extend(ref_problems(&file, &commits.0, &mut lookup));
    let on: Vec<&Kb> = kbs.iter().filter(|kb| kb.is_enabled()).collect();
    problems.extend(kb_problems(&file, &on, &git));
    Ok(Checked {
        problems: problems.iter().map(|p| shown(p)).collect(),
        warnings: Vec::new(),
    })
}

/// `text` with the characters that could end or rewrite a line of output written as `\u{..}`:
/// control characters, line and paragraph separators and bidirectional marks. Problem lines
/// echo export text, and each must stay one line.
fn shown(text: &str) -> String {
    text.chars()
        .map(|c| {
            if c.is_control()
                || matches!(c, '\u{200e}' | '\u{200f}' | '\u{2028}'..='\u{202e}' | '\u{2066}'..='\u{2069}')
            {
                c.escape_unicode().to_string()
            } else {
                c.to_string()
            }
        })
        .collect()
}

/// A `GIT_DIR` or `GIT_WORK_TREE` can define a work tree that discovery from the file's folder
/// does not find (a bare repository with its work tree set to the home folder), so either one
/// fails the check. A work tree set only by a command-line option or another tool's
/// configuration cannot be detected here.
fn refuse_git_environment() -> Result<(), String> {
    for key in ["GIT_DIR", "GIT_WORK_TREE"] {
        if std::env::var_os(key).is_some() {
            return Err(format!(
                "{key} is set in the environment; unset it and run check-findings again."
            ));
        }
    }
    Ok(())
}

/// A file in any work tree is refused, found through its real path so a link cannot hide it.
fn refuse_work_tree(path: &Path) -> Result<(), String> {
    let shown = path.display();
    let real = path
        .canonicalize()
        .map_err(|err| format!("Cannot read {shown}: {err}"))?;
    let dir = real.parent().unwrap_or(&real);
    match Git::work_tree_of(dir) {
        Ok(None) => Ok(()),
        Ok(Some(_)) => Err(format!(
            "{shown} is inside a Git work tree; write the findings outside it."
        )),
        Err(err) => Err(format!("{shown}: cannot check for a work tree: {err}")),
    }
}

fn read_limited(path: &Path) -> Result<Vec<u8>, String> {
    let shown = path.display();
    let file = std::fs::File::open(path).map_err(|err| format!("Cannot read {shown}: {err}"))?;
    let mut bytes = Vec::new();
    file.take(MAX_FILE_BYTES + 1)
        .read_to_end(&mut bytes)
        .map_err(|err| format!("Cannot read {shown}: {err}"))?;
    if bytes.len() as u64 > MAX_FILE_BYTES {
        return Err("The findings file is larger than 1 MiB.".to_owned());
    }
    Ok(bytes)
}

// ---- what the file says about itself ----

fn shape_problems(file: &Findings) -> Vec<String> {
    let mut problems = Vec::new();
    if file.schema != SCHEMA {
        problems.push(format!("schema: must be {SCHEMA}."));
    }
    for (name, sha) in [("head", &file.head), ("old", &file.old)] {
        if !is_full_sha(sha) {
            problems.push(format!(
                "{name}: must be a full lowercase 40-digit commit SHA."
            ));
        }
    }
    check_limits(file, &mut problems);
    for (at, text) in texts(file) {
        if draft::is_blank(text) {
            problems.push(format!("{at}: must not be empty."));
        }
    }
    for (i, gap) in file.gaps.iter().enumerate() {
        if !is_gap_code(gap) {
            problems.push(format!(
                "gaps[{i}]: must be a gap code that repo-context-review prints, such as kb_not_synced."
            ));
        }
    }
    for (i, finding) in file.findings.iter().enumerate() {
        if !finding
            .severity
            .as_str()
            .is_some_and(|s| SEVERITIES.contains(&s))
        {
            problems.push(format!("findings[{i}].severity: must be P0, P1 or P2."));
        }
    }
    problems
}

fn check_limits(file: &Findings, problems: &mut Vec<String>) {
    let mut lists = vec![
        ("findings".to_owned(), file.findings.len()),
        ("withdrawn".to_owned(), file.withdrawn.len()),
        ("open_questions".to_owned(), file.open_questions.len()),
        ("gaps".to_owned(), file.gaps.len()),
    ];
    for (i, finding) in file.findings.iter().enumerate() {
        lists.push((format!("findings[{i}].citations"), finding.citations.len()));
    }
    for (i, item) in file.withdrawn.iter().enumerate() {
        lists.push((format!("withdrawn[{i}].citations"), item.citations.len()));
    }
    for (name, len) in lists {
        if len > MAX_ITEMS {
            problems.push(format!("{name}: more than {MAX_ITEMS} items."));
        }
    }
}

/// The free text fields, with where they are: the ones that could carry copied text.
fn free_texts(file: &Findings) -> Vec<(String, &str)> {
    let mut out = Vec::new();
    for (i, finding) in file.findings.iter().enumerate() {
        out.push((format!("findings[{i}].title"), finding.title.as_str()));
    }
    for (i, item) in file.withdrawn.iter().enumerate() {
        out.push((format!("withdrawn[{i}].concern"), item.concern.as_str()));
        out.push((format!("withdrawn[{i}].reason"), item.reason.as_str()));
    }
    for (i, question) in file.open_questions.iter().enumerate() {
        out.push((format!("open_questions[{i}]"), question.as_str()));
    }
    out
}

/// Every text that must not be empty, with where it is.
fn texts(file: &Findings) -> Vec<(String, &str)> {
    let mut out = free_texts(file);
    for (i, finding) in file.findings.iter().enumerate() {
        cited_texts(&format!("findings[{i}]"), &finding.citations, &mut out);
    }
    for (i, item) in file.withdrawn.iter().enumerate() {
        cited_texts(&format!("withdrawn[{i}]"), &item.citations, &mut out);
    }
    out
}

/// An evidence citation needs an enabled output: without one it is a single problem, since
/// nothing could check it, and an export that cites only code needs none. With at least one, a
/// problem per free text field that hides text in markup or repeats text of an output, and per
/// evidence citation that names no item of an output or gives another locator than the item's.
fn kb_problems(file: &Findings, kbs: &[&Kb], git: &Git) -> Vec<String> {
    if kbs.is_empty() {
        return if evidence_citations(file).is_empty() {
            Vec::new()
        } else {
            vec![
                "evidence citations need --kb with an enabled saved knowledge base output."
                    .to_owned(),
            ]
        };
    }
    let mut problems = Vec::new();
    let fields = free_texts(file);
    for (at, text) in &fields {
        problems.extend(
            draft::plain_text_problems(text)
                .iter()
                .map(|p| in_field(at, p)),
        );
    }
    // One pass and one search budget for every field and output, as for one draft.
    let texts: Vec<&str> = fields.iter().map(|(_, text)| *text).collect();
    for (index, what) in draft::copied_kb_text(&texts, kbs, &file.head, Some(&file.old), git) {
        if let Some((at, _)) = fields.get(index) {
            problems.push(format!("{at}: {what}"));
        }
    }
    problems.extend(evidence_problems(file, kbs));
    problems
}

/// A field is one text, so the line number of the draft check says nothing here.
fn in_field(at: &str, problem: &str) -> String {
    let what = problem.split_once(": ").map_or(problem, |(_, what)| what);
    format!("{at}: {what}")
}

/// Every evidence citation, with where it is.
fn evidence_citations(file: &Findings) -> Vec<(String, &str, Option<&str>)> {
    let mut out = Vec::new();
    let groups = file
        .findings
        .iter()
        .enumerate()
        .map(|(i, f)| (format!("findings[{i}]"), &f.citations))
        .chain(
            file.withdrawn
                .iter()
                .enumerate()
                .map(|(i, w)| (format!("withdrawn[{i}]"), &w.citations)),
        );
    for (at, citations) in groups {
        for (j, citation) in citations.iter().enumerate() {
            if let Citation::Evidence {
                evidence_id,
                locator,
            } = citation
            {
                out.push((
                    format!("{at}.citations[{j}]"),
                    evidence_id.as_str(),
                    locator.as_deref(),
                ));
            }
        }
    }
    out
}

/// The ID must be an item ID of an output and the locator, when given, that item's: the two
/// fields are free text otherwise, and an excerpt fits in either. A problem never quotes them.
fn evidence_problems(file: &Findings, kbs: &[&Kb]) -> Vec<String> {
    let mut problems = Vec::new();
    for (at, id, locator) in evidence_citations(file) {
        let known: Vec<&str> = kbs.iter().flat_map(|kb| kb.locators_of(id)).collect();
        if known.is_empty() {
            problems.push(format!(
                "{at}.evidence_id: is not the ID of an item in the --kb output."
            ));
        } else if locator.is_some_and(|l| !known.contains(&l)) {
            problems.push(format!(
                "{at}.locator: is not the locator of the item with that evidence_id in the --kb output."
            ));
        }
    }
    problems
}

fn cited_texts<'a>(at: &str, citations: &'a [Citation], out: &mut Vec<(String, &'a str)>) {
    for (j, citation) in citations.iter().enumerate() {
        if let Citation::Evidence {
            evidence_id,
            locator,
        } = citation
        {
            out.push((format!("{at}.citations[{j}].evidence_id"), evidence_id));
            if let Some(locator) = locator {
                out.push((format!("{at}.citations[{j}].locator"), locator));
            }
        }
    }
}

fn is_full_sha(text: &str) -> bool {
    text.len() == 40 && text.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

/// No control character, and no empty, `.`, `..` or `.git` segment, which also rules out an
/// absolute path.
fn is_plain_path(path: &str) -> bool {
    !path.chars().any(char::is_control)
        && path
            .split('/')
            .all(|s| !s.is_empty() && s != "." && s != ".." && !s.eq_ignore_ascii_case(".git"))
}

// ---- what the repository says ----

/// The commits among `head` and `old` that the repository has, and a problem for each other.
/// With a graft file, which can fake the ancestry, `old` being an ancestor is not checked.
fn commit_problems(
    file: &Findings,
    lookup: &mut Lookup<'_>,
    grafts: bool,
) -> (HashSet<String>, Vec<String>) {
    let mut found = HashSet::new();
    let mut problems = Vec::new();
    for (name, sha) in [("head", &file.head), ("old", &file.old)] {
        // A malformed SHA is already a problem.
        if is_full_sha(sha) {
            if lookup.has_commit(sha) {
                found.insert(sha.clone());
            } else {
                problems.push(format!("{name}: {sha} is not a commit in this repository."));
            }
        }
    }
    if found.contains(&file.head) && found.contains(&file.old) {
        if grafts {
            problems.push(
                "old: the repository has a .git/info/grafts file, which can fake history, so whether old is an ancestor of head is not checked; move the file aside and check again.".to_owned(),
            );
        } else {
            problems.extend(history_problem(file, lookup));
        }
    }
    (found, problems)
}

/// `old` is the merge base, so it is an ancestor of `head` and not `head` itself.
fn history_problem(file: &Findings, lookup: &Lookup<'_>) -> Option<String> {
    if file.head == file.old {
        return Some("head: must not be the same commit as old.".to_owned());
    }
    match lookup.is_ancestor(&file.old, &file.head) {
        Ok(true) => None,
        Ok(false) => Some("old: must be an ancestor of head (the merge base).".to_owned()),
        Err(err) => Some(format!(
            "old: cannot check that it is an ancestor of head: {err}"
        )),
    }
}

/// One place that names a file at a revision: an anchor or a code citation.
struct Ref<'a> {
    at: String,
    rev: &'a str,
    path: &'a str,
    line: &'a Value,
}

fn refs(file: &Findings) -> Vec<Ref<'_>> {
    let mut out = Vec::new();
    for (i, finding) in file.findings.iter().enumerate() {
        push_refs(
            &format!("findings[{i}]"),
            &finding.anchor,
            &finding.citations,
            &mut out,
        );
    }
    for (i, item) in file.withdrawn.iter().enumerate() {
        push_refs(
            &format!("withdrawn[{i}]"),
            &item.anchor,
            &item.citations,
            &mut out,
        );
    }
    out
}

fn push_refs<'a>(at: &str, anchor: &'a Anchor, citations: &'a [Citation], out: &mut Vec<Ref<'a>>) {
    out.push(Ref {
        at: format!("{at}.anchor"),
        rev: &anchor.rev,
        path: &anchor.path,
        line: &anchor.line,
    });
    for (j, citation) in citations.iter().enumerate() {
        if let Citation::Code { rev, path, line } = citation {
            out.push(Ref {
                at: format!("{at}.citations[{j}]"),
                rev,
                path,
                line,
            });
        }
    }
}

fn ref_problems(
    file: &Findings,
    commits: &HashSet<String>,
    lookup: &mut Lookup<'_>,
) -> Vec<String> {
    let mut problems = Vec::new();
    for r in refs(file) {
        let before = problems.len();
        if r.rev != file.head && r.rev != file.old {
            problems.push(format!("{}.rev: must be head or old.", r.at));
        }
        if !is_plain_path(r.path) {
            problems.push(format!(
                "{}.path: must be relative, with no control character and no empty, `.`, `..` or `.git` segment.",
                r.at
            ));
        }
        let line = r.line.as_u64().filter(|line| *line >= 1);
        if line.is_none() {
            problems.push(format!(
                "{}.line: must be a whole number of 1 or more.",
                r.at
            ));
        }
        if let (true, Some(line), true) = (problems.len() == before, line, commits.contains(r.rev))
        {
            problems.extend(line_problem(&r, line, lookup));
        }
    }
    problems
}

/// A problem when the file is not there or has fewer than `line` lines.
fn line_problem(r: &Ref<'_>, line: u64, lookup: &mut Lookup<'_>) -> Option<String> {
    match lookup.line_count(r.rev, r.path) {
        Err(message) => Some(format!("{}: {message}", r.at)),
        Ok(count) if line > count => Some(format!(
            "{}: line {line} is past the end of {} ({count} lines).",
            r.at, r.path
        )),
        Ok(_) => None,
    }
}

/// Reads commits, file lists and blobs through the existing Git helpers, each once.
struct Lookup<'a> {
    git: &'a Git,
    stream: Option<ObjectStream>,
    /// Blob ids by path, per commit.
    trees: HashMap<String, Result<HashMap<Vec<u8>, String>, String>>,
    counts: HashMap<(String, String), Result<u64, String>>,
}

impl<'a> Lookup<'a> {
    fn new(git: &'a Git) -> Self {
        Lookup {
            git,
            stream: None,
            trees: HashMap::new(),
            counts: HashMap::new(),
        }
    }

    fn has_commit(&self, sha: &str) -> bool {
        self.git.rev(OsStr::new(sha)).is_ok_and(|id| id == sha)
    }

    fn is_ancestor(&self, ancestor: &str, descendant: &str) -> Result<bool, String> {
        self.git.is_ancestor(ancestor, descendant)
    }

    /// The lines of the file `path` at the commit `rev`, or why they cannot be counted.
    fn line_count(&mut self, rev: &str, path: &str) -> Result<u64, String> {
        let key = (rev.to_owned(), path.to_owned());
        if let Some(known) = self.counts.get(&key) {
            return known.clone();
        }
        let counted = self.count(rev, path);
        self.counts.insert(key, counted.clone());
        counted
    }

    fn count(&mut self, rev: &str, path: &str) -> Result<u64, String> {
        let id = self.blob_id(rev, path)?;
        match self.stream()?.blob(&id, MAX_BLOB_BYTES)? {
            Object::Blob(data) => Ok(count_lines(&data)),
            Object::Oversize => Err(format!(
                "{path} is over {} MiB, so a citation in it cannot be checked.",
                MAX_BLOB_BYTES >> 20
            )),
        }
    }

    fn blob_id(&mut self, rev: &str, path: &str) -> Result<String, String> {
        if !self.trees.contains_key(rev) {
            let tree = self
                .git
                .inventory(Some(rev))
                .map(|files| {
                    files
                        .into_iter()
                        .map(|(p, id)| (p.as_bytes().to_vec(), id))
                        .collect()
                })
                .map_err(|err| format!("cannot list the files at {}: {err}", short(rev)));
            self.trees.insert(rev.to_owned(), tree);
        }
        match self.trees.get(rev) {
            Some(Ok(tree)) => tree
                .get(path.as_bytes())
                .cloned()
                .ok_or_else(|| format!("{path} is not a file at {}.", short(rev))),
            Some(Err(message)) => Err(message.clone()),
            None => Err(format!("cannot list the files at {}.", short(rev))),
        }
    }

    fn stream(&mut self) -> Result<&mut ObjectStream, String> {
        if self.stream.is_none() {
            self.stream = Some(self.git.object_stream()?);
        }
        self.stream
            .as_mut()
            .ok_or_else(|| "Git failed: no object stream".to_owned())
    }
}

/// A last line without a newline counts; an empty file has no lines.
fn count_lines(data: &[u8]) -> u64 {
    let newlines = data.iter().filter(|b| **b == b'\n').count() as u64;
    newlines + u64::from(data.last().is_some_and(|b| *b != b'\n'))
}

fn short(rev: &str) -> &str {
    rev.get(..7).unwrap_or(rev)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lines_count_a_last_line_without_a_newline() {
        assert_eq!(count_lines(b""), 0);
        assert_eq!(count_lines(b"\n"), 1);
        assert_eq!(count_lines(b"a"), 1);
        assert_eq!(count_lines(b"a\n"), 1);
        assert_eq!(count_lines(b"a\nb"), 2);
        assert_eq!(count_lines(b"a\n\nb\n"), 3);
    }

    #[test]
    fn paths_are_plain_relative_names() {
        for good in ["a.py", "src/a.py", "a/.github/x", "..a/b", ".gitignore"] {
            assert!(is_plain_path(good), "{good}");
        }
        for bad in [
            "", "/a", "a/", "a//b", ".", "..", "a/./b", "a/../b", ".git/x", "a/.GIT",
        ] {
            assert!(!is_plain_path(bad), "{bad}");
        }
    }

    #[test]
    fn gap_codes_are_the_ones_the_tool_and_the_script_print() {
        for good in [
            "kb_partial_history",
            "kb_unavailable",
            "kb_access_denied",
            "kb_endpoint_rejected",
        ] {
            assert!(is_gap_code(good), "{good}");
        }
        for bad in [
            "kb__",
            "kb_",
            "kb",
            "KB_x",
            "kb_x",
            "kb_a1",
            "kb_a\n",
            "x_kb_partial_history",
        ] {
            assert!(!is_gap_code(bad), "{bad}");
        }
    }

    #[test]
    fn shas_are_forty_lowercase_hex_digits() {
        assert!(is_full_sha(&"a1".repeat(20)));
        assert!(!is_full_sha(&"A1".repeat(20)));
        assert!(!is_full_sha(&"a".repeat(39)));
        assert!(!is_full_sha(&"a".repeat(64)));
    }
}
