//! With `--kb` a draft must be plain Markdown text, so nothing in it can show a reader one
//! thing and hold another. Rather than decode every way to hide text, these checks refuse the
//! means: HTML beyond the hidden marker and a few bare layout tags, character references beyond
//! five, links with nothing to see, bidirectional controls, invisible characters outside the
//! sequences that need them, and words that mix Latin with another script.

use std::sync::LazyLock;

use regex::Regex;

use super::super::parse::{Line, without_code};
use super::super::rx;
use unicode_normalization::char::is_combining_mark;

use super::normalize::is_invisible;

/// The hidden marker the drafts end with: `<!-- repo-context-review summary sha=<head> -->`.
static MARKER: LazyLock<Regex> = LazyLock::new(|| {
    rx(r"^<!-- repo-context-review (?:summary|review) sha=[0-9a-f]{40}(?:[0-9a-f]{24})? -->$")
});
/// Where HTML starts: `<` before a letter, `/`, `!` or `?`.
static HTML_START: LazyLock<Regex> = LazyLock::new(|| rx(r"<[A-Za-z/!?]"));
/// A tag the posted layout uses, without attributes, or `<details open>`.
static LAYOUT_TAG: LazyLock<Regex> =
    LazyLock::new(|| rx(r"^<(?:/?(?:details|summary|code|b|sub|pre|dl|dd)|details open|br ?/?)>"));
/// An autolink, which is a link, not HTML.
static AUTOLINK: LazyLock<Regex> = LazyLock::new(|| rx(r"^<(?i:https?|mailto):[^\s<>]*>"));
/// A character reference: named, decimal or hexadecimal, with or without `;`.
static REFERENCE: LazyLock<Regex> =
    LazyLock::new(|| rx(r"&(?:#[0-9]+|#[xX][0-9A-Fa-f]+|[A-Za-z][A-Za-z0-9]*);"));
/// The start of a numeric reference, with or without `;`.
static NUMERIC: LazyLock<Regex> = LazyLock::new(|| rx(r"&#(?:[0-9]|[xX][0-9A-Fa-f])"));
/// The names a browser also reads without `;` (HTML's legacy references), which GitHub does not
/// render that way, but a reader's other tools may.
static LEGACY_NO_SEMICOLON: LazyLock<Regex> = LazyLock::new(|| {
    rx(
        r"&(?:amp|lt|gt|quot|nbsp|shy|copy|reg|deg|not|para|sect|micro|middot|times|divide|laquo|raquo|iexcl|iquest|cent|pound|yen|curren|brvbar|uml|ordf|ordm|macr|plusmn|sup[123]|acute|cedil|frac(?:14|12|34)|[A-Za-z](?:acute|grave|circ|tilde|uml|ring|cedil|slash)|AElig|aelig|ETH|eth|THORN|thorn|szlig)(?:[^A-Za-z0-9;]|$)",
    )
});
const ALLOWED_REFERENCES: [&str; 5] = ["&amp;", "&lt;", "&gt;", "&quot;", "&#39;"];
/// Bidirectional controls: they reorder what a reader sees.
fn is_bidi(c: char) -> bool {
    matches!(c, '\u{61C}' | '\u{200E}' | '\u{200F}' | '\u{202A}'..='\u{202E}' | '\u{2066}'..='\u{2069}')
}

/// A character an emoji presentation selector may follow.
fn is_emoji(c: char) -> bool {
    matches!(c,
        '\u{A9}' | '\u{AE}' | '\u{203C}' | '\u{2049}'
        | '\u{2100}'..='\u{2BFF}'
        | '\u{3030}' | '\u{303D}' | '\u{3297}' | '\u{3299}'
        | '\u{1F000}'..='\u{1FAFF}')
}

fn is_han(c: char) -> bool {
    matches!(c,
        '\u{3400}'..='\u{4DBF}' | '\u{4E00}'..='\u{9FFF}' | '\u{F900}'..='\u{FAFF}'
        | '\u{20000}'..='\u{3FFFF}')
}

/// The block of a script that joins letters with ZWJ or ZWNJ: Arabic, Syriac and the Indic
/// scripts. `None` for any other character.
fn joining_script(c: char) -> Option<u32> {
    let code = u32::from(c);
    match code {
        0x0600..=0x06FF | 0x0750..=0x077F | 0x08A0..=0x08FF | 0xFB50..=0xFDFF | 0xFE70..=0xFEFF => {
            Some(0x0600)
        }
        0x0700..=0x074F => Some(0x0700),
        0x0900..=0x0DFF => Some(code & !0x7F),
        _ => None,
    }
}

/// The neighbours of a character: the one right before, the one right after, and the last
/// character before it that is not a variation selector (the base an emoji sequence starts
/// from). The scanner keeps `base` as it goes, so a run of selectors costs nothing extra.
#[derive(Clone, Copy, Default)]
struct Around {
    before: Option<char>,
    after: Option<char>,
    base: Option<char>,
}

/// Whether the invisible character `c` is part of a sequence that needs it.
fn allowed_invisible(c: char, around: Around) -> bool {
    let Around {
        before,
        after,
        base,
    } = around;
    match c {
        '\u{200D}' if base.is_some_and(is_emoji) && after.is_some_and(is_emoji) => true,
        '\u{200C}' | '\u{200D}' => {
            let script = before.and_then(joining_script);
            script.is_some() && script == after.and_then(joining_script)
        }
        '\u{FE0E}' | '\u{FE0F}' => {
            before.is_some_and(|b| is_emoji(b) || matches!(b, '0'..='9' | '#' | '*'))
        }
        '\u{E0100}'..='\u{E01EF}' => before.is_some_and(is_han),
        _ => false,
    }
}

/// The flag tag sequence `U+1F3F4`, tag letters, `U+E007F` starting at `index`: its length.
fn flag_sequence(chars: &[char], index: usize) -> Option<usize> {
    if chars.get(index) != Some(&'\u{1F3F4}') {
        return None;
    }
    let tags = chars
        .get(index + 1..)?
        .iter()
        .take_while(|c| matches!(c, '\u{E0020}'..='\u{E007E}'))
        .count();
    (tags > 0 && chars.get(index + 1 + tags) == Some(&'\u{E007F}')).then_some(tags + 2)
}

/// Problems with the characters of one line: bidirectional controls, and invisible characters
/// outside an emoji, keycap, flag, joining or ideographic variation sequence.
fn characters(no: usize, text: &str, problems: &mut Vec<String>) {
    let chars: Vec<char> = text.chars().collect();
    let (mut bidi, mut invisible) = (false, false);
    let mut base: Option<char> = None;
    let mut index = 0;
    while let Some(&c) = chars.get(index) {
        if let Some(len) = flag_sequence(&chars, index) {
            index += len;
            base = chars.get(index - 1).copied();
            continue;
        }
        let around = Around {
            before: index.checked_sub(1).and_then(|i| chars.get(i)).copied(),
            after: chars.get(index + 1).copied(),
            base,
        };
        if is_bidi(c) {
            bidi = true;
        } else if is_invisible(c) && !allowed_invisible(c, around) {
            invisible = true;
        }
        if !matches!(c, '\u{FE0E}' | '\u{FE0F}') {
            base = Some(c);
        }
        index += 1;
    }
    if bidi {
        problems.push(format!(
            "line {no}: has a bidirectional control character; remove it."
        ));
    }
    if invisible {
        problems.push(format!(
            "line {no}: has an invisible character outside an emoji, keycap, flag or joining sequence; remove it."
        ));
    }
}

/// HTML in prose other than the hidden marker line, the bare layout tags and autolinks.
fn html(no: usize, line: &str, prose: &str, problems: &mut Vec<String>) {
    if MARKER.is_match(line.trim()) {
        return;
    }
    let stray = HTML_START.find_iter(prose).any(|start| {
        let rest = prose.get(start.start()..).unwrap_or("");
        !LAYOUT_TAG.is_match(rest) && !AUTOLINK.is_match(rest)
    });
    if stray {
        problems.push(format!(
            "line {no}: has HTML other than the hidden marker or a bare <details>, <summary>, <code>, <b>, <sub>, <br>, <pre>, <dl> or <dd> tag; with --kb, write plain Markdown."
        ));
    }
}

/// Character references in prose other than the five that write Markdown's own characters.
fn references(no: usize, prose: &str, problems: &mut Vec<String>) {
    let named = REFERENCE
        .find_iter(prose)
        .any(|r| !ALLOWED_REFERENCES.contains(&r.as_str()));
    let numeric = NUMERIC.find_iter(prose).any(|r| {
        !prose
            .get(r.start()..)
            .is_some_and(|rest| rest.starts_with("&#39;"))
    });
    if named || numeric || LEGACY_NO_SEMICOLON.is_match(prose) {
        problems.push(format!(
            "line {no}: has an HTML character reference other than &amp;, &lt;, &gt;, &quot; or &#39;; with --kb, write the character itself."
        ));
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Letter {
    Latin,
    Other,
}

/// Latin letters, and `None` for characters that are not letters of a spaced word. Letters
/// that only look Latin (small capitals, IPA, dotless ı, fullwidth and mathematical letters)
/// count as another script, and so do unit symbols outside a unit (see `unit_word`).
fn letter(c: char) -> Option<Letter> {
    if !c.is_alphabetic() || super::copied::is_unspaced(c) {
        return None;
    }
    let latin = matches!(c,
        'A'..='Z' | 'a'..='z' | '\u{AA}' | '\u{BA}'
        | '\u{C0}'..='\u{D6}' | '\u{D8}'..='\u{F6}' | '\u{F8}'..='\u{130}' | '\u{132}'..='\u{24F}'
        | '\u{1E00}'..='\u{1EFF}' | '\u{2C60}'..='\u{2C7F}' | '\u{A720}'..='\u{A7FF}'
        | '\u{AB30}'..='\u{AB6F}');
    Some(if latin { Letter::Latin } else { Letter::Other })
}

/// Unit symbols outside the Latin script: micro, ohm and angstrom.
fn is_unit_symbol(c: char) -> bool {
    matches!(
        c,
        '\u{B5}' | '\u{3BC}' | '\u{3A9}' | '\u{2126}' | '\u{212B}'
    )
}

/// A unit: an optional ASCII prefix letter, one unit symbol and at most one ASCII letter after
/// it, as in `µs`, `9µs` or `10kΩ`. The copy check reads `µ` as `u`, so a unit cannot hide a
/// copied word.
fn unit_word(word: &[char]) -> bool {
    let Some(at) = word.iter().position(|c| is_unit_symbol(*c)) else {
        return false;
    };
    let (before, after) = word.split_at(at);
    let after = after.get(1..).unwrap_or(&[]);
    before.len() <= 1
        && after.len() <= 1
        && before.iter().chain(after).all(char::is_ascii_alphabetic)
}

/// Whether one word (a run of letters) mixes Latin with another script.
fn mixes(word: &[char]) -> bool {
    if unit_word(word) {
        return false;
    }
    let kinds: Vec<Letter> = word.iter().filter_map(|c| letter(*c)).collect();
    kinds.contains(&Letter::Latin) && kinds.contains(&Letter::Other)
}

/// A word, a run of letters, that has Latin letters and letters of another script.
fn mixed_script(no: usize, text: &str, problems: &mut Vec<String>) {
    let mut word: Vec<char> = Vec::new();
    let mut mixed = false;
    for c in text.chars().chain(std::iter::once(' ')) {
        if letter(c).is_some() {
            word.push(c);
        } else if !word.is_empty() {
            mixed |= mixes(&word);
            word.clear();
        }
    }
    if mixed {
        problems.push(format!(
            "line {no}: mixes Latin with letters of another script in one word; with --kb, write each word in one script."
        ));
    }
}

/// A space a reader may not see as one: any space separator other than the ordinary space and
/// the no-break space, and the Braille blank.
fn is_odd_space(c: char) -> bool {
    (c.is_whitespace()
        && !matches!(
            c,
            ' ' | '\u{A0}' | '\t' | '\n' | '\r' | '\u{2028}' | '\u{2029}'
        ))
        || c == '\u{2800}'
}

/// Han, Hiragana, Katakana and Hangul.
fn is_cjk(c: char) -> bool {
    is_han(c)
        || matches!(c, '\u{3040}'..='\u{30FF}' | '\u{1100}'..='\u{11FF}' | '\u{3130}'..='\u{318F}' | '\u{AC00}'..='\u{D7AF}')
}

/// What a space run is made of: spaces, marks and invisible characters.
fn in_space_run(c: char) -> bool {
    c.is_whitespace() || c == '\u{2800}' || is_combining_mark(c) || is_invisible(c)
}

/// A run of spaces with an odd one in it between two letters, or a line or paragraph separator
/// or lone carriage return, anywhere: a reader sees one word, or no break at all, where the text has two.
fn narrow_spaces(no: usize, text: &str, problems: &mut Vec<String>) {
    let chars: Vec<char> = text.chars().collect();
    let mut inside_word = false;
    let mut index = 0;
    while index < chars.len() {
        let Some(&c) = chars.get(index) else {
            break;
        };
        if !is_odd_space(c) {
            index += 1;
            continue;
        }
        let start = chars.get(..index).map_or(0, |b| {
            b.iter()
                .rposition(|c| !in_space_run(*c))
                .map_or(0, |i| i + 1)
        });
        let end = chars
            .get(index..)
            .and_then(|a| a.iter().position(|c| !in_space_run(*c)))
            .map_or(chars.len(), |i| index + i);
        let before = start.checked_sub(1).and_then(|i| chars.get(i));
        let after = chars.get(end);
        let letters =
            before.is_some_and(|c| c.is_alphabetic()) && after.is_some_and(|c| c.is_alphabetic());
        // An ideographic space is how CJK text spaces words; only next to CJK does it pass.
        let ideographic = chars.get(start..end).is_some_and(|run| {
            run.iter()
                .filter(|c| is_odd_space(**c))
                .all(|c| *c == '\u{3000}')
        });
        // At least one side CJK or full-width: `これは　API`, `ＡＰＩ　設定`.
        let wide = |c: &char| is_cjk(*c) || ('\u{FF00}'..='\u{FFEF}').contains(c);
        let cjk = before.is_some_and(wide) || after.is_some_and(wide);
        inside_word |= letters && !(ideographic && cjk);
        index = end.max(index + 1);
    }
    // A line or paragraph separator, or a carriage return without its line feed, breaks the line
    // for some readers and not for others, in prose and in code.
    let separator = chars
        .iter()
        .any(|c| matches!(c, '\u{2028}' | '\u{2029}' | '\r'));
    if inside_word || separator {
        problems.push(format!(
            "line {no}: has a narrow space between letters or a line or paragraph separator; use a normal space or line break."
        ));
    }
}

/// Every plain-text problem of the draft's lines. HTML and character references are read in
/// prose outside inline code, since code shows them as written; links in prose lines; characters and
/// mixed-script words are read everywhere.
pub(super) fn problems(lines: &[Line]) -> Vec<String> {
    let mut problems = Vec::new();
    for (index, line) in lines.iter().enumerate() {
        let no = index + 1;
        characters(no, &line.text, &mut problems);
        narrow_spaces(no, &line.text, &mut problems);
        if line.prose {
            let prose = without_code(&line.text);
            html(no, &line.text, &prose, &mut problems);
            references(no, &prose, &mut problems);
            // Link text is read with its inline code, which shows as text.
            super::link_text::problems(no, &line.text, &mut problems);
        }
        mixed_script(no, &line.text, &mut problems);
    }
    problems
}

#[cfg(test)]
mod tests {
    use super::*;

    fn found(text: &str) -> Vec<String> {
        let line = Line {
            text: text.to_owned(),
            prose: true,
            fence: None,
        };
        problems(&[line])
    }

    #[test]
    fn plain_text_passes() {
        for text in [
            "Return the amount from `payable_cents()` in currency units, not `List<Item>`.",
            "<details>",
            "<summary>Files changed (1) <code>+4 / -2</code></summary>",
            "<details open>",
            "a<br>b<br/>c<br />",
            "<!-- repo-context-review summary sha=3f1c9a7e5b2d4f6081a3c5e7b9d1f3a5c7e9b1d3 -->",
            "R&D, Q&A, AT&T, &amp; &lt; &gt; &quot; &#39; and a < b",
            "See <https://example.invalid/a> and [docs](https://example.invalid/b).",
            "Emoji ❤\u{FE0F} 1\u{FE0F}\u{20E3} #\u{FE0F}\u{20E3} ↩\u{FE0E} \u{1F9D1}\u{200D}\u{1F4BB}",
            "Flag \u{1F3F4}\u{E0067}\u{E0062}\u{E0065}\u{E006E}\u{E0067}\u{E007F} done",
            "Persian \u{0645}\u{06CC}\u{200C}\u{062E}\u{0648}\u{0627}\u{0647}\u{0645}",
            "IVS \u{845B}\u{E0100}",
            "說明：用 API 呼叫，Русский текст, Ελληνικά, naïve café São Paulo Straße",
        ] {
            assert_eq!(found(text), Vec::<String>::new(), "{text:?}");
        }
    }

    #[test]
    fn hiding_places_fail() {
        for (text, needle) in [
            ("abo<!--\n", "HTML"),
            ("abo<span>ve", "HTML"),
            ("<b title=\"x\">x</b>", "HTML"),
            ("<a href=\"https://x\">p</a>", "HTML"),
            ("<!-- repo-context-review summary sha=abc -->", "HTML"),
            ("abo&ZeroWidthSpace;ve", "character reference"),
            ("abo&#118;e", "character reference"),
            ("abo&#118e", "character reference"),
            ("&copy 2026", "character reference"),
            ("abo[](#)ve", "empty or invisible"),
            ("![](x)", "empty or invisible"),
            ("[x]()", "empty or invisible"),
            ("[\u{200B} ](https://x)", "empty or invisible"),
            ("\u{202E}evoba", "bidirectional"),
            ("abo\u{200B}ve", "invisible character"),
            ("abo\u{2060}ve", "invisible character"),
            ("a\u{200D}b", "invisible character"),
            ("x\u{FE0F}", "invisible character"),
            ("\u{E0067}\u{E007F}", "invisible character"),
            ("ab\u{0585}ve", "mixes Latin"),
            ("F\u{0131}nance", "mixes Latin"),
            ("\u{1D00}bove", "mixes Latin"),
            ("\u{13AA}bove", "mixes Latin"),
            ("PA\u{04AE}-1234", "mixes Latin"),
            ("\u{FF52}efunds", "mixes Latin"),
        ] {
            let got = found(text);
            assert!(got.iter().any(|p| p.contains(needle)), "{text:?}: {got:?}");
        }
    }

    #[test]
    fn the_scanner_keeps_the_emoji_base_through_selectors() {
        // A joiner after a selector still sees the emoji before it.
        assert_eq!(
            found("\u{2764}\u{FE0F}\u{200D}\u{1F525}"),
            Vec::<String>::new()
        );
        // A long run of selectors is one problem, read in one pass: each selector looks at its
        // neighbours and the base kept by the scanner, never back along the run.
        let run = format!("\u{2764}{}", "\u{FE0F}".repeat(60_000));
        let got = found(&run);
        assert_eq!(got.len(), 1, "{got:?}");
        assert!(got[0].contains("invisible character"));
    }

    #[test]
    fn units_count_as_latin_only_after_a_number() {
        for text in [
            "12\u{B5}s",
            "9\u{3BC}s",
            "10k\u{3A9}",
            "10M\u{2126}",
            "5\u{212B}",
            "n\u{BA} 4",
        ] {
            assert_eq!(found(text), Vec::<String>::new(), "{text:?}");
        }
        for text in [
            "\u{3BC}nits",
            "10abc\u{3A9}",
            "ch\u{430}nge",
            "F\u{131}nance",
        ] {
            assert_eq!(found(text).len(), 1, "{text:?}");
        }
    }

    #[test]
    fn bidi_controls_fail_in_code_too() {
        let line = Line {
            text: "\u{202E}evoba".to_owned(),
            prose: false,
            fence: Some(String::new()),
        };
        assert_eq!(problems(&[line]).len(), 1);
    }
}
