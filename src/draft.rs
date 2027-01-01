//! `check-draft`: check a PR summary or code review body against the posted format in
//! `references/writing.md` before an agent posts it.
//!
//! It reads one body and returns one line per problem. It checks shape, not content: the
//! sections and their order, the labels, the pinned links, the reviewed commit, and the
//! markup GitHub renders. Then it warns about backticked names and paths that the reviewed
//! commit of the repository in the current directory does not contain; a warning never fails
//! the check. Nothing is written, and Git runs with `GIT_NO_LAZY_FETCH` (Git 2.45.0+ and the
//! maintenance releases 2.39.4, 2.40.2, 2.41.1, 2.42.2, 2.43.4 and 2.44.1 honor it) and no
//! transport allowed, so no Git fetches.
//!
//! This file holds the entry point and the checks both kinds share: markup, collapsed
//! sections and requester lines. `parse` splits the body into lines and `<details>`
//! sections, `summary` checks a PR summary, `review` checks a code review and `names` looks
//! the backticked names up at the reviewed commit. With `--kb`, `kb` fails a draft that
//! repeats or points at what the knowledge base returned.

use std::cell::LazyCell;
use std::io::Read;
use std::path::Path;
use std::sync::LazyLock;

use regex::{Captures, Regex};

use crate::git::Git;

mod kb;
mod names;
mod parse;
mod review;
mod summary;

use parse::{Draft, parse_sections, split_lines, without_code};
use review::check_review;
use summary::check_summary;

/// GitHub's limit for a comment or review body, in characters.
pub const MAX_CHARS: usize = 65_536;
/// A character is at most 4 bytes in UTF-8.
const MAX_BYTES: usize = MAX_CHARS * 4;
const TOO_LONG: &str = "The draft is longer than GitHub's 65,536-character limit.";

#[derive(Clone, Copy, Debug, PartialEq, Eq, clap::ValueEnum)]
pub enum DraftKind {
    /// The PR summary comment.
    Summary,
    /// The body of the code review.
    Review,
}

const ALLOWED_TAGS: [&str; 10] = [
    "details", "summary", "code", "b", "sub", "br", "pre", "a", "dl", "dd",
];
/// Report keys: a line that names one was written for the requester, not the author.
const REPORT_KEYS: [&str; 14] = [
    "call_candidates_hop_1",
    "call_candidates_hop_2",
    "prior_commits_for_changed_paths",
    "prior_reverts_for_changed_paths",
    "security_review",
    "project_context",
    "profile_rules",
    "omitted_hits",
    "omitted_terms",
    "before_scan",
    "after_scan",
    "other_file_hits",
    "tests_or_docs",
    "hunks_old_new",
];

#[allow(clippy::expect_used)] // Every pattern is a literal below; the tests exercise each.
fn rx(pattern: &str) -> Regex {
    Regex::new(pattern).expect("literal pattern")
}

static TAG: LazyLock<Regex> = LazyLock::new(|| rx(r"<(/?)([A-Za-z][A-Za-z0-9-]*)[\s/>]"));

static BLOB: LazyLock<Regex> =
    LazyLock::new(|| rx(r"https://github\.com/[^/\s]+/[^/\s]+/blob/([^/\s)]+)/"));
static P_LABEL: LazyLock<Regex> = LazyLock::new(|| rx(r"\bP[0-2]\b"));
static REPORT_KEY: LazyLock<Regex> =
    LazyLock::new(|| rx(&format!(r"\b({})\b", REPORT_KEYS.join("|"))));
static LINK_TARGET: LazyLock<Regex> = LazyLock::new(|| rx(r"\]\([^)\s]*\)|https?://\S+"));

/// What `run` found: the layout problems, which fail the check, and the warnings about
/// backticked names the reviewed commit does not contain, which never do.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Checked {
    pub problems: Vec<String>,
    pub warnings: Vec<String>,
}

/// Read FILE, or standard input when `path` is `None` or `-`, and check it. A name the commit
/// `head` lacks is looked up at `base` too, when given. With `kb`, the saved output of
/// `repo-context-review-kb` (standard input when `-`), the draft must not repeat or point at
/// what it returned. The error is input that could not be read, or a `kb` file that is not
/// that output.
pub fn run(
    path: Option<&str>,
    kind: DraftKind,
    head: &str,
    base: Option<&str>,
    kb: Option<&Path>,
) -> Result<Checked, String> {
    let kb = kb.map(kb::load).transpose()?;
    let bytes = match path {
        None | Some("-") => read_limited(std::io::stdin().lock(), "standard input")?,
        Some(path) => {
            let file =
                std::fs::File::open(path).map_err(|err| format!("Cannot read {path}: {err}"))?;
            read_limited(file, path)?
        }
    };
    let text = String::from_utf8(bytes).map_err(|_| "The input is not valid UTF-8.".to_owned())?;
    let mut problems = check(&text, kind, head);
    // The repository is read as the knowledge base path does: real objects, none of the
    // caller's Git environment, so neither can make copied text look public or decide which
    // names count as found. It is found only when a check needs it, and then once.
    let git = LazyCell::new(|| {
        Git::isolated_toplevel()
            .ok()
            .map(|top| Git::at(top).isolated())
    });
    if let Some(kb) = &kb {
        problems.extend(kb::problems(&text, kb, head, base, git.as_ref()));
    }
    Ok(Checked {
        problems,
        warnings: names::warnings(&text, head, base, || git.as_ref()),
    })
}

fn read_limited(reader: impl Read, name: &str) -> Result<Vec<u8>, String> {
    let mut bytes = Vec::new();
    reader
        .take(MAX_BYTES as u64 + 1)
        .read_to_end(&mut bytes)
        .map_err(|err| format!("Cannot read {name}: {err}"))?;
    if bytes.len() > MAX_BYTES {
        return Err(TOO_LONG.to_owned());
    }
    Ok(bytes)
}

pub use kb::Kb;

/// Reads the saved output of `repo-context-review-kb` (standard input when `-`), as
/// `check-draft --kb` does.
pub fn load_kb(path: &Path) -> Result<Kb, String> {
    kb::load(path)
}

/// The problems of every text of `fields` that repeats text the knowledge base returned, with
/// the index of the text, checked with the same detection as `check-draft --kb`. All texts and
/// outputs `kbs` are checked in one pass with one budget of repository searches, as one draft
/// is. Text found in the repository `git` reads, at `head` or `base`, passes.
pub fn copied_kb_text(
    fields: &[&str],
    kbs: &[&Kb],
    head: &str,
    base: Option<&str>,
    git: &Git,
) -> Vec<(usize, String)> {
    kb::copied_in_fields(fields, kbs, head, base, git)
}

/// The markup, character and link problems of `text`, the ones `check-draft` finds in a body
/// before it looks at the knowledge base. A line reads `line N: <what>`.
pub fn plain_text_problems(text: &str) -> Vec<String> {
    kb::plain_text_problems(text)
}

/// Whether `text` shows nothing: empty, or only whitespace and invisible format characters
/// such as a zero-width space.
pub fn is_blank(text: &str) -> bool {
    kb::is_blank(text)
}

/// Whether `text` is a full commit SHA in lower case: 40 hex digits, or 64 for SHA-256.
pub fn is_full_sha(text: &str) -> bool {
    matches!(text.len(), 40 | 64) && text.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

fn group(captures: &Captures<'_>, index: usize) -> String {
    captures.get(index).map_or("", |m| m.as_str()).to_owned()
}

/// Every problem with `text` as a draft of `kind` for the reviewed commit `head`.
pub fn check(text: &str, kind: DraftKind, head: &str) -> Vec<String> {
    let text = text
        .strip_prefix('\u{feff}')
        .unwrap_or(text)
        .replace("\r\n", "\n");
    if text.trim().is_empty() {
        return vec!["The draft is empty.".to_owned()];
    }
    let mut problems = Vec::new();
    if text.chars().count() > MAX_CHARS {
        problems.push(TOO_LONG.to_owned());
    }
    let (lines, unclosed) = split_lines(&text);
    if let Some(start) = unclosed {
        problems.push(format!(
            "line {}: the code block is never closed.",
            start + 1
        ));
    }
    let sections = parse_sections(&lines, &mut problems);
    let draft = Draft { lines, sections };
    check_collapsed(&draft, &mut problems);
    check_markup(&draft, &mut problems);
    check_requester_lines(&draft, &mut problems);
    match kind {
        DraftKind::Summary => check_summary(&draft, head, &mut problems),
        DraftKind::Review => check_review(&draft, head, &mut problems),
    }
    check_marker(&draft, kind, head, &mut problems);
    problems
}

/// The hidden line that ends a posted body, so the next run finds the entry on the PR again.
fn marker(kind: DraftKind, head: &str) -> String {
    let name = match kind {
        DraftKind::Summary => "summary",
        DraftKind::Review => "review",
    };
    format!("<!-- repo-context-review {name} sha={head} -->")
}

/// The last non-blank line must be the marker for this kind and the reviewed commit.
fn check_marker(draft: &Draft, kind: DraftKind, head: &str, problems: &mut Vec<String>) {
    let expected = marker(kind, head);
    let last = draft.content().last();
    let prose = last.is_some_and(|(i, _)| draft.lines.get(i).is_some_and(|l| l.prose));
    if !prose || last.map(|(_, t)| t) != Some(expected.as_str()) {
        problems.push(format!(
            "End the body with the marker line `{expected}`, so the next run finds this entry."
        ));
    }
}

/// Only the Diagram section of a code review opens by default.
fn check_collapsed(draft: &Draft, problems: &mut Vec<String>) {
    for section in draft.sections.iter().filter(|s| s.open_attr) {
        if !(section.parent.is_none() && section.summary == "Diagram") {
            problems.push(format!(
                "line {}: keep `{}` collapsed: <details>, not <details open>.",
                section.start + 1,
                section.summary
            ));
        }
    }
}

fn check_markup(draft: &Draft, problems: &mut Vec<String>) {
    for (index, line) in draft.lines.iter().enumerate() {
        let no = index + 1;
        let written = line.prose || line.fence.as_deref() == Some("mermaid");
        let text = if line.prose {
            without_code(&line.text)
        } else {
            line.text.clone()
        };
        if written && text.contains('\u{2014}') {
            problems.push(format!(
                "line {no}: em dash; use a comma, colon or parentheses."
            ));
        }
        for pin in BLOB.captures_iter(&line.text) {
            let pinned = group(&pin, 1);
            if !is_full_sha(&pinned) {
                problems.push(format!(
                    "line {no}: the link pins `{pinned}`, not a full commit SHA."
                ));
            }
        }
        if line.prose {
            check_tags(draft, index, problems);
        }
    }
}

fn check_tags(draft: &Draft, index: usize, problems: &mut Vec<String>) {
    let no = index + 1;
    let text = without_code(draft.line(index));
    for tag in TAG.captures_iter(&text) {
        let name = group(&tag, 2).to_ascii_lowercase();
        if !ALLOWED_TAGS.contains(&name.as_str()) {
            problems.push(format!(
                "line {no}: <{name}> is not a tag GitHub keeps here."
            ));
        }
    }
    if text.trim() == "</details>" && index > 0 {
        let before = draft.line(index - 1).trim();
        if !before.is_empty() && !(before.starts_with('<') && before.ends_with('>')) {
            problems.push(format!("line {no}: leave a blank line before </details>."));
        }
    }
}

fn check_requester_lines(draft: &Draft, problems: &mut Vec<String>) {
    for (index, line) in draft.lines.iter().enumerate().filter(|(_, l)| l.prose) {
        let no = index + 1;
        let text = without_code(&line.text);
        let text = LINK_TARGET.replace_all(&text, "]");
        if let Some(label) = P_LABEL.find(&text) {
            problems.push(format!(
                "line {no}: {} is a report label; use High, Medium or Low.",
                label.as_str()
            ));
        }
        for key in REPORT_KEY.find_iter(&text) {
            problems.push(format!(
                "line {no}: {} is a report detail, not for the author.",
                key.as_str()
            ));
        }
        let start = line.text.trim_start();
        if start.starts_with("Coverage:") || start.starts_with("查核範圍") {
            problems.push(format!(
                "line {no}: Coverage belongs in the report, not on the PR."
            ));
        }
    }
}

fn check_heading(draft: &Draft, heading: &str, problems: &mut Vec<String>) {
    if draft.content().next().map(|(_, t)| t) != Some(heading) {
        problems.push(format!("The draft must start with `{heading}`."));
    }
}

/// `line` is the commit link `pattern` matches, for `head` and its 7-character short SHA.
fn commit_matches(pattern: &Regex, line: &str, head: &str) -> bool {
    pattern
        .captures(line.trim())
        .is_some_and(|c| group(&c, 2) == head && head.starts_with(&group(&c, 1)))
}

fn short(head: &str) -> &str {
    head.get(..7).unwrap_or(head)
}
