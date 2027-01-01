//! `kb-check`: what came back from the knowledge base, as the agent may use it. The transport
//! script hands over the HTTP status (or the transport error) and the body; this turns every
//! outcome into `{status, gaps, items}` and never fails, so the agent always has an answer to
//! go on with and the local report is never held up.
//!
//! The body is untrusted. It is read with a size limit and by key name, unknown fields are
//! ignored, and anything the contract does not allow is dropped, never repaired. Gaps say what
//! is missing in words the binary wrote itself: they never repeat text from the answer and
//! never count what was left out, so they tell no more than the items would have.

use serde::Serialize;
use serde_json::Value;

use super::Use;
use super::item::{self, Expect, Item, Repo};
use super::request::{self, Gap};

/// The most bytes of an answer that are read. A real answer is far smaller: at most 200
/// items, at most 32000 characters of excerpt altogether.
pub const MAX_BODY: usize = 4 * 1024 * 1024;
/// The most items read; the rest are dropped.
pub const MAX_ITEMS: usize = 200;
/// The most gap names kept; the rest count as one the binary does not know, unless they say the
/// answer cannot be trusted, which is looked for in every name.
const MAX_GAPS: usize = 64;
/// The service's own limit on excerpt characters in one answer.
pub const MAX_EXCERPT_CHARS: u32 = 32_000;
/// What the service gives when the request names no `max_excerpt_chars`.
pub const DEFAULT_EXCERPT_CHARS: u32 = 4_000;
/// The largest generation number the contract allows (2^53 - 1).
const MAX_GENERATION: u64 = 9_007_199_254_740_991;

const SCHEMA: &str = "query-response/v1";

pub const UNAVAILABLE: Gap = Gap {
    code: "kb_unavailable",
    message: "The knowledge base did not answer (connection failed, timed out or was unavailable). Go on with the local report alone.",
};
pub const ACCESS_DENIED: Gap = Gap {
    code: "kb_access_denied",
    message: "The knowledge base gave no access. A missing repository looks the same as a refused one, so nothing is known about it. Go on with the local report alone.",
};
pub const VERSION_MISMATCH: Gap = Gap {
    code: "kb_version_mismatch",
    message: "The knowledge base speaks a version of the contract this tool does not. Nothing from it was used.",
};
pub const QUOTA_EXHAUSTED: Gap = Gap {
    code: "kb_quota_exhausted",
    message: "The knowledge base refused for now because of a quota. Do not retry in this run.",
};
pub const BAD_RESPONSE: Gap = Gap {
    code: "kb_bad_response",
    message: "The answer of the knowledge base was not usable. Nothing from it was used.",
};
pub const REVISION_MISMATCH: Gap = Gap {
    code: "kb_revision_mismatch",
    message: "The answer is for another revision than the one asked about. Nothing from it was used.",
};
pub const ITEMS_DROPPED: Gap = Gap {
    code: "kb_items_dropped",
    message: "Some items were left out because they did not meet the request or the checks of this tool.",
};
pub const EXCERPT_OVER_LIMIT: Gap = Gap {
    code: "kb_excerpt_over_limit",
    message: "The excerpts are longer than the request allowed; the ones past the limit were left out.",
};
pub const INCOMPLETE: Gap = Gap {
    code: "kb_incomplete",
    message: "The knowledge base says the answer is not complete.",
};
pub const GAP_UNRECOGNIZED: Gap = Gap {
    code: "kb_gap_unrecognized",
    message: "The answer names a gap this tool does not know, so it counts as incomplete.",
};

/// Gaps of the answer that this tool knows. The first three say the answer cannot be trusted
/// (the policy or the snapshot changed), so every item is dropped with them; the rest only say
/// what is missing. `permission_unverified` is among the latter: the service returns only items
/// that passed its second permission check, and the gap says other data in the repository has a
/// stale check.
static BLOCKING: [Gap; 3] = [
    Gap {
        code: "kb_policy_changed",
        message: "The access policy changed while the knowledge base answered; nothing from it was used.",
    },
    Gap {
        code: "kb_snapshot_unavailable",
        message: "The snapshot for this revision is not available; nothing from the knowledge base was used.",
    },
    Gap {
        code: "kb_snapshot_fenced",
        message: "The snapshot for this revision was withdrawn; nothing from the knowledge base was used.",
    },
];
static INFORMATIVE: [Gap; 6] = [
    Gap {
        code: "kb_permission_unverified",
        message: "Some knowledge base data could not be verified and was left out by the service.",
    },
    Gap {
        code: "kb_item_unavailable",
        message: "The knowledge base left out an item it could not read.",
    },
    Gap {
        code: "kb_partial_history",
        message: "The knowledge base has only part of the history.",
    },
    Gap {
        code: "kb_excerpt_withheld",
        message: "Some excerpts were withheld from the recipients of this request.",
    },
    Gap {
        code: "kb_relations_unavailable",
        message: "Related items could not be looked up.",
    },
    Gap {
        code: "kb_relations_truncated",
        message: "More related items exist than were returned.",
    },
];

/// Gaps the transport script adds itself when it refuses to send.
const SCRIPT_GAPS: [&str; 2] = ["kb_endpoint_rejected", "kb_token_rejected"];

/// Whether `code` is a gap this tool or the transport script can print: what `check-draft
/// --kb` keeps out of a draft, since it describes the requester's run, not the change.
pub fn is_gap_code(code: &str) -> bool {
    let own = [
        UNAVAILABLE,
        ACCESS_DENIED,
        VERSION_MISMATCH,
        QUOTA_EXHAUSTED,
        BAD_RESPONSE,
        REVISION_MISMATCH,
        ITEMS_DROPPED,
        EXCERPT_OVER_LIMIT,
        INCOMPLETE,
        GAP_UNRECOGNIZED,
        request::NOT_SYNCED,
        request::REPO_NOT_MAPPED,
        request::REPO_AMBIGUOUS,
        request::CHECKOUT_NOT_TRUSTED,
        request::NOTHING_TO_QUERY,
        request::OBJECTS_TRUNCATED,
    ];
    own.iter()
        .chain(&BLOCKING)
        .chain(&INFORMATIVE)
        .any(|gap| gap.code == code)
        || SCRIPT_GAPS.contains(&code)
}

/// The request this answer is for: what the answer must agree with and how much it may hold.
#[derive(Debug)]
pub struct Asked {
    pub revision: String,
    pub as_of: Option<String>,
    /// The repository of the request; only known from a request file.
    pub repo: Option<Repo>,
    pub max_excerpt_chars: u32,
    pub audience: Use,
}

/// `{generation}`: the only part of a snapshot kept.
#[derive(Debug, Serialize, PartialEq, Eq)]
pub struct Snapshot {
    generation: u64,
}

#[derive(Debug, Serialize)]
pub struct Checked {
    /// `ok`, `partial` (usable, with gaps) or `failed` (nothing usable).
    pub status: &'static str,
    pub gaps: Vec<&'static Gap>,
    pub items: Vec<Item>,
    #[serde(skip_serializing_if = "Option::is_none")]
    revision: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    snapshot: Option<Snapshot>,
}

impl Checked {
    fn failed(gap: &'static Gap) -> Checked {
        Checked {
            status: "failed",
            gaps: vec![gap],
            items: Vec::new(),
            revision: None,
            snapshot: None,
        }
    }
}

/// The call never got an answer: the connection failed or timed out.
pub fn transport_failed() -> Checked {
    Checked::failed(&UNAVAILABLE)
}

/// An HTTP answer. `body` is `None` when it could not be read within the limit.
pub fn answered(asked: &Asked, status: u16, body: Option<&[u8]>) -> Checked {
    match status {
        200 => body.map_or_else(|| Checked::failed(&BAD_RESPONSE), |b| usable(asked, b)),
        408 | 500 | 502 | 503 | 504 => Checked::failed(&UNAVAILABLE),
        401 | 403 | 404 => Checked::failed(&ACCESS_DENIED),
        429 => Checked::failed(&QUOTA_EXHAUSTED),
        400 => Checked::failed(match error_code(body).as_deref() {
            Some("unsupported_schema_version") => &VERSION_MISMATCH,
            Some("unsupported_audience") => &ACCESS_DENIED,
            _ => &BAD_RESPONSE,
        }),
        _ => Checked::failed(&BAD_RESPONSE),
    }
}

/// `error.code` of an `error/v1` body (with the `message` it requires, never kept); `None` for
/// a body that is not one.
fn error_code(body: Option<&[u8]>) -> Option<String> {
    let value: Value = serde_json::from_slice(body?).ok()?;
    if value.get("schema")? != "error/v1" {
        return None;
    }
    let error = value.get("error")?;
    error.get("message")?.as_str().filter(|m| !m.is_empty())?;
    let code = error.get("code")?.as_str()?;
    Some(code.to_owned())
}

/// The parts of a 200 answer that the checks below rely on, each already checked.
struct Answer<'a> {
    snapshot: Option<Snapshot>,
    complete: bool,
    gaps: Vec<&'static Gap>,
    items: &'a [Value],
    revision: Option<String>,
}

/// The answer as the contract says it is, or the gap for what is wrong with it.
fn parse(body: &[u8]) -> Result<Value, &'static Gap> {
    let Ok(answer @ Value::Object(_)) = serde_json::from_slice::<Value>(body) else {
        return Err(&BAD_RESPONSE);
    };
    match answer.get("schema") {
        None => Err(&BAD_RESPONSE),
        Some(tag) if tag != SCHEMA => Err(&VERSION_MISMATCH),
        Some(_) => Ok(answer),
    }
}

fn fields(answer: &Value) -> Result<Answer<'_>, &'static Gap> {
    let complete = answer.get("complete").and_then(Value::as_bool);
    let items = answer.get("items").and_then(Value::as_array);
    match (
        snapshot(answer.get("snapshot")),
        complete,
        named_gaps(answer.get("gaps")),
        items,
        revision(answer.get("revision")),
    ) {
        (Some(snapshot), Some(complete), Some(gaps), Some(items), Some(revision)) => Ok(Answer {
            snapshot,
            complete,
            gaps,
            items,
            revision,
        }),
        _ => Err(&BAD_RESPONSE),
    }
}

/// A 200 answer.
fn usable(asked: &Asked, body: &[u8]) -> Checked {
    let value = match parse(body) {
        Ok(parsed) => parsed,
        Err(gap) => return Checked::failed(gap),
    };
    let answer = match fields(&value) {
        Ok(answer) => answer,
        Err(gap) => return Checked::failed(gap),
    };
    // The service ran out of time: the same as not answering, whatever else came with it.
    if says_deadline_exceeded(&value) {
        return Checked::failed(&UNAVAILABLE);
    }
    if answer
        .revision
        .as_deref()
        .is_some_and(|r| r != asked.revision)
    {
        return Checked::failed(&REVISION_MISMATCH);
    }
    let mut gaps = answer.gaps;
    if gaps
        .iter()
        .any(|gap| BLOCKING.iter().any(|b| b.code == gap.code))
    {
        return Checked {
            status: "failed",
            gaps,
            items: Vec::new(),
            revision: None,
            snapshot: None,
        };
    }
    if !answer.complete && gaps.is_empty() {
        gaps.push(&INCOMPLETE);
    }
    let (items, dropped, over_limit) = keep_items(asked, answer.items);
    gaps.extend(dropped.then_some(&ITEMS_DROPPED));
    gaps.extend(over_limit.then_some(&EXCERPT_OVER_LIMIT));
    Checked {
        status: if gaps.is_empty() { "ok" } else { "partial" },
        gaps,
        items,
        revision: answer.revision,
        snapshot: answer.snapshot,
    }
}

/// Whether the answer names `deadline_exceeded`, anywhere in its gap list.
fn says_deadline_exceeded(answer: &Value) -> bool {
    answer
        .get("gaps")
        .and_then(Value::as_array)
        .is_some_and(|list| list.iter().any(|name| name == "deadline_exceeded"))
}

/// `Some(None)` for `null`, `Some(Some(_))` for a snapshot, `None` for anything else.
fn snapshot(value: Option<&Value>) -> Option<Option<Snapshot>> {
    match value? {
        Value::Null => Some(None),
        Value::Object(map) => {
            let generation = map
                .get("generation")?
                .as_u64()
                .filter(|g| *g <= MAX_GENERATION)?;
            Some(Some(Snapshot { generation }))
        }
        _ => None,
    }
}

/// `Some(None)` when the answer has no revision, `Some(Some(_))` for a commit-style one.
fn revision(value: Option<&Value>) -> Option<Option<String>> {
    match value {
        None => Some(None),
        Some(Value::String(text)) if crate::draft::is_full_sha(text) => Some(Some(text.clone())),
        Some(_) => None,
    }
}

/// The gaps of the answer, each as one of the binary's own, without repeats and in the order
/// of the answer. Every name is checked, so a gap that says the answer cannot be trusted is
/// found wherever it stands; past `MAX_GAPS` only such gaps are kept and the rest count as one
/// the binary does not know. `None` when `gaps` is not a list of non-empty strings.
fn named_gaps(value: Option<&Value>) -> Option<Vec<&'static Gap>> {
    let list = value?.as_array()?;
    let mut gaps: Vec<&'static Gap> = Vec::new();
    let mut unknown = list.len() > MAX_GAPS;
    for (index, entry) in list.iter().enumerate() {
        let name = entry.as_str().filter(|n| !n.is_empty())?;
        let known = BLOCKING
            .iter()
            .chain(&INFORMATIVE)
            .find(|gap| gap.code.strip_prefix("kb_") == Some(name));
        match known {
            Some(gap) if index >= MAX_GAPS && !BLOCKING.contains(gap) => {}
            Some(gap) if !gaps.contains(&gap) => gaps.push(gap),
            Some(_) => {}
            None => unknown = true,
        }
    }
    gaps.extend(unknown.then_some(&GAP_UNRECOGNIZED));
    Some(gaps)
}

/// The items that pass, whether any was dropped, and whether an excerpt was cut for length.
/// The excerpt budget is shared by all items in order; an excerpt that does not fit is dropped
/// whole (a cut one could end in the middle of a secret) and so is every one after it.
fn keep_items(asked: &Asked, items: &[Value]) -> (Vec<Item>, bool, bool) {
    let expect = Expect {
        revision: &asked.revision,
        as_of: asked.as_of.as_deref(),
        repo: asked.repo.as_ref(),
    };
    let mut budget = u64::from(asked.max_excerpt_chars.min(MAX_EXCERPT_CHARS));
    let mut over_limit = false;
    let mut kept = Vec::new();
    let mut dropped = items.len() > MAX_ITEMS;
    for value in items.iter().take(MAX_ITEMS) {
        let Ok(found) = item::read(value, &expect, asked.audience) else {
            dropped = true;
            continue;
        };
        let item = match found.excerpt_chars().map(|n| n as u64) {
            Some(n) if !over_limit && n <= budget => {
                budget -= n;
                found
            }
            Some(_) => {
                over_limit = true;
                found.without_excerpt()
            }
            None => found,
        };
        kept.push(item);
    }
    (kept, dropped, over_limit)
}
