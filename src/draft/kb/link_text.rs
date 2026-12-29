//! Links that show a reader nothing, or that only a Markdown escape makes work. With `--kb` a
//! link must show its text and name its destination plainly: an empty or blank text, label or
//! destination is refused, and so is any backslash in a destination or reference definition,
//! which no correct link needs.

use std::ops::Range;
use std::sync::LazyLock;

use regex::Regex;

use super::super::parse::INLINE_CODE;
use super::super::rx;
use super::normalize::{is_invisible, strip_layout_tags};

/// An inline link or image: its text and everything between the parentheses.
static INLINE: LazyLock<Regex> = LazyLock::new(|| rx(r"!?\[([^\]]*)\]\(([^)]*)\)?"));
/// Any bracketed text: link text, a reference or shortcut label, a definition label.
static BRACKETS: LazyLock<Regex> = LazyLock::new(|| rx(r"\[((?:[^\]\\]|\\.)*)\]"));
/// A reference definition, also in a quote or list item: its label and destination.
static DEFINITION: LazyLock<Regex> = LazyLock::new(|| {
    rx(r"^ {0,3}(?:>\s*)*(?:[-*+]\s+|\d+[.)]\s+)?\[((?:[^\]\\]|\\.)*)\]:[ \t]*(\S*)")
});

/// Characters that show as nothing, or as a blank: spaces, invisible characters, the Braille
/// blank and the Hangul fillers.
pub(super) fn is_blank_looking(c: char) -> bool {
    c.is_whitespace()
        || is_invisible(c)
        || matches!(
            c,
            '\u{2800}' | '\u{3164}' | '\u{115F}' | '\u{1160}' | '\u{FFA0}'
        )
}

fn blank(text: &str) -> bool {
    strip_layout_tags(text).chars().all(is_blank_looking)
}

/// The destination of an inline link, without its title: the text in `<…>`, or up to the first
/// space.
fn destination(inside: &str) -> &str {
    let inside = inside.trim_start();
    // Only a title, no destination.
    if inside.starts_with(['"', '\'', '(']) {
        return "";
    }
    match inside.strip_prefix('<') {
        Some(rest) => rest.split('>').next().unwrap_or(""),
        None => inside.split(char::is_whitespace).next().unwrap_or(""),
    }
}

/// The byte ranges of the line's inline code spans: brackets there are code, not links.
fn code_spans(line: &str) -> Vec<Range<usize>> {
    INLINE_CODE.find_iter(line).map(|m| m.range()).collect()
}

/// What is wrong with the links of one prose line, if anything: `(empty, backslash)`.
fn faults(line: &str) -> (bool, bool) {
    let spans = code_spans(line);
    let in_code = |at: usize| spans.iter().any(|s| s.contains(&at));
    let (mut empty, mut backslash) = (false, false);
    for found in INLINE.captures_iter(line) {
        let Some(whole) = found.get(0).filter(|m| !in_code(m.start())) else {
            continue;
        };
        let text = found.get(1).map_or("", |m| m.as_str());
        let inside = found.get(2).map_or("", |m| m.as_str());
        let closed = whole.as_str().ends_with(')');
        empty |= blank(text) || (closed && blank(destination(inside)));
        backslash |= inside.contains('\\');
    }
    for found in BRACKETS.captures_iter(line) {
        let Some(whole) = found.get(0).filter(|m| !in_code(m.start())) else {
            continue;
        };
        let label = found.get(1).map_or("", |m| m.as_str());
        // A label with something written in it that shows nothing, or a blank text with a
        // reference label after it. A lone `[ ]` or `[]` is a task box or plain brackets.
        let shows_nothing = !label.trim().is_empty() && blank(label);
        let reference = label.trim().is_empty()
            && line
                .get(whole.end()..)
                .is_some_and(|rest| rest.starts_with('['));
        empty |= shows_nothing || reference;
    }
    if let Some(found) = DEFINITION
        .captures(line)
        .filter(|c| c.get(0).is_some_and(|m| !in_code(m.start())))
    {
        let label = found.get(1).map_or("", |m| m.as_str());
        let target = found.get(2).map_or("", |m| m.as_str());
        backslash |= label.contains('\\') || target.contains('\\');
        empty |= target == "<>";
    }
    (empty, backslash)
}

/// The link problems of one prose line.
pub(super) fn problems(no: usize, line: &str, problems: &mut Vec<String>) {
    let (empty, backslash) = faults(line);
    if empty {
        problems.push(format!(
            "line {no}: has a link or image with empty or invisible text or target; with --kb, every link shows its text."
        ));
    }
    if backslash {
        problems.push(format!(
            "line {no}: has a backslash in a link destination or reference; with --kb, write the link without escapes."
        ));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn links_are_read_outside_code() {
        assert_eq!(faults("Return `[][]byte` and `[](x)`."), (false, false));
        assert_eq!(faults("- [ ] task, - [x] done, list[0][1]"), (false, false));
        assert_eq!(faults("see [](x)"), (true, false));
        assert_eq!(faults("see [][r]"), (true, false));
        assert_eq!(faults("see [<b></b>] here"), (true, false));
        assert_eq!(faults("see [t](<>)"), (true, false));
        assert_eq!(faults("see [t]( \"title\")"), (true, false));
        assert_eq!(faults("[r]: <>"), (true, false));
        assert_eq!(faults("see [t](https://a\\.b/c)"), (false, true));
        assert_eq!(faults("> [r]: https://a\\.b/c"), (false, true));
        assert_eq!(faults("[a\\]b]: https://a.b/c"), (false, true));
        assert_eq!(faults("see [t](https://a.b/c \"title\")"), (false, false));
    }
}
