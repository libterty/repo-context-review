//! Splitting a draft into lines and `<details>` sections.

use std::sync::LazyLock;

use regex::Regex;

use super::{group, rx};

static DETAILS: LazyLock<Regex> =
    LazyLock::new(|| rx(r"<details(\s+open)?\s*>|</details>|<summary>.*?</summary>|<summary>"));
pub(super) static INLINE_CODE: LazyLock<Regex> = LazyLock::new(|| rx(r"`+[^`]*?`+"));

/// One line of the body, and whether it is Markdown prose or part of a fenced block.
pub(super) struct Line {
    pub(super) text: String,
    /// Outside every fence, and not a fence delimiter.
    pub(super) prose: bool,
    /// The info string of the fence this line is in or delimits.
    pub(super) fence: Option<String>,
}

/// A `<details>` section: its summary text, its line range and its parent.
pub(super) struct Section {
    pub(super) summary: String,
    pub(super) open_attr: bool,
    pub(super) start: usize,
    pub(super) end: usize,
    pub(super) parent: Option<usize>,
}

pub(super) struct Draft {
    pub(super) lines: Vec<Line>,
    pub(super) sections: Vec<Section>,
}

impl Draft {
    pub(super) fn line(&self, index: usize) -> &str {
        self.lines.get(index).map_or("", |l| l.text.as_str())
    }

    pub(super) fn fence(&self, index: usize) -> Option<&str> {
        self.lines.get(index).and_then(|l| l.fence.as_deref())
    }

    /// The trimmed non-empty lines, with their indexes.
    pub(super) fn content(&self) -> impl Iterator<Item = (usize, &str)> {
        self.lines
            .iter()
            .enumerate()
            .map(|(i, l)| (i, l.text.trim()))
            .filter(|(_, t)| !t.is_empty())
    }

    pub(super) fn children(
        &self,
        parent: Option<usize>,
    ) -> impl Iterator<Item = (usize, &Section)> {
        self.sections
            .iter()
            .enumerate()
            .filter(move |(_, s)| s.parent == parent)
    }

    /// Prose lines outside every section: the headings and paragraphs of the body itself.
    pub(super) fn body_lines(&self) -> impl Iterator<Item = (usize, &str)> {
        self.lines
            .iter()
            .enumerate()
            .filter(|(i, l)| l.prose && !self.children(None).any(|(_, s)| s.contains(*i)))
            .map(|(i, l)| (i, l.text.trim()))
    }
}

impl Section {
    pub(super) fn contains(&self, line: usize) -> bool {
        (self.start..=self.end).contains(&line)
    }

    /// The trimmed non-empty lines between the section's own summary and its closing tag.
    pub(super) fn inner<'a>(&self, draft: &'a Draft) -> impl Iterator<Item = (usize, &'a str)> {
        let (start, end) = (self.start, self.end);
        draft.content().filter(move |(i, t)| {
            *i > start && *i < end && !(*i == start + 1 && t.starts_with("<summary>"))
        })
    }

    /// Whether the section has a Markdown list item of its own prose.
    pub(super) fn has_bullet(&self, draft: &Draft) -> bool {
        self.inner(draft)
            .any(|(i, t)| t.starts_with("- ") && draft.lines.get(i).is_some_and(|l| l.prose))
    }
}

/// The lines, and the index of a fence still open at the end, if any.
pub(super) fn split_lines(text: &str) -> (Vec<Line>, Option<usize>) {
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
pub(super) fn without_code(text: &str) -> String {
    INLINE_CODE.replace_all(text, "").into_owned()
}

pub(super) fn parse_sections(lines: &[Line], problems: &mut Vec<String>) -> Vec<Section> {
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
