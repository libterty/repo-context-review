//! TypeScript and JavaScript call candidates and syntax-tree seeds, end to end. There is no
//! Python reference for these: the expected values are derived from docs/archive/rust-port-plan.md
//! (Phase 6, decisions D5 to D7). Paths in expectations are repository-relative with `/`.

mod common;

use common::Fixture;
use serde_json::{Value, json};

/// The fixture of the Phase 6 acceptance check: `web/api.ts` calls `web/checkout.ts`, which
/// calls `web/pricing.ts` through an alias. The `feature` branch edits the body of
/// `payableCents`.
fn web() -> Fixture {
    let fx = Fixture::init("web example");
    fx.write(
        "web/pricing.ts",
        "export function payableCents(items: number[]): number {\n  return items.reduce((a, b) => a + b, 0);\n}\n",
    );
    fx.write(
        "web/checkout.ts",
        "import { payableCents as due } from './pricing';\n\nexport function checkout(items: number[]) {\n  return due(items);\n}\n",
    );
    fx.write(
        "web/api.ts",
        "import { checkout } from './checkout.js';\n\nexport const submit = (items: number[]) => checkout(items);\n",
    );
    fx.commit("Base");
    fx.git(&["switch", "-qc", "feature"]);
    fx.write(
        "web/pricing.ts",
        "export function payableCents(items: number[]): number {\n  return Math.round(items.reduce((a, b) => a + b, 0) / 100);\n}\n",
    );
    fx.commit("Normalize pricing amounts");
    fx
}

fn items(review: &Value, hop: &str) -> Vec<Value> {
    review[hop]["items"].as_array().expect("items").clone()
}

#[test]
fn hop_one_resolves_an_aliased_named_import() {
    let review = web().call(&["review", "--base", "main"]);
    let edge = json!([
        "web.checkout.checkout",
        "web.pricing.payableCents",
        "web/checkout.ts",
        4
    ]);
    assert!(
        items(&review, "call_candidates_hop_1").contains(&edge),
        "{}",
        review["call_candidates_hop_1"]
    );
    assert!(edge[3].is_u64());
}

#[test]
fn hop_two_reaches_the_caller_through_a_js_extension_import_and_an_arrow_function() {
    let review = web().call(&["review", "--base", "main"]);
    let second = items(&review, "call_candidates_hop_2");
    assert!(
        second.contains(&json!([
            "web.api.submit",
            "web.checkout.checkout",
            "web/api.ts",
            3
        ])),
        "{second:?}"
    );
    assert!(second.iter().all(|edge| edge[0] == "web.api.submit"));
}

#[test]
fn the_whole_report_of_the_web_fixture() {
    let review = web().call(&["review", "--base", "main"]);
    assert_eq!(review["terms"], json!(["payableCents", "pricing"]));
    assert_eq!(
        review["call_candidates_hop_1"],
        json!({"total": 3, "items": [
            ["web.pricing.payableCents", "Math.round", "web/pricing.ts", 2],
            ["web.pricing.payableCents", "items.reduce", "web/pricing.ts", 2],
            ["web.checkout.checkout", "web.pricing.payableCents", "web/checkout.ts", 4],
        ]})
    );
    assert_eq!(
        review["call_candidates_hop_2"],
        json!({"total": 1, "items": [
            ["web.api.submit", "web.checkout.checkout", "web/api.ts", 3],
        ]})
    );
    assert!(review["coverage"].get("parse_errors").is_none());
}

#[test]
fn the_declaration_is_one_term_though_both_the_tree_and_the_pattern_find_it() {
    let review = web().call(&["review", "--base", "main"]);
    let terms = review["terms"].as_array().expect("terms");
    let count = terms.iter().filter(|t| *t == "payableCents").count();
    assert_eq!(count, 1, "{terms:?}");
}

/// The terms of reviewing `after` against `before`, both the contents of `service.<ext>`.
fn terms_of_change(ext: &str, before: &str, after: &str) -> Vec<String> {
    let fx = Fixture::init("seeds");
    let path = format!("service.{ext}");
    fx.write(&path, before);
    fx.commit("Base");
    fx.git(&["switch", "-qc", "topic"]);
    fx.write(&path, after);
    fx.commit("Change");
    let review = fx.call(&["review", "--base", "main"]);
    review["terms"]
        .as_array()
        .expect("terms")
        .iter()
        .map(|t| t.as_str().expect("text").to_owned())
        .collect()
}

#[test]
fn a_changed_method_seeds_its_class_and_itself() {
    // Neither name is on a line that the declaration pattern would see from the hunk.
    let terms = terms_of_change(
        "ts",
        "class Svc {\n  process(x: number) {\n    return x + 1;\n  }\n}\n",
        "class Svc {\n  process(x: number) {\n    return x + 2;\n  }\n}\n",
    );
    assert_eq!(terms, ["Svc", "process", "service"]);
}

#[test]
fn a_changed_arrow_function_and_a_default_export_are_seeds() {
    let terms = terms_of_change(
        "js",
        "export const submit = (a) => {\n  return a;\n};\n",
        "export const submit = (a) => {\n  return a + 1;\n};\n",
    );
    assert_eq!(terms, ["submit", "service"]);
    let terms = terms_of_change(
        "ts",
        "export default function () {\n  return 1;\n}\n",
        "export default function () {\n  return 2;\n}\n",
    );
    // Nothing names the function, so there is nothing to search for but the file.
    assert_eq!(terms, ["service"]);
}

#[test]
fn anonymous_default_exports_are_not_terms_but_keep_their_caller_name() {
    let anonymous = [
        "export default function () {\n  helper(VALUE);\n}\n",
        "export default () => {\n  helper(VALUE);\n};\n",
        "export default class {\n  m() {\n    helper(VALUE);\n  }\n}\n",
        "export default async function () {\n  helper(VALUE);\n}\n",
    ];
    for source in anonymous {
        let fx = Fixture::init("default");
        fx.write("service.ts", &source.replace("VALUE", "1"));
        fx.commit("Base");
        fx.git(&["switch", "-qc", "topic"]);
        fx.write("service.ts", &source.replace("VALUE", "2"));
        fx.commit("Change");
        let review = fx.call(&["review", "--base", "main", "--term", "helper"]);
        let terms = review["terms"].as_array().expect("terms");
        assert!(!terms.contains(&json!("default")), "{source}: {terms:?}");
        let callers: Vec<String> = items(&review, "call_candidates_hop_1")
            .iter()
            .map(|edge| edge[0].as_str().expect("caller").to_owned())
            .collect();
        assert!(
            callers.iter().any(|c| c.starts_with("service.default")),
            "{source}: {callers:?}"
        );
    }
}

#[test]
fn a_named_default_export_is_seeded_by_its_name() {
    let terms = terms_of_change(
        "ts",
        "export default function foo() {\n  return 1;\n}\n",
        "export default function foo() {\n  return 2;\n}\n",
    );
    assert_eq!(terms, ["foo", "service"]);
}

#[test]
fn a_changed_line_outside_any_function_seeds_nothing_from_the_tree() {
    let terms = terms_of_change(
        "tsx",
        "foo(1);\nfunction f() {}\n",
        "foo(2);\nfunction f() {}\n",
    );
    assert_eq!(terms, ["service"]);
}

#[test]
fn a_file_with_a_syntax_error_keeps_only_the_declaration_pattern_seeds() {
    let fx = Fixture::init("seeds");
    fx.write("service.ts", "class K {\n  m() {\n    return 1;\n  }\n}\n");
    fx.commit("Base");
    fx.git(&["switch", "-qc", "topic"]);
    fx.write(
        "service.ts",
        "class K {\n  m() {\n    return 2;\n  }\n}\nfunction broken( {\n",
    );
    fx.commit("Change");
    let review = fx.call(&["review", "--base", "main"]);
    // K and m come from the base side, which parses; the head side has an error, so only the
    // `function` line of its change is found.
    assert_eq!(review["terms"], json!(["K", "m", "broken", "service"]));
    assert_eq!(
        review["after_scan"]["parse_errors"],
        json!({"typescript": 1})
    );
    assert!(review["before_scan"].get("parse_errors").is_none());
}

#[test]
fn a_broken_typescript_file_counts_one_typescript_parse_error() {
    let fx = Fixture::init("errors");
    fx.write("a.ts", "function (:\n");
    fx.write("b.tsx", "const x = <div>;\n");
    fx.write("ok.ts", "export function fine() { return 1; }\n");
    fx.commit("Files");
    let data = fx.call(&["trace", "nothing_matches_this", "--head", "HEAD"]);
    assert_eq!(data["coverage"]["parse_errors"], json!({"typescript": 2}));
    assert_eq!(data["coverage"]["scanned"], 3);
}

#[test]
fn a_broken_javascript_file_counts_one_javascript_parse_error() {
    let fx = Fixture::init("errors");
    fx.write("a.js", "let = = 1;\n");
    fx.write("ok.mjs", "export function fine() { return 1; }\n");
    fx.commit("Files");
    let data = fx.call(&["trace", "nothing_matches_this", "--head", "HEAD"]);
    assert_eq!(data["coverage"]["parse_errors"], json!({"javascript": 1}));
}

#[test]
fn each_language_is_counted_under_its_own_key() {
    let fx = Fixture::init("errors");
    fx.write("a.js", "let = = 1;\n");
    fx.write("b.cts", "function (:\n");
    fx.write("c.py", "def (:\n");
    fx.commit("Files");
    let data = fx.call(&["trace", "nothing_matches_this", "--head", "HEAD"]);
    assert_eq!(
        data["coverage"]["parse_errors"],
        json!({"javascript": 1, "typescript": 1, "python": 1})
    );
}

#[test]
fn well_formed_files_leave_no_parse_error_counters() {
    let review = web().call(&["review", "--base", "main"]);
    for counters in ["coverage", "before_scan", "after_scan"] {
        assert!(review[counters].get("parse_errors").is_none(), "{counters}");
    }
}

#[test]
fn a_broken_file_does_not_hide_the_calls_of_its_neighbours() {
    let fx = Fixture::init("errors");
    fx.write("a_bad.ts", "function (:\n");
    fx.write("z_good.ts", "export function run() {\n  target();\n}\n");
    fx.commit("Files");
    let data = fx.call(&["trace", "target", "--head", "HEAD"]);
    assert_eq!(
        data["call_candidates_hop_1"],
        json!({"total": 1, "items": [["z_good.run", "target", "z_good.ts", 2]]})
    );
}

#[test]
fn require_and_re_exports_are_not_followed_end_to_end() {
    let fx = Fixture::init("esm");
    fx.write("lib/a.js", "exports.f = function f() {};\n");
    fx.write("lib/b.js", "export { f as g } from './a.js';\n");
    fx.write(
        "lib/use.js",
        "const x = require('./a');\nimport { g } from './b.js';\nexport function run() {\n  x.f();\n  g();\n}\n",
    );
    fx.commit("Files");
    let data = fx.call(&["trace", "f", "--head", "HEAD"]);
    let first = items(&data, "call_candidates_hop_1");
    assert!(first.contains(&json!(["lib.use.run", "x.f", "lib/use.js", 4])));
    // `g` is bound to `./b.js`, whatever that file re-exports.
    let all: Vec<Value> = first
        .into_iter()
        .chain(items(&data, "call_candidates_hop_2"))
        .collect();
    assert!(
        all.iter().all(|edge| edge[1] != "lib.a.f"),
        "no edge may reach lib.a.f: {all:?}"
    );
}
