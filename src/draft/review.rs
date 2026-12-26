//! The checks for a code review: badges, findings, Fix prompts, score and diagram.

use std::sync::LazyLock;

use regex::{Captures, Regex};

use super::parse::{Draft, Section};
use super::{check_heading, commit_matches, group, rx, short};

const SEVERITIES: [&str; 3] = ["🔴 High", "🟡 Medium", "🟢 Low"];
const FIX_PROMPT_PARTS: [&str; 3] = ["Issue", "Focus lines", "Recommended fix"];

static BADGES: LazyLock<Regex> =
    LazyLock::new(|| rx(r"^`🔴 High \((\d+)\)` `🟡 Medium \((\d+)\)` `🟢 Low \((\d+)\)`$"));
static FINDING: LazyLock<Regex> = LazyLock::new(|| rx(r"^(\d+)\. "));
static CATEGORY: LazyLock<Regex> = LazyLock::new(|| {
    rx(concat!(
        r"<code>(Correctness|Security|Reliability|Performance|Compatibility|Tests",
        r"|Maintainability|Requirements)</code>"
    ))
});
/// The score, `(5/5 once CI passes)` when CI still running is the only cap, and the reason.
static SCORE: LazyLock<Regex> =
    LazyLock::new(|| rx(r"^\*\*Confidence Score: ([1-5])/5( \(5/5 once CI passes\))?\*\*(.*)$"));
const CI_PENDING: &str = "(5/5 once CI passes)";
static REVIEWED: LazyLock<Regex> = LazyLock::new(|| {
    rx(concat!(
        r"^<sub>Reviewed commit \[([0-9a-f]{7})\]",
        r"\(https://github\.com/[^/\s)]+/[^/\s)]+/commit/([0-9a-f]+)\) .+</sub>$"
    ))
});

pub(super) fn check_review(draft: &Draft, head: &str, problems: &mut Vec<String>) {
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
    check_score(draft, badges == Some([0; 3]), problems);
    check_diagram(draft, problems);
    // The footer is the last line before the hidden marker, which `check_marker` checks.
    let mut lines: Vec<(usize, &str)> = draft.content().collect();
    if lines.last().is_some_and(|(_, t)| t.starts_with("<!--")) {
        lines.pop();
    }
    let last = lines.last().copied();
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

/// One score line. A review with no findings that scores below 5 says on that line what capped
/// it, and only a 4/5 with no findings may add `(5/5 once CI passes)`.
fn check_score(draft: &Draft, no_findings: bool, problems: &mut Vec<String>) {
    let scores: Vec<Captures<'_>> = draft
        .content()
        .filter_map(|(_, t)| SCORE.captures(t))
        .collect();
    let [score] = scores.as_slice() else {
        problems.push("Give one `**Confidence Score: N/5**` line, N from 1 to 5.".to_owned());
        return;
    };
    let value = group(score, 1);
    let ci_pending = score.get(2).is_some();
    let reason = group(score, 3);
    if ci_pending && !(no_findings && value == "4") {
        problems.push(format!(
            "`{CI_PENDING}` goes only on a 4/5 review with no findings."
        ));
    }
    if no_findings
        && value != "5"
        && reason
            .trim()
            .trim_start_matches([':', '：'])
            .trim()
            .is_empty()
    {
        problems.push(format!(
            "A review with no findings that scores {value}/5 names the gap or merge check that \
             capped it on the score line: `**Confidence Score: {value}/5**: <reason>`."
        ));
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
