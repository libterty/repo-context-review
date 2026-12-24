//! TypeScript and JavaScript: import aliases, scopes and call edges from a tree-sitter tree.
//!
//! Only ES modules are understood: named, default and namespace imports. `require` and
//! re-exports bind nothing, and a type-only import binds nothing because it is erased before
//! the program runs. Imports count for the whole file, as they do at run time (they are
//! hoisted). Specifiers are resolved by their text; nothing is read from the file system.
//!
//! The walk is iterative and follows the source order. A function, class or method is a scope,
//! and so is a function or class assigned to a variable (the variable names it) or exported by
//! default (`default`); other function values are transparent. A call in a decorator is credited
//! to the class or method the decorator belongs to.
//!
//! The walk and its state live here. `imports` reads the `import` statements, `scopes`
//! handles functions, classes and methods, the variables and exports that name them and
//! their decorators, and `calls` turns a call site into an edge.

use std::collections::HashMap;
use std::sync::Arc;

use tree_sitter::{Node, TreeCursor};

use super::{Edge, Extract, FunctionSpan, Lang, Limits, ParseFailure};

mod calls;
mod imports;
mod scopes;

use scopes::enclosing_export;

#[derive(Debug, Default)]
pub(super) struct Analysis {
    pub extract: Extract,
    /// Names bound by imports.
    #[cfg_attr(not(test), allow(dead_code))]
    pub aliases: HashMap<String, String>,
}

pub(super) fn analyze(
    lang: Lang,
    path: &str,
    source: &str,
    limits: &Limits,
) -> Result<Analysis, ParseFailure> {
    let tree = super::parse(lang, source, limits)?;
    let root = tree.root_node();
    let mut walker = Walker::new(path, source.as_bytes(), limits.max_depth);
    walker.imports(root);
    walker.run(root)?;
    Ok(walker.finish())
}

/// Without its extension, `/` as `.` and without a trailing `.index`:
/// `web/lib/index.ts` is `web.lib`.
fn module_id(path: &str) -> String {
    let stem = path.rsplit_once('.').map_or(path, |(stem, _)| stem);
    let id = stem.replace('/', ".");
    match id.strip_suffix(".index") {
        Some(package) => package.to_owned(),
        None => id,
    }
}

enum Work<'t> {
    Visit {
        node: Node<'t>,
        depth: usize,
    },
    /// Leaves a function or class: the caller name goes back to this length.
    Leave(usize),
}

/// What visiting a node leaves to do: the children, in visit order, and the caller name to
/// restore once they are done.
#[derive(Default)]
struct Next<'t> {
    children: Vec<Node<'t>>,
    leave: Option<usize>,
}

struct Walker<'s, 't> {
    source: &'s [u8],
    path: Arc<str>,
    /// The directories of the file, for relative specifiers.
    dir: Vec<String>,
    /// Module plus the names of the enclosing functions and classes.
    caller: String,
    /// How many functions and classes enclose the node being visited.
    scopes: usize,
    max_depth: usize,
    aliases: HashMap<String, String>,
    edges: Vec<Edge>,
    /// Decorators that stand beside what they decorate, by the id of that node.
    pending: HashMap<usize, Vec<Node<'t>>>,
    /// `(enclosing scopes, first byte, span)`
    defs: Vec<(usize, usize, FunctionSpan)>,
}

fn children<'t>(node: Node<'t>, cursor: &mut TreeCursor<'t>) -> Vec<Node<'t>> {
    node.named_children(cursor)
        .filter(|child| child.kind() != "comment")
        .collect()
}

impl<'s, 't> Walker<'s, 't> {
    fn new(path: &str, source: &'s [u8], max_depth: usize) -> Self {
        let dir = path.split('/').collect::<Vec<_>>();
        let dir = dir
            .get(..dir.len().saturating_sub(1))
            .unwrap_or_default()
            .iter()
            .map(|part| (*part).to_owned())
            .collect();
        Walker {
            source,
            path: Arc::from(path),
            dir,
            caller: module_id(path),
            scopes: 0,
            max_depth,
            aliases: HashMap::new(),
            edges: Vec::new(),
            pending: HashMap::new(),
            defs: Vec::new(),
        }
    }

    fn finish(mut self) -> Analysis {
        // Enclosing definitions before the ones they contain; left to right within a level.
        self.defs.sort_by_key(|(level, first, _)| (*level, *first));
        Analysis {
            extract: Extract {
                edges: self.edges,
                functions: self.defs.into_iter().map(|(_, _, span)| span).collect(),
            },
            aliases: self.aliases,
        }
    }

    fn text(&self, node: Node<'_>) -> &'s str {
        node.utf8_text(self.source).unwrap_or_default()
    }

    /// The characters of a string literal, or the text of a name.
    fn name_text(&self, node: Node<'_>) -> &'s str {
        if node.kind() == "string" {
            node.named_child(0)
                .filter(|part| part.kind() == "string_fragment")
                .map_or("", |part| self.text(part))
        } else {
            self.text(node)
        }
    }

    fn run(&mut self, root: Node<'t>) -> Result<(), ParseFailure> {
        let mut cursor = root.walk();
        let mut stack = vec![Work::Visit {
            node: root,
            depth: 0,
        }];
        while let Some(work) = stack.pop() {
            let (node, depth) = match work {
                Work::Leave(length) => {
                    self.caller.truncate(length);
                    self.scopes = self.scopes.saturating_sub(1);
                    continue;
                }
                Work::Visit { node, depth } => (node, depth),
            };
            if depth > self.max_depth {
                return Err(ParseFailure::TooDeep);
            }
            let next = self.visit(node, &mut cursor);
            // Last in, first out: the scope ends after its children, which come in reverse.
            if let Some(length) = next.leave {
                stack.push(Work::Leave(length));
            }
            for child in next.children.into_iter().rev() {
                stack.push(Work::Visit {
                    node: child,
                    depth: depth + 1,
                });
            }
        }
        Ok(())
    }

    fn visit(&mut self, node: Node<'t>, cursor: &mut TreeCursor<'t>) -> Next<'t> {
        match node.kind() {
            "function_declaration"
            | "generator_function_declaration"
            | "class_declaration"
            | "abstract_class_declaration"
            | "method_definition" => {
                let named = node.child_by_field_name("name");
                let name = named.map_or("default", |name| self.member_name(name));
                let outer = enclosing_export(node);
                let body = children(node, cursor);
                self.definition(outer, node.id(), (name, named.is_some()), body)
            }
            "export_statement" => self.export(node, cursor),
            "variable_declarator" => self.variable(node, cursor),
            "class_body" => Next {
                children: self.members(node, cursor),
                leave: None,
            },
            "call_expression" => {
                let callee = node.child_by_field_name("function");
                self.call(node, callee);
                plain(node, cursor)
            }
            "new_expression" => {
                let callee = node.child_by_field_name("constructor");
                self.call(node, callee);
                plain(node, cursor)
            }
            _ => plain(node, cursor),
        }
    }
}

fn plain<'t>(node: Node<'t>, cursor: &mut TreeCursor<'t>) -> Next<'t> {
    Next {
        children: children(node, cursor),
        leave: None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    pub(super) fn run(path: &str, source: &str) -> Analysis {
        let lang = Lang::of_path(path.as_bytes()).expect("a TS or JS path");
        analyze(lang, path, source, &Limits::default()).expect("parses")
    }

    pub(super) fn alias(path: &str, source: &str, name: &str) -> Option<String> {
        run(path, source).aliases.get(name).cloned()
    }

    pub(super) fn aliases(path: &str, source: &str) -> Vec<(String, String)> {
        let mut pairs: Vec<_> = run(path, source).aliases.into_iter().collect();
        pairs.sort();
        pairs
    }

    /// `caller -> callee @line`, in the order the edges were found.
    pub(super) fn edges(path: &str, source: &str) -> Vec<String> {
        run(path, source)
            .extract
            .edges
            .iter()
            .map(|e| format!("{} -> {} @{}", e.caller, e.callee, e.line))
            .collect()
    }

    /// `name @start-end` of each function, in seed order.
    pub(super) fn spans(path: &str, source: &str) -> Vec<String> {
        run(path, source)
            .extract
            .functions
            .iter()
            .map(|f| format!("{} @{}-{}", f.name, f.start, f.end))
            .collect()
    }

    pub(super) fn pairs(rows: &[(&str, &str)]) -> Vec<(String, String)> {
        rows.iter()
            .map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))
            .collect()
    }

    #[test]
    fn module_ids_drop_the_extension_and_a_trailing_index() {
        let rows = [
            ("web/lib/index.ts", "web.lib"),
            ("web/pricing.ts", "web.pricing"),
            ("web/a.test.tsx", "web.a.test"),
            ("index.js", "index"),
            ("web/index.mjs", "web"),
            ("web/indexer.ts", "web.indexer"),
        ];
        for (path, module) in rows {
            let found = edges(path, "f();\n");
            assert_eq!(found, [format!("{module} -> f @1")], "{path}");
        }
    }

    #[test]
    fn tsx_with_generics_and_jsx_parses() {
        let source = "\
import { useState } from 'react';
export const Box = <T,>(props: { v: T }) => {
  const [n, setN] = useState<number>(0);
  return <div onClick={() => setN(n + 1)}>{render(props.v)}</div>;
};
";
        assert_eq!(
            edges("web/Box.tsx", source),
            [
                "web.Box.Box -> react.useState @3",
                "web.Box.Box -> setN @4",
                "web.Box.Box -> render @4",
            ]
        );
    }

    #[test]
    fn jsx_in_a_js_file_parses() {
        let source = "export function App() { return <A x={f()} />; }\n";
        assert_eq!(edges("web/App.jsx", source), ["web.App.App -> f @1"]);
    }

    #[test]
    fn typescript_syntax_does_not_confuse_the_walk() {
        let source = "\
interface I { m(): void; }
abstract class Q { abstract m(): void; foo(): void; }
enum E { A = f() }
namespace N { export function g() { h(); } }
function over(a: string): void;
function over(a: number): void;
function over(a: any) { k(a as any); }
";
        assert_eq!(
            edges("m.ts", source),
            ["m -> f @3", "m.g -> h @4", "m.over -> k @7"]
        );
    }

    // ---- failure ----

    #[test]
    fn a_syntax_error_is_a_parse_failure() {
        let lang = Lang::TypeScript;
        let failed = analyze(lang, "m.ts", "function (:\n", &Limits::default());
        assert_eq!(failed.err(), Some(ParseFailure::Syntax));
        let lang = Lang::JavaScript;
        let failed = analyze(lang, "m.js", "let = = 1;\n", &Limits::default());
        assert_eq!(failed.err(), Some(ParseFailure::Syntax));
    }

    #[test]
    fn a_tree_deeper_than_the_limit_is_too_deep() {
        let source = format!("x = {}1{};\n", "[".repeat(2000), "]".repeat(2000));
        let failed = analyze(Lang::JavaScript, "m.js", &source, &Limits::default());
        assert_eq!(failed.err(), Some(ParseFailure::TooDeep));
    }
}
