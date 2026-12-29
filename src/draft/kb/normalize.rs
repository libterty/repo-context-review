//! What a reader sees, as plain text to compare: HTML character references decoded, tags
//! stripped, compatibility forms folded (NFKD, then NFC), combining marks, invisible format
//! characters and default-ignorable code points dropped, dashes made `-`, and Cyrillic or Greek
//! letters that look like Latin ones made Latin. Both the draft and the knowledge base text go
//! through the same steps, so a disguise on one side cannot hide a match.

use std::sync::LazyLock;

use regex::{Captures, Regex};
use unicode_normalization::UnicodeNormalization;
use unicode_normalization::char::is_combining_mark;

use super::super::rx;

static ENTITY: LazyLock<Regex> =
    LazyLock::new(|| rx(r"&(#[0-9]{1,7}|#[xX][0-9a-fA-F]{1,6}|[A-Za-z][A-Za-z0-9]{1,31});"));
/// An HTML tag or comment.
static TAG: LazyLock<Regex> = LazyLock::new(|| rx(r"<[A-Za-z/!][^<>]*>"));
/// A URL up to whitespace or angle brackets; trailing punctuation is trimmed afterwards.
/// Browsers also read `https:/host` and `https:\\host` as `https://host`.
static BARE_URL: LazyLock<Regex> = LazyLock::new(|| rx(r"(?i)https?:[/\\]+[^\s<>]+"));
static SCHEME: LazyLock<Regex> = LazyLock::new(|| rx(r"(?i)^(https?):[/\\]+"));
/// The target of a Markdown link, which may be followed by text with no space: a URL, a
/// protocol-relative `//host/...` or a `www.` name.
static LINK_URL: LazyLock<Regex> =
    LazyLock::new(|| rx(r"(?i)\]\(\s*<?((?:https?:[/\\]+|[/\\]{2})[^)\s>]+|www\.[^)\s>]+)"));
/// A link reference definition, `[label]: destination`.
static REFERENCE_DEFINITION: LazyLock<Regex> =
    LazyLock::new(|| rx(r"^ {0,3}\[[^\]]+\]:\s*<?([^\s>]+)"));
/// A Markdown backslash escape of ASCII punctuation.
static ESCAPE: LazyLock<Regex> = LazyLock::new(|| rx(r"\\([!-/:-@\[-`{-~])"));

/// A Markdown link destination as GitHub opens it: escaped punctuation unescaped.
fn unescape(destination: &str) -> String {
    ESCAPE.replace_all(destination, "$1").into_owned()
}

/// A `www.` name GitHub turns into a link, not inside a longer name or a URL.
static WWW: LazyLock<Regex> = LazyLock::new(|| rx(r"(?i)(?:^|[^A-Za-z0-9.@/_-])(www\.[^\s<>]+)"));
/// A protocol-relative link, `//host/...`, after a space, a bracket, a quote or `=`.
static PROTOCOL_RELATIVE: LazyLock<Regex> =
    LazyLock::new(|| rx(r#"(?:^|[\s(\[<"'=])(//[^\s<>/][^\s<>]*)"#));

/// Named character references decoded here. Others stay as written; GitHub renders them, but
/// they cannot spell an ASCII letter or digit.
const NAMED: [(&str, char); 56] = [
    ("amp", '&'),
    ("lt", '<'),
    ("gt", '>'),
    ("quot", '"'),
    ("apos", '\''),
    ("nbsp", ' '),
    ("ensp", ' '),
    ("emsp", ' '),
    ("thinsp", ' '),
    ("shy", '\u{AD}'),
    ("zwnj", '\u{200C}'),
    ("zwj", '\u{200D}'),
    ("lrm", '\u{200E}'),
    ("rlm", '\u{200F}'),
    ("colon", ':'),
    ("sol", '/'),
    ("bsol", '\\'),
    ("period", '.'),
    ("comma", ','),
    ("hyphen", '-'),
    ("dash", '-'),
    ("ndash", '\u{2013}'),
    ("mdash", '\u{2014}'),
    ("minus", '\u{2212}'),
    ("lpar", '('),
    ("rpar", ')'),
    ("lsqb", '['),
    ("rsqb", ']'),
    ("lbrack", '['),
    ("rbrack", ']'),
    ("lcub", '{'),
    ("rcub", '}'),
    ("num", '#'),
    ("excl", '!'),
    ("quest", '?'),
    ("semi", ';'),
    ("equals", '='),
    ("plus", '+'),
    ("percnt", '%'),
    ("commat", '@'),
    ("lowbar", '_'),
    ("grave", '`'),
    ("tilde", '~'),
    ("ast", '*'),
    ("verbar", '|'),
    ("vert", '|'),
    ("Hat", '^'),
    ("dollar", '$'),
    ("NewLine", ' '),
    ("Tab", ' '),
    ("hellip", '\u{2026}'),
    ("lsquo", '\u{2018}'),
    ("rsquo", '\u{2019}'),
    ("ldquo", '\u{201C}'),
    ("rdquo", '\u{201D}'),
    ("middot", '\u{B7}'),
];

/// Cyrillic and Greek letters that look like Latin ones.
const CONFUSABLES: [(char, char); 61] = [
    ('а', 'a'),
    ('в', 'b'),
    ('е', 'e'),
    ('ё', 'e'),
    ('һ', 'h'),
    ('і', 'i'),
    ('ї', 'i'),
    ('ј', 'j'),
    ('к', 'k'),
    ('ӏ', 'l'),
    ('м', 'm'),
    ('н', 'h'),
    ('о', 'o'),
    ('р', 'p'),
    ('ԛ', 'q'),
    ('ѕ', 's'),
    ('т', 't'),
    ('с', 'c'),
    ('у', 'y'),
    ('х', 'x'),
    ('ԁ', 'd'),
    ('ԝ', 'w'),
    ('ɡ', 'g'),
    ('А', 'A'),
    ('В', 'B'),
    ('Е', 'E'),
    ('Н', 'H'),
    ('І', 'I'),
    ('Ј', 'J'),
    ('К', 'K'),
    ('М', 'M'),
    ('О', 'O'),
    ('Р', 'P'),
    ('Ѕ', 'S'),
    ('Т', 'T'),
    ('С', 'C'),
    ('У', 'Y'),
    ('Х', 'X'),
    ('α', 'a'),
    ('ε', 'e'),
    ('ι', 'i'),
    ('κ', 'k'),
    ('ν', 'v'),
    ('ο', 'o'),
    ('ρ', 'p'),
    ('τ', 't'),
    ('υ', 'u'),
    ('χ', 'x'),
    ('Α', 'A'),
    ('Β', 'B'),
    ('Ε', 'E'),
    ('Ζ', 'Z'),
    ('Η', 'H'),
    ('Ι', 'I'),
    ('Κ', 'K'),
    ('Μ', 'M'),
    ('Ν', 'N'),
    ('Ο', 'O'),
    ('Ρ', 'P'),
    ('Τ', 'T'),
    ('Χ', 'X'),
];

/// Characters in Unicode's `Cf` (format) category, and the other default-ignorable code points:
/// they show nothing, so they can split a word without a reader noticing.
pub(super) fn is_invisible(c: char) -> bool {
    matches!(c,
        '\u{AD}'
        | '\u{34F}'
        | '\u{600}'..='\u{605}'
        | '\u{61C}'
        | '\u{6DD}'
        | '\u{70F}'
        | '\u{890}'..='\u{891}'
        | '\u{8E2}'
        | '\u{115F}'..='\u{1160}'
        | '\u{17B4}'..='\u{17B5}'
        | '\u{180B}'..='\u{180F}'
        | '\u{200B}'..='\u{200F}'
        | '\u{202A}'..='\u{202E}'
        | '\u{2060}'..='\u{206F}'
        | '\u{3164}'
        | '\u{FE00}'..='\u{FE0F}'
        | '\u{FEFF}'
        | '\u{FFA0}'
        | '\u{FFF0}'..='\u{FFFB}'
        | '\u{110BD}'
        | '\u{110CD}'
        | '\u{13430}'..='\u{1343F}'
        | '\u{1BCA0}'..='\u{1BCA3}'
        | '\u{1D173}'..='\u{1D17A}'
        | '\u{E0000}'..='\u{E0FFF}')
}

fn is_dash(c: char) -> bool {
    matches!(
        c,
        '\u{58A}'
            | '\u{5BE}'
            | '\u{1806}'
            | '\u{2010}'..='\u{2015}'
            | '\u{2212}'
            | '\u{2E17}'
            | '\u{2E1A}'
            | '\u{2E3A}'..='\u{2E3B}'
            | '\u{2E40}'
            | '\u{301C}'
            | '\u{30A0}'
            | '\u{FE58}'
            | '\u{FE63}'
            | '\u{FF0D}'
    )
}

fn plain(c: char) -> char {
    if is_dash(c) {
        return '-';
    }
    CONFUSABLES
        .iter()
        .find(|(from, _)| *from == c)
        .map_or(c, |(_, to)| *to)
}

/// `text` with numeric and the named character references above decoded.
pub(super) fn decode_entities(text: &str) -> String {
    ENTITY
        .replace_all(text, |c: &Captures<'_>| {
            let name = c.get(1).map_or("", |m| m.as_str());
            let numeric = name
                .strip_prefix("#x")
                .or_else(|| name.strip_prefix("#X"))
                .map(|hex| u32::from_str_radix(hex, 16))
                .or_else(|| name.strip_prefix('#').map(str::parse::<u32>));
            match numeric {
                Some(code) => code
                    .ok()
                    .and_then(char::from_u32)
                    .unwrap_or('\u{FFFD}')
                    .to_string(),
                None => NAMED.iter().find(|(n, _)| *n == name).map_or_else(
                    || c.get(0).map_or("", |m| m.as_str()).to_owned(),
                    |(_, ch)| ch.to_string(),
                ),
            }
        })
        .into_owned()
}

/// `text` without HTML tags, as a reader sees it: `<b>`, `<code>` and `<sub>` sit inside a
/// word and leave nothing; any other tag breaks the line or the block and leaves a space.
pub(super) fn strip_layout_tags(text: &str) -> String {
    TAG.replace_all(text, |c: &Captures<'_>| {
        let tag = c.get(0).map_or("", |m| m.as_str()).to_ascii_lowercase();
        let name = tag.trim_start_matches(['<', '/']);
        let inline = ["b>", "code>", "sub>"].iter().any(|n| name.starts_with(n));
        if inline { "" } else { " " }
    })
    .into_owned()
}

/// `text` without HTML tags and comments, each replaced by `with`.
pub(super) fn strip_tags(text: &str, with: &str) -> String {
    TAG.replace_all(text, with).into_owned()
}

/// The folded text: character references decoded when `markdown` (Markdown prose decodes them,
/// code shows them as written), compatibility forms folded, marks and invisible characters
/// dropped, dashes and lookalike letters made plain.
pub(super) fn fold(text: &str, markdown: bool) -> String {
    let decoded;
    let text = if markdown {
        decoded = decode_entities(text);
        decoded.as_str()
    } else {
        text
    };
    text.nfkd()
        .filter(|c| !is_combining_mark(*c) && !is_invisible(*c))
        .nfc()
        .map(plain)
        .collect()
}

/// Every link target in a line, as written, with `https:` or `https://` put in front of a
/// protocol-relative or `www.` one: bare URLs, autolinks, `href` values, `www.` names,
/// `//host/...` and Markdown link targets, also when text follows the closing parenthesis.
pub(super) fn link_targets(line: &str) -> Vec<String> {
    let with_scheme = |target: &str| {
        let www = target
            .get(..4)
            .is_some_and(|w| w.eq_ignore_ascii_case("www."));
        let target = if target.starts_with("//") || target.starts_with("\\\\") {
            format!("https:{target}")
        } else if www {
            format!("https://{target}")
        } else {
            target.to_owned()
        };
        SCHEME
            .replace(&target.replace('\\', "/"), "$1://")
            .into_owned()
    };
    let group = |c: Captures<'_>| c.get(1).map(|m| m.as_str().to_owned());
    // A bare URL is also read unescaped: it may be a reference destination GitHub unescapes,
    // in a quote, a list item or on the line after its label.
    let mut out: Vec<String> = BARE_URL
        .find_iter(line)
        .flat_map(|m| [m.as_str().to_owned(), unescape(m.as_str())])
        .collect();
    // Markdown reads `\.` in a link destination as `.`; only a backslash left after that is
    // the browser's `/`. Bare URLs and autolinks have no Markdown escapes.
    let destinations = LINK_URL
        .captures_iter(line)
        .chain(REFERENCE_DEFINITION.captures_iter(line));
    out.extend(destinations.filter_map(group).map(|d| unescape(&d)));
    out.extend(WWW.captures_iter(line).filter_map(group));
    out.extend(PROTOCOL_RELATIVE.captures_iter(line).filter_map(group));
    out.iter().map(|t| with_scheme(t)).collect()
}

/// The host of a link target, percent-decoded, with the ideographic and fullwidth full stops
/// made `.`. `None` when it is not an `http` or `https` URL.
pub(super) fn host(url: &str) -> Option<String> {
    let (scheme, rest) = url.split_once("://")?;
    if !scheme.eq_ignore_ascii_case("http") && !scheme.eq_ignore_ascii_case("https") {
        return None;
    }
    let cut = rest.find(['/', '?', '#', '\\']).unwrap_or(rest.len());
    let authority = rest.get(..cut).unwrap_or("");
    let host_port = authority.rsplit('@').next().unwrap_or("");
    let host = match host_port.strip_prefix('[') {
        Some(v6) => v6.split(']').next().unwrap_or(""),
        None => host_port.split(':').next().unwrap_or(""),
    };
    let dots = |c: char| match c {
        '\u{3002}' | '\u{FF0E}' | '\u{FF61}' => '.',
        other => other,
    };
    Some(percent_decode(host).chars().map(dots).collect())
}

/// A host this tool cannot compare without IDNA: non-ASCII, or with an `xn--` label.
pub(super) fn is_foreign_host(host: &str) -> bool {
    !host.is_ascii()
        || host.split('.').any(|label| {
            label
                .get(..4)
                .is_some_and(|p| p.eq_ignore_ascii_case("xn--"))
        })
}

/// Bytes of `%XX` decoded; anything else kept.
fn percent_decode(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while let Some(&b) = bytes.get(index) {
        let hex = bytes
            .get(index + 1..index + 3)
            .and_then(|h| std::str::from_utf8(h).ok())
            .and_then(|h| u8::from_str_radix(h, 16).ok());
        match (b, hex) {
            (b'%', Some(value)) => {
                out.push(value);
                index += 3;
            }
            _ => {
                out.push(b);
                index += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// `https://host/path` to compare two links by what they open. `http` counts as `https`; the
/// user info, port, query, fragment and a trailing dot of the host are dropped; percent-encoded
/// bytes are decoded; empty, `.` and `..` path segments are resolved; and the path is compared
/// in lower case, which can only match more. Trailing punctuation that ends a sentence, a
/// Markdown link or a quoted attribute is trimmed first.
pub(super) fn normal_url(url: &str) -> Option<String> {
    let url = url.trim_end_matches([
        '.', ',', ';', ':', '!', '?', ')', ']', '}', '>', '\'', '"', '`', '*', '_',
    ]);
    let host = host(url)?.trim_end_matches('.').to_lowercase();
    let rest = url.split_once("://").map_or("", |(_, rest)| rest);
    let cut = rest.find(['/', '?', '#', '\\']).unwrap_or(rest.len());
    let remainder = rest.get(cut..).unwrap_or("");
    let path = remainder
        .split(['?', '#'])
        .next()
        .unwrap_or("")
        .replace('\\', "/");
    let path = percent_decode(&path).to_lowercase();
    let mut segments: Vec<&str> = Vec::new();
    for segment in path.split('/') {
        match segment {
            "" | "." => {}
            ".." => {
                segments.pop();
            }
            other => segments.push(other),
        }
    }
    Some(format!("https://{host}/{}", segments.join("/")))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn urls_compare_by_what_they_open() {
        let want = Some("https://h.example/a/b".to_owned());
        for url in [
            "https://h.example/a/b",
            "HTTPS://H.Example/a/b/",
            "http://h.example:80/a/b",
            "https://u:p@h.example.:443/a//b?x=1#y",
            "https://h.example/a/%62",
            "https://h.example/A/./c/../B).",
        ] {
            assert_eq!(normal_url(url), want, "{url}");
        }
        assert_eq!(normal_url("ftp://h.example/a"), None);
        assert_eq!(
            normal_url("https://[::1]:8443/x"),
            Some("https://::1/x".to_owned())
        );
    }

    #[test]
    fn folding_shows_the_plain_text() {
        assert_eq!(fold("re\u{AD}fu\u{200B}nds", false), "refunds");
        assert_eq!(fold("\u{FF52}\u{FF45}f", false), "ref");
        assert_eq!(fold("abov\u{435} ev\u{2011}1", false), "above ev-1");
        assert_eq!(fold("ca\u{301}fe\u{301}", false), "cafe");
        assert_eq!(fold("&#114;e&amp;f&bogus;", true), "re&f&bogus;");
        assert_eq!(fold("&#114;", false), "&#114;");
        assert_eq!(fold("한국어", false), "한국어");
    }

    #[test]
    fn link_targets_include_www_and_protocol_relative_ones() {
        assert_eq!(
            link_targets("see www.a.invalid/x, [p](//b.invalid/y)z and (//c.invalid/w)"),
            [
                "https://b.invalid/y",
                "https://www.a.invalid/x,",
                "https://b.invalid/y)z",
                "https://c.invalid/w)",
            ]
        );
        let www = host("https://www.ex%61mple.invalid/p");
        assert_eq!(www.as_deref(), Some("www.example.invalid"));
        let dots = host("https://a\u{3002}b\u{FF61}c/p");
        assert_eq!(dots.as_deref(), Some("a.b.c"));
        assert!(is_foreign_host("xn--bcher-kva.example"));
        assert!(is_foreign_host("b\u{FC}cher.example"));
        assert!(!is_foreign_host("books.example"));
    }
}
