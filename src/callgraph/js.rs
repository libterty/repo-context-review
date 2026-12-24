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

use std::collections::HashMap;
use std::sync::Arc;

use tree_sitter::{Node, TreeCursor};

use super::{Edge, Extract, FunctionSpan, Lang, Limits, ParseFailure};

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

/// Extensions a specifier may carry that the module id leaves out.
const EXTENSIONS: [&str; 8] = ["js", "jsx", "mjs", "cjs", "ts", "tsx", "mts", "cts"];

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

/// The module a specifier names. A relative one is resolved against `dir`, the directories of
/// the importing file; one that climbs out of the repository keeps its text, as do a package
/// name and the repository root.
fn resolve(dir: &[&str], spec: &str) -> String {
    let relative = spec == "." || spec == ".." || spec.starts_with("./") || spec.starts_with("../");
    if !relative {
        return spec.to_owned();
    }
    let mut parts: Vec<&str> = dir.to_vec();
    for part in spec.split('/') {
        match part {
            "" | "." => {}
            ".." => {
                if parts.pop().is_none() {
                    return spec.to_owned();
                }
            }
            name => parts.push(name),
        }
    }
    if let Some(last) = parts.last_mut()
        && let Some((stem, ext)) = last.rsplit_once('.')
        && EXTENSIONS.contains(&ext)
    {
        *last = stem;
    }
    if parts.len() > 1 && parts.last() == Some(&"index") {
        parts.pop();
    }
    if parts.is_empty() {
        spec.to_owned()
    } else {
        parts.join(".")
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

/// Whether the node has a `type` keyword of its own: `import type`, `{ type T }`.
fn has_type_keyword<'t>(node: Node<'t>, cursor: &mut TreeCursor<'t>) -> bool {
    node.children(cursor).any(|child| child.kind() == "type")
}

/// Looks through parentheses and TypeScript's `!`: `(f)(x)` and `a!.b()` call plain names.
fn unwrapped<'t>(mut node: Node<'t>) -> Node<'t> {
    while matches!(
        node.kind(),
        "parenthesized_expression" | "non_null_expression"
    ) && node.named_child_count() == 1
    {
        match node.named_child(0) {
            Some(inner) => node = inner,
            None => break,
        }
    }
    node
}

/// A value that is a function or a class, which a variable or a default export names.
fn is_definition_value(node: Node<'_>) -> bool {
    matches!(
        node.kind(),
        "function_expression" | "generator_function" | "arrow_function" | "class"
    )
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

    /// The import aliases of the file's top-level `import` statements.
    fn imports(&mut self, root: Node<'t>) {
        let mut cursor = root.walk();
        for statement in children(root, &mut cursor) {
            if statement.kind() == "import_statement" {
                self.import(statement, &mut cursor);
            }
        }
    }

    fn import(&mut self, statement: Node<'t>, cursor: &mut TreeCursor<'t>) {
        if has_type_keyword(statement, cursor) {
            return;
        }
        let Some(spec) = statement.child_by_field_name("source") else {
            return;
        };
        let dir: Vec<&str> = self.dir.iter().map(String::as_str).collect();
        let module = resolve(&dir, self.name_text(spec));
        for clause in children(statement, cursor) {
            if clause.kind() != "import_clause" {
                continue;
            }
            for part in children(clause, cursor) {
                match part.kind() {
                    "identifier" => {
                        let name = self.text(part).to_owned();
                        self.aliases.insert(name, format!("{module}.default"));
                    }
                    "namespace_import" => {
                        if let Some(name) = part.named_child(0) {
                            self.aliases
                                .insert(self.text(name).to_owned(), module.clone());
                        }
                    }
                    "named_imports" => self.named_imports(part, &module, cursor),
                    _ => {}
                }
            }
        }
    }

    fn named_imports(&mut self, list: Node<'t>, module: &str, cursor: &mut TreeCursor<'t>) {
        for specifier in children(list, cursor) {
            if specifier.kind() != "import_specifier" || has_type_keyword(specifier, cursor) {
                continue;
            }
            let Some(name) = specifier.child_by_field_name("name") else {
                continue;
            };
            let name = self.name_text(name);
            let bound = specifier
                .child_by_field_name("alias")
                .map_or(name, |alias| self.name_text(alias));
            self.aliases
                .insert(bound.to_owned(), format!("{module}.{name}"));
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

    /// The name a method or class goes by; a computed key has none worth showing.
    fn member_name(&self, name: Node<'_>) -> &'s str {
        match name.kind() {
            "computed_property_name" => "<computed>",
            _ => self.name_text(name),
        }
    }

    /// `export default <function or class>` is a scope called `default`. Decorators written
    /// before `export` go to the declaration they decorate.
    fn export(&mut self, node: Node<'t>, cursor: &mut TreeCursor<'t>) -> Next<'t> {
        let (decorators, rest): (Vec<_>, Vec<_>) = children(node, cursor)
            .into_iter()
            .partition(|child| child.kind() == "decorator");
        let target = node
            .child_by_field_name("declaration")
            .or_else(|| node.child_by_field_name("value"));
        if let Some(value) = target.filter(|value| is_definition_value(*value)) {
            let mut inside = decorators;
            inside.extend(children(value, cursor));
            return self.definition(node, value.id(), ("default", false), inside);
        }
        match target {
            Some(declaration) if !decorators.is_empty() => {
                self.pending.insert(declaration.id(), decorators);
                Next {
                    children: rest,
                    leave: None,
                }
            }
            _ => plain(node, cursor),
        }
    }

    /// `const f = () => ...`, `let C = class {}`: the variable names the function or class.
    fn variable(&mut self, node: Node<'t>, cursor: &mut TreeCursor<'t>) -> Next<'t> {
        let name = node
            .child_by_field_name("name")
            .filter(|name| name.kind() == "identifier");
        let value = node
            .child_by_field_name("value")
            .filter(|value| is_definition_value(*value));
        let (Some(name), Some(value)) = (name, value) else {
            return plain(node, cursor);
        };
        let mut outer = node;
        if let Some(statement) = node.parent()
            && statement.named_child_count() == 1
        {
            outer = enclosing_export(statement);
        }
        let name = self.text(name);
        self.definition(outer, value.id(), (name, true), children(value, cursor))
    }

    /// The members of a class body. A decorator that stands before a method is credited to the
    /// method; before anything else, to the class.
    fn members(&mut self, body: Node<'t>, cursor: &mut TreeCursor<'t>) -> Vec<Node<'t>> {
        let mut found = Vec::new();
        let mut decorators: Vec<Node<'t>> = Vec::new();
        for member in children(body, cursor) {
            if member.kind() == "decorator" {
                decorators.push(member);
            } else if member.kind() == "method_definition" && !decorators.is_empty() {
                self.pending
                    .insert(member.id(), std::mem::take(&mut decorators));
                found.push(member);
            } else {
                found.append(&mut decorators);
                found.push(member);
            }
        }
        found.append(&mut decorators);
        found
    }

    /// A function or class. `outer` is the node whose lines it covers, `key` the node the
    /// decorators waiting for it are filed under. `name` is the caller name and whether it is a
    /// real name: an anonymous default export is a scope called `default`, but searching for
    /// the word would find nothing useful, so it is not a span.
    fn definition(
        &mut self,
        outer: Node<'t>,
        key: usize,
        (name, named): (&str, bool),
        body: Vec<Node<'t>>,
    ) -> Next<'t> {
        let mut inside = self.pending.remove(&key).unwrap_or_default();
        let first = inside
            .iter()
            .map(|decorator| decorator.start_position().row)
            .fold(outer.start_position().row, usize::min);
        if named {
            self.defs.push((
                self.scopes,
                outer.start_byte(),
                FunctionSpan {
                    name: name.to_owned(),
                    qualified: format!("{}.{name}", self.caller),
                    start: first + 1,
                    end: outer.end_position().row + 1,
                },
            ));
        }
        let length = self.caller.len();
        self.caller.push('.');
        self.caller.push_str(name);
        self.scopes += 1;
        inside.extend(body);
        Next {
            children: inside,
            leave: Some(length),
        }
    }

    /// An edge for a call whose callee is a name, or a chain of members on a name. A call on
    /// anything else (`a().b()`, `x[0].m()`) has no edge of its own; its parts are still visited.
    fn call(&mut self, node: Node<'_>, callee: Option<Node<'_>>) {
        let mut tail: Vec<&str> = Vec::new();
        let mut at = callee.map(unwrapped);
        while let Some(current) = at {
            if current.kind() != "member_expression" {
                break;
            }
            if let Some(property) = current.child_by_field_name("property") {
                tail.push(self.text(property));
            }
            at = current.child_by_field_name("object").map(unwrapped);
        }
        let Some(base) = at.filter(|n| matches!(n.kind(), "identifier" | "this" | "super")) else {
            return;
        };
        tail.reverse();
        let id = self.text(base);
        let mut callee = self.aliases.get(id).map_or(id, String::as_str).to_owned();
        for name in tail {
            callee.push('.');
            callee.push_str(name);
        }
        self.edges.push(Edge {
            caller: self.caller.clone(),
            callee,
            path: Arc::clone(&self.path),
            line: node.start_position().row + 1,
        });
    }
}

/// The `export` statement around a declaration, or the declaration itself.
fn enclosing_export(node: Node<'_>) -> Node<'_> {
    node.parent()
        .filter(|parent| parent.kind() == "export_statement")
        .unwrap_or(node)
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

    fn run(path: &str, source: &str) -> Analysis {
        let lang = Lang::of_path(path.as_bytes()).expect("a TS or JS path");
        analyze(lang, path, source, &Limits::default()).expect("parses")
    }

    fn alias(path: &str, source: &str, name: &str) -> Option<String> {
        run(path, source).aliases.get(name).cloned()
    }

    fn aliases(path: &str, source: &str) -> Vec<(String, String)> {
        let mut pairs: Vec<_> = run(path, source).aliases.into_iter().collect();
        pairs.sort();
        pairs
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

    /// `name @start-end` of each function, in seed order.
    fn spans(path: &str, source: &str) -> Vec<String> {
        run(path, source)
            .extract
            .functions
            .iter()
            .map(|f| format!("{} @{}-{}", f.name, f.start, f.end))
            .collect()
    }

    fn pairs(rows: &[(&str, &str)]) -> Vec<(String, String)> {
        rows.iter()
            .map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))
            .collect()
    }

    // ---- Task 1: imports and the alias table ----

    #[test]
    fn a_named_import_with_an_alias_binds_the_alias_to_module_and_name() {
        let source = "import { payableCents as due, round } from './pricing';\n";
        assert_eq!(
            aliases("web/checkout.ts", source),
            pairs(&[
                ("due", "web.pricing.payableCents"),
                ("round", "web.pricing.round")
            ])
        );
    }

    #[test]
    fn default_and_namespace_imports() {
        assert_eq!(
            alias("web/a.ts", "import X from './lib';\n", "X").as_deref(),
            Some("web.lib.default")
        );
        assert_eq!(
            alias("web/a.ts", "import * as p from './pricing';\n", "p").as_deref(),
            Some("web.pricing")
        );
        assert_eq!(
            aliases("web/a.ts", "import X, { a as b } from './m';\n"),
            pairs(&[("X", "web.m.default"), ("b", "web.m.a")])
        );
        assert_eq!(
            aliases("web/a.ts", "import X, * as ns from './m';\n"),
            pairs(&[("X", "web.m.default"), ("ns", "web.m")])
        );
        assert_eq!(
            alias("web/a.ts", "import { default as D } from './m';\n", "D").as_deref(),
            Some("web.m.default")
        );
    }

    #[test]
    fn package_specifiers_are_module_names_as_written() {
        assert_eq!(
            alias("a.ts", "import { useState } from 'react';\n", "useState").as_deref(),
            Some("react.useState")
        );
        assert_eq!(
            alias("a.ts", "import { x as y } from '@scope/pkg';\n", "y").as_deref(),
            Some("@scope/pkg.x")
        );
        assert_eq!(
            alias("a.ts", "import fs from \"node:fs\";\n", "fs").as_deref(),
            Some("node:fs.default")
        );
    }

    #[test]
    fn relative_specifiers_resolve_against_the_directory_without_extensions() {
        let rows: [(&str, &str, &str); 11] = [
            ("web/api.ts", "./checkout.js", "web.checkout"),
            ("web/api.ts", "./checkout.ts", "web.checkout"),
            ("web/api.ts", "./checkout.mjs", "web.checkout"),
            ("web/api.ts", "./checkout.tsx", "web.checkout"),
            ("web/api.ts", "../lib/x", "lib.x"),
            ("web/a/b.ts", "../../lib/x.cjs", "lib.x"),
            ("web/api.ts", "./lib/index", "web.lib"),
            ("web/api.ts", "./lib/index.js", "web.lib"),
            ("web/api.ts", ".", "web"),
            ("web/api.ts", "./a/../b", "web.b"),
            ("api.ts", "./x", "x"),
        ];
        for (path, spec, module) in rows {
            let source = format!("import {{ f }} from '{spec}';\n");
            assert_eq!(
                alias(path, &source, "f"),
                Some(format!("{module}.f")),
                "{path}: {spec}"
            );
        }
    }

    #[test]
    fn a_dotted_name_that_is_not_an_extension_stays() {
        assert_eq!(
            alias("web/a.ts", "import { f } from './x.config';\n", "f").as_deref(),
            Some("web.x.config.f")
        );
    }

    #[test]
    fn a_relative_specifier_that_leaves_the_repository_keeps_the_text() {
        assert_eq!(
            alias("web/a.ts", "import { f } from '../../x';\n", "f").as_deref(),
            Some("../../x.f")
        );
        assert_eq!(
            alias("a.ts", "import { f } from '../x.js';\n", "f").as_deref(),
            Some("../x.js.f")
        );
        // The repository root itself has no module name either.
        assert_eq!(
            alias("a.ts", "import d from '.';\n", "d").as_deref(),
            Some("..default")
        );
    }

    #[test]
    fn require_is_not_resolved() {
        let source = "const x = require('./a');\nx.f();\n";
        assert!(run("web/m.js", source).aliases.is_empty());
        assert_eq!(
            edges("web/m.js", source),
            ["web.m -> require @1", "web.m -> x.f @2"]
        );
        // TypeScript's `import x = require()` is not ESM either.
        let source = "import q = require('./q');\nq.f();\n";
        assert!(run("web/m.ts", source).aliases.is_empty());
        assert_eq!(edges("web/m.ts", source), ["web.m -> q.f @2"]);
    }

    #[test]
    fn re_exports_are_not_followed() {
        let source = "export { a as b } from './x';\nexport * from './y';\nexport * as ns from './z';\nb();\n";
        assert!(run("web/m.ts", source).aliases.is_empty());
        assert_eq!(edges("web/m.ts", source), ["web.m -> b @4"]);
    }

    #[test]
    fn type_only_imports_bind_nothing() {
        // A type is erased before the program runs, so `T()` is not a call of `./t`.
        let source = "import type { T } from './t';\nimport type D from './d';\nimport type * as N from './n';\nimport { type U, a } from './m';\nT();\nU();\na();\n";
        assert_eq!(aliases("web/m.ts", source), pairs(&[("a", "web.m.a")]));
        assert_eq!(
            edges("web/m.ts", source),
            ["web.m -> T @5", "web.m -> U @6", "web.m -> web.m.a @7"]
        );
    }

    #[test]
    fn imports_apply_to_the_whole_file_even_when_written_late() {
        let source = "f();\nimport { f } from './x';\n";
        assert_eq!(edges("web/m.ts", source), ["web.m -> web.x.f @1"]);
    }

    #[test]
    fn side_effect_imports_and_dynamic_imports_bind_nothing() {
        let source = "import './polyfill';\nconst m = import('./lazy');\n";
        assert!(run("a.ts", source).aliases.is_empty());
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

    // ---- Task 2: scopes and destinations ----

    #[test]
    fn functions_classes_and_methods_are_scopes() {
        let source = "\
function a() { f(); }
class C {
  m() { g(); }
  static s() { h(); }
  constructor() { i(); }
  get v() { return j(); }
}
";
        assert_eq!(
            edges("m.ts", source),
            [
                "m.a -> f @1",
                "m.C.m -> g @3",
                "m.C.s -> h @4",
                "m.C.constructor -> i @5",
                "m.C.v -> j @6"
            ]
        );
    }

    #[test]
    fn a_default_export_is_named_default_unless_it_has_a_name() {
        let source = "export default function () { f(); }\n";
        assert_eq!(edges("m.ts", source), ["m.default -> f @1"]);
        let source = "export default function named() { f(); }\n";
        assert_eq!(edges("m.ts", source), ["m.named -> f @1"]);
        let source = "export default () => f();\n";
        assert_eq!(edges("m.ts", source), ["m.default -> f @1"]);
        let source = "export default class { m() { f(); } }\n";
        assert_eq!(edges("m.ts", source), ["m.default.m -> f @1"]);
        let source = "export default foo();\n";
        assert_eq!(edges("m.ts", source), ["m -> foo @1"]);
    }

    #[test]
    fn a_function_value_takes_the_name_of_its_variable() {
        let source = "\
export const submit = () => checkout();
const g = function () { h(); };
let k = async (x) => { await l(x); };
var C = class { m() { n(); } };
const plain = compute();
";
        assert_eq!(
            edges("web/api.ts", source),
            [
                "web.api.submit -> checkout @1",
                "web.api.g -> h @2",
                "web.api.k -> l @3",
                "web.api.C.m -> n @4",
                "web.api -> compute @5"
            ]
        );
    }

    #[test]
    fn a_nested_function_adds_to_the_caller_name() {
        let source = "\
function outer() {
  function inner() { f(); }
  const arrow = () => g();
  items.map((x) => h(x));
}
";
        assert_eq!(
            edges("m.js", source),
            [
                "m.outer.inner -> f @2",
                "m.outer.arrow -> g @3",
                "m.outer -> items.map @4",
                "m.outer -> h @4"
            ]
        );
    }

    #[test]
    fn a_computed_method_name_is_reported_as_computed() {
        let source = "class A {\n  [\"x\"]() {\n    f();\n  }\n}\n";
        assert_eq!(edges("m.ts", source), ["m.A.<computed> -> f @3"]);
        assert_eq!(spans("m.ts", source), ["A @1-5", "<computed> @2-4"]);
    }

    #[test]
    fn abstract_classes_and_generator_functions_are_scopes_and_spans() {
        let source = "\
abstract class A {
  m() {
    f();
  }
}
function* g() {
  yield h();
}
";
        assert_eq!(edges("m.ts", source), ["m.A.m -> f @3", "m.g -> h @7"]);
        assert_eq!(spans("m.ts", source), ["A @1-5", "g @6-8", "m @2-4"]);
    }

    #[test]
    fn this_new_and_optional_chains() {
        let source = "\
class S {
  m() {
    this.f();
    this.a.b();
    new Foo(1);
    new ns.Bar();
    a?.b();
    a?.b?.();
    a.b?.c.d();
    super.run();
  }
}
";
        assert_eq!(
            edges("m.ts", source),
            [
                "m.S.m -> this.f @3",
                "m.S.m -> this.a.b @4",
                "m.S.m -> Foo @5",
                "m.S.m -> ns.Bar @6",
                "m.S.m -> a.b @7",
                "m.S.m -> a.b @8",
                "m.S.m -> a.b.c.d @9",
                "m.S.m -> super.run @10",
            ]
        );
    }

    #[test]
    fn a_callee_that_is_not_a_name_chain_has_no_edge_but_its_parts_do() {
        let source = "\
a().b();
x[0].m();
(await f()).g();
(h)();
y!.z();
new (getClass())();
f()();
";
        // `x[0].m()` and `(await f()).g()` have no edge of their own.
        assert_eq!(
            edges("m.ts", source),
            [
                "m -> a @1",
                "m -> f @3",
                "m -> h @4",
                "m -> y.z @5",
                "m -> getClass @6",
                "m -> f @7",
            ]
        );
    }

    #[test]
    fn aliases_replace_only_the_leftmost_name() {
        let source = "\
import { payableCents as due } from './pricing';
import * as p from './pricing';
import X from './lib';
due();
p.payableCents();
p.a.b();
X.run();
other.due();
this.due();
";
        assert_eq!(
            edges("web/checkout.ts", source),
            [
                "web.checkout -> web.pricing.payableCents @4",
                "web.checkout -> web.pricing.payableCents @5",
                "web.checkout -> web.pricing.a.b @6",
                "web.checkout -> web.lib.default.run @7",
                "web.checkout -> other.due @8",
                "web.checkout -> this.due @9",
            ]
        );
    }

    #[test]
    fn decorators_belong_to_the_decorated_method_or_class() {
        let source = "\
@Controller('x')
class S {
  @Get()
  m() { this.f(); }
  @Input() name = compute();
}
";
        assert_eq!(
            edges("mod.ts", source),
            [
                "mod.S -> Controller @1",
                "mod.S.m -> Get @3",
                "mod.S.m -> this.f @4",
                "mod.S -> Input @5",
                "mod.S -> compute @5",
            ]
        );
    }

    #[test]
    fn decorators_around_export_belong_to_the_class() {
        let source = "@A() export class X { }\nexport @B() class Y { }\n";
        assert_eq!(edges("mod.ts", source), ["mod.X -> A @1", "mod.Y -> B @2"]);
    }

    #[test]
    fn calls_in_template_strings_are_found() {
        let source = "const s = `a ${f(1)} b ${ns.g()}`;\n";
        assert_eq!(edges("m.ts", source), ["m -> f @1", "m -> ns.g @1"]);
    }

    #[test]
    fn a_call_over_several_lines_has_the_line_it_starts_on() {
        let source = "\
const r = client
  .get(
    url,
  );
f(
  g(),
);
";
        assert_eq!(
            edges("m.ts", source),
            ["m -> client.get @1", "m -> f @5", "m -> g @6"]
        );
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

    // ---- Task 2b: function spans (seeds) ----

    #[test]
    fn spans_list_every_function_class_and_method_enclosing_first() {
        let source = "\
class C {
  m() {
    return 1;
  }
}
function f() {}
export const submit = () => {
  go();
};
export default function () {}
";
        assert_eq!(
            spans("m.ts", source),
            ["C @1-5", "f @6-6", "submit @7-9", "m @2-4"]
        );
    }

    #[test]
    fn an_anonymous_default_export_is_a_scope_but_not_a_span() {
        let source = "export default function () { f(); }\n";
        assert_eq!(edges("m.ts", source), ["m.default -> f @1"]);
        assert!(spans("m.ts", source).is_empty());
        let source = "export default class { m() { f(); } }\n";
        assert_eq!(edges("m.ts", source), ["m.default.m -> f @1"]);
        assert_eq!(spans("m.ts", source), ["m @1-1"]);
        let source = "export default function named() { f(); }\n";
        assert_eq!(spans("m.ts", source), ["named @1-1"]);
    }

    #[test]
    fn a_span_starts_at_its_export_and_its_decorators() {
        let source = "@Ctl()\nexport class S {\n  @Get()\n  m() {}\n}\n";
        assert_eq!(spans("m.ts", source), ["S @1-5", "m @3-4"]);
    }

    #[test]
    fn anonymous_callbacks_are_not_spans() {
        let source = "items.map((x) => x + 1);\nsetTimeout(function () { f(); }, 1);\n";
        assert!(spans("m.js", source).is_empty());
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
