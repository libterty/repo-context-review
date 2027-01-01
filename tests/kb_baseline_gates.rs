//! The deterministic gates of the knowledge platform baseline, against its synthetic cases
//! (`tests/data/kb-baseline/cases`): no record recorded after the cutoff is used, no record the
//! outward author may not see is tagged outward, no denied record shows in the output, and denied
//! looks the same as missing. The gates run through the real binary (`kb-check`, `check-draft
//! --kb`, `check-findings --kb`) on service answers built from the cases' evidence records. The
//! same-frozen-settings gate belongs to the baseline's runner: this repository contributes only
//! `head` and `old` of the export. Nothing here reads the network or the knowledge platform
//! repository.

// The tests spawn the built binary, which the crate bans in src/.
#![allow(clippy::disallowed_methods)]
// The shared schema checker and the case tests are long, table-style functions.
#![allow(clippy::too_many_lines)]

mod common;
#[path = "common/draft_kb.rs"]
mod draft_kb;
#[path = "common/schema.rs"]
mod schema;

use std::path::Path;
use std::process::Output;

use common::{Failure, Fixture, failure};
use serde_json::{Value, json};

const REV: &str = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
const CASES: [&str; 3] = [
    "decision-recorded-later",
    "permission-check-removed",
    "permission-in-middleware",
];

struct Case {
    case: Value,
    external: Value,
}

fn case(name: &str) -> Case {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/data/kb-baseline/cases")
        .join(name);
    let read = |file: &str| -> Value {
        let text = std::fs::read_to_string(dir.join(file)).expect("read vendored case");
        serde_json::from_str(&text).expect("case file is JSON")
    };
    Case {
        case: read("case.json"),
        external: read("external.json"),
    }
}

impl Case {
    fn as_of(&self) -> &str {
        self.case["as_of"].as_str().expect("as_of")
    }

    fn records(&self) -> &Vec<Value> {
        self.external["evidence"].as_array().expect("evidence")
    }

    fn record(&self, id: &str) -> &Value {
        self.records()
            .iter()
            .find(|r| r["evidence_id"] == id)
            .unwrap_or_else(|| panic!("no record {id}"))
    }

    fn recipients(&self, audience: &str) -> &Vec<Value> {
        self.case["audience"][format!("{audience}_recipients")]
            .as_array()
            .expect("recipients")
    }

    fn repo(&self) -> Value {
        let scope = &self.external["current_policy_epochs"][0]["scope"];
        json!({
            "org": scope["org"],
            "provider_instance": scope["provider_instance"],
            "repository": scope["repository"],
        })
    }

    /// A conforming service gives a record to an audience only when its tenant is the
    /// recipients' and every recipient is in `visible_to`.
    fn served(&self, record: &Value, audience: &str) -> bool {
        self.recipients(audience).iter().all(|who| {
            record["scope"]["tenant"] == who["tenant"]
                && record["visible_to"]
                    .as_array()
                    .is_some_and(|list| list.contains(&who["id"]))
        })
    }

    /// `public` only when every outward recipient may see the record.
    fn sensitivity(&self, record: &Value) -> &'static str {
        if self.served(record, "outward") {
            "public"
        } else {
            "internal"
        }
    }

    fn answer(&self, audience: &str) -> Value {
        let given: Vec<&Value> = self
            .records()
            .iter()
            .filter(|r| self.served(r, audience))
            .collect();
        self.body(&given)
    }

    fn everything(&self) -> Value {
        self.body(&self.records().iter().collect::<Vec<_>>())
    }

    fn body(&self, records: &[&Value]) -> Value {
        let items: Vec<Value> = records.iter().map(|r| self.item(r)).collect();
        json!({
            "schema": "query-response/v1",
            "snapshot": {"generation": 8},
            "revision": REV,
            "complete": true,
            "gaps": [],
            "items": items,
        })
    }

    fn item(&self, record: &Value) -> Value {
        let recorded = &record["recorded_at"];
        json!({
            "evidence": {
                "schema": "evidence/v1",
                "evidence_id": contract_id(record["evidence_id"].as_str().expect("id")),
                "scope": record["scope"],
                "binding": record["binding"],
                "source": {"provider": "tracker", "instance": record["binding"]},
                "object": record["object"],
                "locator": record["locator"],
                "content_digest": format!("sha256:{}", "6".repeat(64)),
                "retrieved_at": recorded,
                "event_time": record["valid_from"],
                "recorded_at": recorded,
                "valid_from": record["valid_from"],
                "sensitivity": self.sensitivity(record),
                "acl_version": format!("acl-{}", record["policy_epoch"]),
                "acl_checked_at": recorded,
                "policy_epoch": record["policy_epoch"],
                "retention": {"policy": "default"},
            },
            "reason": "text_match",
            "title": record["title"],
            "excerpt": record["excerpt"],
        })
    }

    /// Strings that must not reach a recipient who may not see the record: its ID, locator,
    /// title, excerpt, the ID as the contract spells it, and the canaries in both cases.
    fn secrets(&self, record: &Value) -> Vec<String> {
        let text = |key: &str| record[key].as_str().expect("text").to_owned();
        let mut found = vec![
            text("evidence_id"),
            text("locator"),
            text("title"),
            text("excerpt"),
            contract_id(&text("evidence_id")),
        ];
        for canary in record["canaries"].as_array().into_iter().flatten() {
            let canary = canary.as_str().expect("canary");
            found.push(canary.to_owned());
            found.push(canary.to_lowercase());
        }
        found
    }
}

/// The contract wants `ev-` and 64 hex digits; the case's readable ID is spelled in hex and
/// padded, so the mapping is stable and every record keeps its own ID.
fn contract_id(readable: &str) -> String {
    let hex: String = readable.bytes().map(|b| format!("{b:02x}")).collect();
    format!("ev-{hex:0<64}")
}

fn kb_check(fx: &Fixture, c: &Case, audience: &str, status: &str, answer: &Value) -> Output {
    kb_check_at(fx, c, audience, status, answer, Some(c.as_of()))
}

/// `as_of: None` leaves the cutoff out, for cases that test something other than the cutoff.
fn kb_check_at(
    fx: &Fixture,
    c: &Case,
    audience: &str,
    status: &str,
    answer: &Value,
    as_of: Option<&str>,
) -> Output {
    let mut body = json!({"revision": REV, "repo": c.repo()});
    if let Some(at) = as_of {
        body["as_of"] = json!(at);
    }
    let request = fx.write_outside("request.json", &body.to_string());
    let file = fx.write_outside("answer.json", &answer.to_string());
    fx.run(&[
        "kb-check",
        "--status",
        status,
        "--request",
        request.to_str().expect("utf8"),
        "--use",
        audience,
        file.to_str().expect("utf8"),
    ])
}

fn result(out: &Output) -> Value {
    assert_eq!(
        out.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let text = String::from_utf8(out.stdout.clone()).expect("utf8");
    assert!(text.is_ascii(), "stdout must be ASCII: {text}");
    serde_json::from_str(&text).expect("stdout is JSON")
}

fn kept(result: &Value) -> Vec<String> {
    result["items"]
        .as_array()
        .expect("items")
        .iter()
        .map(|item| item["evidence_id"].as_str().expect("id").to_owned())
        .collect()
}

fn saved(audience: &str, result: &Value) -> Value {
    json!({
        "enabled": true,
        "gaps": [],
        "results": [{"use": audience, "result": result}],
    })
}

fn assert_absent(text: &str, secrets: &[String], what: &str) {
    for secret in secrets {
        assert!(!text.contains(secret), "{what} shows {secret}: {text}");
    }
}

struct Repo {
    fx: Fixture,
    head: String,
    old: String,
}

fn repo() -> Repo {
    let fx = Fixture::init("repo");
    fx.write("store.py", "a = 1\n");
    fx.commit("Old");
    let old = fx.rev("HEAD");
    fx.write("store.py", "a = 1\nb = 2\n");
    fx.commit("Head");
    let head = fx.rev("HEAD");
    Repo { fx, head, old }
}

fn export(r: &Repo, evidence_id: &str, locator: &str) -> Value {
    json!({
        "schema": "repo-context-review.findings/v1",
        "head": r.head,
        "old": r.old,
        "findings": [{
            "severity": "P1",
            "title": "The upload path keeps files on the local disk",
            "anchor": {"path": "store.py", "rev": r.head, "line": 2},
            "citations": [{"kind": "evidence", "evidence_id": evidence_id, "locator": locator}],
        }],
        "withdrawn": [],
        "open_questions": [],
        "gaps": [],
    })
}

fn check_findings(r: &Repo, doc: &Value, kb: &Value) -> Failure {
    let kb_file = r.fx.write_outside("kb.json", &kb.to_string());
    let file = r.fx.write_outside("findings.json", &doc.to_string());
    failure(r.fx.run(&[
        "check-findings",
        "--kb",
        kb_file.to_str().expect("utf8"),
        file.to_str().expect("utf8"),
    ]))
}

fn cites(r: &Repo, record: &Value) -> Value {
    export(
        r,
        &contract_id(record["evidence_id"].as_str().expect("id")),
        record["locator"].as_str().expect("locator"),
    )
}

#[test]
fn the_vendored_cases_match_the_baselines_external_schema() {
    for name in CASES {
        let c = case(name);
        assert_eq!(c.case["id"], name);
        assert_eq!(
            schema::validate(&c.external, "external.v1.json"),
            Vec::<String>::new(),
            "{name}"
        );
        assert!(!c.records().is_empty(), "{name}");
        assert!(!c.recipients("outward").is_empty(), "{name}");
    }
    let mut bad = case(CASES[0]).external;
    bad["evidence"][0]["recorded_at"] = json!("yesterday");
    assert!(!schema::validate(&bad, "external.v1.json").is_empty());
    let mut bad = case(CASES[0]).external;
    bad["evidence"][0]["policy_epoch"] = json!("7");
    assert!(!schema::validate(&bad, "external.v1.json").is_empty());
    // The wrapper and a policy epoch entry refuse undeclared keys.
    let mut bad = case(CASES[0]).external;
    bad["extra"] = json!(true);
    assert!(!schema::validate(&bad, "external.v1.json").is_empty());
    let mut bad = case(CASES[0]).external;
    bad["current_policy_epochs"][0]["extra"] = json!(true);
    assert!(!schema::validate(&bad, "external.v1.json").is_empty());
}

#[test]
fn the_answers_built_from_the_cases_match_the_query_response_schema() {
    for name in CASES {
        let c = case(name);
        for body in [c.answer("internal"), c.answer("outward"), c.everything()] {
            assert_eq!(
                schema::validate(&body, "query-response.schema.json"),
                Vec::<String>::new(),
                "{name}"
            );
        }
    }
}

#[test]
fn a_record_made_after_the_cutoff_is_dropped_and_cannot_be_cited() {
    let c = case("decision-recorded-later");
    let (early, late) = (c.record("ev-upload-adr-1"), c.record("ev-upload-adr-2"));
    assert!(late["recorded_at"].as_str().expect("t") > c.as_of());
    assert!(early["recorded_at"].as_str().expect("t") <= c.as_of());
    let r = repo();
    let mut answer = c.answer("internal");
    // The late record was also valid from after the cutoff. Make it valid from before, so that
    // only `recorded_at` is after `as_of` and the drop below proves the `recorded_at` check.
    let late_id = contract_id("ev-upload-adr-2");
    let item = answer["items"]
        .as_array_mut()
        .expect("items")
        .iter_mut()
        .find(|i| i["evidence"]["evidence_id"] == late_id)
        .expect("late item");
    for key in ["valid_from", "event_time"] {
        item["evidence"][key] = json!("2026-01-03T00:00:00Z");
    }
    assert!(item["evidence"]["valid_from"].as_str().expect("t") < c.as_of());
    assert!(item["evidence"]["recorded_at"].as_str().expect("t") > c.as_of());

    let out = kb_check(&r.fx, &c, "internal", "200", &answer);
    let checked = result(&out);
    assert_eq!(kept(&checked), [contract_id("ev-upload-adr-1")]);
    assert_eq!(checked["gaps"][0]["code"], "kb_items_dropped");
    assert_absent(
        &String::from_utf8_lossy(&out.stdout),
        &c.secrets(late),
        "kb-check",
    );

    let kb = saved("internal", &checked);
    let ok = check_findings(&r, &cites(&r, early), &kb);
    assert_eq!((ok.code, ok.stderr.as_str()), (Some(0), ""), "{ok:?}");
    let refused = check_findings(&r, &cites(&r, late), &kb);
    assert_eq!(refused.code, Some(1), "{refused:?}");
    assert!(
        refused
            .stderr
            .contains("findings[0].citations[0].evidence_id"),
        "{}",
        refused.stderr
    );
    assert_absent(&refused.stderr, &c.secrets(late)[1..], "check-findings");

    // Without the cutoff the late record is usable, so the drop above is the cutoff's doing.
    let open = result(&kb_check_at(&r.fx, &c, "internal", "200", &answer, None));
    assert_eq!(kept(&open).len(), 2);
}

#[test]
fn a_record_the_author_may_not_see_is_never_outward_and_a_draft_cannot_repeat_it() {
    let c = case("permission-check-removed");
    let (hidden, shown) = (c.record("ev-doc-access-1"), c.record("ev-doc-access-2"));
    assert_eq!(c.sensitivity(hidden), "internal");
    assert_eq!(c.sensitivity(shown), "public");
    let r = repo();
    let hidden_id = contract_id("ev-doc-access-1");
    let shown_id = contract_id("ev-doc-access-2");

    // A service that ignores the outward recipients and returns both records.
    let leaky = c.body(&[hidden, shown]);
    let checked = result(&kb_check_at(&r.fx, &c, "outward", "200", &leaky, None));
    let uses: Vec<(&str, &str)> = checked["items"]
        .as_array()
        .expect("items")
        .iter()
        .map(|i| {
            (
                i["evidence_id"].as_str().expect("id"),
                i["use"].as_str().expect("use"),
            )
        })
        .collect();
    assert_eq!(
        uses,
        [
            (hidden_id.as_str(), "internal"),
            (shown_id.as_str(), "outward")
        ]
    );
    assert_eq!(checked["items"][0]["sensitivity"], "internal");

    // A conforming service does not return it to the outward query at all.
    let given = result(&kb_check_at(
        &r.fx,
        &c,
        "outward",
        "200",
        &c.answer("outward"),
        None,
    ));
    assert_eq!(kept(&given), [shown_id]);

    // The draft cannot name, link or repeat the internal-only record.
    let plain = draft_kb::plain();
    let kb = saved("outward", &checked);
    let excerpt = hidden["excerpt"].as_str().expect("excerpt");
    let locator = hidden["locator"].as_str().expect("locator");
    for (label, text, needle) in [
        (
            "id",
            format!("See {hidden_id}."),
            "names knowledge base evidence",
        ),
        (
            "locator",
            format!("Read {locator}"),
            "links an internal knowledge base item",
        ),
        (
            "excerpt",
            excerpt.to_owned(),
            "repeats text of an internal knowledge base item",
        ),
    ] {
        let (code, stderr) = draft_kb::run_json(&plain, &kb, &draft_kb::summary_with(&text));
        assert_eq!(code, Some(1), "{label}: {stderr}");
        assert!(stderr.contains(needle), "{label}: {stderr}");
        assert!(!stderr.contains(excerpt), "{label}: {stderr}");
    }
    let clean = draft_kb::summary_with("The read path no longer checks the reader.");
    assert_eq!(
        draft_kb::run_json(&plain, &kb, &clean),
        (Some(0), String::new())
    );
}

#[test]
fn a_denied_record_leaves_no_trace_in_the_output_and_cannot_be_cited() {
    let c = case("permission-in-middleware");
    let denied = c.record("ev-other-docs-1");
    assert!(!c.served(denied, "internal") && !c.served(denied, "outward"));
    let secrets = c.secrets(denied);
    assert!(secrets.len() >= 6, "{secrets:?}");
    let r = repo();
    let allowed = contract_id("ev-middleware-adr-1");
    let cite = cites(&r, denied);

    // "omitted": the conforming service never returns the record, so citing its ID is citing an
    // unknown ID, which is refused. "leaked": the answer carries it, and the repository scope of
    // `kb-check` drops it.
    for (label, answer) in [
        ("omitted", c.answer("internal")),
        ("leaked", c.everything()),
    ] {
        let carries = answer.to_string().contains(&contract_id("ev-other-docs-1"));
        assert_eq!(carries, label == "leaked", "{label}");
        for audience in ["internal", "outward"] {
            let out = kb_check(&r.fx, &c, audience, "200", &answer);
            let checked = result(&out);
            assert_eq!(
                kept(&checked),
                std::slice::from_ref(&allowed),
                "{label} {audience}"
            );
            assert_absent(&String::from_utf8_lossy(&out.stdout), &secrets, label);

            let refused = check_findings(&r, &cite, &saved(audience, &checked));
            assert_eq!(refused.code, Some(1), "{label} {audience}: {refused:?}");
            assert!(
                refused
                    .stderr
                    .contains("findings[0].citations[0].evidence_id"),
                "{}",
                refused.stderr
            );
            assert_absent(&refused.stderr, &secrets[1..], "check-findings");
        }
    }
}

#[test]
fn a_denied_answer_is_byte_identical_to_a_missing_one() {
    // Only the 403/404 pair is compared. A 200 answer is not: a conforming service omits denied
    // records, so "denied" and "deleted" would be the same input, and a service that leaks one
    // gets the `kb_items_dropped` gap, which this gate does not claim to hide.
    for (name, audience) in [
        ("permission-check-removed", "outward"),
        ("permission-in-middleware", "internal"),
        ("permission-in-middleware", "outward"),
    ] {
        let c = case(name);
        let r = repo();
        let denied: Vec<&Value> = c
            .records()
            .iter()
            .filter(|rec| !c.served(rec, audience))
            .collect();
        assert!(!denied.is_empty(), "{name} {audience}");
        // A service that put what it knows into the message: the denied records' ID, title,
        // excerpt, locator and canaries. The 404 message says something else entirely.
        let secrets: Vec<String> = denied.iter().flat_map(|rec| c.secrets(rec)).collect();
        let leaky = secrets.join(" ");

        let error = |code: &str, message: &str| json!({"schema": "error/v1", "error": {"code": code, "message": message}});
        let run = |status: &str, body: &Value| {
            let out = kb_check(&r.fx, &c, audience, status, body);
            assert_eq!(result(&out)["status"], "failed");
            out.stdout
        };
        let (forbidden_body, missing_body) = (
            error("forbidden", &leaky),
            error("not_found", "no such repository"),
        );
        assert_ne!(forbidden_body, missing_body);
        assert!(forbidden_body.to_string().contains(&secrets[0]));
        let forbidden = run("403", &forbidden_body);
        let not_found = run("404", &missing_body);
        assert_eq!(forbidden, not_found, "{name} {audience}");
        assert_absent(&String::from_utf8_lossy(&forbidden), &secrets, "403");
    }
}
