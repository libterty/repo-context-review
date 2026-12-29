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
/// A reference definition, also indented or in nested quotes and list items: its label and
/// destination.
static DEFINITION: LazyLock<Regex> = LazyLock::new(|| {
    rx(r"^[ \t]*(?:(?:>|[-*+]|\d+[.)])[ \t]*)*\[((?:[^\]\\]|\\.)*)\]:[ \t]*(\S*)")
});
/// Where an inline destination starts, whatever the link text holds: `](`.
static DESTINATION: LazyLock<Regex> = LazyLock::new(|| rx(r"\]\(([^)]*)(\)?)"));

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

/// Inline links and images with nothing to show: blank text, or a closed destination that is
/// blank. A destination that starts in a code span is code, not a destination.
fn inline_empty(line: &str, in_code: &dyn Fn(usize) -> bool) -> bool {
    INLINE.captures_iter(line).any(|found| {
        let Some(whole) = found.get(0).filter(|m| !in_code(m.start())) else {
            return false;
        };
        let text = found.get(1).map_or("", |m| m.as_str());
        let inside = found.get(2);
        if inside.is_some_and(|m| in_code(m.start())) {
            return blank(text);
        }
        let closed = whole.as_str().ends_with(')');
        blank(text) || (closed && blank(destination(inside.map_or("", |m| m.as_str()))))
    })
}

/// A backslash in an inline destination: after any `](` outside code, also after link text
/// with brackets or code in it. Only the destination counts, as a title may hold a path such
/// as `C:\docs`; an unclosed one is cut at a `)` an escape may have hidden, so all of it counts.
fn destination_backslash(line: &str, in_code: &dyn Fn(usize) -> bool) -> bool {
    DESTINATION.captures_iter(line).any(|found| {
        let outside = found.get(0).is_some_and(|w| !in_code(w.start()));
        let Some(inside) = found.get(1).filter(|m| outside && !in_code(m.start())) else {
            return false;
        };
        let closed = found.get(2).is_some_and(|m| !m.as_str().is_empty());
        if closed {
            destination(inside.as_str()).contains('\\')
        } else {
            inside.as_str().contains('\\')
        }
    })
}

/// Brackets whose label has something written in it that shows nothing, or blank text with a
/// reference label after it. A lone `[ ]` or `[]` is a task box or plain brackets.
fn bracket_empty(line: &str, in_code: &dyn Fn(usize) -> bool) -> bool {
    BRACKETS.captures_iter(line).any(|found| {
        let Some(whole) = found.get(0).filter(|m| !in_code(m.start())) else {
            return false;
        };
        let label = found.get(1).map_or("", |m| m.as_str());
        let shows_nothing = !label.trim().is_empty() && blank(label);
        let next = line.get(whole.end()..);
        shows_nothing || (label.trim().is_empty() && next.is_some_and(|r| r.starts_with('[')))
    })
}

/// A reference definition's faults: `(empty, backslash)`. `[^1]: …` is a footnote, not a link.
fn definition_faults(line: &str, in_code: &dyn Fn(usize) -> bool) -> (bool, bool) {
    let Some(found) = DEFINITION
        .captures(line)
        .filter(|c| c.get(0).is_some_and(|m| !in_code(m.start())))
    else {
        return (false, false);
    };
    let label = found.get(1).map_or("", |m| m.as_str());
    let target = found.get(2).map_or("", |m| m.as_str());
    if label.starts_with('^') {
        return (false, false);
    }
    (
        target == "<>",
        label.contains('\\') || target.contains('\\'),
    )
}

/// What is wrong with the links of one prose line, if anything: `(empty, backslash)`.
fn faults(line: &str) -> (bool, bool) {
    let spans = code_spans(line);
    let in_code = |at: usize| spans.iter().any(|s| s.contains(&at));
    let (definition_empty, definition_backslash) = definition_faults(line, &in_code);
    let empty = inline_empty(line, &in_code) || bracket_empty(line, &in_code) || definition_empty;
    let backslash = destination_backslash(line, &in_code) || definition_backslash;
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
