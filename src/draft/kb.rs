//! `check-draft --kb FILE`: a draft must not repeat or point at what the knowledge base
//! returned. FILE is the saved output of `repo-context-review-kb`. Anything else fails closed:
//! a draft checked against a file that is not that output would pass for the wrong reason.

use std::collections::HashMap;
use std::io::Read;
use std::path::Path;
use std::sync::LazyLock;

use regex::Regex;
use serde_json::Value;

use super::names::{Lookup, MAX_LOOKUPS};
use super::parse::{INLINE_CODE, Line, split_lines, without_code};
use super::{LINK_TARGET, rx};
use crate::git::Git;
use crate::kb::check::{MAX_BODY, is_gap_code};

/// What the drafts are checked against: every item of every result, in order. Empty when the
/// knowledge base is off.
#[derive(Debug, Default)]
pub(super) struct Kb {
    enabled: bool,
    items: Vec<KbItem>,
}

/// The parts of one item the checks read. Everything here is data from the knowledge base and
/// is never echoed in a problem line, apart from the start of the evidence ID.
#[derive(Debug)]
struct KbItem {
    evidence_id: String,
    locator: String,
    /// The item is `outward` and came back for the outward request.
    outward: bool,
    kind: String,
    native_id: String,
    revision: String,
    excerpt: Option<String>,
}

fn invalid(why: &str) -> String {
    format!("The --kb file is not the output of repo-context-review-kb: {why}.")
}

/// Reads and checks FILE, or standard input when `path` is `-`.
pub(super) fn load(path: &Path) -> Result<Kb, String> {
    let bytes = if path.as_os_str() == "-" {
        read_limited(std::io::stdin().lock())
    } else {
        std::fs::File::open(path)
            .map_err(|err| invalid(&format!("cannot read it ({err})")))
            .and_then(read_limited)
    }?;
    let value: Value = serde_json::from_slice(&bytes).map_err(|_| invalid("it is not JSON"))?;
    parse(&value)
}

fn read_limited(reader: impl Read) -> Result<Vec<u8>, String> {
    let mut bytes = Vec::new();
    reader
        .take(MAX_BODY as u64 + 1)
        .read_to_end(&mut bytes)
        .map_err(|err| invalid(&format!("cannot read it ({err})")))?;
    if bytes.len() > MAX_BODY {
        return Err(invalid("it is larger than 4 MiB"));
    }
    Ok(bytes)
}

fn parse(value: &Value) -> Result<Kb, String> {
    let object = value
        .as_object()
        .ok_or_else(|| invalid("it is not a JSON object"))?;
    let enabled = object
        .get("enabled")
        .and_then(Value::as_bool)
        .ok_or_else(|| invalid("it has no `enabled` true or false"))?;
    if !enabled {
        return Ok(Kb::default());
    }
    if !object.get("gaps").is_some_and(Value::is_array) {
        return Err(invalid("`gaps` is not a list"));
    }
    let results = object
        .get("results")
        .and_then(Value::as_array)
        .ok_or_else(|| invalid("`results` is not a list"))?;
    let mut items = Vec::new();
    for result in results {
        let outward = match result.get("use").and_then(Value::as_str) {
            Some("internal") => false,
            Some("outward") => true,
            _ => return Err(invalid("a result has no `use` of internal or outward")),
        };
        let listed = result
            .get("result")
            .and_then(|r| r.get("items"))
            .and_then(Value::as_array)
            .ok_or_else(|| invalid("a result has no `items` list"))?;
        for item in listed {
            items.push(read_item(item, outward)?);
        }
    }
    Ok(Kb {
        enabled: true,
        items,
    })
}

fn read_item(item: &Value, outward_request: bool) -> Result<KbItem, String> {
    let text = |key: &str| {
        item.get(key)
            .and_then(Value::as_str)
            .filter(|t| !t.is_empty())
            .map(str::to_owned)
    };
    let (Some(evidence_id), Some(locator)) = (text("evidence_id"), text("locator")) else {
        return Err(invalid("an item has no `evidence_id` or `locator`"));
    };
    let excerpt = match item.get("excerpt") {
        None => None,
        Some(Value::String(excerpt)) => Some(excerpt.clone()),
        Some(_) => return Err(invalid("an item has an `excerpt` that is not text")),
    };
    let object = item.get("object");
    let field = |key: &str| {
        object
            .and_then(|o| o.get(key))
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_owned()
    };
    Ok(KbItem {
        evidence_id,
        locator,
        outward: outward_request && text("use").as_deref() == Some("outward"),
        kind: field("type"),
        native_id: field("native_id"),
        revision: field("revision"),
        excerpt,
    })
}

/// Object types whose revision is a commit; at `--head` or `--base` they are code every reader
/// of the pull request can see.
const CODE_OBJECTS: [&str; 3] = ["commit", "file", "symbol"];
/// Owner decision for the pilot: an `outward` item is blocked like an internal one. The two stay
/// apart in the data, so a later release can let outward text through by changing this.
const PILOT_BLOCKS_OUTWARD: bool = true;
/// The shortest native ID looked for: shorter ones match ordinary words.
const MIN_NATIVE_ID: usize = 3;

/// The start of an evidence ID; seven hex digits are enough to point at one.
static EVIDENCE: LazyLock<Regex> = LazyLock::new(|| rx(r"(?i)ev-[0-9a-f]{7,64}"));
/// A URL as it appears in Markdown or plain text, up to whitespace, quotes or angle brackets.
static URL: LazyLock<Regex> = LazyLock::new(|| rx(r#"(?i)https?://[^\s<>"'`]+"#));
static GAP_CODE: LazyLock<Regex> = LazyLock::new(|| rx(r"\bkb_[a-z_]+\b"));

impl KbItem {
    fn is_code(&self) -> bool {
        CODE_OBJECTS.contains(&self.kind.as_str())
    }

    /// Code at the reviewed commit or the base: the pull request shows it to every reader.
    fn exempt(&self, head: &str, base: Option<&str>) -> bool {
        self.is_code() && (self.revision == head || base == Some(self.revision.as_str()))
    }

    /// Whether the draft may not repeat or point at this item.
    fn blocked(&self, head: &str, base: Option<&str>) -> bool {
        !self.exempt(head, base) && (!self.outward || PILOT_BLOCKS_OUTWARD)
    }

    /// The evidence ID cut to `ev-` and seven characters, the only part a problem line shows.
    fn short_id(&self) -> String {
        let start: String = self.evidence_id.chars().take(10).collect();
        format!("{start}…")
    }
}

/// One line per way `text` repeats or points at an item of `kb`. Code at `head`, or at `base`
/// when given, is what every reader of the pull request sees, so items for it are exempt; an
/// evidence ID is refused whatever the item. A problem line never quotes the item.
pub(super) fn problems(text: &str, kb: &Kb, head: &str, base: Option<&str>) -> Vec<String> {
    if !kb.enabled {
        return Vec::new();
    }
    let text = text
        .strip_prefix('\u{feff}')
        .unwrap_or(text)
        .replace("\r\n", "\n");
    let (lines, _) = split_lines(&text);
    let blocked: Vec<&KbItem> = kb.items.iter().filter(|i| i.blocked(head, base)).collect();
    let links: Vec<String> = blocked
        .iter()
        .filter_map(|i| normal_url(&i.locator))
        .collect();
    let mut problems = Vec::new();
    for (index, line) in lines.iter().enumerate() {
        let no = index + 1;
        evidence_ids(no, &line.text, &kb.items, &mut problems);
        locators(no, &line.text, &links, &mut problems);
        if line.prose {
            native_ids(no, &line.text, &blocked, &mut problems);
            gap_codes(no, &line.text, &mut problems);
        }
    }
    problems.extend(copied_text(&lines, &blocked, head, base));
    problems
}

/// Any item's evidence ID, or its start of seven or more hex digits, anywhere in the line:
/// code blocks and HTML comments are posted too.
fn evidence_ids(no: usize, line: &str, items: &[KbItem], problems: &mut Vec<String>) {
    let mut named: Vec<&KbItem> = Vec::new();
    for found in EVIDENCE.find_iter(line) {
        let found = found.as_str().to_ascii_lowercase();
        for item in items.iter().filter(|i| i.evidence_id.starts_with(&found)) {
            if !named.iter().any(|n| n.evidence_id == item.evidence_id) {
                named.push(item);
            }
        }
    }
    for item in named {
        problems.push(format!(
            "line {no}: names knowledge base evidence {}; evidence IDs stay in the report.",
            item.short_id()
        ));
    }
}

/// A link to a blocked item's locator (`links`, normalized), compared by scheme, host and path.
fn locators(no: usize, line: &str, links: &[String], problems: &mut Vec<String>) {
    let hit = URL
        .find_iter(line)
        .filter_map(|m| normal_url(m.as_str()))
        .any(|url| links.contains(&url));
    if hit {
        problems.push(format!(
            "line {no}: links an internal knowledge base item; cite code public in this PR or leave it out."
        ));
    }
}

/// `scheme://host/path` in lower case for the scheme and host, without the query, the fragment,
/// trailing punctuation that ends a sentence or a Markdown link, and one trailing `/`.
fn normal_url(url: &str) -> Option<String> {
    let url = url.trim_end_matches(['.', ',', ';', ':', '!', '?', ')', ']', '>', '*', '_']);
    let (scheme, rest) = url.split_once("://")?;
    let scheme = scheme.to_ascii_lowercase();
    if scheme != "http" && scheme != "https" {
        return None;
    }
    let rest = rest.split(['?', '#']).next().unwrap_or("");
    let (host, path) = rest.find('/').map_or((rest, ""), |i| rest.split_at(i));
    let path = path.strip_suffix('/').unwrap_or(path);
    Some(format!("{scheme}://{}{path}", host.to_ascii_lowercase()))
}

/// A blocked item's native ID (a ticket key, a thread ID) as a whole word in prose, inline code
/// and link targets included. Code objects are exempt: their ID is a path or a name. So are IDs
/// shorter than three characters and all-digit ones, which match ordinary numbers.
fn native_ids(no: usize, line: &str, blocked: &[&KbItem], problems: &mut Vec<String>) {
    let lower = line.to_ascii_lowercase();
    for item in blocked.iter().filter(|i| !i.is_code()) {
        let id = item.native_id.to_ascii_lowercase();
        if id.chars().count() < MIN_NATIVE_ID || id.bytes().all(|b| b.is_ascii_digit()) {
            continue;
        }
        if contains_word(&lower, &id) {
            problems.push(format!(
                "line {no}: names an internal knowledge base item by its ID ({}); cite code public in this PR or leave it out.",
                item.short_id()
            ));
        }
    }
}

/// ASCII only, so an ID right next to Chinese text, as in `見PAY-1234。`, is still a word.
fn is_word_char(c: char) -> bool {
    c.is_ascii_alphanumeric() || c == '_'
}

/// `needle` in `haystack` with no ASCII letter, digit or `_` right before or after it.
fn contains_word(haystack: &str, needle: &str) -> bool {
    haystack.match_indices(needle).any(|(start, _)| {
        let before = haystack[..start].chars().next_back();
        let after = haystack[start + needle.len()..].chars().next();
        !before.is_some_and(is_word_char) && !after.is_some_and(is_word_char)
    })
}

/// A gap code of this tool or the transport script in prose outside inline code and link
/// targets: it tells the requester what the knowledge base did, not the author.
fn gap_codes(no: usize, line: &str, problems: &mut Vec<String>) {
    let text = without_code(line);
    let text = LINK_TARGET.replace_all(&text, "]");
    for code in GAP_CODE.find_iter(&text) {
        if is_gap_code(code.as_str()) {
            problems.push(format!(
                "line {no}: {} is a report detail, not for the author.",
                code.as_str()
            ));
        }
    }
}

// ---- copied text ----

/// A run is copied when it reaches this weight: 8 Latin words (3 each) or 12 CJK characters
/// (2 each), or a mix in proportion.
const COPIED_WEIGHT: u32 = 24;
const LATIN_WEIGHT: u32 = 3;
const CJK_WEIGHT: u32 = 2;
/// An excerpt too short to hold a copied run is matched whole when it has this many
/// characters after normalization.
const MIN_WHOLE_EXCERPT: usize = 20;
/// Markdown emphasis marks, dropped so `**rounds** down` reads as `rounds down`.
const EMPHASIS: [char; 3] = ['*', '_', '~'];

/// One normalized token: a lower-case word, or one Han, Kana or Hangul character.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Token {
    text: String,
    cjk: bool,
}

impl Token {
    fn weight(&self) -> u32 {
        if self.cjk { CJK_WEIGHT } else { LATIN_WEIGHT }
    }
}

/// A token of the draft, with its 0-based line and the code segment it is in, if any.
struct Placed {
    token: Token,
    line: usize,
    code: Option<usize>,
}

fn is_cjk(c: char) -> bool {
    matches!(c,
        '\u{1100}'..='\u{11FF}'
        | '\u{3040}'..='\u{30FF}'
        | '\u{3130}'..='\u{318F}'
        | '\u{3400}'..='\u{4DBF}'
        | '\u{4E00}'..='\u{9FFF}'
        | '\u{AC00}'..='\u{D7AF}'
        | '\u{F900}'..='\u{FAFF}'
        | '\u{20000}'..='\u{2FFFF}')
}

/// The tokens of `text`: case, whitespace (line breaks included), punctuation, quote marks and
/// emphasis do not count.
fn tokens(text: &str) -> Vec<Token> {
    let mut out = Vec::new();
    let mut word = String::new();
    let flush = |word: &mut String, out: &mut Vec<Token>| {
        if !word.is_empty() {
            out.push(Token {
                text: std::mem::take(word),
                cjk: false,
            });
        }
    };
    for c in text.chars() {
        if EMPHASIS.contains(&c) {
            continue;
        }
        if is_cjk(c) {
            flush(&mut word, &mut out);
            out.push(Token {
                text: c.to_string(),
                cjk: true,
            });
        } else if c.is_alphanumeric() {
            word.extend(c.to_lowercase());
        } else {
            flush(&mut word, &mut out);
        }
    }
    flush(&mut word, &mut out);
    out
}

/// The end of the shortest run from `start` that reaches `COPIED_WEIGHT`.
fn run_end(tokens: &[Token], start: usize) -> Option<usize> {
    let mut weight = 0;
    for (index, token) in tokens.iter().enumerate().skip(start) {
        weight += token.weight();
        if weight >= COPIED_WEIGHT {
            return Some(index + 1);
        }
    }
    None
}

fn key<'a>(tokens: impl Iterator<Item = &'a Token>) -> String {
    tokens
        .map(|t| t.text.as_str())
        .collect::<Vec<_>>()
        .join("\u{1}")
}

/// What a draft is matched against: every shortest copied run of each blocked excerpt, and the
/// whole of each excerpt too short to hold one, by length in tokens. Values index `items`.
#[derive(Default)]
struct Excerpts {
    runs: HashMap<String, usize>,
    whole: HashMap<usize, HashMap<String, usize>>,
}

impl Excerpts {
    fn new(items: &[&KbItem]) -> Excerpts {
        let mut found = Excerpts::default();
        for (index, item) in items.iter().enumerate() {
            let Some(excerpt) = &item.excerpt else {
                continue;
            };
            let toks = tokens(excerpt);
            let mut any = false;
            for start in 0..toks.len() {
                let Some(run) = run_end(&toks, start).and_then(|end| toks.get(start..end)) else {
                    break;
                };
                any = true;
                found.runs.entry(key(run.iter())).or_insert(index);
            }
            let chars = toks
                .iter()
                .map(|t| t.text.chars().count() + 1)
                .sum::<usize>();
            if !any && chars > MIN_WHOLE_EXCERPT {
                let by_len = found.whole.entry(toks.len()).or_default();
                by_len.entry(key(toks.iter())).or_insert(index);
            }
        }
        found
    }

    /// Every `(start, end, item)` where the draft repeats an excerpt.
    fn matches(&self, draft: &[Placed]) -> Vec<(usize, usize, usize)> {
        let toks: Vec<Token> = draft.iter().map(|p| p.token.clone()).collect();
        let mut out = Vec::new();
        for start in 0..toks.len() {
            let end = run_end(&toks, start);
            let run = end.and_then(|end| toks.get(start..end));
            if let (Some(end), Some(&item)) = (end, run.and_then(|r| self.runs.get(&key(r.iter()))))
            {
                out.push((start, end, item));
            }
            for (&len, keys) in &self.whole {
                let end = start + len;
                if let Some(&item) = toks.get(start..end).and_then(|w| keys.get(&key(w.iter()))) {
                    out.push((start, end, item));
                }
            }
        }
        out
    }
}

/// The draft's tokens, and the text of each code segment: an inline code span, or one line of
/// a fenced block. Fence lines themselves hold no tokens.
fn draft_tokens(lines: &[Line]) -> (Vec<Placed>, Vec<String>) {
    let mut placed = Vec::new();
    let mut segments = Vec::new();
    let mut push = |text: &str, line: usize, code: Option<usize>| {
        placed.extend(
            tokens(text)
                .into_iter()
                .map(|token| Placed { token, line, code }),
        );
    };
    for (index, line) in lines.iter().enumerate() {
        if !line.prose {
            let trimmed = line.text.trim();
            if trimmed.starts_with("```") || trimmed.starts_with("~~~") {
                continue;
            }
            segments.push(trimmed.to_owned());
            push(&line.text, index, Some(segments.len() - 1));
            continue;
        }
        let mut last = 0;
        for span in INLINE_CODE.find_iter(&line.text) {
            push(&line.text[last..span.start()], index, None);
            segments.push(span.as_str().trim_matches('`').trim().to_owned());
            push(span.as_str(), index, Some(segments.len() - 1));
            last = span.end();
        }
        push(&line.text[last..], index, None);
    }
    (placed, segments)
}

/// Whether code segments are in the repository at `head` or `base`: a quote of code every
/// reader can open. A segment that cannot be looked up, or past `MAX_LOOKUPS`, is not.
struct CodeCheck<'a> {
    at: Vec<Lookup<'a>>,
    found: HashMap<usize, bool>,
}

impl CodeCheck<'_> {
    fn in_repo(&mut self, segment: usize, text: &str) -> bool {
        if let Some(&known) = self.found.get(&segment) {
            return known;
        }
        let found = !text.is_empty()
            && self.found.len() < MAX_LOOKUPS
            && self.at.iter().any(|at| at.contains_text(text));
        self.found.insert(segment, found);
        found
    }
}

/// `head` and `base` in the repository, when there is one and they are commits there.
fn lookups<'a>(git: Option<&'a Git>, head: &str, base: Option<&str>) -> Vec<Lookup<'a>> {
    git.into_iter()
        .flat_map(|git| {
            [Some(head), base]
                .into_iter()
                .flatten()
                .filter_map(move |commit| Lookup::open(git, commit))
        })
        .collect()
}

/// One line per place the draft repeats a blocked item's excerpt, unless the whole run is code
/// that is in the repository at `head` or `base`.
fn copied_text(lines: &[Line], blocked: &[&KbItem], head: &str, base: Option<&str>) -> Vec<String> {
    let excerpts = Excerpts::new(blocked);
    if excerpts.runs.is_empty() && excerpts.whole.is_empty() {
        return Vec::new();
    }
    let (placed, segments) = draft_tokens(lines);
    let matches = excerpts.matches(&placed);
    let run = |start: usize, end: usize| placed.get(start..end).unwrap_or_default();
    let all_code = |start: usize, end: usize| run(start, end).iter().all(|p| p.code.is_some());
    // Git runs only when a copied run is all code, which is the only case it can exempt.
    let git = matches
        .iter()
        .any(|&(start, end, _)| all_code(start, end))
        .then(|| Git::toplevel().ok().map(Git::at))
        .flatten();
    let mut code = CodeCheck {
        at: lookups(git.as_ref(), head, base),
        found: HashMap::new(),
    };
    let mut seen = Vec::new();
    let mut problems = Vec::new();
    for (start, end, item) in matches {
        let (Some(first), Some(blocked_item)) = (placed.get(start), blocked.get(item)) else {
            continue;
        };
        let line = first.line;
        if seen.contains(&(line, item)) {
            continue;
        }
        let quoted_code = all_code(start, end)
            && run(start, end).iter().all(|p| {
                p.code
                    .is_some_and(|s| code.in_repo(s, segments.get(s).map_or("", String::as_str)))
            });
        if quoted_code {
            continue;
        }
        seen.push((line, item));
        problems.push(format!(
            "line {}: repeats text of an internal knowledge base item ({}); restate it with code public in this PR or leave it out.",
            line + 1,
            blocked_item.short_id()
        ));
    }
    problems
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn urls_compare_by_scheme_host_and_path() {
        let want = Some("https://h.example/a/b".to_owned());
        for url in [
            "https://h.example/a/b",
            "HTTPS://H.Example/a/b/",
            "https://h.example/a/b?x=1#y",
            "https://h.example/a/b).",
        ] {
            assert_eq!(normal_url(url), want, "{url}");
        }
        assert_ne!(normal_url("https://h.example/A/b"), want);
        assert_eq!(normal_url("ftp://h.example/a"), None);
        assert_eq!(
            normal_url("https://h.example"),
            Some("https://h.example".to_owned())
        );
    }

    #[test]
    fn words_need_a_boundary_on_both_sides() {
        assert!(contains_word("see pay-1234.", "pay-1234"));
        assert!(contains_word("pay-1234", "pay-1234"));
        assert!(!contains_word("pay-12345", "pay-1234"));
        assert!(!contains_word("xpay-1234", "pay-1234"));
        assert!(!contains_word("pay-1234_b", "pay-1234"));
        assert!(contains_word("見pay-1234。", "pay-1234"));
    }

    fn words(text: &str) -> Vec<String> {
        tokens(text).into_iter().map(|t| t.text).collect()
    }

    #[test]
    fn tokens_ignore_case_spacing_punctuation_and_emphasis() {
        assert_eq!(
            words("> **Refunds**\n  above, the _monthly_ CEILING."),
            ["refunds", "above", "the", "monthly", "ceiling"]
        );
        assert_eq!(words("old_func(x)"), ["oldfunc", "x"]);
        let cjk = tokens("退款 API 需要");
        assert_eq!(cjk.len(), 5);
        assert!(cjk[0].cjk && !cjk[2].cjk && cjk[4].cjk);
        assert_eq!(cjk[2].text, "api");
    }

    #[test]
    fn a_copied_run_needs_eight_words_or_twelve_cjk_characters() {
        let latin = tokens("a b c d e f g h");
        assert_eq!(run_end(&latin, 0), Some(8));
        assert_eq!(run_end(&latin, 1), None);
        let cjk = tokens("一二三四五六七八九十百千");
        assert_eq!(run_end(&cjk, 0), Some(12));
        assert_eq!(run_end(&cjk, 1), None);
        // Mixed: 6 words (18) and 3 characters (6) reach 24.
        assert_eq!(run_end(&tokens("a b c d e f 一二三"), 0), Some(9));
    }
}
