//! One item of a knowledge base answer. Everything in it is untrusted data: the answer came
//! over the network from a service that holds other people's text. An item is read by key
//! name, every field the agent will see is checked against the contract (`query-response/v1`
//! and `evidence/v1`), and an item that fails any check is dropped whole. Text that the
//! contract leaves free (`excerpt`) is kept as an opaque string, never interpreted. Text that
//! only names a kind (`reason`, `excerpt_withheld`) is kept only when it looks like a name.

use serde::Serialize;
use serde_json::Value;

use super::Use;
use crate::draft::is_full_sha;

/// The most characters of an object's native ID or fragment (a path, a name, an issue number).
const MAX_NATIVE_ID: usize = 1024;
/// The longest locator the contract allows.
const MAX_LOCATOR: usize = 2048;
/// The longest kind name (`file`, `pull_request`) or revision kept.
const MAX_NAME: usize = 64;
const MAX_REVISION: usize = 128;

/// What an unknown label becomes: the contract says a reader treats it as `restricted`.
const RESTRICTED: &str = "restricted";
const KNOWN_SENSITIVITY: [&str; 4] = ["public", "internal", "confidential", "restricted"];
const CODE_OBJECTS: [&str; 3] = ["commit", "file", "symbol"];

#[derive(Debug, Serialize)]
pub struct ObjectOut {
    #[serde(rename = "type")]
    kind: String,
    native_id: String,
    revision: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    fragment: Option<String>,
}

/// What the agent gets of an item: where to look, how sensitive it is, why it came back and,
/// when the service shared it and the budget allowed, the excerpt. No scope, tenant, ACL or
/// binding data.
#[derive(Debug, Serialize)]
pub struct Item {
    /// `outward` only when the outward query returned the excerpt: only then may the text
    /// go into a pull request. Everything else is for the agent's own work.
    #[serde(rename = "use")]
    audience: &'static str,
    evidence_id: String,
    object: ObjectOut,
    locator: String,
    sensitivity: &'static str,
    recorded_at: String,
    reason: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    excerpt: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    excerpt_withheld: Option<String>,
}

/// What the item must agree with.
pub struct Expect<'a> {
    pub revision: &'a str,
    pub as_of: Option<&'a str>,
}

/// Why the item was not kept; only the caller's flag says so, never which item or why.
#[derive(Debug, PartialEq, Eq)]
pub struct Dropped;

/// The item as the contract and the request allow it, with the excerpt still in place (the
/// budget is the caller's, since it is shared by all items in order).
pub fn read(value: &Value, expect: &Expect<'_>, audience: Use) -> Result<Item, Dropped> {
    let evidence = value
        .get("evidence")
        .filter(|e| e.is_object())
        .ok_or(Dropped)?;
    let object = read_object(evidence.get("object"), expect.revision)?;
    let recorded_at = timestamp(evidence.get("recorded_at"))?;
    if expect
        .as_of
        .is_some_and(|as_of| recorded_at.as_str() > as_of)
    {
        return Err(Dropped);
    }
    let sensitivity = sensitivity(evidence.get("sensitivity"))?;
    let excerpt = match value.get("excerpt") {
        None => None,
        Some(Value::String(text)) => (sensitivity != RESTRICTED).then(|| text.clone()),
        Some(_) => return Err(Dropped),
    };
    Ok(Item {
        audience: tag(audience, excerpt.is_some()),
        evidence_id: evidence_id(evidence.get("evidence_id"))?,
        object,
        locator: locator(evidence.get("locator"))?,
        sensitivity,
        recorded_at,
        reason: name_or_other(value.get("reason"))?,
        excerpt,
        excerpt_withheld: match value.get("excerpt_withheld") {
            None => None,
            Some(label) => Some(name_or_other(Some(label))?),
        },
    })
}

impl Item {
    /// The characters of the excerpt, if it has one.
    pub fn excerpt_chars(&self) -> Option<usize> {
        self.excerpt.as_ref().map(|text| text.chars().count())
    }

    /// The same item without its excerpt, and so for the agent's own work only.
    pub fn without_excerpt(mut self) -> Item {
        self.excerpt = None;
        self.audience = "internal";
        self
    }
}

/// Outward only when the outward query returned the item with its excerpt.
fn tag(audience: Use, has_excerpt: bool) -> &'static str {
    match (audience, has_excerpt) {
        (Use::Outward, true) => "outward",
        _ => "internal",
    }
}

fn read_object(value: Option<&Value>, revision: &str) -> Result<ObjectOut, Dropped> {
    let object = value.filter(|v| v.is_object()).ok_or(Dropped)?;
    let kind = text(object.get("type"), MAX_NAME)?;
    let found = text(object.get("revision"), MAX_REVISION)?;
    // A code object is a commit, file or symbol at a commit; anything else is not at the
    // revision we asked about, so only code is held to it.
    if CODE_OBJECTS.contains(&kind) && (!is_full_sha(found) || found != revision) {
        return Err(Dropped);
    }
    let fragment = match object.get("fragment") {
        None => None,
        Some(value) => Some(text(Some(value), MAX_NATIVE_ID)?.to_owned()),
    };
    Ok(ObjectOut {
        kind: kind.to_owned(),
        native_id: text(object.get("native_id"), MAX_NATIVE_ID)?.to_owned(),
        revision: found.to_owned(),
        fragment,
    })
}

/// A non-empty string of at most `max` characters without control characters.
fn text(value: Option<&Value>, max: usize) -> Result<&str, Dropped> {
    let text = value.and_then(Value::as_str).ok_or(Dropped)?;
    let ok = !text.is_empty() && text.chars().count() <= max && !text.chars().any(char::is_control);
    ok.then_some(text).ok_or(Dropped)
}

/// A lower-case name (`text_match`, `relation`), or `other` for any other non-empty string.
fn name_or_other(value: Option<&Value>) -> Result<String, Dropped> {
    let text = value
        .and_then(Value::as_str)
        .filter(|t| !t.is_empty())
        .ok_or(Dropped)?;
    Ok(if is_name(text) { text } else { "other" }.to_owned())
}

/// `[a-z][a-z0-9_]{0,63}`: a name the service gives to a kind, never a sentence.
pub fn is_name(text: &str) -> bool {
    let mut bytes = text.bytes();
    bytes.next().is_some_and(|b| b.is_ascii_lowercase())
        && text.len() <= MAX_NAME
        && bytes.all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_')
}

fn sensitivity(value: Option<&Value>) -> Result<&'static str, Dropped> {
    let label = value
        .and_then(Value::as_str)
        .filter(|l| !l.is_empty())
        .ok_or(Dropped)?;
    Ok(KNOWN_SENSITIVITY
        .iter()
        .find(|known| **known == label)
        .copied()
        .unwrap_or(RESTRICTED))
}

fn evidence_id(value: Option<&Value>) -> Result<String, Dropped> {
    let id = value.and_then(Value::as_str).ok_or(Dropped)?;
    let digits = id.strip_prefix("ev-").ok_or(Dropped)?;
    let ok = digits.len() == 64
        && digits
            .bytes()
            .all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'));
    ok.then(|| id.to_owned()).ok_or(Dropped)
}

/// `YYYY-MM-DDTHH:MM:SSZ`, UTC. The fixed width makes the text order the time order.
pub fn is_timestamp(text: &str) -> bool {
    let bytes = text.as_bytes();
    bytes.len() == 20
        && bytes.iter().enumerate().all(|(i, &b)| match i {
            4 | 7 => b == b'-',
            10 => b == b'T',
            13 | 16 => b == b':',
            19 => b == b'Z',
            17 => (b'0'..=b'5').contains(&b),
            _ => b.is_ascii_digit(),
        })
}

fn timestamp(value: Option<&Value>) -> Result<String, Dropped> {
    let text = value
        .and_then(Value::as_str)
        .filter(|t| is_timestamp(t))
        .ok_or(Dropped)?;
    Ok(text.to_owned())
}

/// An `http` or `https` URL of at most 2048 characters with a host, no credentials and no
/// whitespace or control characters (U+FEFF counts as whitespace), as `evidence/v1` says.
fn locator(value: Option<&Value>) -> Result<String, Dropped> {
    let url = value.and_then(Value::as_str).ok_or(Dropped)?;
    let rest = url
        .strip_prefix("https://")
        .or_else(|| url.strip_prefix("http://"))
        .ok_or(Dropped)?;
    let bad = |c: char| c.is_whitespace() || c.is_control() || c == '\u{feff}';
    let host_end = rest.find(['/', '?', '#']).unwrap_or(rest.len());
    let host = rest.get(..host_end).unwrap_or_default();
    let ok = url.chars().count() <= MAX_LOCATOR
        && !host.is_empty()
        && !host.contains('@')
        && !url.chars().any(bad);
    ok.then(|| url.to_owned()).ok_or(Dropped)
}
