//! Rust call candidates and syntax-tree seeds, end to end. No Python counterpart exists, so the
//! expected values are written by hand from the rules in src/callgraph/rust.rs.

// Table-style tests list many cases in one function, so they may run past the 50-line limit.
#![allow(clippy::too_many_lines)]

mod common;

use common::Fixture;
use serde_json::{Value, json};

const LIB: &str = "pub mod api;\npub mod cart;\npub mod checkout;\npub mod legacy;\npub mod pricing;\npub mod report;\n";

/// One crate under `src/`; `feature` changes the body of `pricing::payable_cents`.
fn shop() -> Fixture {
    let fx = Fixture::init("shop");
    fx.write("src/lib.rs", LIB);
    fx.write(
        "src/pricing.rs",
        "pub fn payable_cents(cents: u32) -> u32 {\n    cents\n}\n",
    );
    // A direct caller through a module path.
    fx.write(
        "src/checkout.rs",
        "use crate::pricing;\n\npub fn checkout() -> u32 {\n    pricing::payable_cents(1)\n}\n",
    );
    // A caller through a renamed import.
    fx.write(
        "src/report.rs",
        "use crate::pricing::payable_cents as due;\n\npub fn report() -> u32 {\n    due(2)\n}\n",
    );
    // A method that calls it through `super::`, and a method call on `self`.
    fx.write(
        "src/cart.rs",
        "pub struct Cart;\n\
         \n\
         impl Cart {\n    \
             pub fn new() -> Cart {\n        \
                 Cart\n    \
             }\n\
         \n    \
             pub fn total(&self) -> u32 {\n        \
                 super::pricing::payable_cents(3)\n    \
             }\n\
         \n    \
             pub fn checkout_total(&self) -> u32 {\n        \
                 self.total()\n    \
             }\n\
         }\n",
    );
    // A function of the same name in another module, called through `self::` and by name.
    fx.write(
        "src/legacy.rs",
        "pub fn payable_cents() -> u32 {\n    0\n}\n\npub fn old() -> u32 {\n    self::payable_cents()\n}\n\npub fn older() -> u32 {\n    payable_cents()\n}\n",
    );
    // Hop two: a caller of `checkout`, an associated function and a method call.
    fx.write(
        "src/api.rs",
        "use crate::cart::Cart;\n\
         use crate::checkout::checkout;\n\
         \n\
         pub fn submit() -> u32 {\n    \
             checkout()\n\
         }\n\
         \n\
         pub fn build() -> u32 {\n    \
             let cart = Cart::new();\n    \
             cart.total()\n\
         }\n",
    );
    fx.commit("Base");
    fx.git(&["switch", "-qc", "feature"]);
    fx.write(
        "src/pricing.rs",
        "pub fn payable_cents(cents: u32) -> u32 {\n    cents * 100\n}\n",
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
fn module_paths_aliases_and_super_lead_to_the_changed_function() {
    let fx = shop();
    let review = fx.call(&["review", "--base", "main"]);
    assert_eq!(
        review["call_candidates_hop_1"],
        json!({"total": 3, "items": [
            ["crate.cart.Cart.total", "crate.pricing.payable_cents", "src/cart.rs", 9],
            ["crate.checkout.checkout", "crate.pricing.payable_cents", "src/checkout.rs", 4],
            ["crate.report.report", "crate.pricing.payable_cents", "src/report.rs", 4],
        ]})
    );
    assert!(strings(&review["terms"]).contains(&"payable_cents"));
    assert!(review["coverage"].get("parse_errors").is_none());
}

#[test]
fn a_same_named_function_in_another_module_is_not_in_hop_one() {
    let fx = shop();
    let review = fx.call(&["review", "--base", "main"]);
    let items = review["call_candidates_hop_1"]["items"]
        .as_array()
        .expect("items");
    // `legacy` calls its own `payable_cents`, through `self::` and by its plain name. The
    // changed function is `crate.pricing.payable_cents`, so neither call is a candidate.
    assert!(!items.iter().any(|e| e[2] == "src/legacy.rs"), "{items:?}");
    // A term you give has no changed definition to compare with: it matches every function
    // of that name.
    let trace = fx.call(&["trace", "payable_cents", "--head", "feature"]);
    let traced = trace["call_candidates_hop_1"]["items"]
        .as_array()
        .expect("items");
    for edge in [
        json!([
            "crate.legacy.old",
            "crate.legacy.payable_cents",
            "src/legacy.rs",
            6
        ]),
        json!(["crate.legacy.older", "payable_cents", "src/legacy.rs", 10]),
    ] {
        assert!(traced.contains(&edge), "{traced:?}");
    }
}

#[test]
fn production_calls_come_before_test_calls() {
    let fx = Fixture::init("order");
    fx.write("src/lib.rs", "pub mod pricing;\npub mod shop;\n");
    fx.write("src/pricing.rs", "pub fn due(c: u32) -> u32 {\n    c\n}\n");
    // Read after the test file: it is neither changed nor next to a changed file.
    fx.write("src/shop/mod.rs", "pub mod cart;\n");
    fx.write(
        "src/shop/cart.rs",
        "use crate::pricing::due;\n\npub fn total() -> u32 {\n    due(1)\n}\n",
    );
    fx.write(
        "tests/pricing.rs",
        "use shop::pricing::due;\n\n#[test]\nfn due_is_cents() {\n    due(2);\n}\n",
    );
    fx.commit("Base");
    fx.git(&["switch", "-qc", "topic"]);
    fx.write(
        "src/pricing.rs",
        "pub fn due(c: u32) -> u32 {\n    c * 100\n}\n",
    );
    fx.commit("Change");
    let review = fx.call(&["review", "--base", "main"]);
    let hop = &review["call_candidates_hop_1"];
    let paths: Vec<&str> = hop["items"]
        .as_array()
        .expect("items")
        .iter()
        .map(|e| e[2].as_str().expect("path"))
        .collect();
    assert_eq!(paths, ["src/shop/cart.rs", "tests/pricing.rs"], "{hop}");
    assert_eq!(hop["total"], 2);
}

#[test]
fn hop_two_finds_the_callers_of_the_callers_through_imports_and_methods() {
    let fx = shop();
    let review = fx.call(&["review", "--base", "main"]);
    // `cart.total` on a variable matches by its last segment only, so it comes last.
    assert_eq!(
        review["call_candidates_hop_2"],
        json!({"total": 3, "items": [
            ["crate.api.submit", "crate.checkout.checkout", "src/api.rs", 5],
            ["crate.cart.Cart.checkout_total", "crate.cart.Cart.total", "src/cart.rs", 13],
            ["crate.api.build", "cart.total", "src/api.rs", 10],
        ]})
    );
}

#[test]
fn an_associated_function_resolves_through_its_imported_type() {
    let fx = shop();
    let trace = fx.call(&["trace", "new", "--head", "feature"]);
    let items = trace["call_candidates_hop_1"]["items"]
        .as_array()
        .expect("items");
    let edge = json!(["crate.api.build", "crate.cart.Cart.new", "src/api.rs", 9]);
    assert!(items.contains(&edge), "{items:?}");
}

#[test]
fn a_changed_method_seeds_its_name() {
    let fx = Fixture::init("seeds");
    fx.write(
        "src/svc.rs",
        "pub struct S;\n\nimpl S {\n    pub fn run(&self) {\n        step(1);\n    }\n}\n\nfn helper() {\n    step(1);\n}\n",
    );
    fx.commit("Base");
    fx.git(&["switch", "-qc", "topic"]);
    fx.write(
        "src/svc.rs",
        "pub struct S;\n\nimpl S {\n    pub fn run(&self) {\n        step(2);\n    }\n}\n\nfn helper() {\n    step(2);\n}\n",
    );
    fx.commit("Change");
    let review = fx.call(&["review", "--base", "main"]);
    assert_eq!(review["terms"], json!(["run", "helper", "svc"]));
}

#[test]
fn a_broken_rust_file_is_one_parse_error_and_keeps_only_declaration_seeds() {
    let fx = Fixture::init("broken");
    fx.write("src/a.rs", "fn old() {\n    step(1);\n}\n");
    fx.commit("Base");
    fx.git(&["switch", "-qc", "topic"]);
    fx.write("src/a.rs", "fn old() {\n    step(2);\n}\n\nfn new_one( {\n");
    fx.commit("Change");
    let review = fx.call(&["review", "--base", "main"]);
    assert_eq!(review["coverage"]["parse_errors"], json!({"rust": 1}));
    assert_eq!(review["after_scan"]["parse_errors"], json!({"rust": 1}));
    assert!(review["before_scan"].get("parse_errors").is_none());
    assert!(strings(&review["terms"]).contains(&"new_one"));
}

#[test]
fn well_formed_rust_leaves_no_parse_error_counters() {
    let fx = shop();
    let review = fx.call(&["review", "--base", "main"]);
    for counters in ["coverage", "before_scan", "after_scan"] {
        assert!(review[counters].get("parse_errors").is_none(), "{counters}");
    }
}
