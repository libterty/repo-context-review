//! Call sites: the callee path of a call and the edge it records.

use std::sync::Arc;

use tree_sitter::Node;

use crate::callgraph::Edge;

/// Whether a `type_alias_statement` is really an assignment to something that starts with a
/// call of `type`.
pub(super) fn misparsed_as_alias(node: Node<'_>) -> bool {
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

impl<'s> super::Walker<'s> {
    /// An edge for a call whose callee is a name, or a chain of attributes on a name. A call
    /// on anything else (`a()()`, `x[0].m()`) has no edge of its own; its parts are still visited.
    pub(super) fn call(&mut self, node: Node<'_>) {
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
    pub(super) fn edge(&mut self, id: &str, tail: &[&str], line: usize) {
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

#[cfg(test)]
mod tests {
    use super::super::tests::{edges, run};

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
    fn repeated_calls_are_all_kept_and_the_path_is_the_file_path() {
        let found = run("a/m.py", "f(); f()\n").extract.edges;
        assert_eq!(found.len(), 2);
        assert_eq!(found[0], found[1]);
        assert_eq!(&*found[0].path, "a/m.py");
    }
}
