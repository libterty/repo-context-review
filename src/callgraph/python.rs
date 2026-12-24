//! Python: import aliases, scopes and call edges from a tree-sitter tree.
//!
//! The walk imitates `ast.NodeVisitor` of `the Python helper`, including what looks like
//! accidents, because the reports must agree with it: aliases accumulate over the whole file in
//! visit order, and children are visited in `ast`'s field order, which differs from the source
//! order for a function (arguments, body, decorators, return annotation), a call (positional
//! arguments before keywords), a dict (all keys before all values) and a conditional
//! expression (test, body, else). A call in a decorator, a default value or a class base is
//! credited to the definition it belongs to.

use std::collections::HashMap;
use std::sync::Arc;

use tree_sitter::{Node, TreeCursor};

use super::{Edge, Extract, FunctionSpan, Lang, Limits, ParseFailure};

#[derive(Debug, Default)]
pub(super) struct Analysis {
    pub extract: Extract,
    /// Names bound by imports, accumulated over the whole file in visit order.
    #[cfg_attr(not(test), allow(dead_code))]
    pub aliases: HashMap<String, String>,
}

pub(super) fn analyze(path: &str, source: &str, limits: &Limits) -> Result<Analysis, ParseFailure> {
    let tree = super::parse(Lang::Python, source, limits)?;
    let mut walker = Walker::new(path, source.as_bytes(), limits.max_depth);
    walker.run(tree.root_node())?;
    Ok(walker.finish())
}

/// `orders/__init__.py` is `orders`, `orders/a.py` is `orders.a`.
fn module_id(path: &str) -> String {
    let stem = path.strip_suffix(".py").unwrap_or(path).replace('/', ".");
    match stem.strip_suffix(".__init__") {
        Some(package) => package.to_owned(),
        None => stem,
    }
}

enum Work<'t> {
    /// `level` is the depth an `ast` statement placed here would have; it orders the
    /// functions the way `ast.walk` does.
    Visit {
        node: Node<'t>,
        depth: usize,
        level: usize,
    },
    /// Leaves a function or class: the caller name goes back to this length.
    Leave(usize),
}

/// What visiting a node leaves to do: the children, in visit order, and the caller name to
/// restore once they are done.
#[derive(Default)]
struct Next<'t> {
    children: Vec<(Node<'t>, usize)>,
    leave: Option<usize>,
}

struct Walker<'s> {
    source: &'s [u8],
    path: Arc<str>,
    module: String,
    /// Whether relative imports start from this very package.
    is_init: bool,
    /// Module plus the names of the enclosing functions and classes.
    caller: String,
    max_depth: usize,
    aliases: HashMap<String, String>,
    edges: Vec<Edge>,
    /// `(level, first byte, span)`
    defs: Vec<(usize, usize, FunctionSpan)>,
}

fn children<'t>(node: Node<'t>, cursor: &mut TreeCursor<'t>) -> Vec<Node<'t>> {
    node.named_children(cursor)
        .filter(|child| child.kind() != "comment")
        .collect()
}

/// 1-based line of the last character a node covers. A node that ends at column 0 ends on the
/// line before.
fn line_of_end(node: Node<'_>) -> usize {
    let end = node.end_position();
    if end.column == 0 && end.row > 0 {
        end.row
    } else {
        end.row + 1
    }
}

/// The end of the last token that is not a comment: tree-sitter puts trailing comments inside
/// the block, `ast` does not.
fn last_code_line(node: Node<'_>) -> usize {
    let mut cursor = node.walk();
    let mut last = node;
    while cursor.goto_last_child() {
        while cursor.node().kind() == "comment" {
            if !cursor.goto_previous_sibling() {
                cursor.goto_parent();
                return line_of_end(cursor.node());
            }
        }
        last = cursor.node();
    }
    line_of_end(last)
}

/// Whether a `type_alias_statement` is really an assignment to something that starts with a
/// call of `type`.
fn misparsed_as_alias(node: Node<'_>) -> bool {
    let left = node.child_by_field_name("left");
    let first = left.and_then(|left| left.named_child(0));
    first.is_some_and(|first| !matches!(first.kind(), "identifier" | "generic_type"))
}

/// Looks through parentheses: `(f)(x)` and `(a).b()` call a plain name, as in `ast`.
fn unparenthesized<'t>(mut node: Node<'t>) -> Node<'t> {
    while node.kind() == "parenthesized_expression" && node.named_child_count() == 1 {
        match node.named_child(0) {
            Some(inner) => node = inner,
            None => break,
        }
    }
    node
}

impl<'s> Walker<'s> {
    fn new(path: &str, source: &'s [u8], max_depth: usize) -> Self {
        let module = module_id(path);
        Walker {
            source,
            path: Arc::from(path),
            caller: module.clone(),
            module,
            is_init: path.ends_with("/__init__.py"),
            max_depth,
            aliases: HashMap::new(),
            edges: Vec::new(),
            defs: Vec::new(),
        }
    }

    fn finish(mut self) -> Analysis {
        // At one level ast.walk meets them left to right.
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

    /// `a.b.c` of a dotted name, without spaces or comments between the parts.
    fn dotted<'t>(&self, node: Node<'t>, cursor: &mut TreeCursor<'t>) -> String {
        let parts: Vec<&str> = node
            .named_children(cursor)
            .filter(|part| part.kind() == "identifier")
            .map(|part| self.text(part))
            .collect();
        parts.join(".")
    }

    fn run(&mut self, root: Node<'_>) -> Result<(), ParseFailure> {
        let mut cursor = root.walk();
        let mut stack = vec![Work::Visit {
            node: root,
            depth: 0,
            level: 0,
        }];
        while let Some(work) = stack.pop() {
            let (node, depth, level) = match work {
                Work::Leave(length) => {
                    self.caller.truncate(length);
                    continue;
                }
                Work::Visit { node, depth, level } => (node, depth, level),
            };
            if depth > self.max_depth {
                return Err(ParseFailure::TooDeep);
            }
            let next = self.visit(node, level, &mut cursor)?;
            // Last in, first out: the scope ends after its children, which come in reverse.
            if let Some(length) = next.leave {
                stack.push(Work::Leave(length));
            }
            for (child, child_level) in next.children.into_iter().rev() {
                stack.push(Work::Visit {
                    node: child,
                    depth: depth + 1,
                    level: child_level,
                });
            }
        }
        Ok(())
    }

    fn visit<'t>(
        &mut self,
        node: Node<'t>,
        level: usize,
        cursor: &mut TreeCursor<'t>,
    ) -> Result<Next<'t>, ParseFailure> {
        let mut next = Next::default();
        match node.kind() {
            // Python 2 statements, which Python 3 refuses. `print >>f, x` is the exception: there
            // it is an expression.
            "exec_statement" => return Err(ParseFailure::Syntax),
            "print_statement" => {
                if !children(node, cursor).iter().any(|c| c.kind() == "chevron") {
                    return Err(ParseFailure::Syntax);
                }
                next.children = ordered(children(node, cursor), level);
            }
            "import_statement" => self.import(node, cursor),
            "import_from_statement" | "future_import_statement" => {
                self.import_from(node, cursor)?;
            }
            "function_definition" | "class_definition" => {
                self.definition(node, node, level, cursor, &mut next);
            }
            "decorated_definition" => {
                if let Some(inner) = node.child_by_field_name("definition") {
                    self.definition(node, inner, level, cursor, &mut next);
                }
            }
            // tree-sitter reads `type(x).attr = v` as a `type` alias statement. A real alias
            // has a plain name or `Name[T]` on the left; anything else is that call's target.
            "type_alias_statement" => {
                if misparsed_as_alias(node) {
                    self.edge("type", &[], node.start_position().row + 1);
                }
                next.children = ordered(children(node, cursor), level);
            }
            "call" => {
                self.call(node);
                next.children = ordered(
                    [
                        node.child_by_field_name("function"),
                        node.child_by_field_name("arguments"),
                    ]
                    .into_iter()
                    .flatten(),
                    level,
                );
            }
            "argument_list" => {
                let kids = children(node, cursor);
                let (keywords, positional): (Vec<_>, Vec<_>) = kids
                    .into_iter()
                    .partition(|c| matches!(c.kind(), "keyword_argument" | "dictionary_splat"));
                next.children = ordered(positional.into_iter().chain(keywords), level);
            }
            "dictionary" => {
                let kids = children(node, cursor);
                let keys = kids
                    .iter()
                    .filter(|c| c.kind() == "pair")
                    .filter_map(|c| c.child_by_field_name("key"));
                let values = kids.iter().filter_map(|c| match c.kind() {
                    "pair" => c.child_by_field_name("value"),
                    _ => Some(*c),
                });
                next.children = ordered(keys.chain(values), level);
            }
            "conditional_expression" => {
                let kids = children(node, cursor);
                next.children = match kids.as_slice() {
                    [body, test, orelse] => ordered([*test, *body, *orelse], level),
                    _ => ordered(kids, level),
                };
            }
            "parameters" | "lambda_parameters" => {
                next.children = ordered(parameter_parts(children(node, cursor)), level);
            }
            _ => {
                let kind = node.kind();
                let mut elifs = 0;
                next.children = children(node, cursor)
                    .into_iter()
                    .map(|child| {
                        let below = match (kind, child.kind()) {
                            ("module", _) | (_, "block") => level + 1,
                            ("if_statement", "elif_clause") => {
                                elifs += 1;
                                level + elifs
                            }
                            ("if_statement", "else_clause") => level + elifs,
                            (_, "except_clause" | "except_group_clause") => level + 1,
                            _ => level,
                        };
                        (child, below)
                    })
                    .collect();
            }
        }
        Ok(next)
    }

    /// A function or class. `outer` is the decorated definition around `inner`, or `inner`.
    /// Its calls go to the scope of its own name, including the decorators', defaults' and
    /// base classes'.
    fn definition<'t>(
        &mut self,
        outer: Node<'t>,
        inner: Node<'t>,
        level: usize,
        cursor: &mut TreeCursor<'t>,
        next: &mut Next<'t>,
    ) {
        let name = inner
            .child_by_field_name("name")
            .map(|n| self.text(n))
            .unwrap_or_default();
        self.defs.push((
            level,
            outer.start_byte(),
            FunctionSpan {
                name: name.to_owned(),
                qualified: format!("{}.{name}", self.caller),
                start: outer.start_position().row + 1,
                end: last_code_line(inner),
            },
        ));
        next.leave = Some(self.caller.len());
        self.caller.push('.');
        self.caller.push_str(name);
        let decorators: Vec<Node<'t>> = if outer == inner {
            Vec::new()
        } else {
            children(outer, cursor)
                .into_iter()
                .filter(|c| c.kind() == "decorator")
                .collect()
        };
        let field = |name: &str| inner.child_by_field_name(name);
        let body = field("body").map(|body| (body, level + 1));
        let rest = |nodes: Vec<Node<'t>>| nodes.into_iter().map(|n| (n, level + 1));
        // ast's order: arguments or bases, body, decorators, return annotation, type parameters.
        next.children = if inner.kind() == "class_definition" {
            let bases = field("superclasses");
            rest(bases.into_iter().collect())
                .chain(body)
                .chain(rest(decorators))
                .chain(rest(field("type_parameters").into_iter().collect()))
                .collect()
        } else {
            rest(field("parameters").into_iter().collect())
                .chain(body)
                .chain(rest(decorators))
                .chain(rest(field("return_type").into_iter().collect()))
                .chain(rest(field("type_parameters").into_iter().collect()))
                .collect()
        };
    }

    /// `import a.b as c` binds `c` to `a.b`; `import a.b` binds nothing that matters here.
    fn import<'t>(&mut self, node: Node<'t>, cursor: &mut TreeCursor<'t>) {
        for item in children(node, cursor) {
            if item.kind() == "aliased_import" {
                let name = item.child_by_field_name("name");
                let alias = item.child_by_field_name("alias");
                if let (Some(name), Some(alias)) = (name, alias) {
                    let full = self.dotted(name, cursor);
                    self.aliases.insert(self.text(alias).to_owned(), full);
                }
            }
        }
    }

    /// `from <module> import <name> [as <alias>]`, with the module resolved against this file
    /// when it is relative.
    fn import_from<'t>(
        &mut self,
        node: Node<'t>,
        cursor: &mut TreeCursor<'t>,
    ) -> Result<(), ParseFailure> {
        let mut level = 0;
        let mut module = String::new();
        match node.child_by_field_name("module_name") {
            Some(from) if from.kind() == "relative_import" => {
                for part in children(from, cursor) {
                    match part.kind() {
                        "import_prefix" => {
                            level = self.text(part).bytes().filter(|b| *b == b'.').count();
                        }
                        "dotted_name" => module = self.dotted(part, cursor),
                        _ => {}
                    }
                }
            }
            Some(from) => module = self.dotted(from, cursor),
            None if node.kind() == "future_import_statement" => {
                "__future__".clone_into(&mut module)
            }
            None => {}
        }
        let prefix = if level == 0 {
            module
        } else {
            // `from .. import c` in orders/a/b.py: up two from the module orders.a.b. In a
            // package's __init__.py the first dot is the package itself.
            let package: Vec<&str> = self.module.split('.').collect();
            let up = level - usize::from(self.is_init);
            let keep = if up == 0 {
                package.len()
            } else {
                package.len().saturating_sub(up)
            };
            let mut parts: Vec<&str> = package.get(..keep).unwrap_or_default().to_vec();
            if !module.is_empty() {
                parts.push(&module);
            }
            parts.join(".")
        };
        let module_node = node.child_by_field_name("module_name").map(|n| n.id());
        let mut names: Vec<(String, Option<&str>)> = Vec::new();
        for item in children(node, cursor) {
            if Some(item.id()) == module_node {
                continue;
            }
            let (name, alias) = match item.kind() {
                "wildcard_import" => ("*".to_owned(), None),
                "dotted_name" => (self.dotted(item, cursor), None),
                "aliased_import" => {
                    let name = item.child_by_field_name("name");
                    let alias = item.child_by_field_name("alias");
                    match (name, alias) {
                        (Some(name), Some(alias)) => {
                            (self.dotted(name, cursor), Some(self.text(alias)))
                        }
                        _ => continue,
                    }
                }
                _ => continue,
            };
            // `from x import a.b` is a syntax error in Python.
            if name.contains('.') {
                return Err(ParseFailure::Syntax);
            }
            names.push((name, alias));
        }
        for (name, alias) in names {
            let full = format!("{prefix}.{name}");
            let key = alias.map_or(name, str::to_owned);
            self.aliases.insert(key, full.trim_matches('.').to_owned());
        }
        Ok(())
    }

    /// An edge for a call whose callee is a name, or a chain of attributes on a name. A call
    /// on anything else (`a()()`, `x[0].m()`) has no edge of its own; its parts are still visited.
    fn call(&mut self, node: Node<'_>) {
        let mut tail: Vec<&str> = Vec::new();
        let mut at = node.child_by_field_name("function").map(unparenthesized);
        let mut line = node.start_position().row + 1;
        while let Some(current) = at {
            match current.kind() {
                "attribute" => {
                    if let Some(name) = current.child_by_field_name("attribute") {
                        tail.push(self.text(name));
                    }
                    at = current.child_by_field_name("object").map(unparenthesized);
                }
                // tree-sitter reads `[*a()]` as a call of `*a` and `*a.b()` as a call on
                // `*a`; `ast` has a starred call. Look through the star.
                "list_splat" => {
                    at = current.named_child(0).map(unparenthesized);
                    line = at.map_or(line, |n| n.start_position().row + 1);
                }
                _ => break,
            }
        }
        let Some(base) = at.filter(|n| n.kind() == "identifier") else {
            return;
        };
        tail.reverse();
        self.edge(self.text(base), &tail, line);
    }

    /// Records a call of `id.tail...` where `id` may be an import alias.
    fn edge(&mut self, id: &str, tail: &[&str], line: usize) {
        let mut callee = self.aliases.get(id).map_or(id, String::as_str).to_owned();
        for name in tail {
            callee.push('.');
            callee.push_str(name);
        }
        self.edges.push(Edge {
            caller: self.caller.clone(),
            callee,
            path: Arc::clone(&self.path),
            line,
        });
    }
}

fn ordered<'t>(nodes: impl IntoIterator<Item = Node<'t>>, level: usize) -> Vec<(Node<'t>, usize)> {
    nodes.into_iter().map(|node| (node, level)).collect()
}

/// The pieces of a parameter list that `ast.arguments` visits, in its order: annotations of
/// positional parameters, of `*args`, of keyword-only parameters, then the defaults of
/// keyword-only parameters, the annotation of `**kwargs`, and the defaults of the positional ones.
fn parameter_parts(parameters: Vec<Node<'_>>) -> Vec<Node<'_>> {
    let (mut positional, mut vararg, mut keyword_only) = (Vec::new(), Vec::new(), Vec::new());
    let (mut keyword_defaults, mut kwarg, mut defaults) = (Vec::new(), Vec::new(), Vec::new());
    let mut after_star = false;
    for parameter in parameters {
        let annotation = parameter.child_by_field_name("type");
        let default = parameter.child_by_field_name("value");
        let annotations = if after_star {
            &mut keyword_only
        } else {
            &mut positional
        };
        match parameter.kind() {
            "keyword_separator" | "list_splat_pattern" => after_star = true,
            "typed_parameter" => {
                let kind = parameter.named_child(0).map(|n| n.kind());
                match (kind, annotation) {
                    (Some("list_splat_pattern"), found) => {
                        after_star = true;
                        vararg.extend(found);
                    }
                    (Some("dictionary_splat_pattern"), found) => kwarg.extend(found),
                    (_, found) => annotations.extend(found),
                }
            }
            "default_parameter" | "typed_default_parameter" => {
                annotations.extend(annotation);
                if after_star {
                    keyword_defaults.extend(default);
                } else {
                    defaults.extend(default);
                }
            }
            _ => {}
        }
    }
    [
        positional,
        vararg,
        keyword_only,
        keyword_defaults,
        kwarg,
        defaults,
    ]
    .concat()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(path: &str, source: &str) -> Analysis {
        analyze(path, source, &Limits::default()).expect("parses")
    }

    fn alias(path: &str, source: &str, name: &str) -> Option<String> {
        run(path, source).aliases.get(name).cloned()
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

    // Expected values below come from running the Python helper's `Calls` (python3.13).

    #[test]
    fn relative_imports_resolve_against_the_module_path() {
        let rows: [(&str, &str, &str, &str); 8] = [
            (
                "orders/checkout.py",
                "from .pricing import payable_cents as due\n",
                "due",
                "orders.pricing.payable_cents",
            ),
            ("orders/__init__.py", "from . import x\n", "x", "orders.x"),
            (
                "orders/__init__.py",
                "from .sub import y\n",
                "y",
                "orders.sub.y",
            ),
            ("orders/a/b.py", "from .. import c\n", "c", "orders.c"),
            (
                "orders/a/b.py",
                "from ..m import c as d\n",
                "d",
                "orders.m.c",
            ),
            ("a.py", "from . import x\n", "x", "x"),
            ("a.py", "from ...x import y\n", "y", "x.y"),
            // The root __init__.py is the module `__init__`, not a package named by a directory.
            ("__init__.py", "from . import x\n", "x", "x"),
        ];
        for (path, source, name, expected) in rows {
            assert_eq!(
                alias(path, source, name).as_deref(),
                Some(expected),
                "{path}: {source}"
            );
        }
    }

    #[test]
    fn absolute_imports_only_record_names_that_are_renamed() {
        assert_eq!(
            alias("pkg/m.py", "import a.b as c\n", "c").as_deref(),
            Some("a.b")
        );
        let plain = run("pkg/m.py", "import a.b\na.b.f()\n");
        assert!(plain.aliases.is_empty(), "{:?}", plain.aliases);
        assert_eq!(
            edges("pkg/m.py", "import a.b\na.b.f()\n"),
            ["pkg.m -> a.b.f @2"]
        );
        let several = run(
            "pkg/m.py",
            "import a, b as c, d.e as f\nfrom ...  import (g, h as i)\n",
        );
        let mut pairs: Vec<_> = several.aliases.into_iter().collect();
        pairs.sort();
        let expected = [("c", "b"), ("f", "d.e"), ("g", "g"), ("i", "h")]
            .map(|(k, v)| (k.to_owned(), v.to_owned()));
        assert_eq!(pairs, expected);
    }

    #[test]
    fn a_star_import_binds_the_name_star() {
        assert_eq!(
            alias("pkg/m.py", "from x import *\n", "*").as_deref(),
            Some("x.*")
        );
    }

    #[test]
    fn a_future_import_binds_its_name_under_the_module_future() {
        assert_eq!(
            alias("pkg/m.py", "from __future__ import annotations as a\n", "a").as_deref(),
            Some("__future__.annotations")
        );
        assert_eq!(
            alias(
                "pkg/m.py",
                "from __future__ import annotations\n",
                "annotations"
            )
            .as_deref(),
            Some("__future__.annotations")
        );
    }

    #[test]
    fn a_call_before_its_import_is_not_rewritten() {
        assert_eq!(
            edges("pkg/m.py", "due()\nfrom a import due\ndue()\n"),
            ["pkg.m -> due @1", "pkg.m -> a.due @3"]
        );
    }

    #[test]
    fn the_scope_and_destination_table() {
        let rows: [(&str, &[&str]); 12] = [
            ("f()\n", &["m -> f @1"]),
            ("def f():\n    g()\n", &["m.f -> g @2"]),
            ("async def f():\n    await g()\n", &["m.f -> g @2"]),
            ("def f(x=g()):\n    pass\n", &["m.f -> g @1"]),
            ("h = lambda: g()\n", &["m -> g @1"]),
            (
                "def outer():\n    def inner():\n        g()\n    inner()\n",
                &["m.outer.inner -> g @3", "m.outer -> inner @4"],
            ),
            (
                "class C(Base(), metaclass=Meta()):\n    x = mk()\n",
                &["m.C -> Base @1", "m.C -> Meta @1", "m.C -> mk @2"],
            ),
            ("a().b()\n", &["m -> a @1"]),
            ("x[0].m()\n", &[]),
            ("s = f\"{g()}\"\n", &["m -> g @1"]),
            (
                "r = f(\n    1,\n    h(\n        2),\n)\n",
                &["m -> f @1", "m -> h @3"],
            ),
            (
                "(f)()\n(a).b()\n(yield_)(1)\n",
                &["m -> f @1", "m -> a.b @2", "m -> yield_ @3"],
            ),
        ];
        for (source, expected) in rows {
            assert_eq!(edges("m.py", source), expected, "{source}");
        }
    }

    #[test]
    fn a_method_call_on_self_keeps_the_attribute_chain() {
        assert_eq!(
            edges(
                "pkg/m.py",
                "class C:\n    def m(self):\n        self.g()\n        self.a.b()\n"
            ),
            ["pkg.m.C.m -> self.g @3", "pkg.m.C.m -> self.a.b @4"]
        );
    }

    #[test]
    fn decorator_calls_belong_to_the_decorated_definition_and_come_after_its_body() {
        // ast visits a function's arguments, body, decorators, then return annotation.
        assert_eq!(
            edges("m.py", "@app.route('/')\ndef index():\n    render()\n"),
            ["m.index -> render @3", "m.index -> app.route @1"]
        );
        assert_eq!(
            edges(
                "m.py",
                "@d1\n@d2(x)\nclass C:\n    @staticmethod\n    def m(): n()\n"
            ),
            ["m.C.m -> n @5", "m.C -> d2 @2"]
        );
    }

    #[test]
    fn an_import_in_a_body_is_seen_by_the_decorator_visited_after_it() {
        assert_eq!(
            edges(
                "m.py",
                "@dec()\ndef f():\n    from x import dec\n    dec()\n"
            ),
            ["m.f -> x.dec @4", "m.f -> x.dec @1"]
        );
    }

    #[test]
    fn children_are_visited_in_the_order_ast_does_not_the_source_order() {
        let rows: [(&str, &[&str]); 6] = [
            ("f(a=k(), *s())\n", &["m -> f @1", "m -> s @1", "m -> k @1"]),
            (
                "d = {a(): b(), c(): d()}\nd2 = {**p(), k(): v()}\n",
                &[
                    "m -> a @1",
                    "m -> c @1",
                    "m -> b @1",
                    "m -> d @1",
                    "m -> k @2",
                    "m -> p @2",
                    "m -> v @2",
                ],
            ),
            (
                "y = t() if c() else e()\n",
                &["m -> c @1", "m -> t @1", "m -> e @1"],
            ),
            (
                "def f(a: A(), b=B(), *c: C(), d: D()=E(), **k: K()) -> R():\n    pass\n",
                &[
                    "m.f -> A @1",
                    "m.f -> C @1",
                    "m.f -> D @1",
                    "m.f -> E @1",
                    "m.f -> K @1",
                    "m.f -> B @1",
                    "m.f -> R @1",
                ],
            ),
            (
                "h = lambda a=f(), *, b=g(): 0\n",
                &["m -> g @1", "m -> f @1"],
            ),
            (
                "[f(x) for x in g() if h(x)]\n",
                &["m -> f @1", "m -> g @1", "m -> h @1"],
            ),
        ];
        for (source, expected) in rows {
            assert_eq!(edges("m.py", source), expected, "{source}");
        }
    }

    #[test]
    fn repeated_calls_are_all_kept_and_the_path_is_the_file_path() {
        let found = run("a/m.py", "f(); f()\n").extract.edges;
        assert_eq!(found.len(), 2);
        assert_eq!(found[0], found[1]);
        assert_eq!(&*found[0].path, "a/m.py");
    }

    /// `name start-end` of every function and class in the order `ast.walk` meets them.
    fn spans(source: &str) -> Vec<String> {
        run("m.py", source)
            .extract
            .functions
            .iter()
            .map(|f| format!("{} {}-{}", f.name, f.start, f.end))
            .collect()
    }

    #[test]
    fn a_span_starts_at_its_first_decorator_and_ends_at_its_last_statement() {
        let rows: [(&str, &[&str]); 9] = [
            ("@d\ndef f():\n    pass\n", &["f 1-3"]),
            ("async def f():\n    pass\n", &["f 1-2"]),
            ("@a\n@b(\n  1)\nclass C:\n    x = 1\n", &["C 1-5"]),
            ("def f():\n    s = \'\'\'a\nb\n\'\'\'\n", &["f 1-4"]),
            ("def f(): pass;\n", &["f 1-1"]),
            ("def f():\n    return (1,\n      2\n    )\n", &["f 1-4"]),
            ("def f():\n    x = 1 \\\n      + 2\n", &["f 1-3"]),
            ("def f():\n    pass\n    \n", &["f 1-2"]),
            (
                "class A:\n    def m(self):\n        pass\n\n\n    # after blank\n\nx = 1",
                &["A 1-3", "m 2-3"],
            ),
        ];
        for (source, expected) in rows {
            assert_eq!(spans(source), expected, "{source}");
        }
    }

    #[test]
    fn trailing_comments_are_not_part_of_the_function() {
        assert_eq!(
            spans("def f():\n    x = 1\n    # trailing\n# col0\ny = 2\n"),
            ["f 1-2"]
        );
        assert_eq!(
            spans("def f():\n    if x:\n        y()\n        # c\n    # d\n"),
            ["f 1-3"]
        );
    }

    #[test]
    fn spans_come_in_breadth_first_order() {
        let rows: [(&str, &[&str]); 5] = [
            (
                "class C:\n    def m(self):\n        pass\n    def n(self):\n        pass\n",
                &["C 1-5", "m 2-3", "n 4-5"],
            ),
            (
                "def top():\n    def inner(): pass\nclass K:\n    def m(self): pass\n@d\ndef h(): pass\n",
                &["top 1-2", "K 3-4", "h 5-6", "inner 2-2", "m 4-4"],
            ),
            // Each elif is one more `If` level in ast, so it sits one level deeper.
            (
                "if a:\n    def f(): pass\nelif b:\n    def g(): pass\nelif c:\n    def h(): pass\nelse:\n    def i(): pass\nclass Z:\n    def zz(): pass\ndef y(): pass\n",
                &[
                    "Z 9-10", "y 11-11", "f 2-2", "zz 10-10", "g 4-4", "h 6-6", "i 8-8",
                ],
            ),
            (
                "try:\n    def a(): pass\nexcept E:\n    def b(): pass\nelse:\n    def c(): pass\nfinally:\n    def d(): pass\nfor x in y:\n    def e(): pass\nelse:\n    def f(): pass\nwith q:\n    def g(): pass\nclass C2:\n    def m(): pass\n",
                &[
                    "C2 15-16", "a 2-2", "c 6-6", "d 8-8", "e 10-10", "f 12-12", "g 14-14",
                    "m 16-16", "b 4-4",
                ],
            ),
            (
                "match x:\n    case 1:\n        def a(): pass\ndef b(): pass\nclass K:\n    def m(): pass\n",
                &["b 4-4", "K 5-6", "m 6-6", "a 3-3"],
            ),
        ];
        for (source, expected) in rows {
            assert_eq!(spans(source), expected, "{source}");
        }
    }

    #[test]
    fn tree_sitter_misreads_are_repaired() {
        // `type(...)` at the start of an assignment is read as a `type` alias statement.
        assert_eq!(
            edges(
                "m.py",
                "type(f(a)).y = g(b)\ntype(x)[0] = 1\ntype X = int\ntype Y[T] = list[T]\n"
            ),
            ["m -> type @1", "m -> f @1", "m -> g @1", "m -> type @2"]
        );
        // `*a()` is read as a call of `*a`.
        assert_eq!(
            edges(
                "m.py",
                "u = [*a()]\nv = [*c.d(1)]\nw = f(x, *\n   e.g())\n{*h()}\n"
            ),
            [
                "m -> a @1",
                "m -> c.d @2",
                "m -> f @3",
                "m -> e.g @4",
                "m -> h @5"
            ]
        );
    }

    #[test]
    fn python_2_statements_are_syntax_errors_but_print_chevron_is_an_expression() {
        assert_eq!(edges("m.py", "print >>f, g()\n"), ["m -> g @1"]);
        for source in ["print 'x'\n", "exec 'x'\n", "from x import a.b\n"] {
            let failed = analyze("m.py", source, &Limits::default());
            assert_eq!(failed.err(), Some(ParseFailure::Syntax), "{source}");
        }
    }

    #[test]
    fn a_syntax_error_anywhere_gives_nothing() {
        let failed = analyze(
            "m.py",
            "def ok():\n    f()\ndef bad(:\n",
            &Limits::default(),
        );
        assert_eq!(failed.err(), Some(ParseFailure::Syntax));
    }

    #[test]
    fn nesting_deeper_than_the_limit_is_refused_without_recursion() {
        let deep = format!("x = {}1{}\n", "(".repeat(10_000), ")".repeat(10_000));
        let failed = analyze("m.py", &deep, &Limits::default());
        assert_eq!(failed.err(), Some(ParseFailure::TooDeep));
        let nest = |levels: usize| format!("x = {}1{}\n", "[".repeat(levels), "]".repeat(levels));
        let tight = Limits {
            max_depth: 40,
            ..Limits::default()
        };
        assert!(analyze("m.py", &nest(5), &tight).is_ok());
        assert_eq!(
            analyze("m.py", &nest(60), &tight).err(),
            Some(ParseFailure::TooDeep)
        );
    }
}
