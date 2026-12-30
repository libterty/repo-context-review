//! `check-draft --kb FILE`: a draft must not repeat or point at what the knowledge base
//! returned. FILE is the saved output of `repo-context-review-kb`. Anything else fails closed:
//! a draft checked against a file that is not that output would pass for the wrong reason.
//!
//! Every check reads the draft as a reader sees it (`normalize`), so invisible characters,
//! character references, tags, compatibility forms and lookalike letters hide nothing.
//! `copied` finds excerpt text the draft repeats.

use std::io::Read;
use std::path::Path;
use std::sync::LazyLock;

use regex::Regex;
use serde_json::Value;

use super::parse::{split_lines, without_code};
use super::{LINK_TARGET, rx};
use crate::git::Git;
use crate::kb::check::{MAX_BODY, is_gap_code};

mod copied;
mod link_text;
mod normalize;
mod plain;

use aho_corasick::{AhoCorasick, MatchKind};

use normalize::{
    decode_entities, fold, host, is_foreign_host, link_targets, normal_url, strip_tags,
};

/// What the drafts are checked against: every item of every result, in order. Empty when the
/// knowledge base is off.
#[derive(Debug, Default)]
pub struct Kb {
    enabled: bool,
    items: Vec<KbItem>,
}

impl Kb {
    /// Whether the knowledge base was on, so its output has items to check against.
    pub fn is_enabled(&self) -> bool {
        self.enabled
    }

    /// The locator of every item with this evidence ID, in order; empty when no item has it.
    pub fn locators_of(&self, evidence_id: &str) -> Vec<&str> {
        self.items
            .iter()
            .filter(|i| i.evidence_id == evidence_id)
            .map(|i| i.locator.as_str())
            .collect()
    }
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
    let object = item
        .get("object")
        .ok_or_else(|| invalid("an item has no `object`"))?;
    let field = |key: &str| {
        object
            .get(key)
            .and_then(Value::as_str)
            .filter(|t| !t.is_empty())
            .map(str::to_owned)
            .ok_or_else(|| invalid("an item's `object` lacks a `type`, `native_id` or `revision`"))
    };
    Ok(KbItem {
        evidence_id,
        locator,
        outward: outward_request && text("use").as_deref() == Some("outward"),
        kind: field("type")?,
        native_id: field("native_id")?,
        revision: field("revision")?,
        excerpt,
    })
}

/// Object types whose revision is a commit.
const CODE_OBJECTS: [&str; 3] = ["commit", "file", "symbol"];
/// Owner decision for the pilot: an `outward` item is blocked like an internal one. The two stay
/// apart in the data, so a later release can let outward text through by changing this.
const PILOT_BLOCKS_OUTWARD: bool = true;
/// The shortest native ID looked for: shorter ones match ordinary words.
const MIN_NATIVE_ID: usize = 3;

/// The start of an evidence ID; seven hex digits are enough to point at one.
static EVIDENCE: LazyLock<Regex> = LazyLock::new(|| rx(r"(?i)ev-[0-9a-f]{7,64}"));
static GAP_CODE: LazyLock<Regex> = LazyLock::new(|| rx(r"\bkb_[a-z_]+\b"));

impl KbItem {
    fn is_code(&self) -> bool {
        CODE_OBJECTS.contains(&self.kind.as_str())
    }

    /// A link every reader of the pull request can open: the item is code at `head` or `base`,
    /// and its locator, as written, is a permalink with that full SHA as a path segment. The
    /// locator is not decoded first, so `foo%2F<sha>` is one segment, not the SHA.
    fn public_link(&self, head: &str, base: Option<&str>) -> bool {
        let at = self.revision.to_ascii_lowercase();
        let pinned = self.is_code() && (at == head || base == Some(at.as_str()));
        pinned && raw_path_segments(&self.locator).any(|segment| segment.eq_ignore_ascii_case(&at))
    }

    /// Whether the draft may not repeat or point at this item.
    fn blocked(&self) -> bool {
        !self.outward || PILOT_BLOCKS_OUTWARD
    }

    /// The evidence ID cut to `ev-` and seven characters, the only part a problem line shows.
    fn short_id(&self) -> String {
        let start: String = self.evidence_id.chars().take(10).collect();
        format!("{start}…")
    }
}

/// The problems of every field of `fields` that repeats excerpt text or a key-like value of an
/// item of `kbs`, with the index of the field: one pass over all fields and outputs, one budget of
/// repository searches for the whole run. Each field is split into lines on its own, so a code
/// block never runs on into the next field. Code public at `head` or `base` passes, as in
/// `problems`. Each problem reads `<what>`, without the line number.
pub(super) fn copied_in_fields(
    fields: &[&str],
    kbs: &[&Kb],
    head: &str,
    base: Option<&str>,
    git: &Git,
) -> Vec<(usize, String)> {
    let mut lines = Vec::new();
    let mut owner: Vec<usize> = Vec::new();
    for (index, text) in fields.iter().enumerate() {
        let (split, _) = split_lines(&text.replace("\r\n", "\n"));
        owner.extend(std::iter::repeat_n(index, split.len()));
        lines.extend(split);
    }
    let blocked: Vec<&KbItem> = kbs
        .iter()
        .filter(|kb| kb.enabled)
        .flat_map(|kb| kb.items.iter())
        .filter(|i| i.blocked())
        .collect();
    copied::problems(&lines, &blocked, head, base, Some(git))
        .into_iter()
        .filter_map(|problem| {
            let (line, what) = problem.strip_prefix("line ")?.split_once(": ")?;
            let field = owner.get(line.parse::<usize>().ok()?.checked_sub(1)?)?;
            Some((*field, what.to_owned()))
        })
        .collect()
}

/// Whether `text` shows nothing: empty, or only whitespace, invisible format characters, the
/// Braille blank and the Hangul fillers.
pub(super) fn is_blank(text: &str) -> bool {
    text.chars().all(link_text::is_blank_looking)
}

/// The plain-text problems of `text` (HTML, character references, invisible and bidirectional
/// characters, links), as `check-draft` finds them; each line reads `line N: <what>`.
pub(super) fn plain_text_problems(text: &str) -> Vec<String> {
    let text = text.replace("\r\n", "\n");
    let (lines, unclosed) = split_lines(&text);
    let mut problems = plain::problems(&lines);
    if let Some(start) = unclosed {
        problems.push(format!(
            "line {}: the code block is never closed.",
            start + 1
        ));
    }
    problems
}

/// One line per way `text` repeats or points at an item of `kb`. Code at `head`, or at `base`
/// when given, is public: a permalink to it and text found there verbatim pass. An evidence ID
/// is refused whatever the item. A problem line never quotes the item.
pub(super) fn problems(
    text: &str,
    kb: &Kb,
    head: &str,
    base: Option<&str>,
    git: Option<&Git>,
) -> Vec<String> {
    if !kb.enabled {
        return Vec::new();
    }
    let text = text
        .strip_prefix('\u{feff}')
        .unwrap_or(text)
        .replace("\r\n", "\n");
    let (lines, _) = split_lines(&text);
    let blocked: Vec<&KbItem> = kb.items.iter().filter(|i| i.blocked()).collect();
    let links: Vec<String> = blocked
        .iter()
        .filter(|i| !i.public_link(head, base))
        .filter_map(|i| normal_url(&fold(&i.locator, false)))
        .collect();
    let ids = Needles::new(
        blocked
            .iter()
            .filter(|i| !i.is_code())
            .map(|i| (fold(&i.native_id, false).to_lowercase(), i.short_id()))
            .filter(|(id, _)| {
                id.chars().count() >= MIN_NATIVE_ID && !id.chars().all(|c| c.is_ascii_digit())
            })
            .collect(),
    );
    let mut problems = plain::problems(&lines);
    for (index, line) in lines.iter().enumerate() {
        let no = index + 1;
        let folded = fold(&line.text, true);
        let untagged = fold(&strip_tags(&line.text, ""), true);
        let views = [folded.as_str(), untagged.as_str()];
        evidence_ids(no, &views, &kb.items, &mut problems);
        locators(no, &line.text, &folded, &links, &mut problems);
        native_ids(no, &views, &ids, &mut problems);
        if line.prose {
            gap_codes(no, &line.text, &mut problems);
        }
    }
    problems.extend(copied::problems(&lines, &blocked, head, base, git));
    problems
}

/// Any item's evidence ID, or its start of seven or more hex digits, anywhere in the line:
/// code blocks and HTML comments are posted too.
fn evidence_ids(no: usize, views: &[&str], items: &[KbItem], problems: &mut Vec<String>) {
    let mut named: Vec<&KbItem> = Vec::new();
    for found in views.iter().flat_map(|v| EVIDENCE.find_iter(v)) {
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

/// The path segments of a URL as written: no decoding, no folding.
fn raw_path_segments(url: &str) -> impl Iterator<Item = &str> {
    let rest = url.split_once("://").map_or("", |(_, rest)| rest);
    let path = rest.find('/').and_then(|i| rest.get(i..)).unwrap_or("");
    let path = path.split(['?', '#']).next().unwrap_or("");
    path.split('/')
}

/// `page` (`host/path`) in `text`, not inside a longer host name or path segment.
fn names_page(text: &str, page: &str) -> bool {
    let part_of_name = |c: char| c.is_alphanumeric() || matches!(c, '-' | '_' | '~' | '%');
    text.match_indices(page).any(|(start, _)| {
        let before = text.get(..start).and_then(|t| t.chars().next_back());
        let after = text
            .get(start + page.len()..)
            .and_then(|t| t.chars().next());
        !before.is_some_and(|c| part_of_name(c) || c == '.') && !after.is_some_and(part_of_name)
    })
}

/// Links in the line. A link to a host that is not plain ASCII, or that has an `xn--` label,
/// cannot be compared without IDNA, so it is a problem itself. A link to a blocked item's
/// locator (`links`, normalized) is another.
fn locators(no: usize, raw: &str, folded: &str, links: &[String], problems: &mut Vec<String>) {
    let written = link_targets(&decode_entities(raw));
    let foreign = written
        .iter()
        .filter_map(|target| host(target))
        .any(|h| is_foreign_host(&h));
    if foreign {
        problems.push(format!(
            "line {no}: links a host with non-ASCII letters or an xn-- label; with --kb, link only to plain ASCII host names."
        ));
    }
    // A locator written out without a scheme names the same page, link or not.
    let lower = folded.to_lowercase();
    let named = links.iter().any(|link| {
        let page = link.trim_start_matches("https://");
        page.contains('/') && !page.ends_with('/') && names_page(&lower, page)
    });
    let linked = named
        || written
            .iter()
            .chain(&link_targets(folded))
            .filter_map(|target| normal_url(&fold(target, false)))
            .any(|url| links.contains(&url));
    if linked {
        problems.push(format!(
            "line {no}: links an internal knowledge base item; cite code public in this PR or leave it out."
        ));
    }
}

/// Strings to find in a line, each with a label, all at once.
pub(super) struct Needles<T> {
    automaton: Option<AhoCorasick>,
    words: Vec<(String, T)>,
}

impl<T> Needles<T> {
    pub(super) fn new(words: Vec<(String, T)>) -> Needles<T> {
        // Only the standard match kind reports overlapping occurrences. If the automaton
        // cannot be built, every word is searched for one by one.
        let automaton = AhoCorasick::builder()
            .match_kind(MatchKind::Standard)
            .build(words.iter().map(|(w, _)| w))
            .ok();
        Needles { automaton, words }
    }

    /// The labels of the words found in `text`, with their byte ranges, in no order.
    pub(super) fn find<'a>(&'a self, text: &str) -> Vec<(&'a T, usize, usize)> {
        match &self.automaton {
            Some(automaton) => automaton
                .find_overlapping_iter(text)
                .filter_map(|m| {
                    let (_, label) = self.words.get(m.pattern().as_usize())?;
                    Some((label, m.start(), m.end()))
                })
                .collect(),
            None => self
                .words
                .iter()
                .flat_map(|(word, label)| {
                    text.match_indices(word.as_str())
                        .map(move |(at, w)| (label, at, at + w.len()))
                })
                .collect(),
        }
    }
}

/// A blocked item's native ID (a ticket key, a thread ID) as a whole word anywhere in the line,
/// in any case. `ids` holds the folded, lower-case IDs with the short evidence ID to name;
/// code objects are left out (their ID is a path or a name), and so are IDs shorter than three
/// characters and all-digit ones, which match ordinary numbers.
fn native_ids(no: usize, views: &[&str], ids: &Needles<String>, problems: &mut Vec<String>) {
    let mut named: Vec<&String> = Vec::new();
    for view in views {
        let lower = view.to_lowercase();
        for (short, start, end) in ids.find(&lower) {
            let before = lower.get(..start).and_then(|t| t.chars().next_back());
            let after = lower.get(end..).and_then(|t| t.chars().next());
            let word = !before.is_some_and(is_word_char) && !after.is_some_and(is_word_char);
            if word && !named.contains(&short) {
                named.push(short);
            }
        }
    }
    for short in named {
        problems.push(format!(
            "line {no}: names an internal knowledge base item by its ID ({short}); cite code public in this PR or leave it out."
        ));
    }
}

/// ASCII only, so an ID right next to Chinese text, as in `見PAY-1234。`, is still a word.
fn is_word_char(c: char) -> bool {
    c.is_ascii_alphanumeric() || c == '_'
}

/// A gap code of this tool or the transport script in prose outside inline code and link
/// targets: it tells the requester what the knowledge base did, not the author.
fn gap_codes(no: usize, line: &str, problems: &mut Vec<String>) {
    let text = without_code(line);
    let text = LINK_TARGET.replace_all(&text, "]");
    let text = fold(&strip_tags(&text, ""), true);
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

    fn named(line: &str) -> usize {
        let ids = Needles::new(vec![("pay-1234".to_owned(), "ev-1…".to_owned())]);
        let mut problems = Vec::new();
        native_ids(1, &[line], &ids, &mut problems);
        problems.len()
    }

    #[test]
    fn ids_need_an_ascii_word_boundary_on_both_sides() {
        assert_eq!(named("see PAY-1234."), 1);
        assert_eq!(named("pay-1234"), 1);
        assert_eq!(named("見PAY-1234。"), 1);
        assert_eq!(named("pay-12345"), 0);
        assert_eq!(named("xpay-1234"), 0);
        assert_eq!(named("pay-1234_b"), 0);
        assert_eq!(named("pay-12345 and pay-1234"), 1);
    }
}
