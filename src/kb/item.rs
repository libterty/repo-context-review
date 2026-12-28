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
/// The largest policy epoch the contract allows (2^53 - 1).
const MAX_EPOCH: u64 = 9_007_199_254_740_991;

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
    /// `outward` only when the outward query returned the excerpt of a `public` item: only
    /// then may the text go into a pull request, since every reader may see it. Everything
    /// else is for the agent's own work.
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

/// The repository a request is for, as `query-request/v1` names it.
#[derive(Debug)]
pub struct Repo {
    pub org: String,
    pub provider_instance: String,
    pub repository: String,
}

/// What the item must agree with. `repo` is known only when the request file is given.
pub struct Expect<'a> {
    pub revision: &'a str,
    pub as_of: Option<&'a str>,
    pub repo: Option<&'a Repo>,
}

/// Why the item was not kept; only the caller's flag says so, never which item or why.
#[derive(Debug, PartialEq, Eq)]
pub struct Dropped;

/// The bitemporal checks: a window that ends before it starts is dropped; with an `as_of`, the
/// item must be recorded and valid by then (`valid_to` is exclusive). Times are fixed-width
/// UTC text, so comparing the strings compares the instants.
fn check_validity(evidence: &Value, recorded_at: &str, as_of: Option<&str>) -> Result<(), Dropped> {
    let valid_from = timestamp(evidence.get("valid_from"))?;
    let valid_to = evidence
        .get("valid_to")
        .map(|v| timestamp(Some(v)))
        .transpose()?;
    if valid_to
        .as_deref()
        .is_some_and(|to| to < valid_from.as_str())
    {
        return Err(Dropped);
    }
    if let Some(as_of) = as_of {
        let ended = valid_to.as_deref().is_some_and(|to| to <= as_of);
        if recorded_at > as_of || valid_from.as_str() > as_of || ended {
            return Err(Dropped);
        }
    }
    Ok(())
}

/// The item as the contract and the request allow it, with the excerpt still in place (the
/// budget is the caller's, since it is shared by all items in order).
pub fn read(value: &Value, expect: &Expect<'_>, audience: Use) -> Result<Item, Dropped> {
    let evidence = value
        .get("evidence")
        .filter(|e| e.is_object())
        .ok_or(Dropped)?;
    let object = read_object(evidence.get("object"), expect.revision)?;
    check_provenance(evidence, &object.kind)?;
    if let Some(repo) = expect.repo {
        check_scope(evidence, repo)?;
    }
    let recorded_at = timestamp(evidence.get("recorded_at"))?;
    check_validity(evidence, &recorded_at, expect.as_of)?;
    let sensitivity = sensitivity(evidence.get("sensitivity"))?;
    let excerpt = match value.get("excerpt") {
        None => None,
        Some(Value::String(text)) => (sensitivity != RESTRICTED).then(|| text.clone()),
        Some(_) => return Err(Dropped),
    };
    let reason = name_or_other(value.get("reason"))?;
    Ok(Item {
        audience: tag(audience, excerpt.is_some(), sensitivity, &reason),
        evidence_id: evidence_id(evidence.get("evidence_id"))?,
        object,
        locator: locator(evidence.get("locator"))?,
        sensitivity,
        recorded_at,
        reason,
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

/// The reasons of a direct hit, the ones `query-response/v1` services give an item that the
/// request asked for. Any other reason (`relation`, a later one, `other`) is not one of them.
const DIRECT_HIT_REASONS: [&str; 3] = ["requested_object", "text_match", "recent"];

/// Outward only when the outward query returned the item with its excerpt, the item is
/// `public` and it is a direct hit: text of anything less open may not go to every reader of a
/// pull request. Any other reason is internal, a `relation` one included: it is the evidence a
/// link points to, and the link itself may come from evidence that is not public. An allowlist,
/// so a reason added later is internal until this tool is changed to know it.
fn tag(audience: Use, has_excerpt: bool, sensitivity: &str, reason: &str) -> &'static str {
    let direct = DIRECT_HIT_REASONS.contains(&reason);
    match (audience, has_excerpt, sensitivity, direct) {
        (Use::Outward, true, "public", true) => "outward",
        _ => "internal",
    }
}

/// The item belongs to the repository the request named: an answer for another repository is
/// an isolation failure of the service, so the item is dropped.
fn check_scope(evidence: &Value, repo: &Repo) -> Result<(), Dropped> {
    let scope = evidence.get("scope").ok_or(Dropped)?;
    let same = |key: &str, want: &str| scope.get(key).and_then(Value::as_str) == Some(want);
    (same("org", &repo.org)
        && same("provider_instance", &repo.provider_instance)
        && same("repository", &repo.repository))
    .then_some(())
    .ok_or(Dropped)
}

/// What `evidence/v1` requires besides the fields that are kept: its schema tag and the
/// provenance, permission and retention fields. They are checked, never kept: an item without
/// them says nothing about where it came from or who may read it.
fn check_provenance(evidence: &Value, object_kind: &str) -> Result<(), Dropped> {
    if evidence.get("schema").and_then(Value::as_str) != Some("evidence/v1") {
        return Err(Dropped);
    }
    let scope = evidence.get("scope").ok_or(Dropped)?;
    let source = evidence.get("source").ok_or(Dropped)?;
    let retention = evidence.get("retention").ok_or(Dropped)?;
    for (parent, keys) in [
        (
            scope,
            &["tenant", "org", "provider_instance", "repository"][..],
        ),
        (source, &["provider", "instance"][..]),
        (retention, &["policy"][..]),
    ] {
        for key in keys {
            non_empty(parent.get(key))?;
        }
    }
    non_empty(evidence.get("binding"))?;
    non_empty(evidence.get("acl_version"))?;
    digest(evidence.get("content_digest"))?;
    for key in ["retrieved_at", "valid_from", "acl_checked_at"] {
        timestamp(evidence.get(key))?;
    }
    // Optional ones are checked when present; `event_time` is required of what is not code.
    for key in ["valid_to", "event_time"] {
        let required = key == "event_time" && !CODE_OBJECTS.contains(&object_kind);
        match evidence.get(key) {
            None if !required => {}
            found => {
                timestamp(found)?;
            }
        }
    }
    if let Some(expires) = retention.get("expires_at") {
        timestamp(Some(expires))?;
    }
    evidence
        .get("policy_epoch")
        .and_then(Value::as_u64)
        .filter(|n| *n <= MAX_EPOCH)
        .ok_or(Dropped)?;
    Ok(())
}

/// A non-empty string; what it says is not used.
fn non_empty(value: Option<&Value>) -> Result<(), Dropped> {
    value
        .and_then(Value::as_str)
        .filter(|t| !t.is_empty())
        .map(drop)
        .ok_or(Dropped)
}

/// `sha256:` and 64 lower-case hex digits.
fn digest(value: Option<&Value>) -> Result<(), Dropped> {
    let hex = value
        .and_then(Value::as_str)
        .and_then(|t| t.strip_prefix("sha256:"))
        .ok_or(Dropped)?;
    let ok = hex.len() == 64 && hex.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'));
    ok.then_some(()).ok_or(Dropped)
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

/// `YYYY-MM-DDTHH:MM:SSZ`, UTC, and a real time (a day that exists in that month and year,
/// no leap second). The fixed width makes the text order the time order.
pub fn is_timestamp(text: &str) -> bool {
    let bytes = text.as_bytes();
    let shaped = bytes.len() == 20
        && bytes.iter().enumerate().all(|(i, &b)| match i {
            4 | 7 => b == b'-',
            10 => b == b'T',
            13 | 16 => b == b':',
            19 => b == b'Z',
            _ => b.is_ascii_digit(),
        });
    if !shaped {
        return false;
    }
    let number = |from: usize, to: usize| text[from..to].parse::<u32>().unwrap_or(u32::MAX);
    let (year, month, day) = (number(0, 4), number(5, 7), number(8, 10));
    let leap = year % 4 == 0 && (year % 100 != 0 || year % 400 == 0);
    let days = match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 if leap => 29,
        2 => 28,
        _ => 0,
    };
    (1..=days).contains(&day) && number(11, 13) < 24 && number(14, 16) < 60 && number(17, 19) < 60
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
