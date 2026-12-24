//! Python: import aliases, scopes and call edges from a tree-sitter tree.
//!
//! The walk imitates `ast.NodeVisitor` of `the Python helper`, including what looks like
//! accidents, because the reports must agree with it: aliases accumulate over the whole file in
//! visit order, and children are visited in `ast`'s field order, which differs from the source
//! order for a function (arguments, body, decorators, return annotation), a call (positional
//! arguments before keywords), a dict (all keys before all values) and a conditional
//! expression (test, body, else). A call in a decorator, a default value or a class base is
//! credited to the definition it belongs to.
//!
//! Where each part lives: this file holds the walk itself (the state, the work stack and
//! `visit`, which dispatches each node); `order` has the order `ast` visits a parameter
//! list in; `scopes` the functions and classes with their spans; `imports` the names
//! `import` statements bind; `calls` the call sites and the edges they record. `misparsed_as_alias`, the parse repair
//! `visit` applies to a `type_alias_statement`, stays here next to that dispatch.

mod calls;
mod imports;
mod order;
mod scopes;

use std::collections::HashMap;
use std::sync::Arc;

use tree_sitter::{Node, TreeCursor};

use super::{Edge, Extract, FunctionSpan, Lang, Limits, ParseFailure};

use order::parameter_parts;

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

/// Whether a `type_alias_statement` is really an assignment to something that starts with a
/// call of `type`.
fn misparsed_as_alias(node: Node<'_>) -> bool {
    let left = node.child_by_field_name("left");
    let first = left.and_then(|left| left.named_child(0));
    first.is_some_and(|first| !matches!(first.kind(), "identifier" | "generic_type"))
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
}

fn ordered<'t>(nodes: impl IntoIterator<Item = Node<'t>>, level: usize) -> Vec<(Node<'t>, usize)> {
    nodes.into_iter().map(|node| (node, level)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    pub(super) fn run(path: &str, source: &str) -> Analysis {
        analyze(path, source, &Limits::default()).expect("parses")
    }

    pub(super) fn alias(path: &str, source: &str, name: &str) -> Option<String> {
        run(path, source).aliases.get(name).cloned()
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

    // Expected values below come from running the Python helper's `Calls` (python3.13).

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
