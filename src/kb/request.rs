//! The requests the transport script sends, as the binary prints them. Everything in a request
//! comes from the trusted config and from Git: the revision, the repository, the audience and
//! the recipients. The objects are paths and names found in Git at that revision. Nothing the
//! agent writes, no free text and no head-only name, goes into a request.
//!
//! A request follows `query-request/v1` of the knowledge platform contract.

use std::path::Path;

use serde::Serialize;
use serde_json::{Map, Value, json};

use super::config::{Config, RepoRef};

/// The most objects one request names.
pub const MAX_OBJECTS: usize = 50;

/// The one question `map` asks: fixed text, not typed by anyone.
pub const MAP_TEXT: &str = "Modules, components and ownership of this repository";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Purpose {
    Onboarding,
    Trace,
    Review,
}

impl Purpose {
    fn as_str(self) -> &'static str {
        match self {
            Purpose::Onboarding => "onboarding",
            Purpose::Trace => "trace",
            Purpose::Review => "review",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    File,
    Symbol,
}

impl Kind {
    fn as_str(self) -> &'static str {
        match self {
            Kind::File => "file",
            Kind::Symbol => "symbol",
        }
    }
}

/// A file path or a name that exists at the revision.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Object {
    pub kind: Kind,
    pub native_id: String,
}

/// What to ask: a full commit SHA that is known to the knowledge base's remote, and the objects
/// found at it.
#[derive(Debug)]
pub struct Query {
    pub purpose: Purpose,
    pub revision: String,
    pub objects: Vec<Object>,
    /// Objects were left out before they were collected (for example terms past the search
    /// limit), so the request must say so even when `objects` fits.
    pub truncated: bool,
}

/// One request and who may see what comes back: `internal` for the agent's own work, `outward`
/// for text that goes into a pull request.
#[derive(Debug, Serialize)]
pub struct Request {
    #[serde(rename = "use")]
    pub audience: &'static str,
    pub body: Value,
}

/// Why there is no (or no complete) request. `code` is stable.
#[derive(Debug, Serialize, PartialEq, Eq)]
pub struct Gap {
    pub code: &'static str,
    pub message: &'static str,
}

pub const NOT_SYNCED: Gap = Gap {
    code: "kb_not_synced",
    message: "The revision is not in the default branch of a mapped remote, so the knowledge base cannot know it. Fetch, run `git remote set-head <name> --auto`, or push to the default branch, then ask again.",
};
pub const REPO_NOT_MAPPED: Gap = Gap {
    code: "kb_repo_not_mapped",
    message: "No remote of this checkout is in the repos of the knowledge base config.",
};
pub const CHECKOUT_NOT_TRUSTED: Gap = Gap {
    code: "kb_checkout_not_trusted",
    message: "This checkout's top-level folder is not in the paths of its remote's mapping in the knowledge base config. If you trust this checkout, add that folder to the mapping's paths in kb.json.",
};
pub const REPO_AMBIGUOUS: Gap = Gap {
    code: "kb_repo_ambiguous",
    message: "The mapped remotes of this checkout stand for different repositories.",
};
pub const NOTHING_TO_QUERY: Gap = Gap {
    code: "kb_nothing_to_query",
    message: "No file or name of this inspection exists at the revision the knowledge base knows.",
};
pub const OBJECTS_TRUNCATED: Gap = Gap {
    code: "kb_objects_truncated",
    message: "More objects than one request may name; only the first ones were kept.",
};

/// What `--kb-request` prints when the client is on.
#[derive(Debug, Serialize)]
pub struct Plan<'a> {
    pub enabled: bool,
    pub endpoint: &'a str,
    pub token_file: &'a Path,
    pub deadline_ms: u32,
    pub requests: Vec<Request>,
    pub gaps: Vec<Gap>,
}

impl<'a> Plan<'a> {
    /// No request, only the reasons.
    pub fn gaps_only(config: &'a Config, gaps: Vec<Gap>) -> Plan<'a> {
        Plan::new(config, Vec::new(), gaps)
    }

    fn new(config: &'a Config, requests: Vec<Request>, gaps: Vec<Gap>) -> Plan<'a> {
        Plan {
            enabled: true,
            endpoint: &config.endpoint,
            token_file: &config.token_file,
            deadline_ms: config.deadline_ms,
            requests,
            gaps,
        }
    }

    /// The internal request, and for a review also the outward one when the config names an
    /// outward audience. Both name the same objects at the same revision.
    pub fn build(config: &'a Config, repo: &RepoRef, query: Query) -> Plan<'a> {
        let mut gaps = Vec::new();
        let mut objects = query.objects;
        if objects.len() > MAX_OBJECTS || query.truncated {
            objects.truncate(MAX_OBJECTS);
            gaps.push(OBJECTS_TRUNCATED);
        }
        let mut requests = vec![Request {
            audience: "internal",
            body: body(
                config,
                repo,
                &query.revision,
                query.purpose,
                &objects,
                &config.audience_internal,
            ),
        }];
        if let (Purpose::Review, Some(audience)) = (query.purpose, &config.audience_outward) {
            requests.push(Request {
                audience: "outward",
                body: body(
                    config,
                    repo,
                    &query.revision,
                    query.purpose,
                    &objects,
                    audience,
                ),
            });
        }
        Plan::new(config, requests, gaps)
    }
}

fn body(
    config: &Config,
    repo: &RepoRef,
    revision: &str,
    purpose: Purpose,
    objects: &[Object],
    audience: &str,
) -> Value {
    let mut body = Map::new();
    body.insert("schema".into(), json!("query-request/v1"));
    body.insert(
        "repo".into(),
        json!({
            "org": repo.org,
            "provider_instance": repo.provider_instance,
            "repository": repo.repository,
        }),
    );
    body.insert("revision".into(), json!(revision));
    if purpose == Purpose::Onboarding {
        body.insert("text".into(), json!(MAP_TEXT));
    }
    if !objects.is_empty() {
        let list: Vec<Value> = objects
            .iter()
            .map(|object| {
                json!({
                    "type": object.kind.as_str(),
                    "native_id": object.native_id,
                    "revision": revision,
                })
            })
            .collect();
        body.insert("objects".into(), Value::Array(list));
    }
    body.insert("purpose".into(), json!(purpose.as_str()));
    body.insert("audience".into(), json!(audience));
    body.insert(
        "recipients".into(),
        json!([{
            "type": "model",
            "provider": config.model.provider,
            "region": config.model.region,
        }]),
    );
    if let Some(chars) = config.max_excerpt_chars {
        body.insert("max_excerpt_chars".into(), json!(chars));
    }
    body.insert("deadline_ms".into(), json!(config.deadline_ms));
    Value::Object(body)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::kb::config::Model;
    use std::path::PathBuf;

    const SHA: &str = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";

    fn config(outward: Option<&str>, excerpt: Option<u32>) -> Config {
        Config {
            endpoint: "https://kb.example.invalid".to_owned(),
            token_file: PathBuf::from("/secrets/token"),
            repos: Vec::new(),
            model: Model {
                provider: "example-model".to_owned(),
                region: "example-region".to_owned(),
            },
            audience_internal: "self".to_owned(),
            audience_outward: outward.map(str::to_owned),
            deadline_ms: 650,
            max_excerpt_chars: excerpt,
        }
    }

    fn repo() -> RepoRef {
        RepoRef {
            org: "example-org".to_owned(),
            provider_instance: "scm.example.invalid".to_owned(),
            repository: "repo-17".to_owned(),
        }
    }

    fn query(purpose: Purpose, count: usize) -> Query {
        Query {
            purpose,
            revision: SHA.to_owned(),
            truncated: false,
            objects: (0..count)
                .map(|n| Object {
                    kind: Kind::Symbol,
                    native_id: format!("name{n}"),
                })
                .collect(),
        }
    }

    fn audiences(plan: &Plan<'_>) -> Vec<(&'static str, String)> {
        plan.requests
            .iter()
            .map(|r| {
                (
                    r.audience,
                    r.body["audience"].as_str().unwrap_or_default().to_owned(),
                )
            })
            .collect()
    }

    #[test]
    fn a_review_has_an_internal_and_an_outward_request_over_the_same_objects() {
        let cfg = config(Some("readers"), Some(800));
        let plan = Plan::build(&cfg, &repo(), query(Purpose::Review, 2));
        assert_eq!(
            audiences(&plan),
            [
                ("internal", "self".to_owned()),
                ("outward", "readers".to_owned())
            ]
        );
        let [internal, outward] = [&plan.requests[0].body, &plan.requests[1].body];
        assert_eq!(internal["objects"], outward["objects"]);
        assert_eq!(internal["revision"], json!(SHA));
        assert_eq!(internal["objects"][0]["revision"], json!(SHA));
        assert_eq!(internal["max_excerpt_chars"], 800);
        assert!(internal.get("text").is_none());
        assert!(plan.gaps.is_empty());
    }

    #[test]
    fn other_purposes_and_a_config_without_outward_have_one_request() {
        let cfg = config(Some("readers"), None);
        for purpose in [Purpose::Onboarding, Purpose::Trace] {
            let plan = Plan::build(&cfg, &repo(), query(purpose, 1));
            assert_eq!(audiences(&plan), [("internal", "self".to_owned())]);
        }
        let cfg = config(None, None);
        let plan = Plan::build(&cfg, &repo(), query(Purpose::Review, 1));
        assert_eq!(plan.requests.len(), 1);
        assert!(plan.requests[0].body.get("max_excerpt_chars").is_none());
    }

    #[test]
    fn map_carries_fixed_text_and_no_objects() {
        let cfg = config(None, None);
        let plan = Plan::build(&cfg, &repo(), query(Purpose::Onboarding, 0));
        let body = &plan.requests[0].body;
        assert_eq!(body["text"], MAP_TEXT);
        assert_eq!(body["purpose"], "onboarding");
        assert!(body.get("objects").is_none());
    }

    #[test]
    fn the_recipient_is_always_the_configured_model() {
        let cfg = config(None, None);
        let plan = Plan::build(&cfg, &repo(), query(Purpose::Trace, 1));
        assert_eq!(
            plan.requests[0].body["recipients"],
            json!([{"type": "model", "provider": "example-model", "region": "example-region"}])
        );
    }

    #[test]
    fn too_many_objects_are_cut_and_reported() {
        let cfg = config(None, None);
        let plan = Plan::build(&cfg, &repo(), query(Purpose::Trace, MAX_OBJECTS + 3));
        assert_eq!(
            plan.requests[0].body["objects"].as_array().map(Vec::len),
            Some(MAX_OBJECTS)
        );
        assert_eq!(plan.gaps, [OBJECTS_TRUNCATED]);
        let plan = Plan::build(&cfg, &repo(), query(Purpose::Trace, MAX_OBJECTS));
        assert!(plan.gaps.is_empty());
    }

    #[test]
    fn the_plan_names_the_endpoint_and_the_token_path_but_holds_no_secret() {
        let cfg = config(None, None);
        let plan = Plan::gaps_only(&cfg, vec![NOT_SYNCED]);
        let text = serde_json::to_string(&plan).expect("json");
        assert!(text.contains("\"endpoint\":\"https://kb.example.invalid\""));
        assert!(text.contains("\"token_file\":\"/secrets/token\""));
        assert!(text.contains("kb_not_synced"));
        assert!(plan.requests.is_empty());
    }
}
