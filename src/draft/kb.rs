//! `check-draft --kb FILE`: a draft must not repeat or point at what the knowledge base
//! returned. FILE is the saved output of `repo-context-review-kb`. Anything else fails closed:
//! a draft checked against a file that is not that output would pass for the wrong reason.

use std::io::Read;
use std::path::Path;

use serde_json::Value;

use crate::kb::check::MAX_BODY;

/// What the drafts are checked against: every item of every result, in order. Empty when the
/// knowledge base is off.
#[derive(Debug, Default)]
pub(super) struct Kb {
    #[expect(dead_code, reason = "read by the checks of the next phase")]
    items: Vec<KbItem>,
}

/// The parts of one item the checks read. Everything here is data from the knowledge base and
/// is never echoed in a problem line, apart from the start of the evidence ID.
#[derive(Debug)]
#[expect(dead_code, reason = "read by the checks of the next phase")]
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
    Ok(Kb { items })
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

/// One line per way `text` repeats or points at an item of `kb`. Code at `head`, or at `base`
/// when given, is what every reader of the pull request sees, so items for it are exempt.
pub(super) fn problems(_text: &str, _kb: &Kb, _head: &str, _base: Option<&str>) -> Vec<String> {
    Vec::new()
}
