//! `prior_reverts_for_changed_paths`: written only by `review --plan advanced`, it lists the
//! commits at or before the base that touched a changed file and whose message names a revert,
//! a rollback, an incident or a hotfix as a whole word.

mod common;

use common::Fixture;
use serde_json::Value;

const KEY: &str = "prior_reverts_for_changed_paths";

/// The full IDs of the commits the review should list, newest first.
struct Expected {
    revert: String,
    hotfix: String,
    incident: String,
}

/// `main` holds, oldest first: an unrelated commit, an incident fix to `app/old.py`, a hotfix
/// named only in the body of a commit to `app/pay.py`, a plain change and its `git revert`, a
/// rollback and incident commit that touches only `other/notes.py`, and a commit to
/// `app/pay.py` whose message has the words only inside longer words. `feature` edits
/// `app/pay.py` and renames `app/old.py`.
fn history() -> (Fixture, Expected) {
    let fx = Fixture::init("reverts");
    fx.write("app/pay.py", "def pay(cart):\n    return sum(cart)\n");
    fx.write("app/old.py", "RETRIES = 5\n");
    fx.write("other/notes.py", "NOTE = 1\n");
    fx.commit("Add payments");

    fx.write("app/old.py", "RETRIES = 3\n");
    fx.commit("Incident 42: cap retries");
    let incident = fx.rev("HEAD");

    fx.write(
        "app/pay.py",
        "def pay(cart):\n    return sum(cart or [0])\n",
    );
    fx.commit("Guard an empty cart\n\nHotfix for the checkout crash.");
    let hotfix = fx.rev("HEAD");

    fx.append("app/pay.py", "ROUNDING = 2\n");
    fx.commit("Tune rounding");
    fx.git(&["revert", "--no-edit", "HEAD"]);
    let revert = fx.rev("HEAD");

    fx.write("other/notes.py", "NOTE = 2\n");
    fx.commit("Rollback notes after the incident");

    fx.append("app/pay.py", "# see migrations\n");
    fx.commit("Merge hotfixes/cart and add the 001_rollback_users migration note");

    fx.git(&["switch", "-qc", "feature"]);
    fx.append("app/pay.py", "LIMIT = 10\n");
    fx.git(&["mv", "app/old.py", "app/new.py"]);
    fx.commit("Raise the cart limit");
    (
        fx,
        Expected {
            revert,
            hotfix,
            incident,
        },
    )
}

/// `[short id, date, match]` as `(full id it abbreviates, match)`, checked against `expected`.
fn assert_items(items: &[Value], expected: &[(&str, &str)]) {
    assert_eq!(items.len(), expected.len(), "{items:?}");
    for (item, (full, word)) in items.iter().zip(expected) {
        let parts = item.as_array().expect("item is an array");
        let short = parts[0].as_str().expect("short id");
        assert!(
            short.len() >= 4 && full.starts_with(short),
            "{item} vs {full}"
        );
        let date = parts[1].as_str().expect("date");
        assert_eq!(date.len(), 10, "{item}");
        assert_eq!(&date[4..5], "-", "{item}");
        assert_eq!(parts[2], *word, "{item}");
    }
}

#[test]
fn advanced_lists_only_matching_commits_that_touched_the_changed_paths() {
    let (fx, want) = history();
    let report = fx.call(&["review", "--base", "main", "--plan", "advanced"]);
    let reverts = &report[KEY];
    assert_eq!(reverts["total"], 3, "{reverts}");
    assert_items(
        reverts["items"].as_array().expect("items"),
        &[
            (&want.revert, "revert"),
            (&want.hotfix, "hotfix"),
            (&want.incident, "incident"),
        ],
    );
}

#[test]
fn basic_and_the_default_have_no_revert_key() {
    let (fx, _) = history();
    for args in [
        &["review", "--base", "main"][..],
        &["review", "--base", "main", "--plan", "basic"],
    ] {
        let report = fx.call(args);
        assert!(report.get(KEY).is_none(), "{args:?}");
        assert!(report.get("prior_commits_for_changed_paths").is_some());
    }
}

#[test]
fn map_and_trace_have_no_revert_key() {
    let (fx, _) = history();
    for args in [
        &["map", "--plan", "advanced"][..],
        &["trace", "pay", "--plan", "advanced"],
    ] {
        assert!(fx.call(args).get(KEY).is_none(), "{args:?}");
    }
}

#[test]
fn the_limit_caps_the_items_but_not_the_total() {
    let (fx, want) = history();
    let report = fx.call(&[
        "review", "--base", "main", "--plan", "advanced", "--limit", "2",
    ]);
    let reverts = &report[KEY];
    assert_eq!(reverts["total"], 3, "{reverts}");
    assert_items(
        reverts["items"].as_array().expect("items"),
        &[(&want.revert, "revert"), (&want.hotfix, "hotfix")],
    );
}

#[test]
fn a_review_with_no_matching_history_lists_nothing() {
    let (fx, _) = history();
    fx.git(&["switch", "-q", "main"]);
    fx.write("other/notes.py", "NOTE = 3\n");
    fx.write("fresh.py", "X = 1\n");
    // other/notes.py was touched by a rollback commit; only staged fresh.py is reviewed.
    fx.git(&["add", "fresh.py"]);
    let report = fx.call(&["review", "--staged", "--plan", "advanced"]);
    assert_eq!(report[KEY]["total"], 0);
    assert_eq!(report[KEY]["items"], serde_json::json!([]));
}

#[test]
fn an_empty_review_has_no_revert_key() {
    let (fx, _) = history();
    let report = fx.call(&["review", "--base", "HEAD", "--plan", "advanced"]);
    assert_eq!(report["plan"], "advanced");
    assert!(report.get(KEY).is_none());
}
