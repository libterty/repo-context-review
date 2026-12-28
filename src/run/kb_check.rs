//! `kb-check`: read the answer and the request it is for, and print what the agent may use.
//! Reads only the arguments, the request file and the answer; writes nothing and opens no
//! connection. A request file or an argument that is wrong is a usage error (the script is
//! wrong), but any answer, however broken, is a result with gaps: exit 0.

use std::io::Read;
use std::path::Path;

use serde_json::Value;

use super::Failure;
use crate::cli::KbCheck;
use crate::kb::check::{self, Asked, DEFAULT_EXCERPT_CHARS, MAX_BODY, MAX_EXCERPT_CHARS};
use crate::kb::item::{Repo, is_timestamp};
use crate::output;

/// The most bytes of a request file.
const MAX_REQUEST: usize = 64 * 1024;

pub fn run(args: &KbCheck) -> Result<String, Failure> {
    let asked = asked(args)?;
    let checked = match (args.transport_error, args.status) {
        (Some(_), _) | (None, None) => check::transport_failed(),
        (None, Some(status)) => {
            let body = read_body(args.path.as_deref());
            check::answered(&asked, status, body.as_deref())
        }
    };
    output::to_json(&checked)
        .map_err(|err| Failure::Runtime(format!("Cannot encode output: {err}")))
}

/// The answer, or `None` when it cannot be read within the limit: the caller treats that as
/// an answer that is not usable.
fn read_body(path: Option<&str>) -> Option<Vec<u8>> {
    match path {
        None | Some("-") => read_limited(std::io::stdin().lock(), MAX_BODY),
        Some(path) => read_limited(std::fs::File::open(path).ok()?, MAX_BODY),
    }
}

/// At most `max` bytes; `None` for more, or when the read fails.
fn read_limited(reader: impl Read, max: usize) -> Option<Vec<u8>> {
    let mut bytes = Vec::new();
    reader.take(max as u64 + 1).read_to_end(&mut bytes).ok()?;
    (bytes.len() <= max).then_some(bytes)
}

fn asked(args: &KbCheck) -> Result<Asked, Failure> {
    let mut asked = Asked {
        revision: args.revision.clone().unwrap_or_default(),
        as_of: None,
        repo: None,
        max_excerpt_chars: DEFAULT_EXCERPT_CHARS,
        audience: args.audience,
    };
    if let Some(path) = &args.request {
        read_request(path, &mut asked)?;
    }
    Ok(asked)
}

/// What the answer must agree with: `revision` (required), `repo` (when it has one), `as_of` and `max_excerpt_chars`.
fn read_request(path: &Path, asked: &mut Asked) -> Result<(), Failure> {
    let usage = |what: &str| Failure::Usage(format!("{}: {what}", path.display()));
    let file = std::fs::File::open(path).map_err(|err| usage(&format!("cannot read: {err}")))?;
    let bytes = read_limited(file, MAX_REQUEST).ok_or_else(|| usage("cannot read or too large"))?;
    let Ok(Value::Object(request)) = serde_json::from_slice(&bytes) else {
        return Err(usage("is not a JSON object"));
    };
    asked.revision = request
        .get("revision")
        .and_then(Value::as_str)
        .filter(|r| crate::draft::is_full_sha(r))
        .ok_or_else(|| usage("needs a `revision` that is a full SHA in lower case"))?
        .to_owned();
    if let Some(repo) = request.get("repo") {
        asked.repo = Some(read_repo(repo).ok_or_else(|| {
            usage("has a `repo` without `org`, `provider_instance` and `repository`")
        })?);
    }
    if let Some(as_of) = request.get("as_of") {
        let text = as_of.as_str().filter(|t| is_timestamp(t));
        asked.as_of = Some(
            text.ok_or_else(|| usage("has an `as_of` that is not YYYY-MM-DDTHH:MM:SSZ"))?
                .to_owned(),
        );
    }
    if let Some(chars) = request.get("max_excerpt_chars") {
        let chars = chars.as_u64().filter(|n| *n >= 1);
        let chars = chars
            .ok_or_else(|| usage("has a `max_excerpt_chars` that is not a positive integer"))?;
        asked.max_excerpt_chars = u32::try_from(chars)
            .unwrap_or(u32::MAX)
            .min(MAX_EXCERPT_CHARS);
    }
    Ok(())
}

/// The three names of a `repo`, each a non-empty string.
fn read_repo(value: &Value) -> Option<Repo> {
    let name = |key: &str| {
        value
            .get(key)
            .and_then(Value::as_str)
            .filter(|t| !t.is_empty())
            .map(str::to_owned)
    };
    Some(Repo {
        org: name("org")?,
        provider_instance: name("provider_instance")?,
        repository: name("repository")?,
    })
}
