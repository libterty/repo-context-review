//! Go: import aliases, scopes and call edges from a tree-sitter tree.

use std::collections::HashMap;
use std::sync::Arc;

use tree_sitter::Node;

use super::{Edge, Extract, FunctionSpan, Lang, Limits, ParseFailure};

#[derive(Debug, Default)]
pub(super) struct Analysis {
    pub extract: Extract,
    /// Names bound by imports: the alias or package name to the import path.
    #[cfg_attr(not(test), allow(dead_code))]
    pub aliases: HashMap<String, String>,
}

pub(super) fn analyze(path: &str, source: &str, limits: &Limits) -> Result<Analysis, ParseFailure> {
    let tree = super::parse(Lang::Go, source, limits)?;
    let mut walker = Walker::new(path, source.as_bytes());
    walker.run(tree.root_node(), limits.max_depth)?;
    Ok(walker.finish())
}

/// `orders/checkout` is `orders.checkout`.
fn dotted(directory: &str) -> String {
    directory.replace('/', ".")
}

/// The package name an import without an alias binds: the last path segment, or the one before
/// it when that is a major version (`x/y/v2`), and without a `.vN` suffix (`yaml.v3`).
fn package_name(import_path: &str) -> &str {
    let mut segments = import_path.rsplit('/');
    let last = segments.next().unwrap_or(import_path);
    let name = match segments.next() {
        Some(previous) if is_major_version(last) => previous,
        _ => last,
    };
    match name.rsplit_once(".v") {
        Some((base, digits)) if !base.is_empty() && all_digits(digits) => base,
        _ => name,
    }
}

fn all_digits(text: &str) -> bool {
    !text.is_empty() && text.bytes().all(|b| b.is_ascii_digit())
}

fn is_major_version(segment: &str) -> bool {
    segment.strip_prefix('v').is_some_and(all_digits)
}

/// Looks through parentheses: `(f)(x)` calls a plain name.
fn unparenthesized(mut node: Node<'_>) -> Node<'_> {
    while node.kind() == "parenthesized_expression" && node.named_child_count() == 1 {
        match node.named_child(0) {
            Some(inner) => node = inner,
            None => break,
        }
    }
    node
}

struct Walker<'s> {
    source: &'s [u8],
    path: Arc<str>,
    /// What a function name is put after: the directory id, or nothing for the repository root.
    prefix: String,
    /// The current caller; a function replaces it for the length of its subtree. Outside any
    /// function it is the directory id (the file's module id at the repository root).
    caller: String,
    aliases: HashMap<String, String>,
    edges: Vec<Edge>,
    functions: Vec<FunctionSpan>,
}

impl<'s> Walker<'s> {
    fn new(path: &str, source: &'s [u8]) -> Self {
        let (directory, file) = path.rsplit_once('/').unwrap_or(("", path));
        let prefix = dotted(directory);
        let caller = if prefix.is_empty() {
            dotted(file.strip_suffix(".go").unwrap_or(file))
        } else {
            prefix.clone()
        };
        Walker {
            source,
            path: Arc::from(path),
            prefix,
            caller,
            aliases: HashMap::new(),
            edges: Vec::new(),
            functions: Vec::new(),
        }
    }

    fn finish(self) -> Analysis {
        Analysis {
            extract: Extract {
                edges: self.edges,
                functions: self.functions,
            },
            aliases: self.aliases,
        }
    }

    fn text(&self, node: Node<'_>) -> &'s str {
        node.utf8_text(self.source).unwrap_or_default()
    }

    /// Imports come before every other declaration, so the whole table is known by the time a
    /// call is met.
    fn imports(&mut self, root: Node<'_>) {
        let mut cursor = root.walk();
        let mut specs = Vec::new();
        for declaration in root.named_children(&mut cursor) {
            if declaration.kind() != "import_declaration" {
                continue;
            }
            let mut inner = declaration.walk();
            for item in declaration.named_children(&mut inner) {
                match item.kind() {
                    "import_spec" => specs.push(item),
                    "import_spec_list" => {
                        let mut list = item.walk();
                        specs.extend(
                            item.named_children(&mut list)
                                .filter(|spec| spec.kind() == "import_spec"),
                        );
                    }
                    _ => {}
                }
            }
        }
        for spec in specs {
            let Some(literal) = spec.child_by_field_name("path") else {
                continue;
            };
            let import_path = self.text(literal).trim_matches(['"', '`']).to_owned();
            let name = match spec.child_by_field_name("name") {
                Some(name) if matches!(name.kind(), "blank_identifier" | "dot") => continue,
                Some(name) => self.text(name),
                None => package_name(&import_path),
            };
            if name.is_empty() {
                continue;
            }
            let name = name.to_owned();
            self.aliases.insert(name, import_path);
        }
    }

    fn run(&mut self, root: Node<'_>, max_depth: usize) -> Result<(), ParseFailure> {
        self.imports(root);
        let mut cursor = root.walk();
        let mut depth = 0usize;
        // The depth and caller length to go back to when a function's subtree is left.
        let mut scopes: Vec<(usize, usize)> = Vec::new();
        'walk: loop {
            let node = cursor.node();
            if matches!(node.kind(), "function_declaration" | "method_declaration") {
                scopes.push((depth, self.caller.len()));
                self.enter(node);
            } else if node.kind() == "call_expression" {
                self.call(node);
            }
            if node.child_count() > 0 {
                if depth >= max_depth {
                    return Err(ParseFailure::TooDeep);
                }
                if cursor.goto_first_child() {
                    depth += 1;
                    continue;
                }
            }
            loop {
                if let Some(&(_, length)) = scopes.last().filter(|(at, _)| *at == depth) {
                    self.caller.truncate(length);
                    scopes.pop();
                }
                if cursor.goto_next_sibling() {
                    continue 'walk;
                }
                if !cursor.goto_parent() {
                    return Ok(());
                }
                depth -= 1;
            }
        }
    }

    /// Records a function or method and makes it the caller.
    fn enter(&mut self, node: Node<'_>) {
        let name = node
            .child_by_field_name("name")
            .map(|n| self.text(n))
            .unwrap_or_default();
        let receiver = node
            .child_by_field_name("receiver")
            .and_then(|list| self.receiver_type(list));
        let mut caller = self.prefix.clone();
        for part in receiver.into_iter().chain(Some(name)) {
            if !caller.is_empty() {
                caller.push('.');
            }
            caller.push_str(part);
        }
        self.functions.push(FunctionSpan {
            name: name.to_owned(),
            qualified: caller.clone(),
            start: node.start_position().row + 1,
            end: node.end_position().row + 1,
        });
        self.caller = caller;
    }

    /// The type name of a receiver: `(h *H)`, `(H)` and `(g *G[T])` all name the type.
    fn receiver_type(&self, list: Node<'_>) -> Option<&'s str> {
        let mut node = list.named_child(0)?.child_by_field_name("type")?;
        while matches!(node.kind(), "pointer_type" | "generic_type") {
            node = match node.kind() {
                "generic_type" => node.child_by_field_name("type")?,
                _ => node.named_child(0)?,
            };
        }
        (node.kind() == "type_identifier").then(|| self.text(node))
    }

    /// An edge for a call whose callee is a name, or a chain of selectors on a name. A call on
    /// anything else (a generic instantiation, `f()()`, `x[0].m()`, a function literal) has no
    /// edge of its own; its parts are still visited.
    fn call(&mut self, node: Node<'_>) {
        let mut tail: Vec<&str> = Vec::new();
        let mut at = node.child_by_field_name("function").map(unparenthesized);
        while let Some(current) = at {
            if current.kind() != "selector_expression" {
                break;
            }
            if let Some(field) = current.child_by_field_name("field") {
                tail.push(self.text(field));
            }
            at = current.child_by_field_name("operand").map(unparenthesized);
        }
        let Some(base) = at.filter(|n| n.kind() == "identifier") else {
            return;
        };
        let name = self.text(base);
        let mut callee = self
            .aliases
            .get(name)
            .map_or(name, String::as_str)
            .to_owned();
        for part in tail.iter().rev() {
            callee.push('.');
            callee.push_str(part);
        }
        self.edges.push(Edge {
            caller: self.caller.clone(),
            callee,
            path: Arc::clone(&self.path),
            line: node.start_position().row + 1,
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(path: &str, source: &str) -> Analysis {
        analyze(path, source, &Limits::default()).expect("parses")
    }

    /// The import table, sorted.
    fn imports(source: &str) -> Vec<(String, String)> {
        let mut found: Vec<_> = run("a/b.go", source).aliases.into_iter().collect();
        found.sort();
        found
    }

    fn pairs(rows: &[(&str, &str)]) -> Vec<(String, String)> {
        rows.iter()
            .map(|(a, b)| ((*a).to_owned(), (*b).to_owned()))
            .collect()
    }

    /// `caller -> callee @line`, in the order the edges were found.
    fn edges(path: &str, source: &str) -> Vec<String> {
        run(path, source)
            .extract
            .edges
            .iter()
            .map(|e| format!("{} -> {} @{}", e.caller, e.callee, e.line))
            .collect()
    }

    fn spans(source: &str) -> Vec<(String, usize, usize)> {
        run("a/b.go", source)
            .extract
            .functions
            .into_iter()
            .map(|f| (f.name, f.start, f.end))
            .collect()
    }

    #[test]
    fn a_named_import_binds_its_alias() {
        assert_eq!(
            imports("package a\nimport p \"example.org/shop/orders/pricing\"\n"),
            pairs(&[("p", "example.org/shop/orders/pricing")])
        );
    }

    #[test]
    fn an_import_without_an_alias_binds_the_last_path_segment() {
        assert_eq!(
            imports("package a\nimport \"example.org/shop/orders/checkout\"\n"),
            pairs(&[("checkout", "example.org/shop/orders/checkout")])
        );
        assert_eq!(
            imports("package a\nimport \"fmt\"\nimport `net/http`\n"),
            pairs(&[("fmt", "fmt"), ("http", "net/http")])
        );
    }

    #[test]
    fn a_version_suffix_is_not_the_package_name() {
        assert_eq!(
            imports("package a\nimport \"gopkg.in/yaml.v3\"\n"),
            pairs(&[("yaml", "gopkg.in/yaml.v3")])
        );
        assert_eq!(
            imports("package a\nimport \"github.com/x/y/v2\"\n"),
            pairs(&[("y", "github.com/x/y/v2")])
        );
        // Nothing before it to fall back on, and not a version at all.
        assert_eq!(
            imports("package a\nimport \"v2\"\nimport \"x/vx\"\nimport \"a.v\"\n"),
            pairs(&[("a.v", "a.v"), ("v2", "v2"), ("vx", "x/vx")])
        );
    }

    #[test]
    fn blank_and_dot_imports_bind_nothing() {
        assert_eq!(
            imports("package a\nimport _ \"x/driver\"\nimport . \"x/dsl\"\n"),
            pairs(&[])
        );
    }

    #[test]
    fn grouped_and_single_line_imports_are_both_read() {
        let source = "package a\n\nimport (\n\t\"os\"\n\tj \"encoding/json\"\n\t_ \"x/y\"\n)\nimport \"io\"\n";
        assert_eq!(
            imports(source),
            pairs(&[("io", "io"), ("j", "encoding/json"), ("os", "os")])
        );
    }

    #[test]
    fn a_function_is_its_own_caller_under_the_directory_id() {
        let source = "package checkout\n\nfunc Checkout() {\n\thelper()\n}\n";
        assert_eq!(
            edges("orders/checkout/checkout.go", source),
            ["orders.checkout.Checkout -> helper @4"]
        );
    }

    #[test]
    fn a_method_is_credited_to_its_receiver_type_without_the_pointer() {
        let source = "package api\n\
                      type H struct{}\n\
                      func (h *H) Submit() { run() }\n\
                      func (H) Plain() { run() }\n\
                      func (g *G[T]) Generic() { run() }\n";
        assert_eq!(
            edges("orders/api/api.go", source),
            [
                "orders.api.H.Submit -> run @3",
                "orders.api.H.Plain -> run @4",
                "orders.api.G.Generic -> run @5",
            ]
        );
    }

    #[test]
    fn a_file_at_the_root_has_no_directory_id() {
        let source = "package main\nvar x = f()\nfunc run() { g() }\n";
        assert_eq!(edges("main.go", source), ["main -> f @2", "run -> g @3"]);
    }

    #[test]
    fn package_level_calls_belong_to_the_directory() {
        let source = "package a\nvar x = f()\n";
        assert_eq!(edges("lib/a.go", source), ["lib -> f @2"]);
    }

    #[test]
    fn a_selector_chain_keeps_its_parts_and_an_alias_becomes_the_import_path() {
        let source = "package a\n\
                      import p \"example.org/shop/orders/pricing\"\n\
                      func F(s S) {\n\
                      \ts.repo.Save()\n\
                      \tp.PayableCents()\n\
                      \tp.Nested.Deep()\n\
                      }\n";
        assert_eq!(
            edges("a/a.go", source),
            [
                "a.F -> s.repo.Save @4",
                "a.F -> example.org/shop/orders/pricing.PayableCents @5",
                "a.F -> example.org/shop/orders/pricing.Nested.Deep @6",
            ]
        );
    }

    #[test]
    fn go_and_defer_statements_make_edges() {
        let source =
            "package a\nfunc F() {\n\tgo worker()\n\tdefer cleanup()\n\tdefer mu.Unlock()\n}\n";
        assert_eq!(
            edges("a/a.go", source),
            [
                "a.F -> worker @3",
                "a.F -> cleanup @4",
                "a.F -> mu.Unlock @5"
            ]
        );
    }

    #[test]
    fn generic_instantiations_and_literal_calls_make_no_edge_but_their_parts_are_visited() {
        let source = "package a\n\
                      func F() {\n\
                      \tG[int](inner())\n\
                      \tfunc() { body() }()\n\
                      \tx[0].m()\n\
                      \tf()()\n\
                      \t(h)()\n\
                      }\n";
        assert_eq!(
            edges("a/a.go", source),
            [
                "a.F -> inner @3",
                "a.F -> body @4",
                "a.F -> f @6",
                "a.F -> h @7",
            ]
        );
    }

    #[test]
    fn calls_in_a_function_literal_belong_to_the_enclosing_function() {
        let source = "package a\nfunc F() {\n\tg := func() {\n\t\tinside()\n\t}\n\tg()\n}\nfunc H() { after() }\n";
        assert_eq!(
            edges("a/a.go", source),
            ["a.F -> inside @4", "a.F -> g @6", "a.H -> after @8"]
        );
    }

    #[test]
    fn a_call_over_several_lines_is_at_its_first_line() {
        let source = "package a\nfunc F() {\n\tfoo(\n\t\t1,\n\t\t2,\n\t)\n\ts.\n\t\tbar()\n}\n";
        assert_eq!(
            edges("a/a.go", source),
            ["a.F -> foo @3", "a.F -> s.bar @7"]
        );
    }

    #[test]
    fn functions_and_methods_are_spans_in_source_order() {
        let source = "package a\n\nfunc One() {\n\tx()\n}\n\ntype T struct{}\n\nfunc (t *T) Two() {}\nfunc three()\n";
        assert_eq!(
            spans(source),
            [
                ("One".to_owned(), 3, 5),
                ("Two".to_owned(), 9, 9),
                ("three".to_owned(), 10, 10)
            ]
        );
    }

    #[test]
    fn a_syntax_error_is_a_failure() {
        assert_eq!(
            analyze("a/a.go", "package a\nfunc (", &Limits::default()).err(),
            Some(ParseFailure::Syntax)
        );
    }

    #[test]
    fn a_deeply_nested_tree_is_too_deep_and_walked_without_recursion() {
        let source = format!(
            "package a\nfunc F() {{\n{}x(){}\n}}\n",
            "func() {".repeat(600),
            "}()".repeat(600)
        );
        assert_eq!(
            analyze("a/a.go", &source, &Limits::default()).err(),
            Some(ParseFailure::TooDeep)
        );
    }
}
