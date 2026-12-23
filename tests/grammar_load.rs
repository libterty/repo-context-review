use repo_context_review::callgraph::language_for;
use tree_sitter::Parser;

fn assert_parses_cleanly(ext: &str, source: &str) {
    let language = language_for(ext).unwrap_or_else(|| panic!("no grammar for {ext}"));
    let mut parser = Parser::new();
    parser
        .set_language(&language)
        .unwrap_or_else(|e| panic!("set_language failed for {ext}: {e}"));
    let tree = parser.parse(source, None).expect("parse returned no tree");
    assert!(!tree.root_node().has_error(), "syntax error parsing {ext}");
}

#[test]
fn python_grammar_parses() {
    assert_parses_cleanly("py", "def f():\n    g()\n");
}

#[test]
fn javascript_grammar_parses() {
    assert_parses_cleanly("js", "export function f(){ g() }");
}

#[test]
fn typescript_grammar_parses() {
    assert_parses_cleanly("ts", "const x: number = f();");
}

#[test]
fn tsx_grammar_parses() {
    assert_parses_cleanly("tsx", "const x = <A/>;");
}

#[test]
fn go_grammar_parses() {
    assert_parses_cleanly("go", "package p\nfunc F(){ G() }\n");
}

#[test]
fn rust_grammar_parses() {
    assert_parses_cleanly("rs", "fn f() { g(); }\n");
}

#[test]
fn every_supported_extension_maps_to_a_language() {
    for ext in [
        "py", "js", "jsx", "mjs", "cjs", "ts", "mts", "cts", "tsx", "go", "rs",
    ] {
        assert!(language_for(ext).is_some(), "{ext} should be supported");
    }
}

#[test]
fn unknown_extensions_return_none() {
    for ext in ["rb", "", "PY", "py ", "RS", "rlib"] {
        assert!(language_for(ext).is_none(), "{ext:?} should be unsupported");
    }
}

#[test]
fn broken_code_is_reported_as_error() {
    let language = language_for("py").expect("python grammar");
    let mut parser = Parser::new();
    parser.set_language(&language).expect("set_language");
    let tree = parser.parse("def (:\n", None).expect("tree");
    assert!(tree.root_node().has_error());
}
