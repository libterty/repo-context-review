//! The Python smoke-test contract for map and review output that Phase 2 owns: entry points, documents,
//! project_context and security_review. Each test follows the Python smoke tests' order, changing one
//! repository step by step.

// Table-style tests list many cases in one function, so they may run past the 50-line limit.
#![allow(clippy::too_many_lines)]

mod common;

use std::collections::BTreeSet;

use common::Fixture;
use serde_json::Value;

fn technologies(result: &Value) -> BTreeSet<String> {
    result["project_context"]["signals"]["items"]
        .as_array()
        .expect("signals")
        .iter()
        .map(|row| row["name"].as_str().expect("name").to_owned())
        .collect()
}

fn set(names: &[&str]) -> BTreeSet<String> {
    names.iter().map(|name| (*name).to_owned()).collect()
}

fn strings(value: &Value) -> Vec<&str> {
    value
        .as_array()
        .expect("array")
        .iter()
        .map(|item| item.as_str().expect("string"))
        .collect()
}

#[test]
fn payment_fixture_lists_entry_points_and_documents() {
    let fx = Fixture::payment();
    let map = fx.call(&["map"]);
    assert!(map["entry_candidates"]["total"].as_u64().expect("total") > 0);
    let review = fx.call(&["review", "--base", "main"]);
    assert_eq!(review["documents"]["total"], 1);
    assert_eq!(review["documents"]["items"][0], "docs/adr/004-payment.md");
    assert_eq!(review["security_review"]["status"], "review_required");
}

#[test]
fn polyglot_fixture_follows_the_smoke_contract() {
    let fx = Fixture::polyglot();
    let result = fx.call(&["map"]);
    let context = &result["project_context"];
    let languages: BTreeSet<String> = context["languages"]
        .as_array()
        .expect("languages")
        .iter()
        .map(|row| row["name"].as_str().expect("name").to_owned())
        .collect();
    assert_eq!(languages, set(&["Python", "TypeScript", "Go", "Rust"]));
    assert_eq!(
        technologies(&result),
        set(&[
            "React",
            "Vue",
            "PostgreSQL",
            "Gin",
            "Terraform",
            "Container build",
            "Flask",
            "SQLite"
        ]),
        "framework, store and infra hints exclude prose and secrets"
    );
    assert!(!context.to_string().contains("DO_NOT_EMIT"));
    let signals = context["signals"]["items"].as_array().expect("signals");
    assert!(signals.iter().any(|s| s["name"] == "Vue"
        && s["path"] == "web/package.json"
        && s["evidence"] == "devDependencies"));
    assert!(
        signals
            .iter()
            .any(|s| s["name"] == "Flask" && s["line"] == 2)
    );
    let focused = fx.call(&["map", "--focus", "worker", "--limit", "1"]);
    assert_eq!(
        focused["project_context"]["signals"]["items"][0]["name"],
        "Gin"
    );
    assert!(result.get("security_review").is_none());
    assert!(
        fx.call(&["review", "--base", "HEAD"])
            .get("security_review")
            .is_none()
    );

    fx.write("web/package.json", r#"{"dependencies":{"express":"1"}}"#);
    fx.write("api/requirements.txt", "Django==2\n");
    fx.write("web/yarn.lock", "example lock\n");
    fx.write(".github/workflows/check.yml", "name: check\n");
    fx.commit("Change dependency and automation metadata");
    fx.write("api/requirements.txt", "FastAPI==3\n");
    fx.git(&["add", "api/requirements.txt"]);
    fx.write("api/requirements.txt", "redis==4\n");
    let branch = fx.call(&["review", "--base", "main"]);
    let staged = fx.call(&["review", "--staged"]);
    let work = fx.call(&["review", "--worktree"]);
    let history = fx.call(&["trace", "value", "--head", "main"]);
    assert!(technologies(&history).contains("Flask"));
    assert!(technologies(&branch).contains("Django"));
    assert!(technologies(&staged).contains("FastAPI"));
    assert!(technologies(&work).contains("Redis"));
    assert!(!technologies(&staged).contains("Redis"));

    let review = &branch["security_review"];
    assert_eq!(review["status"], "review_required");
    assert!(review.get("findings").is_none());
    let checks = strings(&review["checks"]);
    assert!(
        checks.contains(&"deployment_permissions") && checks.contains(&"dependency_advisories")
    );
    assert_eq!(
        strings(&review["deployment_changes"]["items"]),
        [".github/workflows/check.yml"]
    );
    assert!(strings(&review["dependency_changes"]["items"]).contains(&"web/yarn.lock"));
    assert!(!strings(&staged["security_review"]["checks"]).contains(&"deployment_permissions"));

    fx.write("web/yarn.lock", "another version\n");
    fx.git(&["add", "web/yarn.lock"]);
    fx.git(&[
        "commit",
        "-qm",
        "Lockfile update",
        "--only",
        "--",
        "web/yarn.lock",
    ]);
    let lock_change = fx.call(&["review", "--base", "HEAD~1"]);
    assert_eq!(strings(&lock_change["changed"]["items"]), ["web/yarn.lock"]);
    assert!(strings(&lock_change["security_review"]["checks"]).contains(&"dependency_advisories"));

    fx.write("web/package.json", "invalid json");
    assert_eq!(
        fx.call(&["map"])["project_context"]["coverage"]["invalid_json"],
        1
    );
    std::fs::remove_file(fx.repo.join("api/requirements.txt")).expect("remove");
    assert!(!technologies(&fx.call(&["map"])).contains("FastAPI"));
}

#[test]
fn unknown_stack_keeps_the_baseline_controls_and_manifests_are_bounded() {
    let fx = Fixture::unknown();
    let unknown = fx.call(&["review", "--worktree"]);
    assert!(technologies(&unknown).is_empty());
    assert!(
        unknown["project_context"]["languages"]
            .as_array()
            .expect("languages")
            .is_empty()
    );
    assert_eq!(
        strings(&unknown["security_review"]["checks"]),
        ["access_control", "data_handling", "input_and_output"]
    );

    // A link named package.json (mode 120000) is not a regular file, so nothing reads through it.
    fx.write("private/requirements.txt", "Django==1\n");
    fx.stage_raw("120000", b"package.json", b"private/requirements.txt");
    assert!(technologies(&fx.call(&["map"])).is_empty());
    std::fs::remove_file(fx.repo.join("private/requirements.txt")).expect("remove");

    for index in 0..101 {
        fx.write(&format!("m{index}/package.json"), "{}");
    }
    fx.git(&["add", "."]);
    let coverage = fx.call(&["map"])["project_context"]["coverage"].clone();
    assert_eq!(coverage["manifest_skips"], 1);
    assert_eq!(coverage["manifest_count"], 101);
}

#[test]
fn every_path_of_an_empty_report_keeps_phase_one_keys_only() {
    // An empty diff returns before any scan: no project_context, areas or coverage.
    let fx = Fixture::payment();
    let empty = fx.call(&["review", "--base", "HEAD"]);
    for key in [
        "project_context",
        "areas",
        "entry_candidates",
        "documents",
        "coverage",
    ] {
        assert!(empty.get(key).is_none(), "{key}");
    }
}

#[test]
fn map_reports_areas_and_top_level_coverage() {
    let fx = Fixture::payment();
    let map = fx.call(&["map", "--head", "main"]);
    // Six regular files, counted per first path segment, most files first.
    assert_eq!(
        map["areas"],
        serde_json::json!([["orders", 3], ["analytics", 1], ["docs", 1], ["tests", 1]])
    );
    assert_eq!(map["coverage"]["regular_files"], 6);
    assert_eq!(map["coverage"]["filtered"], 0);
    assert!(map["coverage"].get("non_utf8_paths").is_none());
}

#[test]
fn report_keys_keep_the_script_order() {
    let fx = Fixture::payment();
    let out = fx.run(&["review", "--base", "main"]);
    let stdout = String::from_utf8(out.stdout).expect("utf8");
    let value: Value = serde_json::from_str(&stdout).expect("json");
    let keys: Vec<&String> = value.as_object().expect("object").keys().collect();
    assert_eq!(
        keys,
        [
            "snapshot",
            "head",
            "shallow",
            "base_tip",
            "old",
            "changed",
            "project_context",
            "profile_rules",
            "security_review",
            "areas",
            "entry_candidates",
            "documents",
            "coverage",
            "hunks_old_new",
            "before_scan",
            "after_scan",
            "prior_commits_for_changed_paths",
            "terms",
            "other_file_hits",
            "tests_or_docs",
            "changed_file_hits",
            "call_candidates_hop_1",
            "call_candidates_hop_2",
            // Added after the script; they come last so the keys before them keep their order.
            "call_candidates_hop_1_name_matched",
            "call_candidates_hop_2_name_matched"
        ]
    );
}

#[test]
fn a_form_feed_does_not_shift_manifest_line_numbers() {
    // Python's splitlines() breaks at \x0c, so its line numbers drift from `git grep -n`.
    let fx = Fixture::init("repo");
    fx.write("requirements.txt", "# top\n\u{c}\nflask==1\n");
    fx.commit("manifest");
    let map = fx.call(&["map", "--head", "HEAD"]);
    let signals = map["project_context"]["signals"]["items"]
        .as_array()
        .expect("signals");
    assert_eq!(signals.len(), 1);
    assert_eq!(signals[0]["line"], 3);
    let grep = fx.git(&["grep", "-n", "flask", "--", "requirements.txt"]);
    assert!(grep.starts_with("requirements.txt:3:"), "{grep}");
}
