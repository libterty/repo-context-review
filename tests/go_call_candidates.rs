//! Go call candidates and syntax-tree seeds, end to end. No Python counterpart exists, so the
//! expected values are written by hand from the rules in docs/archive/rust-port-plan.md (Phase 6).

mod common;

use common::Fixture;
use serde_json::{Value, json};

const PRICING: &str =
    "package pricing\n\nfunc PayableCents(items []int) int {\n\treturn sum(items)\n}\n";

/// main has three packages; `feature` changes the body of `PayableCents`.
fn shop() -> Fixture {
    let fx = Fixture::init("shop");
    fx.write("orders/pricing/pricing.go", PRICING);
    fx.write(
        "orders/checkout/checkout.go",
        "package checkout\n\nimport p \"example.org/shop/orders/pricing\"\n\nfunc Checkout() {\n\tp.PayableCents(nil)\n}\n",
    );
    fx.write(
        "orders/api/api.go",
        "package api\n\nimport \"example.org/shop/orders/checkout\"\n\ntype Handler struct{}\n\nfunc (h *Handler) Submit() {\n\tcheckout.Checkout()\n}\n",
    );
    fx.commit("Base");
    fx.git(&["switch", "-qc", "feature"]);
    fx.write(
        "orders/pricing/pricing.go",
        "package pricing\n\nfunc PayableCents(items []int) int {\n\treturn sum(items) / 100\n}\n",
    );
    fx.commit("Change pricing");
    fx
}

fn strings(value: &Value) -> Vec<&str> {
    value
        .as_array()
        .expect("array")
        .iter()
        .map(|v| v.as_str().expect("text"))
        .collect()
}

#[test]
fn an_import_alias_leads_to_the_import_path_and_hop_two_finds_the_method() {
    let fx = shop();
    let review = fx.call(&["review", "--base", "main"]);
    let hop_one = review["call_candidates_hop_1"]["items"]
        .as_array()
        .expect("items");
    let edge = json!([
        "orders.checkout.Checkout",
        "example.org/shop/orders/pricing.PayableCents",
        "orders/checkout/checkout.go",
        6
    ]);
    assert!(hop_one.contains(&edge), "{hop_one:?}");
    assert_eq!(
        review["call_candidates_hop_2"],
        json!({"total": 1, "items": [[
            "orders.api.Handler.Submit",
            "example.org/shop/orders/checkout.Checkout",
            "orders/api/api.go",
            8
        ]]})
    );
    assert!(strings(&review["terms"]).contains(&"PayableCents"));
    assert!(review["coverage"].get("parse_errors").is_none());
}

#[test]
fn a_changed_function_seeds_its_name_and_a_changed_method_seeds_the_method() {
    let fx = Fixture::init("seeds");
    fx.write(
        "svc/svc.go",
        "package svc\n\ntype S struct{}\n\nfunc (s *S) Run() {\n\tx := 1\n}\n\nfunc helper() {\n\ty := 1\n}\n",
    );
    fx.commit("Base");
    fx.git(&["switch", "-qc", "topic"]);
    fx.write(
        "svc/svc.go",
        "package svc\n\ntype S struct{}\n\nfunc (s *S) Run() {\n\tx := 2\n}\n\nfunc helper() {\n\ty := 2\n}\n",
    );
    fx.commit("Change");
    let review = fx.call(&["review", "--base", "main"]);
    // `S` is the declaration pattern looking back from the changed line, kept as before.
    assert_eq!(review["terms"], json!(["Run", "helper", "S", "svc"]));
}

#[test]
fn a_broken_go_file_is_one_parse_error_and_keeps_only_declaration_seeds() {
    let fx = Fixture::init("broken");
    fx.write("lib/a.go", "package lib\n\nfunc Old() {\n\tx := 1\n}\n");
    fx.commit("Base");
    fx.git(&["switch", "-qc", "topic"]);
    fx.write(
        "lib/a.go",
        "package lib\n\nfunc Old() {\n\tx := 2\n}\n\nfunc New( {\n",
    );
    fx.commit("Change");
    let review = fx.call(&["review", "--base", "main"]);
    assert_eq!(review["coverage"]["parse_errors"], json!({"go": 1}));
    assert_eq!(review["after_scan"]["parse_errors"], json!({"go": 1}));
    assert!(review["before_scan"].get("parse_errors").is_none());
    // The new side keeps the `func` lines that changed; the tree is not trusted.
    assert!(strings(&review["terms"]).contains(&"New"));
}

#[test]
fn well_formed_go_leaves_no_parse_error_counters() {
    let fx = shop();
    let review = fx.call(&["review", "--base", "main"]);
    for counters in ["coverage", "before_scan", "after_scan"] {
        assert!(review[counters].get("parse_errors").is_none(), "{counters}");
    }
}
