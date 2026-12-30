//! The 1.0.0 JSON and CLI contract. The constants below are the frozen list: a key that is
//! missing from a report in the situation the docs name, a key the report has that is not
//! listed, or a table in either research doc that differs from the list, fails here. Adding a
//! key is a minor change and means adding it to the list and to both docs in the same commit.

// Table-style tests list many cases in one function, so they may run past the 50-line limit.
#![allow(clippy::too_many_lines)]

mod common;

use std::collections::BTreeSet;

use common::Fixture;
use serde_json::{Map, Value};

/// Top-level keys that are part of the contract.
const CONTRACT_KEYS: [&str; 27] = [
    "snapshot",
    "head",
    "old",
    "shallow",
    "plan",
    "untracked_count",
    "changed",
    "tickets",
    "project_context",
    "profile_rules",
    "security_review",
    "documents",
    "entry_candidates",
    "coverage",
    "hunks_old_new",
    "before_scan",
    "after_scan",
    "prior_commits_for_changed_paths",
    "prior_reverts_for_changed_paths",
    "terms",
    "other_file_hits",
    "tests_or_docs",
    "changed_file_hits",
    "call_candidates_hop_1",
    "call_candidates_hop_2",
    "call_candidates_hop_1_name_matched",
    "call_candidates_hop_2_name_matched",
];

/// Top-level keys that are informational: present, but not promised.
const INFORMATIVE_KEYS: [&str; 2] = ["areas", "base_tip"];

/// Counter keys, written `<counter>.<key>` as in the docs. `parse_errors` is the nested object.
const COUNTER_KEYS: [&str; 39] = [
    "coverage.regular_files",
    "coverage.filtered",
    "coverage.omitted_terms",
    "coverage.changed_skipped",
    "coverage.file_budget_skips",
    "coverage.omitted_hits",
    "coverage.match_lines",
    "coverage.bytes",
    "coverage.scanned",
    "coverage.missing_or_link",
    "coverage.oversize",
    "coverage.binary",
    "coverage.budget_skips",
    "coverage.non_utf8_paths",
    "coverage.long_terms_skipped",
    "coverage.hunks_name_collisions",
    "coverage.parse_errors",
    "project_context.coverage.manifest_count",
    "project_context.coverage.manifest_skips",
    "project_context.coverage.bytes",
    "project_context.coverage.scanned",
    "project_context.coverage.missing_or_link",
    "project_context.coverage.oversize",
    "project_context.coverage.binary",
    "project_context.coverage.budget_skips",
    "before_scan.bytes",
    "before_scan.scanned",
    "before_scan.oversize",
    "before_scan.binary",
    "before_scan.budget_skips",
    "before_scan.parse_errors",
    "after_scan.bytes",
    "after_scan.scanned",
    "after_scan.missing_or_link",
    "after_scan.oversize",
    "after_scan.binary",
    "after_scan.budget_skips",
    "after_scan.parse_errors",
    "project_context.coverage.invalid_json",
];

/// What `prior_reverts_for_changed_paths` reports as the match, lowercased.
const REVERT_WORDS: [&str; 5] = [
    "revert",
    "rollback",
    "incident",
    "hotfix",
    "this reverts commit",
];

/// The languages `parse_errors` may name, written `parse_errors.<language>` in the docs.
const PARSE_ERROR_LANGUAGES: [&str; 5] = ["python", "typescript", "javascript", "go", "rust"];

const FLAGS: [&str; 19] = [
    "--base",
    "--staged",
    "--worktree",
    "--head",
    "--term",
    "--ticket",
    "--focus",
    "--limit",
    "--plan",
    "--ascii",
    "--profile",
    "--kind",
    "--kb",
    "--kb-request",
    "--status",
    "--transport-error",
    "--request",
    "--revision",
    "--use",
];

fn set(items: &[&str]) -> BTreeSet<String> {
    items.iter().map(|item| (*item).to_owned()).collect()
}

fn keys_of(object: &Map<String, Value>) -> BTreeSet<String> {
    object.keys().cloned().collect()
}

// --- shapes --------------------------------------------------------------------------------

fn array<'a>(value: &'a Value, what: &str) -> &'a Vec<Value> {
    value
        .as_array()
        .unwrap_or_else(|| panic!("{what} is not an array: {value}"))
}

fn is_int(value: &Value) -> bool {
    value.is_u64() || value.is_i64()
}

/// `{total: int, items: [...]}` with every item accepted by `item`; returns the items.
fn shown<'a>(value: &'a Value, what: &str, item: fn(&Value, &str)) -> &'a Vec<Value> {
    let object = value
        .as_object()
        .unwrap_or_else(|| panic!("{what} is not an object: {value}"));
    assert_eq!(keys_of(object), set(&["total", "items"]), "{what}");
    assert!(is_int(&object["total"]), "{what}.total: {value}");
    let items = array(&object["items"], what);
    assert!(
        object["total"].as_u64() >= Some(items.len() as u64),
        "{what}: total below the items shown"
    );
    for entry in items {
        item(entry, what);
    }
    items
}

fn path(value: &Value, what: &str) {
    assert!(value.is_string(), "{what}: path {value}");
}

/// `[path: str, line: int, match: str]`
fn hit(value: &Value, what: &str) {
    let parts = array(value, what);
    assert_eq!(parts.len(), 3, "{what}: {value}");
    assert!(parts[0].is_string(), "{what}: {value}");
    assert!(
        is_int(&parts[1]) && parts[1].as_u64() >= Some(1),
        "{what}: {value}"
    );
    assert!(parts[2].is_string(), "{what}: {value}");
}

/// `[caller: str, callee: str, path: str, line: int]`
fn edge(value: &Value, what: &str) {
    let parts = array(value, what);
    assert_eq!(parts.len(), 4, "{what}: {value}");
    assert!(parts[..3].iter().all(Value::is_string), "{what}: {value}");
    assert!(
        is_int(&parts[3]) && parts[3].as_u64() >= Some(1),
        "{what}: {value}"
    );
}

/// `[commit: str, date: str, match: str]`: a short commit ID, its `YYYY-MM-DD` committer date
/// and the lowercase word or phrase that matched.
fn revert(value: &Value, what: &str) {
    let parts = array(value, what);
    assert_eq!(parts.len(), 3, "{what}: {value}");
    assert!(parts.iter().all(Value::is_string), "{what}: {value}");
    assert_eq!(parts[1].as_str().map(str::len), Some(10), "{what}: {value}");
    assert!(
        REVERT_WORDS.contains(&parts[2].as_str().unwrap_or_default()),
        "{what}: {value}"
    );
}

/// `{path: [[[lo, hi], ...], [[lo, hi], ...]]}`: old ranges, then new ranges.
fn hunks(value: &Value) {
    let object = value.as_object().expect("hunks_old_new is an object");
    for (name, sides) in object {
        let sides = array(sides, name);
        assert_eq!(sides.len(), 2, "{name}: {sides:?}");
        for side in sides {
            for range in array(side, name) {
                let range = array(range, name);
                assert_eq!(range.len(), 2, "{name}: {range:?}");
                assert!(range.iter().all(is_int), "{name}: {range:?}");
            }
        }
    }
}

fn one_of(value: &Value, allowed: &[&str]) -> bool {
    value.as_str().is_some_and(|text| allowed.contains(&text))
}

/// `profile_rules`: where the profiles came from, the checkout's remotes, the matching profiles
/// with their rule IDs, and how many profiles could not be read.
fn profile_rules(value: &Value) {
    let object = value.as_object().expect("profile_rules is an object");
    assert_eq!(
        keys_of(object),
        set(&["source", "repositories", "profiles", "unread"])
    );
    assert!(
        one_of(&object["source"], &["installed", "embedded", "given"]),
        "{value}"
    );
    let remotes = array(&object["repositories"], "repositories");
    assert!(remotes.iter().all(Value::is_string));
    assert!(is_int(&object["unread"]));
    for profile in array(&object["profiles"], "profiles") {
        let profile = profile.as_object().expect("profile");
        assert_eq!(
            keys_of(profile),
            set(&[
                "profile",
                "repository",
                "rules",
                "applicable",
                "applicable_by_path",
                "applicable_by_default",
                "not_active",
                "invalid_fields",
                "sections"
            ])
        );
        assert!(profile["profile"].is_string() && is_int(&profile["rules"]));
        assert!(profile["repository"].is_string() || profile["repository"].is_null());
        let applicable = array(&profile["applicable"], "applicable");
        assert!(applicable.iter().all(Value::is_string));
        let by_path = array(&profile["applicable_by_path"], "applicable_by_path");
        let by_default = array(&profile["applicable_by_default"], "applicable_by_default");
        assert!(by_path.iter().chain(by_default).all(Value::is_string));
        assert_eq!(by_path.len() + by_default.len(), applicable.len());
        assert!(
            by_path
                .iter()
                .chain(by_default)
                .all(|id| applicable.contains(id))
        );
        for skipped in array(&profile["not_active"], "not_active") {
            let skipped = skipped.as_object().expect("not_active item");
            assert_eq!(keys_of(skipped), set(&["id", "status"]));
            assert!(one_of(
                &skipped["status"],
                &["pending", "retired", "invalid"]
            ));
        }
        for field in array(&profile["invalid_fields"], "invalid_fields") {
            let field = field.as_object().expect("invalid_fields item");
            assert_eq!(keys_of(field), set(&["id", "key", "reason"]));
            assert!(field["key"].is_string() || field["key"].is_null());
            let reasons = ["malformed", "unknown_key", "repeated", "invalid_value"];
            assert!(one_of(&field["reason"], &reasons), "{field:?}");
        }
        for section in array(&profile["sections"], "sections") {
            let section = section.as_object().expect("sections item");
            assert_eq!(keys_of(section), set(&["heading", "mentions_changed"]));
            assert!(section["heading"].is_string() && section["mentions_changed"].is_boolean());
        }
    }
}

/// A counter object: every key is listed for `scope`, every value an integer except the
/// nested `parse_errors`, whose keys are the four languages.
fn counter(value: &Value, scope: &str, listed: &BTreeSet<String>) -> BTreeSet<String> {
    let object = value
        .as_object()
        .unwrap_or_else(|| panic!("{scope} is not an object: {value}"));
    let mut seen = BTreeSet::new();
    for (key, entry) in object {
        let full = format!("{scope}.{key}");
        assert!(listed.contains(&full), "unlisted counter {full}");
        if key == "parse_errors" {
            let nested = entry.as_object().expect("parse_errors is an object");
            assert!(!nested.is_empty(), "{full} appears only with a failure");
            for (language, count) in nested {
                assert!(
                    PARSE_ERROR_LANGUAGES.contains(&language.as_str()),
                    "{full}.{language}"
                );
                assert!(
                    is_int(count) && count.as_u64() >= Some(1),
                    "{full}.{language}"
                );
            }
        } else {
            assert!(is_int(entry), "{full}: {entry}");
        }
        seen.insert(full);
    }
    seen
}

fn require(seen: &BTreeSet<String>, keys: &[&str], scope: &str) {
    for key in keys {
        assert!(
            seen.contains(&format!("{scope}.{key}")),
            "{scope}.{key} missing: {seen:?}"
        );
    }
}

/// Checks a whole report against the contract and returns the top-level keys and the counter
/// keys it had. `review` reports skip the early-return rules in the caller.
fn check(report: &Value) -> (BTreeSet<String>, BTreeSet<String>) {
    let object = report.as_object().expect("report is an object");
    let contract = set(&CONTRACT_KEYS);
    let informative = set(&INFORMATIVE_KEYS);
    let listed_counters = set(&COUNTER_KEYS);
    let top = keys_of(object);
    for key in &top {
        assert!(
            contract.contains(key) || informative.contains(key),
            "top-level key {key} is not in the contract"
        );
    }
    assert!(object["snapshot"].is_string() && object["head"].is_string());
    assert!(object["shallow"].is_boolean());
    if let Some(old) = object.get("old") {
        assert!(old.is_string());
    }
    // Written only when the plan is not basic.
    if let Some(plan) = object.get("plan") {
        assert_eq!(plan, "advanced");
    }
    if let Some(count) = object.get("untracked_count") {
        assert!(is_int(count));
    }
    if let Some(tip) = object.get("base_tip") {
        assert!(tip.is_string());
    }
    for key in ["changed", "documents", "entry_candidates"] {
        if let Some(value) = object.get(key) {
            shown(value, key, path);
        }
    }
    if let Some(areas) = object.get("areas") {
        for row in array(areas, "areas") {
            let row = array(row, "areas");
            assert!(
                row.len() == 2 && row[0].is_string() && is_int(&row[1]),
                "{row:?}"
            );
        }
    }
    if let Some(tickets) = object.get("tickets") {
        let tickets = tickets.as_object().expect("tickets");
        assert_eq!(
            keys_of(tickets),
            set(&["status", "source", "checks", "items"])
        );
        assert!(tickets["status"].is_string() && tickets["source"].is_string());
        for list in ["checks", "items"] {
            assert!(array(&tickets[list], list).iter().all(Value::is_string));
        }
    }
    let mut counters = BTreeSet::new();
    if let Some(context) = object.get("project_context") {
        let context = context.as_object().expect("project_context");
        assert_eq!(
            keys_of(context),
            set(&["languages", "manifests", "signals", "coverage"])
        );
        for language in array(&context["languages"], "languages") {
            let language = language.as_object().expect("language");
            assert_eq!(keys_of(language), set(&["name", "files", "example"]));
            assert!(language["name"].is_string() && language["example"].is_string());
            assert!(is_int(&language["files"]));
        }
        shown(&context["manifests"], "manifests", path);
        shown(&context["signals"], "signals", |signal, _| {
            let signal = signal.as_object().expect("signal");
            let keys = keys_of(signal);
            assert!(
                keys == set(&["kind", "name", "path", "evidence"])
                    || keys == set(&["kind", "name", "path", "evidence", "line"]),
                "{keys:?}"
            );
            assert!(signal.values().take(4).all(|v| v.is_string() || is_int(v)));
            assert!(signal.get("line").is_none_or(is_int));
        });
        let seen = counter(
            &context["coverage"],
            "project_context.coverage",
            &listed_counters,
        );
        require(
            &seen,
            &["manifest_count", "manifest_skips"],
            "project_context.coverage",
        );
        counters.extend(seen);
    }
    if let Some(rules) = object.get("profile_rules") {
        profile_rules(rules);
    }
    if let Some(review) = object.get("security_review") {
        let review = review.as_object().expect("security_review");
        assert_eq!(
            keys_of(review),
            set(&[
                "status",
                "checks",
                "dependency_changes",
                "deployment_changes"
            ])
        );
        assert!(review["status"].is_string());
        assert!(
            array(&review["checks"], "checks")
                .iter()
                .all(Value::is_string)
        );
        shown(&review["dependency_changes"], "dependency_changes", path);
        shown(&review["deployment_changes"], "deployment_changes", path);
    }
    if let Some(value) = object.get("hunks_old_new") {
        hunks(value);
    }
    for scope in ["coverage", "before_scan", "after_scan"] {
        if let Some(value) = object.get(scope) {
            counters.extend(counter(value, scope, &listed_counters));
        }
    }
    if let Some(commits) = object.get("prior_commits_for_changed_paths") {
        assert!(array(commits, "prior_commits").iter().all(Value::is_string));
    }
    // Written only by `review --plan advanced`.
    if let Some(value) = object.get("prior_reverts_for_changed_paths") {
        assert_eq!(object.get("plan"), Some(&Value::from("advanced")));
        shown(value, "prior_reverts_for_changed_paths", revert);
    }
    if let Some(terms) = object.get("terms") {
        assert!(array(terms, "terms").iter().all(Value::is_string));
    }
    for key in ["other_file_hits", "tests_or_docs", "changed_file_hits"] {
        if let Some(value) = object.get(key) {
            shown(value, key, hit);
        }
    }
    for key in ["call_candidates_hop_1", "call_candidates_hop_2"] {
        let marked = format!("{key}_name_matched");
        assert_eq!(
            object.contains_key(key),
            object.contains_key(&marked),
            "{marked}"
        );
        if let Some(value) = object.get(key) {
            let edges = shown(value, key, edge);
            // Every marked edge is one of the hop's edges, so no more are found or shown.
            let names = shown(&object[&marked], &marked, edge);
            assert!(object[&marked]["total"].as_u64() <= value["total"].as_u64());
            assert!(names.len() <= edges.len(), "{marked}");
        }
    }
    (top, counters)
}

fn has(report: &Value, keys: &[&str]) {
    for key in keys {
        assert!(report.get(key).is_some(), "{key} missing: {report}");
    }
}

fn lacks(report: &Value, keys: &[&str]) {
    for key in keys {
        assert!(report.get(key).is_none(), "{key} present");
    }
}

// --- reports -------------------------------------------------------------------------------

#[test]
fn map_and_trace_follow_the_contract() {
    let fx = Fixture::payment();
    let map = fx.call(&["map"]);
    check(&map);
    has(
        &map,
        &[
            "snapshot",
            "head",
            "shallow",
            "untracked_count",
            "project_context",
            "coverage",
        ],
    );
    has(&map, &["terms", "areas", "entry_candidates", "documents"]);
    lacks(
        &map,
        &[
            "old",
            "changed",
            "profile_rules",
            "tickets",
            "security_review",
            "hunks_old_new",
        ],
    );
    lacks(
        &map,
        &[
            "before_scan",
            "after_scan",
            "other_file_hits",
            "call_candidates_hop_1",
        ],
    );
    let seen = counter(&map["coverage"], "coverage", &set(&COUNTER_KEYS));
    require(
        &seen,
        &["regular_files", "filtered", "omitted_terms"],
        "coverage",
    );

    let pinned = fx.call(&["map", "--head", "main"]);
    check(&pinned);
    lacks(&pinned, &["untracked_count"]);

    let trace = fx.call(&["trace", "payable_cents", "--head", "main"]);
    let (_, counters) = check(&trace);
    has(
        &trace,
        &[
            "other_file_hits",
            "tests_or_docs",
            "changed_file_hits",
            "call_candidates_hop_1",
            "call_candidates_hop_2",
        ],
    );
    require(
        &counters,
        &[
            "file_budget_skips",
            "omitted_hits",
            "match_lines",
            "bytes",
            "scanned",
        ],
        "coverage",
    );
    assert!(
        !trace["call_candidates_hop_1"]["items"]
            .as_array()
            .expect("items")
            .is_empty()
    );
}

#[test]
fn review_base_follows_the_contract() {
    let fx = Fixture::payment();
    let report = fx.call(&["review", "--base", "main"]);
    let (_, counters) = check(&report);
    has(
        &report,
        &[
            "old",
            "changed",
            "profile_rules",
            "security_review",
            "hunks_old_new",
            "before_scan",
            "after_scan",
        ],
    );
    has(
        &report,
        &["prior_commits_for_changed_paths", "terms", "base_tip"],
    );
    lacks(&report, &["untracked_count", "tickets"]);
    require(&counters, &["changed_skipped"], "coverage");
    require(&counters, &["bytes", "scanned"], "before_scan");
    require(&counters, &["bytes", "scanned"], "after_scan");
}

#[test]
fn review_staged_and_worktree_follow_the_contract() {
    let fx = Fixture::payment();
    let staged = fx.call(&["review", "--staged", "--ticket", "https://example.com/1"]);
    check(&staged);
    assert_eq!(staged["snapshot"], "INDEX");
    has(&staged, &["tickets", "changed", "hunks_old_new"]);
    lacks(&staged, &["untracked_count", "base_tip"]);

    let worktree = fx.call(&["review", "--worktree"]);
    check(&worktree);
    assert_eq!(worktree["snapshot"], "WORKTREE");
    has(
        &worktree,
        &["untracked_count", "changed", "security_review"],
    );
}

#[test]
fn an_empty_review_stops_after_the_changed_list() {
    let fx = Fixture::payment();
    let empty = fx.call(&[
        "review",
        "--base",
        "HEAD",
        "--ticket",
        "https://example.com/1",
    ]);
    let (top, counters) = check(&empty);
    assert_eq!(
        top,
        set(&[
            "snapshot", "head", "shallow", "old", "base_tip", "changed", "tickets"
        ])
    );
    assert!(counters.is_empty());
    assert_eq!(empty["changed"]["total"], 0);
    let worktree = fx.call(&["review", "--worktree"]);
    assert!(worktree.get("changed").is_some());
}

#[test]
fn a_file_that_does_not_parse_is_counted_per_language() {
    // The event fixture stages a malformed test.py.
    let fx = Fixture::event();
    let report = fx.call(&["review", "--staged"]);
    let (_, counters) = check(&report);
    assert!(counters.contains("after_scan.parse_errors"), "{counters:?}");
    assert_eq!(report["after_scan"]["parse_errors"]["python"], 1);
    assert!(report["before_scan"].get("parse_errors").is_none());
    assert!(counters.contains("coverage.parse_errors"), "{counters:?}");
}

#[test]
fn the_other_counters_appear_when_they_happen() {
    let fx = Fixture::init("repo");
    fx.write("package.json", "not json");
    fx.write("main.py", "def run():\n    pass\n");
    fx.write("data.txt", "a\u{0}b");
    fx.commit("seed");
    fx.write("main.py", "def run():\n    return 1\n");
    fx.stage_raw("100644", b"\xff.py", b"def other():\n    pass\n");
    let report = fx.call(&["review", "--worktree", "--term", "run"]);
    let (_, counters) = check(&report);
    require(
        &counters,
        &["invalid_json", "manifest_count"],
        "project_context.coverage",
    );
    require(&counters, &["binary"], "coverage");
    // Windows passes command-line arguments as UTF-16, so the fixture's `\xff.py` reaches git as
    // a valid U+FFFD name there and no path is counted. Only Unix can stage the raw byte.
    if cfg!(unix) {
        require(&counters, &["non_utf8_paths"], "coverage");
        assert_eq!(report["coverage"]["non_utf8_paths"], 1);
    } else {
        assert!(report["coverage"].get("non_utf8_paths").is_none());
    }
    assert!(report["coverage"].get("long_terms_skipped").is_none());
}

#[test]
fn every_top_level_key_shows_up_in_some_report() {
    let fx = Fixture::payment();
    let mut seen = BTreeSet::new();
    for args in [
        &["map"][..],
        &["review", "--base", "main"],
        &["review", "--staged", "--ticket", "https://example.com/1"],
        &["map", "--plan", "advanced"],
        &["review", "--base", "main", "--plan", "advanced"],
    ] {
        seen.extend(check(&fx.call(args)).0);
    }
    let mut all = set(&CONTRACT_KEYS);
    all.extend(set(&INFORMATIVE_KEYS));
    assert_eq!(seen, all);
}

// --- plans ---------------------------------------------------------------------------------

fn stdout_of(fx: &Fixture, args: &[&str]) -> String {
    let out = fx.run(args);
    assert_eq!(
        out.status.code(),
        Some(0),
        "{args:?}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8(out.stdout).expect("utf8 stdout")
}

const PLAN_LINE: &str = "\"plan\": \"advanced\",";

#[test]
fn basic_is_the_default_plan_and_prints_the_same_bytes() {
    let fx = Fixture::payment();
    for args in [
        &["map"][..],
        &["trace", "payable_cents", "--head", "main"],
        &["review", "--base", "main"],
        &["review", "--base", "HEAD"],
        &["review", "--staged", "--ticket", "https://example.com/1"],
        &["review", "--worktree"],
    ] {
        let default = stdout_of(&fx, args);
        let basic = stdout_of(&fx, &[args, &["--plan", "basic"]].concat());
        assert_eq!(default, basic, "{args:?}");
        assert!(!default.contains("\"plan\""), "{args:?}: {default}");
    }
}

/// Keys that `--plan advanced` adds to a review, after `plan` itself.
const ADVANCED_REVIEW_KEYS: [&str; 1] = ["prior_reverts_for_changed_paths"];

#[test]
fn the_advanced_plan_only_adds_the_plan_key_to_map_and_trace() {
    let fx = Fixture::payment();
    for args in [
        &["map"][..],
        &["trace", "payable_cents", "--head", "main"],
        // An empty review stops early; only the plan key is added.
        &["review", "--base", "HEAD"],
    ] {
        let basic = stdout_of(&fx, args);
        let advanced = stdout_of(&fx, &[args, &["--plan", "advanced"]].concat());
        let report: Value = serde_json::from_str(&advanced).expect("JSON");
        check(&report);
        assert_eq!(report["plan"], "advanced", "{args:?}");
        let marked: Vec<&str> = advanced
            .lines()
            .filter(|line| line.trim() == PLAN_LINE)
            .collect();
        assert_eq!(marked.len(), 1, "{args:?}: {advanced}");
        let without: String = advanced
            .split_inclusive('\n')
            .filter(|line| line.trim() != PLAN_LINE)
            .collect();
        assert_eq!(without, basic, "{args:?}");
    }
}

#[test]
fn the_advanced_plan_only_adds_keys_to_a_review() {
    let fx = Fixture::payment();
    for args in [
        &["review", "--base", "main"][..],
        &["review", "--staged"],
        &["review", "--worktree"],
    ] {
        let basic: Value = serde_json::from_str(&stdout_of(&fx, args)).expect("JSON");
        let mut advanced: Value =
            serde_json::from_str(&stdout_of(&fx, &[args, &["--plan", "advanced"]].concat()))
                .expect("JSON");
        check(&advanced);
        let object = advanced.as_object_mut().expect("object");
        assert_eq!(object.shift_remove("plan"), Some(Value::from("advanced")));
        for key in ADVANCED_REVIEW_KEYS {
            assert!(object.shift_remove(key).is_some(), "{args:?}: {key}");
        }
        // Same keys in the same order with the same values.
        let order = |value: &Value| -> Vec<String> {
            value.as_object().expect("object").keys().cloned().collect()
        };
        assert_eq!(order(&advanced), order(&basic), "{args:?}");
        assert_eq!(advanced, basic, "{args:?}");
    }
}

#[test]
fn the_last_plan_given_wins() {
    let fx = Fixture::minimal();
    let report = fx.call(&["map", "--plan", "basic", "--plan", "advanced"]);
    assert_eq!(report["plan"], "advanced");
    let report = fx.call(&["map", "--plan", "advanced", "--plan", "basic"]);
    assert!(report.get("plan").is_none());
}

// --- CLI -----------------------------------------------------------------------------------

#[test]
fn exit_codes_are_0_for_success_1_for_a_failed_run_and_2_for_bad_arguments() {
    let fx = Fixture::minimal();
    assert_eq!(fx.call_fail(&["map"]).code, Some(0));
    assert_eq!(fx.call_fail(&["--version"]).code, Some(0));
    assert_eq!(
        fx.call_fail(&["map", "--head", "no-such-ref"]).code,
        Some(1)
    );
    assert_eq!(
        fx.call_fail(&["review", "--base", "no-such-ref"]).code,
        Some(1)
    );
    let plain = Fixture::plain("plain");
    assert_eq!(plain.call_fail(&["map"]).code, Some(1));
    // Usage errors, from clap and from the cross-checks.
    assert_eq!(fx.call_fail(&["review"]).code, Some(2));
    assert_eq!(fx.call_fail(&["map", "--limit", "0"]).code, Some(2));
    assert_eq!(fx.call_fail(&["map", "--limit", "201"]).code, Some(2));
    assert_eq!(
        fx.call_fail(&["review", "--staged", "--worktree"]).code,
        Some(2)
    );
    assert_eq!(fx.call_fail(&["trace"]).code, Some(2));
    assert_eq!(
        fx.call_fail(&["map", "--ticket", "https://example.com/1"])
            .code,
        Some(2)
    );
    assert_eq!(fx.call_fail(&["bogus"]).code, Some(2));
}

#[test]
fn limit_accepts_1_to_200_and_changed_lists_at_least_50() {
    let fx = Fixture::init("repo");
    let names: Vec<String> = (0..60).map(|i| format!("f{i:02}.txt")).collect();
    for name in &names {
        fx.write(name, "a\n");
    }
    fx.commit("base");
    for name in &names {
        fx.write(name, "b\n");
    }
    let small = fx.call(&["review", "--worktree", "--limit", "1"]);
    assert_eq!(
        small["changed"]["items"].as_array().expect("items").len(),
        50
    );
    assert_eq!(small["changed"]["total"], 60);
    assert_eq!(
        small["documents"]["items"].as_array().expect("items").len(),
        0
    );
    let large = fx.call(&["review", "--worktree", "--limit", "200"]);
    assert_eq!(
        large["changed"]["items"].as_array().expect("items").len(),
        60
    );
    assert_eq!(fx.call_fail(&["map", "--limit", "1"]).code, Some(0));
    assert_eq!(fx.call_fail(&["map", "--limit", "200"]).code, Some(0));
    let default = fx.call(&["map"]);
    assert_eq!(
        default["entry_candidates"]["items"]
            .as_array()
            .expect("items")
            .len(),
        0
    );
}

#[test]
fn the_documented_limits_match_the_code() {
    use repo_context_review::{blobs, terms, tickets};
    assert_eq!(blobs::LIMIT, 512 * 1024);
    assert_eq!(blobs::BUDGET, 32 * 1024 * 1024);
    assert_eq!(terms::MAX_TERMS, 32);
    assert_eq!(tickets::LIMIT, 10);
    assert_eq!(tickets::MAX_LENGTH, 2048);
    assert_eq!(repo_context_review::cli::TERM_LENGTH, 200);
    assert_eq!(repo_context_review::git::REVERT_SCAN, 1000);
    use repo_context_review::profile_rules::discover;
    assert_eq!(discover::MAX_PROFILES, 100);
    assert_eq!(discover::MAX_BYTES, 512 * 1024);
    assert_eq!(repo_context_review::profile_rules::MENTION_PATHS, 60);
    use repo_context_review::diagram as d;
    assert_eq!(d::MAX_INPUT, 64 * 1024);
    assert_eq!(
        [d::MAX_BLOCKS, d::MAX_NODES, d::MAX_EDGES, d::MAX_SUBGRAPHS],
        [10, 40, 50, 12]
    );
    assert_eq!([d::MAX_PARTICIPANTS, d::MAX_MESSAGES], [20, 100]);
    assert_eq!([d::MAX_ENTITIES, d::MAX_RELATIONSHIPS], [30, 60]);
}

// --- the docs ------------------------------------------------------------------------------

const DOCS: [&str; 2] = [
    "docs/reference/json-and-cli.md",
    "docs/reference/json-and-cli.zh-TW.md",
];

fn contract_text(file: &str) -> String {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(file);
    // A Windows checkout may have CRLF line endings.
    std::fs::read_to_string(path)
        .unwrap_or_else(|err| panic!("{file}: {err}"))
        .replace("\r\n", "\n")
}

/// The first-column keys of the contract tables.
fn documented_keys(file: &str) -> Vec<String> {
    contract_text(file)
        .lines()
        .filter_map(|line| {
            let cell = line.strip_prefix("| `")?;
            let (key, rest) = cell.split_once('`')?;
            rest.trim_start().starts_with('|').then(|| key.to_owned())
        })
        .collect()
}

fn documented(file: &str) -> [BTreeSet<String>; 4] {
    let keys = documented_keys(file);
    let unique: BTreeSet<String> = keys.iter().cloned().collect();
    assert_eq!(unique.len(), keys.len(), "{file}: a key is listed twice");
    let mut top = BTreeSet::new();
    let mut counters = BTreeSet::new();
    let mut languages = BTreeSet::new();
    let mut flags = BTreeSet::new();
    for key in keys {
        if key.starts_with("--") {
            flags.insert(key);
        } else if let Some(language) = key.strip_prefix("parse_errors.") {
            languages.insert(language.to_owned());
        } else if key.contains('.') {
            counters.insert(key);
        } else {
            top.insert(key);
        }
    }
    [top, counters, languages, flags]
}

#[test]
fn both_docs_list_the_frozen_top_level_keys() {
    let mut expected = set(&CONTRACT_KEYS);
    expected.extend(set(&INFORMATIVE_KEYS));
    for file in DOCS {
        assert_eq!(documented(file)[0], expected, "{file}");
    }
}

#[test]
fn both_docs_list_the_frozen_counters() {
    for file in DOCS {
        let [_, counters, languages, _] = documented(file);
        assert_eq!(counters, set(&COUNTER_KEYS), "{file}");
        assert_eq!(languages, set(&PARSE_ERROR_LANGUAGES), "{file}");
    }
}

#[test]
fn both_docs_list_the_flags() {
    for file in DOCS {
        assert_eq!(documented(file)[3], set(&FLAGS), "{file}");
    }
}

/// The table rows (lines starting with `|`) from `heading` up to the next heading of the same or a
/// higher level, so a number elsewhere in the document cannot stand in for a removed row.
fn table_rows(file: &str, heading: &str) -> String {
    let text = contract_text(file);
    let level = heading.chars().take_while(|c| *c == '#').count();
    let mut lines = text.lines().skip_while(|line| line.trim_end() != heading);
    assert!(lines.next().is_some(), "{file} has no `{heading}` section");
    lines
        .take_while(|line| {
            let hashes = line.chars().take_while(|c| *c == '#').count();
            !(hashes > 0 && hashes <= level && line[hashes..].starts_with(' '))
        })
        .filter(|line| line.starts_with('|'))
        .collect::<Vec<_>>()
        .join("\n")
}

#[test]
fn both_docs_state_the_limits_and_exit_codes() {
    for file in DOCS {
        let cli = table_rows(file, "## CLI");
        for needle in [
            "60", "32", "5,000", "512 KiB", "32 MiB", "100", "3,000", "200", "2048", "50", "1,000",
        ] {
            assert!(cli.contains(needle), "{file}: the CLI tables lack {needle}");
        }
        for code in ["| 0 |", "| 1 |", "| 2 |"] {
            assert!(cli.contains(code), "{file}: no exit code row {code}");
        }
        // The diagram limits, written as 40, 50, 12 or 40、50、12.
        let diagram = table_rows(file, "### `diagram`");
        assert!(diagram.contains("64 KiB"), "{file}: no diagram input limit");
        assert!(
            diagram.contains("40, 50, 12") || diagram.contains("40、50、12"),
            "{file}: no flowchart limits"
        );
        assert!(
            contract_text(file).contains("call_candidates_hop_1"),
            "{file}"
        );
    }
}

// --- list-profiles -------------------------------------------------------------------------

/// Checks one `list-profiles` document: `source`, `profiles` and `unread`, each profile with
/// exactly four keys, and a `researched` that is null or `{commit, date}`.
fn listing(value: &Value) {
    let object = value.as_object().expect("object");
    assert_eq!(keys_of(object), set(&["source", "profiles", "unread"]));
    assert!(one_of(
        &object["source"],
        &["installed", "embedded", "given"]
    ));
    assert!(is_int(&object["unread"]));
    for profile in array(&object["profiles"], "profiles") {
        let profile = profile.as_object().expect("profile");
        assert_eq!(
            keys_of(profile),
            set(&["profile", "repositories", "researched", "invalid_fields"])
        );
        match &profile["researched"] {
            Value::Null => {}
            Value::Object(found) => assert_eq!(keys_of(found), set(&["commit", "date"])),
            other => panic!("researched: {other}"),
        }
    }
}

/// `list-profiles`, since 1.7.0, is its own document and is documented in both languages.
#[test]
#[allow(clippy::disallowed_methods)] // writes a synthetic profile
fn list_profiles_follows_the_contract() {
    let fx = Fixture::plain("plain");
    let root = fx.tempdir().join("checkout");
    let dir = root.join("references/projects/secrets/shop");
    std::fs::create_dir_all(&dir).expect("mkdir");
    let sha = "0123456789abcdef0123456789abcdef01234567";
    std::fs::write(
        dir.join("profile.md"),
        format!("# Shop\n\n`repository: https://github.com/o/r` `researched: {sha} 2026-12-01`\n"),
    )
    .expect("write");
    listing(&fx.call(&["list-profiles"]));
    let given = fx.call(&["list-profiles", root.to_str().expect("utf8")]);
    listing(&given);
    assert_eq!(given["profiles"][0]["researched"]["commit"], sha);
    for file in DOCS {
        let text = contract_text(file);
        assert!(
            text.contains("Since 1.7.0. `list-profiles")
                || text.contains("1.7.0 起。`list-profiles"),
            "{file}"
        );
    }
}

/// `kb-check`, since 1.9.0, is its own document: these keys, and the gap codes it can give, are
/// documented in both languages.
const KB_CHECK_KEYS: [&str; 5] = ["status", "gaps", "items", "revision", "snapshot"];
const KB_CHECK_ITEM_KEYS: [&str; 9] = [
    "use",
    "evidence_id",
    "object",
    "locator",
    "sensitivity",
    "recorded_at",
    "reason",
    "excerpt",
    "excerpt_withheld",
];
const KB_CHECK_GAPS: [&str; 19] = [
    "kb_unavailable",
    "kb_access_denied",
    "kb_version_mismatch",
    "kb_quota_exhausted",
    "kb_bad_response",
    "kb_revision_mismatch",
    "kb_items_dropped",
    "kb_excerpt_over_limit",
    "kb_incomplete",
    "kb_gap_unrecognized",
    "kb_permission_unverified",
    "kb_policy_changed",
    "kb_snapshot_unavailable",
    "kb_snapshot_fenced",
    "kb_partial_history",
    "kb_excerpt_withheld",
    "kb_relations_unavailable",
    "kb_relations_truncated",
    "kb_item_unavailable",
];

/// The part of the `kb-check` section of a document up to the next `###` heading.
fn kb_check_section(file: &str) -> String {
    let text = contract_text(file);
    let start = text.find("### `kb-check`").expect("kb-check section");
    let rest = &text[start + 3..];
    let end = rest.find("\n### ").unwrap_or(rest.len());
    rest[..end].to_owned()
}

#[test]
fn kb_check_follows_the_contract() {
    let fx = Fixture::minimal();
    let rev = "a".repeat(40);
    let evidence = serde_json::json!({
        "schema": "evidence/v1",
        "evidence_id": format!("ev-{}", "5".repeat(64)),
        "scope": {"tenant": "t", "org": "o", "provider_instance": "p", "repository": "r"},
        "binding": "repo-main",
        "source": {"provider": "scm", "instance": "scm.example.invalid"},
        "object": {"type": "file", "native_id": "a.py", "revision": rev, "fragment": "L1"},
        "locator": "https://scm.example.invalid/a.py",
        "content_digest": format!("sha256:{}", "6".repeat(64)),
        "retrieved_at": "2026-01-04T08:00:00Z",
        "recorded_at": "2026-01-04T09:00:00Z",
        "valid_from": "2026-01-03T08:00:00Z",
        "sensitivity": "internal",
        "acl_version": "acl-7",
        "acl_checked_at": "2026-01-04T08:30:00Z",
        "policy_epoch": 5,
        "retention": {"policy": "default"},
    });
    let answer = serde_json::json!({
        "schema": "query-response/v1",
        "snapshot": {"generation": 3},
        "revision": rev,
        "complete": true,
        "gaps": [],
        "items": [{"evidence": evidence, "reason": "text_match", "excerpt": "x", "excerpt_withheld": "recipient"}],
    });
    fx.write("answer.json", &answer.to_string());
    let args = [
        "kb-check",
        "answer.json",
        "--status",
        "200",
        "--revision",
        &rev,
    ];
    let out = fx.call(&args);
    let keys: BTreeSet<String> = keys_of(out.as_object().expect("object"));
    assert_eq!(keys, set(&KB_CHECK_KEYS));
    let item = out["items"][0].as_object().expect("item");
    assert_eq!(keys_of(item), set(&KB_CHECK_ITEM_KEYS));
    assert_eq!(out["status"], "ok");
    // A failure is exit 0 with the same keys minus the optional ones; a usage error is exit 2.
    let down = fx.call(&["kb-check", "--transport-error", "7", "--revision", &rev]);
    assert_eq!(
        keys_of(down.as_object().expect("object")),
        set(&["status", "gaps", "items"])
    );
    assert_eq!(
        fx.call_fail(&["kb-check", "--revision", &rev]).code,
        Some(2)
    );
    assert_eq!(fx.call_fail(&["kb-check", "--status", "200"]).code, Some(2));
    let both = [
        "kb-check",
        "--status",
        "200",
        "--transport-error",
        "7",
        "--revision",
        &rev,
    ];
    assert_eq!(fx.call_fail(&both).code, Some(2));
    for file in DOCS {
        let section = kb_check_section(file);
        for key in KB_CHECK_KEYS.iter().chain(&KB_CHECK_ITEM_KEYS) {
            assert!(section.contains(&format!("`{key}`")), "{file}: no `{key}`");
        }
        for code in KB_CHECK_GAPS {
            assert!(section.contains(code), "{file}: no {code}");
        }
        for needle in ["4 MiB", "64 KiB", "200", "1.9.0"] {
            assert!(section.contains(needle), "{file}: no {needle}");
        }
    }
}

/// `check-findings`, since 1.9.0: the keys of the export it checks, and the limits, are
/// documented in both languages.
const FINDINGS_KEYS: [&str; 19] = [
    "schema",
    "head",
    "old",
    "findings",
    "withdrawn",
    "open_questions",
    "gaps",
    "severity",
    "title",
    "anchor",
    "citations",
    "concern",
    "reason",
    "path",
    "rev",
    "line",
    "kind",
    "evidence_id",
    "locator",
];

/// The part of the `check-findings` section of a document up to the next `###` heading.
fn check_findings_section(file: &str) -> String {
    let text = contract_text(file);
    let start = text
        .find("### `check-findings`")
        .expect("check-findings section");
    let rest = &text[start + 3..];
    let end = rest.find("\n### ").unwrap_or(rest.len());
    rest[..end].to_owned()
}

#[test]
fn check_findings_follows_the_contract() {
    let fx = Fixture::minimal();
    let old = fx.rev("HEAD");
    fx.write("second.md", "second\n");
    fx.commit("Second");
    let head = fx.rev("HEAD");
    let doc = serde_json::json!({
        "schema": "repo-context-review.findings/v1",
        "head": head,
        "old": old,
        "findings": [{
            "severity": "P2",
            "title": "t",
            "anchor": {"path": "README.md", "rev": head, "line": 1},
            "citations": [
                {"kind": "code", "rev": head, "path": "README.md", "line": 1},
                {"kind": "evidence", "evidence_id": "ev_1", "locator": "l"},
            ],
        }],
        "withdrawn": [{
            "concern": "c",
            "anchor": {"path": "README.md", "rev": head, "line": 1},
            "reason": "r",
            "citations": [],
        }],
        "open_questions": ["q"],
        "gaps": ["kb_partial_history"],
    });
    let file = fx.write_outside("findings.json", &doc.to_string());
    let path = file.to_str().expect("utf8");
    // Exit 0 prints nothing at all; exit 1 is an invalid file; exit 2 is a usage error.
    // The evidence citation needs an enabled output.
    let item = serde_json::json!({
        "use": "internal", "evidence_id": "ev_1", "locator": "l",
        "object": {"type": "issue", "native_id": "X", "revision": "1"},
    });
    let kb = serde_json::json!({
        "enabled": true, "gaps": [],
        "results": [{"use": "internal", "result": {"items": [item]}}],
    });
    let kb = fx.write_outside("kb.json", &kb.to_string());
    let alone = fx.call_fail(&["check-findings", path]);
    assert_eq!((alone.code, alone.stdout.as_str()), (Some(1), ""));
    let ok = fx.call_fail(&["check-findings", "--kb", kb.to_str().expect("utf8"), path]);
    assert_eq!(
        (ok.code, ok.stdout.as_str(), ok.stderr.as_str()),
        (Some(0), "", "")
    );
    let missing = fx.root().join("absent.json");
    let bad = fx.call_fail(&["check-findings", missing.to_str().expect("utf8")]);
    assert_eq!((bad.code, bad.stdout.as_str()), (Some(1), ""));
    assert_eq!(fx.call_fail(&["check-findings"]).code, Some(2));
    assert_eq!(
        fx.call_fail(&["check-findings", path, "--kind", "summary"])
            .code,
        Some(2)
    );
    // The example uses every key the test lists, and every document names each of them.
    let mut used = BTreeSet::new();
    collect_keys(&doc, &mut used);
    assert_eq!(used, set(&FINDINGS_KEYS));
    for file in DOCS {
        let section = check_findings_section(file);
        for key in FINDINGS_KEYS {
            assert!(section.contains(&format!("`{key}`")), "{file}: no `{key}`");
        }
        for needle in [
            "repo-context-review.findings/v1",
            "1 MiB",
            "200",
            "40",
            "1.9.0",
            "excerpt",
            "kb_",
            "--kb",
            "16 MiB",
            "source_unavailable",
            "partial_history",
            "excerpt_withheld",
            "permission_unverified",
            "not_synced",
            "kb_unavailable",
            "kb_access_denied",
            "GIT_DIR",
            "GIT_WORK_TREE",
        ] {
            assert!(section.contains(needle), "{file}: no {needle}");
        }
    }
}

/// Every object key in `value`, at any depth.
fn collect_keys(value: &Value, keys: &mut BTreeSet<String>) {
    match value {
        Value::Object(map) => {
            for (key, inner) in map {
                keys.insert(key.clone());
                collect_keys(inner, keys);
            }
        }
        Value::Array(items) => items.iter().for_each(|item| collect_keys(item, keys)),
        _ => {}
    }
}
