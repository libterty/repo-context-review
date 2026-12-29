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
static NUMERIC_ENTITY: LazyLock<Regex> =
    LazyLock::new(|| rx(r"&#(?:[0-9]{1,7}|[xX][0-9a-fA-F]{1,6});"));
/// An HTML tag or comment.
static TAG: LazyLock<Regex> = LazyLock::new(|| rx(r"<[A-Za-z/!][^<>]*>"));
/// A URL up to whitespace or angle brackets; trailing punctuation is trimmed afterwards.
static BARE_URL: LazyLock<Regex> = LazyLock::new(|| rx(r"(?i)https?://[^\s<>]+"));
/// The target of a Markdown link, which may be followed by text with no space.
static LINK_URL: LazyLock<Regex> = LazyLock::new(|| rx(r"(?i)\]\(\s*<?(https?://[^)\s>]+)"));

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

/// Whether prose (inline code already removed) hides text from a reader: a numeric character
/// reference, or an invisible character other than the joiner and variation selector inside an
/// emoji sequence.
pub(super) fn hides_text(prose: &str) -> bool {
    if NUMERIC_ENTITY.is_match(prose) {
        return true;
    }
    let decoded = decode_entities(prose);
    let mut before: Option<char> = None;
    for c in decoded.chars() {
        let in_emoji = matches!(c, '\u{200D}' | '\u{FE0F}')
            && before.is_some_and(|b| !b.is_ascii() && !b.is_alphanumeric());
        if is_invisible(c) && !in_emoji {
            return true;
        }
        before = Some(c);
    }
    false
}

/// Every URL in a folded line, normalized: bare URLs, autolinks, `href` values and Markdown link
/// targets, also when text follows the closing parenthesis.
pub(super) fn urls(line: &str) -> Vec<String> {
    let bare = BARE_URL.find_iter(line).map(|m| m.as_str());
    let linked = LINK_URL
        .captures_iter(line)
        .filter_map(|c| c.get(1).map(|m| m.as_str()));
    bare.chain(linked).filter_map(normal_url).collect()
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
    let (scheme, rest) = url.split_once("://")?;
    if !scheme.eq_ignore_ascii_case("http") && !scheme.eq_ignore_ascii_case("https") {
        return None;
    }
    let cut = rest.find(['/', '?', '#', '\\']).unwrap_or(rest.len());
    let (authority, remainder) = rest.split_at(cut);
    let host_port = authority.rsplit('@').next().unwrap_or("");
    let host = match host_port.strip_prefix('[') {
        Some(v6) => v6.split(']').next().unwrap_or(""),
        None => host_port.split(':').next().unwrap_or(""),
    };
    let host = host.trim_end_matches('.').to_lowercase();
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
    fn hidden_text_is_seen() {
        assert!(hides_text("a\u{200B}b"));
        assert!(hides_text("a &#x41; b"));
        assert!(hides_text("a&shy;b"));
        assert!(!hides_text("a &amp; b"));
        assert!(!hides_text("\u{1F9D1}\u{200D}\u{1F4BB} \u{2728}\u{FE0F}"));
        assert!(hides_text("a\u{200D}b"));
    }
}
