//! The checks for a PR summary: labels, purpose line, sections and Merge Risk.

use std::sync::LazyLock;

use regex::Regex;

use super::parse::{Draft, Section, without_code};
use super::{check_heading, commit_matches, rx, short};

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

static LEVEL: LazyLock<Regex> = LazyLock::new(|| rx(r"<code>(🟢 Low|🟡 Medium|🔴 High)</code>"));
static FILES_CHANGED: LazyLock<Regex> =
    LazyLock::new(|| rx(r"^Files changed \(\d+\) <code>\+\d+ / -\d+</code>$"));

static ASSESSED: LazyLock<Regex> = LazyLock::new(|| {
    rx(concat!(
        r"^<sub>Assessed commit \[([0-9a-f]{7})\]",
        r"\(https://github\.com/[^/\s)]+/[^/\s)]+/commit/([0-9a-f]+)\)</sub>$"
    ))
});

pub(super) fn check_summary(draft: &Draft, head: &str, problems: &mut Vec<String>) {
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
