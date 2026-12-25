//! `check-draft`: check a PR summary or code review body against the posted format in
//! `references/writing.md` before an agent posts it.
//!
//! It reads one body and returns one line per problem. It checks shape, not content: the
//! sections and their order, the labels, the pinned links, the reviewed commit, and the
//! markup GitHub renders. It reads only the input; nothing is written and nothing is fetched.

use std::io::Read;
use std::sync::LazyLock;

use regex::{Captures, Regex};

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

const CHANGE_TYPES: [&str; 8] = [
    "🐞 Bug fix",
    "✨ Enhancement",
    "♻️ Refactor",
    "🧪 Tests",
    "📝 Documentation",
    "⚙️ Configuration",
    "📦 Dependencies",
    "🔒 Security",
];
const REVIEW_TIMES: [&str; 4] = [
    "🕐 <10 Minutes",
    "🕐 10–20 Minutes",
    "🕐 20–40 Minutes",
    "🕐 40+ Minutes",
];
const SUMMARY_SECTIONS: [&str; 4] = [
    "Description",
    "Merge Risk",
    "High-Level Assessment",
    "Files changed",
];
const DIMENSIONS: [&str; 3] = ["Blast radius", "Behavioral complexity", "Potential damage"];
/// The tag badge each dimension carries after its level, in the order of `DIMENSIONS`.
const DIMENSION_TAGS: [&str; 3] = ["💥", "🧩", "🩹"];
const SEVERITIES: [&str; 3] = ["🔴 High", "🟡 Medium", "🟢 Low"];
const FIX_PROMPT_PARTS: [&str; 3] = ["Issue", "Focus lines", "Recommended fix"];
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
static DETAILS: LazyLock<Regex> =
    LazyLock::new(|| rx(r"<details(\s+open)?\s*>|</details>|<summary>.*?</summary>|<summary>"));
static INLINE_CODE: LazyLock<Regex> = LazyLock::new(|| rx(r"`+[^`]*?`+"));
static BLOB: LazyLock<Regex> =
    LazyLock::new(|| rx(r"https://github\.com/[^/\s]+/[^/\s]+/blob/([^/\s)]+)/"));
static P_LABEL: LazyLock<Regex> = LazyLock::new(|| rx(r"\bP[0-2]\b"));
static REPORT_KEY: LazyLock<Regex> =
    LazyLock::new(|| rx(&format!(r"\b({})\b", REPORT_KEYS.join("|"))));
static LINK_TARGET: LazyLock<Regex> = LazyLock::new(|| rx(r"\]\([^)\s]*\)|https?://\S+"));
static LEVEL: LazyLock<Regex> = LazyLock::new(|| rx(r"<code>(🟢 Low|🟡 Medium|🔴 High)</code>"));
static FILES_CHANGED: LazyLock<Regex> =
    LazyLock::new(|| rx(r"^Files changed \(\d+\) <code>\+\d+ / -\d+</code>$"));
static BADGES: LazyLock<Regex> =
    LazyLock::new(|| rx(r"^`🔴 High \((\d+)\)` `🟡 Medium \((\d+)\)` `🟢 Low \((\d+)\)`$"));
static FINDING: LazyLock<Regex> = LazyLock::new(|| rx(r"^(\d+)\. "));
static CATEGORY: LazyLock<Regex> = LazyLock::new(|| {
    rx(concat!(
        r"<code>(Correctness|Security|Reliability|Performance|Compatibility|Tests",
        r"|Maintainability|Requirements)</code>"
    ))
});
static SCORE: LazyLock<Regex> = LazyLock::new(|| rx(r"^\*\*Confidence Score: [1-5]/5\*\*"));
static REVIEWED: LazyLock<Regex> = LazyLock::new(|| {
    rx(concat!(
        r"^<sub>Reviewed commit \[([0-9a-f]{7})\]",
        r"\(https://github\.com/[^/\s)]+/[^/\s)]+/commit/([0-9a-f]+)\) .+</sub>$"
    ))
});
static ASSESSED: LazyLock<Regex> = LazyLock::new(|| {
    rx(concat!(
        r"^<sub>Assessed commit \[([0-9a-f]{7})\]",
        r"\(https://github\.com/[^/\s)]+/[^/\s)]+/commit/([0-9a-f]+)\)</sub>$"
    ))
});

/// Read FILE, or standard input when `path` is `None` or `-`, and check it. The error holds
/// one problem per line.
pub fn run(path: Option<&str>, kind: DraftKind, head: &str) -> Result<(), String> {
    let bytes = match path {
        None | Some("-") => read_limited(std::io::stdin().lock(), "standard input")?,
        Some(path) => {
            let file =
                std::fs::File::open(path).map_err(|err| format!("Cannot read {path}: {err}"))?;
            read_limited(file, path)?
        }
    };
    let text = String::from_utf8(bytes).map_err(|_| "The input is not valid UTF-8.".to_owned())?;
    let problems = check(&text, kind, head);
    if problems.is_empty() {
        Ok(())
    } else {
        Err(problems.join("\n"))
    }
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

/// Whether `text` is a full commit SHA in lower case: 40 hex digits, or 64 for SHA-256.
pub fn is_full_sha(text: &str) -> bool {
    matches!(text.len(), 40 | 64) && text.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

/// One line of the body, and whether it is Markdown prose or part of a fenced block.
struct Line {
    text: String,
    /// Outside every fence, and not a fence delimiter.
    prose: bool,
    /// The info string of the fence this line is in or delimits.
    fence: Option<String>,
}

/// A `<details>` section: its summary text, its line range and its parent.
struct Section {
    summary: String,
    open_attr: bool,
    start: usize,
    end: usize,
    parent: Option<usize>,
}

struct Draft {
    lines: Vec<Line>,
    sections: Vec<Section>,
}

impl Draft {
    fn line(&self, index: usize) -> &str {
        self.lines.get(index).map_or("", |l| l.text.as_str())
    }

    fn fence(&self, index: usize) -> Option<&str> {
        self.lines.get(index).and_then(|l| l.fence.as_deref())
    }

    /// The trimmed non-empty lines, with their indexes.
    fn content(&self) -> impl Iterator<Item = (usize, &str)> {
        self.lines
            .iter()
            .enumerate()
            .map(|(i, l)| (i, l.text.trim()))
            .filter(|(_, t)| !t.is_empty())
    }

    fn children(&self, parent: Option<usize>) -> impl Iterator<Item = (usize, &Section)> {
        self.sections
            .iter()
            .enumerate()
            .filter(move |(_, s)| s.parent == parent)
    }

    /// Prose lines outside every section: the headings and paragraphs of the body itself.
    fn body_lines(&self) -> impl Iterator<Item = (usize, &str)> {
        self.lines
            .iter()
            .enumerate()
            .filter(|(i, l)| l.prose && !self.children(None).any(|(_, s)| s.contains(*i)))
            .map(|(i, l)| (i, l.text.trim()))
    }
}

impl Section {
    fn contains(&self, line: usize) -> bool {
        (self.start..=self.end).contains(&line)
    }

    /// The trimmed non-empty lines between the section's own summary and its closing tag.
    fn inner<'a>(&self, draft: &'a Draft) -> impl Iterator<Item = (usize, &'a str)> {
        let (start, end) = (self.start, self.end);
        draft.content().filter(move |(i, t)| {
            *i > start && *i < end && !(*i == start + 1 && t.starts_with("<summary>"))
        })
    }

    /// Whether the section has a Markdown list item of its own prose.
    fn has_bullet(&self, draft: &Draft) -> bool {
        self.inner(draft)
            .any(|(i, t)| t.starts_with("- ") && draft.lines.get(i).is_some_and(|l| l.prose))
    }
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
    problems
}

/// The lines, and the index of a fence still open at the end, if any.
fn split_lines(text: &str) -> (Vec<Line>, Option<usize>) {
    let mut lines = Vec::new();
    // The fence character, its length and its info string while inside a fence.
    let mut open: Option<(char, usize, String)> = None;
    let mut opened_at = 0;
    for (index, raw) in text.lines().enumerate() {
        let trimmed = raw.trim_start_matches(' ');
        // Four spaces of indentation make indented code, not a fence.
        let fence_indent = raw.len() - trimmed.len() <= 3;
        let marker = trimmed
            .chars()
            .next()
            .filter(|c| fence_indent && (*c == '`' || *c == '~'));
        let run = marker.map_or(0, |m| trimmed.chars().take_while(|c| *c == m).count());
        let rest = trimmed.get(run..).unwrap_or("").trim();
        let (prose, fence) = match (&open, marker) {
            (None, Some(m)) if run >= 3 => {
                open = Some((m, run, rest.to_owned()));
                opened_at = index;
                (false, Some(rest.to_owned()))
            }
            (Some((m, n, info)), Some(c)) if c == *m && run >= *n && rest.is_empty() => {
                let fence = Some(info.clone());
                open = None;
                (false, fence)
            }
            (Some((_, _, info)), _) => (false, Some(info.clone())),
            (None, _) => (true, None),
        };
        lines.push(Line {
            text: raw.to_owned(),
            prose,
            fence,
        });
    }
    (lines, open.map(|_| opened_at))
}

/// Prose with inline code removed, so `List<Item>` in backticks is not read as markup.
fn without_code(text: &str) -> String {
    INLINE_CODE.replace_all(text, "").into_owned()
}

fn parse_sections(lines: &[Line], problems: &mut Vec<String>) -> Vec<Section> {
    let mut sections: Vec<Section> = Vec::new();
    let mut stack: Vec<usize> = Vec::new();
    for (index, line) in lines.iter().enumerate().filter(|(_, l)| l.prose) {
        let text = without_code(&line.text);
        for tag in DETAILS.captures_iter(&text) {
            let whole = group(&tag, 0);
            if whole.starts_with("<details") {
                sections.push(Section {
                    summary: String::new(),
                    open_attr: tag.get(1).is_some(),
                    start: index,
                    end: index,
                    parent: stack.last().copied(),
                });
                stack.push(sections.len() - 1);
            } else if whole == "</details>" {
                close_section(&mut sections, &mut stack, index, problems);
            } else if whole.ends_with("</summary>") {
                let open = stack.last().and_then(|open| sections.get_mut(*open));
                if let Some(section) = open.filter(|s| s.summary.is_empty()) {
                    section.summary = summary_text(&line.text);
                }
                check_after_summary(lines, index, problems);
            } else {
                problems.push(format!(
                    "line {}: put <summary>…</summary> on one line.",
                    index + 1
                ));
            }
        }
    }
    for open in stack {
        if let Some(section) = sections.get_mut(open) {
            problems.push(format!(
                "line {}: <details> is never closed.",
                section.start + 1
            ));
            section.end = lines.len().saturating_sub(1);
        }
    }
    sections
}

/// Ends the innermost open section at line `index`, or reports a `</details>` with none open.
fn close_section(
    sections: &mut [Section],
    stack: &mut Vec<usize>,
    index: usize,
    problems: &mut Vec<String>,
) {
    match stack.pop().and_then(|open| sections.get_mut(open)) {
        Some(section) => section.end = index,
        None => problems.push(format!("line {}: </details> without <details>.", index + 1)),
    }
}

/// The raw text between `<summary>` and `</summary>`, inline code included.
fn summary_text(line: &str) -> String {
    let start = line.find("<summary>").map_or(0, |i| i + "<summary>".len());
    let end = line.rfind("</summary>").unwrap_or(line.len()).max(start);
    line.get(start..end).unwrap_or("").trim().to_owned()
}

fn check_after_summary(lines: &[Line], index: usize, problems: &mut Vec<String>) {
    let next = lines.get(index + 1).map(|l| l.text.trim());
    if !matches!(next, None | Some("")) {
        problems.push(format!(
            "line {}: leave a blank line after </summary>, or GitHub shows the Markdown as text.",
            index + 1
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

fn check_summary(draft: &Draft, head: &str, problems: &mut Vec<String>) {
    check_heading(draft, "### PR summary", problems);
    check_purpose(draft, problems);
    check_labels(draft, problems);
    let top: Vec<(usize, &Section)> = draft.children(None).collect();
    let order: Vec<&str> = top.iter().map(|(_, s)| summary_name(&s.summary)).collect();
    let expected: Vec<&str> = SUMMARY_SECTIONS
        .into_iter()
        .filter(|name| *name != "High-Level Assessment" || order.contains(name))
        .collect();
    if order != expected {
        problems.push(format!(
            "The top-level sections are {order:?}; the PR summary needs {expected:?}, in that order."
        ));
    }
    for (index, section) in top {
        match summary_name(&section.summary) {
            "Merge Risk" => check_merge_risk(draft, index, section, head, problems),
            "Description" if !section.has_bullet(draft) => problems
                .push("Description needs at least one bullet on what the PR does.".to_owned()),
            "Files changed" => {
                if !FILES_CHANGED.is_match(&section.summary) {
                    problems.push(
                        "Write the Files changed summary as `Files changed (N) <code>+A / -D</code>`."
                            .to_owned(),
                    );
                }
                if section.inner(draft).next().is_none() {
                    problems.push("Files changed needs the changed files.".to_owned());
                }
            }
            _ => {}
        }
    }
}

/// One line under the heading that states the PR's purpose, before the labels.
fn check_purpose(draft: &Draft, problems: &mut Vec<String>) {
    let second = draft.content().nth(1).map_or("", |(_, t)| t);
    let is_labels = second.starts_with('`') && without_code(second).trim().is_empty();
    if second.is_empty() || is_labels || second.starts_with('<') || second.starts_with('#') {
        problems
            .push("Put one line that states the PR's purpose under `### PR summary`.".to_owned());
    }
}

/// The fixed section name a summary starts with, or the whole summary when it has none.
fn summary_name(summary: &str) -> &str {
    SUMMARY_SECTIONS
        .into_iter()
        .find(|name| summary.starts_with(name))
        .unwrap_or(summary)
}

fn check_labels(draft: &Draft, problems: &mut Vec<String>) {
    let first_section = draft
        .sections
        .first()
        .map_or(draft.lines.len(), |s| s.start);
    let labels: Vec<&str> = draft
        .content()
        .take_while(|(i, _)| *i < first_section)
        .filter(|(_, t)| t.starts_with('`') && without_code(t).trim().is_empty())
        .flat_map(|(_, t)| t.split('`').filter(|l| !l.trim().is_empty()))
        .collect();
    let types = labels.iter().filter(|l| CHANGE_TYPES.contains(l)).count();
    let times = labels.iter().filter(|l| REVIEW_TIMES.contains(l)).count();
    if !(1..=3).contains(&types) {
        problems.push(
            "Give one to three change-type labels, such as `✨ Enhancement`, under the title."
                .to_owned(),
        );
    }
    if times != 1 {
        problems.push(
            "Give one review-time label, such as `🕐 <10 Minutes`, under the title.".to_owned(),
        );
    }
    for label in labels
        .iter()
        .filter(|l| !CHANGE_TYPES.contains(l) && !REVIEW_TIMES.contains(l))
    {
        problems.push(format!(
            "`{label}` is not a change-type or review-time label."
        ));
    }
}

fn check_merge_risk(
    draft: &Draft,
    index: usize,
    risk: &Section,
    head: &str,
    problems: &mut Vec<String>,
) {
    if !LEVEL.is_match(&risk.summary) {
        problems
            .push("Merge Risk needs its overall level, such as <code>🟡 Medium</code>.".to_owned());
    }
    let parts: Vec<&Section> = draft.children(Some(index)).map(|(_, s)| s).collect();
    let names: Vec<&str> = parts
        .iter()
        .map(|s| {
            DIMENSIONS
                .into_iter()
                .find(|d| s.summary.starts_with(d))
                .unwrap_or(&s.summary)
        })
        .collect();
    if names != DIMENSIONS {
        problems.push(format!(
            "Merge Risk has {names:?}; it needs {DIMENSIONS:?}, in that order."
        ));
    }
    for part in parts.iter().filter(|s| !LEVEL.is_match(&s.summary)) {
        problems.push(format!(
            "`{}` needs a level: 🟢 Low, 🟡 Medium or 🔴 High.",
            part.summary
        ));
    }
    for (part, (name, tag)) in parts.iter().zip(DIMENSIONS.iter().zip(DIMENSION_TAGS)) {
        if !part.summary.contains(&format!("<code>{tag}")) {
            problems.push(format!(
                "`{name}` needs its tag after the level, such as <code>{tag} …</code>."
            ));
        }
        if !part.has_bullet(draft) {
            problems.push(format!("`{name}` needs bullets with its evidence."));
        }
    }
    let footer = risk.inner(draft).last().map_or("", |(_, t)| t);
    let assessed = commit_matches(&ASSESSED, footer, head);
    if !assessed {
        problems.push(format!(
            "End Merge Risk with `<sub>Assessed commit [{}](…/commit/{head})</sub>`.",
            short(head)
        ));
    }
}

fn short(head: &str) -> &str {
    head.get(..7).unwrap_or(head)
}

fn check_review(draft: &Draft, head: &str, problems: &mut Vec<String>) {
    check_heading(draft, "### Code review", problems);
    let badges = draft
        .content()
        .nth(1)
        .and_then(|(_, t)| BADGES.captures(t))
        .map(|c| [1, 2, 3].map(|i| group(&c, i).parse::<usize>().unwrap_or(usize::MAX)));
    match badges {
        Some(badges) => check_findings(draft, badges, problems),
        None => problems.push(
            "Put the severity counts under the heading: `🔴 High (n)` `🟡 Medium (n)` `🟢 Low (n)`."
                .to_owned(),
        ),
    }
    check_score(draft, problems);
    check_diagram(draft, problems);
    // A hidden `<!-- … -->` marker may follow the footer: GitHub does not render it.
    let last = draft
        .content()
        .filter(|(_, t)| !t.starts_with("<!--"))
        .last();
    let prose = last.is_some_and(|(i, _)| draft.lines.get(i).is_some_and(|l| l.prose));
    if !prose || !commit_matches(&REVIEWED, last.map_or("", |(_, t)| t), head) {
        problems.push(format!(
            "End with `<sub>Reviewed commit [{}](…/commit/{head}) …</sub>`.",
            short(head)
        ));
    }
}

fn check_findings(draft: &Draft, badges: [usize; 3], problems: &mut Vec<String>) {
    let counts = count_findings(draft, problems);
    for ((name, expected), got) in SEVERITIES.iter().zip(badges).zip(counts) {
        if expected != got {
            problems.push(format!(
                "The badge says {name} ({expected}), but the {name} group has {got} findings."
            ));
        }
    }
    for (index, heading) in draft.body_lines().filter(|(_, t)| t.starts_with("#### ")) {
        let name = heading.trim_start_matches("#### ");
        match SEVERITIES.iter().position(|s| *s == name) {
            Some(g) if counts.get(g) == Some(&0) => problems.push(format!(
                "line {}: leave out a severity group with no findings.",
                index + 1
            )),
            Some(_) => {}
            None => problems.push(format!(
                "line {}: `{heading}` is not a severity group.",
                index + 1
            )),
        }
    }
}

/// Count the numbered findings under each severity heading, and check each one.
fn count_findings(draft: &Draft, problems: &mut Vec<String>) -> [usize; 3] {
    let mut counts = [0; 3];
    let mut last_group = 0;
    let mut number = 0;
    for (index, section) in draft.children(None) {
        let Some(n) = FINDING.captures(&section.summary).map(|c| group(&c, 1)) else {
            continue;
        };
        let no = section.start + 1;
        number += 1;
        if n != number.to_string() {
            problems.push(format!(
                "line {no}: finding {n} should be numbered {number}."
            ));
        }
        match severity_above(draft, section.start) {
            Some(g) => {
                if let Some(count) = counts.get_mut(g) {
                    *count += 1;
                }
                if g < last_group {
                    problems.push(format!("line {no}: list High, then Medium, then Low."));
                }
                last_group = g;
            }
            None => problems.push(format!(
                "line {no}: finding {n} is outside a severity group."
            )),
        }
        check_finding(draft, index, section, problems);
    }
    counts
}

/// The severity heading above `line`, unless a `**…**` paragraph ends the groups first.
fn severity_above(draft: &Draft, line: usize) -> Option<usize> {
    draft
        .body_lines()
        .filter(|(i, t)| *i < line && (t.starts_with("#### ") || t.starts_with("**")))
        .last()
        .and_then(|(_, t)| t.strip_prefix("#### "))
        .and_then(|name| SEVERITIES.iter().position(|s| *s == name))
}

fn check_finding(draft: &Draft, index: usize, finding: &Section, problems: &mut Vec<String>) {
    let no = finding.start + 1;
    if !CATEGORY.is_match(&finding.summary) {
        problems.push(format!(
            "line {no}: give the finding one category, such as <code>Correctness</code>."
        ));
    }
    let prompt = draft
        .children(Some(index))
        .find(|(_, s)| s.summary == "Fix prompt");
    let Some((_, prompt)) = prompt else {
        problems.push(format!(
            "line {no}: the finding needs a collapsed Fix prompt section."
        ));
        return;
    };
    let block: Vec<&str> = (prompt.start..=prompt.end)
        .filter(|i| draft.fence(*i) == Some("text"))
        .map(|i| draft.line(i).trim())
        .filter(|t| !t.is_empty() && !t.starts_with("```") && !t.starts_with("~~~"))
        .collect();
    for part in FIX_PROMPT_PARTS {
        let Some(at) = block.iter().position(|t| *t == part) else {
            problems.push(format!(
                "line {no}: the Fix prompt's `text` block needs a `{part}` line."
            ));
            continue;
        };
        let body: Vec<&str> = block
            .iter()
            .skip(at + 1)
            .take_while(|t| !FIX_PROMPT_PARTS.contains(t))
            .copied()
            .collect();
        let empty =
            body.is_empty() || (part == "Focus lines" && !body.iter().any(|t| t.starts_with("- ")));
        if empty {
            problems.push(format!(
                "line {no}: the Fix prompt's `{part}` part is empty."
            ));
        }
    }
}

fn check_score(draft: &Draft, problems: &mut Vec<String>) {
    if draft.content().filter(|(_, t)| SCORE.is_match(t)).count() != 1 {
        problems.push("Give one `**Confidence Score: N/5**` line, N from 1 to 5.".to_owned());
    }
}

fn check_diagram(draft: &Draft, problems: &mut Vec<String>) {
    let diagram = draft.children(None).find(|(_, s)| s.summary == "Diagram");
    match diagram {
        Some((_, section)) => {
            if !section.open_attr {
                problems.push("Open the Diagram section by default: <details open>.".to_owned());
            }
            if !(section.start..=section.end).any(|i| draft.fence(i) == Some("mermaid")) {
                problems.push("The Diagram section needs a ```mermaid block.".to_owned());
            }
        }
        None if draft
            .body_lines()
            .any(|(_, t)| t.starts_with("No diagram:")) => {}
        None => problems.push(
            "Add the Diagram section with a ```mermaid block, or the one line `No diagram: …`."
                .to_owned(),
        ),
    }
}
