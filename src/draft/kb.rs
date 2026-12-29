//! `check-draft --kb FILE`: a draft must not repeat or point at what the knowledge base
//! returned. FILE is the saved output of `repo-context-review-kb`. Anything else fails closed:
//! a draft checked against a file that is not that output would pass for the wrong reason.

use std::io::Read;
use std::path::Path;
use std::sync::LazyLock;

use regex::Regex;
use serde_json::Value;

use super::parse::{split_lines, without_code};
use super::{LINK_TARGET, rx};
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
    #[expect(dead_code, reason = "read by the copied-text check of the next phase")]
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
}
