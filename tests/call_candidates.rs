//! Python call candidates and syntax-tree seeds, end to end. The Python smoke checks "import alias",
//! "two hops" and "index content and parser fallback", plus what the syntax tree adds to a
//! review's terms. Expected values are what the Python helper prints (python3.13).

mod common;

use common::Fixture;
use serde_json::json;

#[test]
fn import_alias() {
    let fx = Fixture::payment();
    let review = fx.call(&["review", "--base", "main"]);
    let edge = json!([
        "orders.checkout.checkout",
        "orders.pricing.payable_cents",
        "orders/checkout.py",
        4
    ]);
    let items = review["call_candidates_hop_1"]["items"]
        .as_array()
        .expect("items");
    assert!(items.contains(&edge), "{items:?}");
    // The edge is an array of caller, callee, path and an integer line.
    assert!(edge[3].is_u64());
    // Not what the Python helper prints: `analytics.report.report` calls its own module's
    // `payable_cents`, and the test comes after the code.
    assert_eq!(
        review["call_candidates_hop_1"],
        json!({"total": 4, "items": [
            ["orders.pricing.payable_cents", "round", "orders/pricing.py", 2],
            ["orders.pricing.payable_cents", "sum", "orders/pricing.py", 2],
            ["orders.checkout.checkout", "orders.pricing.payable_cents", "orders/checkout.py", 4],
            ["tests.test_order.test_empty", "orders.pricing.payable_cents", "tests/test_order.py", 4],
        ]})
    );
}

#[test]
fn a_same_named_function_in_another_module_is_not_in_hop_one() {
    let fx = Fixture::payment();
    fx.write(
        "analytics/summary.py",
        "from analytics import report\n\ndef summary(total):\n    return report.payable_cents(total)\n",
    );
    fx.commit("Summarize");
    fx.git(&["tag", "summarized"]);
    fx.write(
        "orders/pricing.py",
        "def payable_cents(items):\n    return round(sum(items) / 100, 3)\n",
    );
    fx.commit("Round to three places");
    let review = fx.call(&["review", "--base", "summarized"]);
    let items = review["call_candidates_hop_1"]["items"]
        .as_array()
        .expect("items");
    // Both call `analytics.report.payable_cents`, by its plain name and through the module.
    assert!(
        !items
            .iter()
            .any(|e| e[2] == "analytics/report.py" || e[2] == "analytics/summary.py"),
        "{items:?}"
    );
    // A term you give matches every function of that name.
    let trace = fx.call(&["trace", "payable_cents"]);
    let traced = trace["call_candidates_hop_1"]["items"]
        .as_array()
        .expect("items");
    let edge = json!([
        "analytics.report.report",
        "payable_cents",
        "analytics/report.py",
        5
    ]);
    assert!(traced.contains(&edge), "{traced:?}");
}

#[test]
fn production_calls_come_before_test_calls() {
    let fx = Fixture::init("order");
    fx.write("orders/pricing.py", "def due(c):\n    return c\n");
    // Read after the test file: it is neither changed nor next to a changed file.
    fx.write(
        "web/views.py",
        "from orders.pricing import due\n\ndef view(c):\n    return due(c)\n",
    );
    fx.write(
        "tests/test_pricing.py",
        "from orders.pricing import due\n\ndef test_due():\n    assert due(1) == 100\n",
    );
    fx.commit("Base");
    fx.git(&["switch", "-qc", "topic"]);
    fx.write("orders/pricing.py", "def due(c):\n    return c * 100\n");
    fx.commit("Change");
    let review = fx.call(&["review", "--base", "main"]);
    let hop = &review["call_candidates_hop_1"];
    let paths: Vec<&str> = hop["items"]
        .as_array()
        .expect("items")
        .iter()
        .map(|e| e[2].as_str().expect("path"))
        .collect();
    assert_eq!(paths, ["web/views.py", "tests/test_pricing.py"], "{hop}");
    assert_eq!(hop["total"], 2);
}

#[test]
fn two_hops() {
    let fx = Fixture::payment();
    let review = fx.call(&["review", "--base", "main"]);
    assert_eq!(
        review["call_candidates_hop_2"],
        json!({"total": 1, "items": [["orders.api.submit", "orders.checkout.checkout", "orders/api.py", 4]]})
    );
}

#[test]
fn trace_matches_the_callee_or_the_caller_in_hop_one_and_only_the_callee_in_hop_two() {
    let fx = Fixture::payment();
    let trace = fx.call(&["trace", "checkout", "--head", "main"]);
    // The first is a call of `checkout`, the other two are calls made inside it.
    assert_eq!(
        trace["call_candidates_hop_1"],
        json!({"total": 3, "items": [
            ["orders.api.submit", "orders.checkout.checkout", "orders/api.py", 4],
            ["orders.checkout.checkout", "orders.pricing.payable_cents", "orders/checkout.py", 4],
            ["orders.checkout.checkout", "gateway.charge", "orders/checkout.py", 5],
        ]})
    );
    // Hop one names `orders.api.submit`, `orders.pricing.payable_cents` and `charge`. Not what
    // the Python helper prints: `analytics.report.report` calls its own module's
    // `payable_cents`, so it is not in hop two.
    assert_eq!(
        trace["call_candidates_hop_2"],
        json!({"total": 1, "items": [
            ["tests.test_order.test_empty", "orders.pricing.payable_cents", "tests/test_order.py", 4],
        ]})
    );
}

#[test]
fn the_limit_shortens_the_lists_but_not_the_totals() {
    let fx = Fixture::payment();
    let trace = fx.call(&["trace", "payable_cents", "--head", "main", "--limit", "1"]);
    assert_eq!(trace["call_candidates_hop_1"]["total"], 4);
    assert_eq!(
        trace["call_candidates_hop_1"]["items"]
            .as_array()
            .expect("items")
            .len(),
        1
    );
}

#[test]
fn a_map_has_no_terms_so_no_call_candidates() {
    let fx = Fixture::payment();
    let map = fx.call(&["map"]);
    for key in ["call_candidates_hop_1", "call_candidates_hop_2"]
        .into_iter()
        .chain(MARKED)
    {
        assert!(map.get(key).is_none(), "{key}");
    }
}

#[test]
fn a_term_nobody_calls_gives_empty_hops() {
    let fx = Fixture::payment();
    let trace = fx.call(&["trace", "no_such_symbol_anywhere", "--head", "main"]);
    for key in ["call_candidates_hop_1", "call_candidates_hop_2"]
        .into_iter()
        .chain(MARKED)
    {
        assert_eq!(trace[key], json!({"total": 0, "items": []}), "{key}");
    }
}

/// The lists of the hop 1 and hop 2 edges that were matched by their last segment only.
const MARKED: [&str; 2] = [
    "call_candidates_hop_1_name_matched",
    "call_candidates_hop_2_name_matched",
];

#[test]
fn a_method_call_on_a_variable_is_marked_as_matched_by_name() {
    let fx = Fixture::init("cart");
    fx.write(
        "orders/cart.py",
        "class Cart:\n    def total(self):\n        return 1\n",
    );
    fx.write(
        "orders/checkout.py",
        "def checkout(cart):\n    return cart.total()\n",
    );
    fx.commit("Base");
    fx.git(&["switch", "-qc", "topic"]);
    fx.write(
        "orders/cart.py",
        "class Cart:\n    def total(self):\n        return 2\n",
    );
    fx.commit("Change");
    let review = fx.call(&["review", "--base", "main"]);
    let call = json!([
        "orders.checkout.checkout",
        "cart.total",
        "orders/checkout.py",
        2
    ]);
    let hop = review["call_candidates_hop_1"]["items"]
        .as_array()
        .expect("items");
    assert!(hop.contains(&call), "{hop:?}");
    let marked = review[MARKED[0]]["items"].as_array().expect("items");
    assert!(marked.contains(&call), "{marked:?}");
}

#[test]
fn a_full_path_match_is_not_marked_and_a_given_term_is() {
    let fx = Fixture::payment();
    let review = fx.call(&["review", "--base", "main"]);
    let hop = review["call_candidates_hop_1"]["items"]
        .as_array()
        .expect("items");
    let full = json!([
        "orders.checkout.checkout",
        "orders.pricing.payable_cents",
        "orders/checkout.py",
        4
    ]);
    assert!(hop.contains(&full), "{hop:?}");
    let marked = review[MARKED[0]]["items"].as_array().expect("items");
    assert!(!marked.contains(&full), "{marked:?}");
    // A term given with `trace` or `--term` matches by its last segment only.
    let trace = fx.call(&["trace", "payable_cents", "--head", "main"]);
    assert_eq!(trace[MARKED[0]], trace["call_candidates_hop_1"]);
    let given = fx.call(&["review", "--base", "main", "--term", "charge"]);
    let call = json!([
        "orders.checkout.checkout",
        "gateway.charge",
        "orders/checkout.py",
        5
    ]);
    let marked = given[MARKED[0]]["items"].as_array().expect("items");
    assert!(marked.contains(&call), "{marked:?}");
    assert!(!marked.contains(&full), "{marked:?}");
}

#[test]
fn the_marked_lists_hold_only_edges_of_their_hop() {
    let fx = Fixture::payment();
    for args in [
        &["trace", "checkout", "--head", "main"][..],
        &["review", "--base", "main", "--term", "charge"],
    ] {
        let report = fx.call(args);
        for (hop, marked) in ["call_candidates_hop_1", "call_candidates_hop_2"]
            .into_iter()
            .zip(MARKED)
        {
            let all = report[hop]["items"].as_array().expect("items");
            let names = report[marked]["items"].as_array().expect("items");
            assert!(names.iter().all(|e| all.contains(e)), "{args:?} {marked}");
            assert!(report[marked]["total"].as_u64() <= report[hop]["total"].as_u64());
        }
    }
}

#[test]
fn index_content_and_parser_fallback() {
    let fx = Fixture::event();
    let data = fx.call(&["review", "--staged", "--term", "order.created"]);
    assert_eq!(data["coverage"]["parse_errors"], json!({"python": 1}));
    assert_eq!(data["after_scan"]["parse_errors"], json!({"python": 1}));
    // The base side has no malformed file.
    assert!(data["before_scan"].get("parse_errors").is_none());
}

#[test]
fn well_formed_files_leave_no_parse_error_counters() {
    let fx = Fixture::payment();
    let review = fx.call(&["review", "--base", "main"]);
    for counters in ["coverage", "before_scan", "after_scan"] {
        assert!(review[counters].get("parse_errors").is_none(), "{counters}");
    }
    assert!(
        review["project_context"]["coverage"]
            .get("parse_errors")
            .is_none()
    );
}

/// The terms of reviewing `after` against `before`, both the contents of `service.py`.
fn terms_of_change(before: &str, after: &str) -> Vec<String> {
    let fx = Fixture::init("seeds");
    fx.write("service.py", before);
    fx.commit("Base");
    fx.git(&["switch", "-qc", "topic"]);
    fx.write("service.py", after);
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
fn a_changed_decorator_line_seeds_the_function() {
    let terms = terms_of_change(
        "@app.route('/')\ndef index():\n    return 1\n",
        "@app.route('/home')\ndef index():\n    return 1\n",
    );
    assert_eq!(terms, ["index", "service"]);
}

#[test]
fn a_changed_trailing_comment_does_not_seed_the_function() {
    let terms = terms_of_change(
        "def f():\n    x = 1\n    # one\n",
        "def f():\n    x = 1\n    # two\n",
    );
    assert_eq!(terms, ["service"]);
}

#[test]
fn a_changed_method_seeds_its_class_first() {
    let terms = terms_of_change(
        "class C:\n    def m(self):\n        x = 1\n",
        "class C:\n    def m(self):\n        x = 2\n",
    );
    assert_eq!(terms, ["C", "m", "service"]);
}

#[test]
fn an_async_function_is_seeded_like_any_other() {
    let terms = terms_of_change(
        "async def go():\n    x = 1\n",
        "async def go():\n    x = 2\n",
    );
    assert_eq!(terms, ["go", "service"]);
}

#[test]
fn a_file_with_a_syntax_error_keeps_only_the_declaration_pattern_seeds() {
    let fx = Fixture::init("seeds");
    fx.write("service.py", "class K:\n    def m(self):\n        x = 1\n");
    fx.commit("Base");
    fx.git(&["switch", "-qc", "topic"]);
    fx.write(
        "service.py",
        "class K:\n    def m2(self):\n        x = 1\ndef broken(:\n",
    );
    fx.commit("Change");
    let review = fx.call(&["review", "--base", "main"]);
    // K and m come from the old side, which parses; the new side has an error, so its
    // enclosing class is not found and only the `def` lines of the change are.
    assert_eq!(
        review["terms"],
        json!(["K", "m", "m2", "broken", "service"])
    );
    assert_eq!(review["after_scan"]["parse_errors"], json!({"python": 1}));
    assert!(review["before_scan"].get("parse_errors").is_none());
    assert_eq!(review["coverage"]["parse_errors"], json!({"python": 1}));
}
