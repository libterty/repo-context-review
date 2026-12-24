//! Locks the order of the counter keys in a report. `Counter` writes its keys in first-insert
//! order and `serde_json` keeps that order (`preserve_order`), so moving one counter call changes
//! the output bytes. `json_contract.rs` compares key sets only; this file compares ordered lists.
//! The expected lists are what the binary printed at `345dd84`; change them only on purpose.

mod common;

use common::Fixture;
use serde_json::Value;

/// The keys of the object at `path` in report order, or `None` when there is no object there.
fn keys<'a>(report: &'a Value, path: &[&str]) -> Option<Vec<&'a str>> {
    path.iter()
        .try_fold(report, |value, key| value.get(key))
        .and_then(Value::as_object)
        .map(|object| object.keys().map(String::as_str).collect())
}

/// Asserts the ordered keys of `coverage`, `before_scan`, `after_scan` and
/// `project_context.coverage`, in that order. `None` means the object is absent.
fn assert_order(report: &Value, what: &str, expected: [(&[&str], Option<&[&str]>); 4]) {
    for (path, want) in expected {
        assert_eq!(
            keys(report, path).as_deref(),
            want,
            "{what}: {}",
            path.join(".")
        );
    }
}

const COVERAGE: &[&str] = &["coverage"];
const BEFORE: &[&str] = &["before_scan"];
const AFTER: &[&str] = &["after_scan"];
const PROJECT: &[&str] = &["project_context", "coverage"];

/// The `coverage` keys a review writes before the optional ones.
const REVIEW_COVERAGE: [&str; 8] = [
    "regular_files",
    "filtered",
    "changed_skipped",
    "omitted_terms",
    "file_budget_skips",
    "bytes",
    "scanned",
    "match_lines",
];

/// A review's `coverage` keys: `extra` comes right after `match_lines`, `last` after
/// `omitted_hits`.
fn review_coverage(extra: &[&'static str], last: &[&'static str]) -> Vec<&'static str> {
    [&REVIEW_COVERAGE[..], extra, &["omitted_hits"], last].concat()
}

#[test]
fn map_writes_its_counters_in_a_fixed_order() {
    let fx = Fixture::payment();
    let report = fx.call(&["map"]);
    assert_order(
        &report,
        "map",
        [
            (
                COVERAGE,
                Some(&["regular_files", "filtered", "omitted_terms"]),
            ),
            (BEFORE, None),
            (AFTER, None),
            (PROJECT, Some(&["manifest_count", "manifest_skips"])),
        ],
    );
}

#[test]
fn an_advanced_review_writes_its_counters_in_a_fixed_order() {
    let fx = Fixture::payment();
    let report = fx.call(&["review", "--base", "main", "--plan", "advanced"]);
    assert_order(
        &report,
        "review --base main --plan advanced",
        [
            (COVERAGE, Some(&review_coverage(&[], &[]))),
            (BEFORE, Some(&["bytes", "scanned"])),
            (AFTER, Some(&["bytes", "scanned"])),
            (PROJECT, Some(&["manifest_count", "manifest_skips"])),
        ],
    );
}

#[test]
fn parse_errors_come_last() {
    // The event fixture stages a malformed test.py.
    let fx = Fixture::event();
    let report = fx.call(&["review", "--staged"]);
    assert_order(
        &report,
        "review --staged",
        [
            (COVERAGE, Some(&review_coverage(&[], &["parse_errors"]))),
            (BEFORE, Some(&[])),
            (AFTER, Some(&["bytes", "scanned", "parse_errors"])),
            (PROJECT, Some(&["manifest_count", "manifest_skips"])),
        ],
    );
}

#[test]
fn optional_counters_keep_their_place() {
    let fx = Fixture::init("repo");
    fx.write("package.json", "not json");
    fx.write("main.py", "def run():\n    pass\n");
    fx.write("data.txt", "a\u{0}b");
    fx.commit("seed");
    fx.write("main.py", "def run():\n    return 1\n");
    let report = fx.call(&["review", "--worktree", "--term", "run"]);
    assert_order(
        &report,
        "review --worktree --term run",
        [
            (COVERAGE, Some(&review_coverage(&["binary"], &[]))),
            (BEFORE, Some(&["bytes", "scanned"])),
            (AFTER, Some(&["bytes", "scanned"])),
            (
                PROJECT,
                Some(&[
                    "manifest_count",
                    "manifest_skips",
                    "bytes",
                    "scanned",
                    "invalid_json",
                ]),
            ),
        ],
    );
}
