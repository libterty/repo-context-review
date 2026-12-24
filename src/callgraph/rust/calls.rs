//! Calls: the second walk, functions and call edges.

use std::sync::Arc;

use tree_sitter::Node;

use super::{Edge, FunctionSpan};

/// The prelude's variant constructors: written like calls, never a function.
const CONSTRUCTORS: [&str; 3] = ["Some", "Ok", "Err"];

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

impl<'s> super::Walker<'s> {
    /// Second walk: functions and call edges.
    pub(super) fn calls(&mut self, node: Node<'_>, entering: bool) {
        self.track_frames(node, entering);
        if !entering {
            return;
        }
        match node.kind() {
            "function_item" | "function_signature_item" => {
                let name = self
                    .frames
                    .last()
                    .map(|f| f.name.clone())
                    .unwrap_or_default();
                self.functions.push(FunctionSpan {
                    name,
                    qualified: self.caller(),
                    start: node.start_position().row + 1,
                    end: node.end_position().row + 1,
                });
            }
            "call_expression" => self.call(node),
            _ => {}
        }
    }

    /// An edge for a call of a name, a path or a method on a name, `self` or a field chain of
    /// one. A call on anything else (`f()()`, `x[0].m()`, `a().b()`) has no edge of its own;
    /// its parts are still visited.
    fn call(&mut self, node: Node<'_>) {
        let Some(mut function) = node.child_by_field_name("function").map(unparenthesized) else {
            return;
        };
        if function.kind() == "generic_function" {
            match function.child_by_field_name("function") {
                Some(inner) => function = inner,
                None => return,
            }
        }
        let module = self.module();
        let callee = match function.kind() {
            "identifier" => {
                let name = self.text(function);
                if CONSTRUCTORS.contains(&name) {
                    return;
                }
                self.resolve(&module, &[name])
            }
            "scoped_identifier" => match self.segments(function) {
                Some(parts) => self.resolve(&module, &parts),
                None => return,
            },
            "field_expression" => match self.method(function) {
                Some(callee) => callee,
                None => return,
            },
            _ => return,
        };
        self.edges.push(Edge {
            caller: self.caller(),
            callee,
            path: Arc::clone(&self.path),
            line: node.start_position().row + 1,
        });
    }

    /// `a.b.m` as written; `self.m` as the method of the `impl` type.
    fn method(&self, function: Node<'_>) -> Option<String> {
        let mut tail: Vec<&str> = Vec::new();
        let mut at = function;
        while at.kind() == "field_expression" {
            tail.push(self.text(at.child_by_field_name("field")?));
            at = unparenthesized(at.child_by_field_name("value")?);
        }
        let base = match at.kind() {
            "self" if tail.len() == 1 => self.self_type().unwrap_or("self"),
            "identifier" | "self" => self.text(at),
            _ => return None,
        };
        let mut callee = base.to_owned();
        for part in tail.iter().rev() {
            callee.push('.');
            callee.push_str(part);
        }
        Some(callee)
    }
}

#[cfg(test)]
mod tests {
    use super::super::tests::edges;

    #[test]
    fn method_calls_keep_the_receiver_as_written_and_trait_dispatch_is_not_resolved() {
        let source = "fn f(p: &dyn Price, g: impl Price, w: W) {\n\
                      \tp.price();\n\
                      \tg.price();\n\
                      \tw.inner.run();\n\
                      \tw.make().run();\n\
                      \tlist[0].run();\n\
                      \tw.0.go();\n\
                      }\n";
        assert_eq!(
            edges("src/a.rs", source),
            [
                "crate.a.f -> p.price @2",
                "crate.a.f -> g.price @3",
                "crate.a.f -> w.inner.run @4",
                "crate.a.f -> w.make @5",
                "crate.a.f -> w.0.go @7",
            ]
        );
    }

    #[test]
    fn macros_and_variant_constructors_make_no_edge_and_closures_belong_to_their_function() {
        let source = "fn f() -> Result<(), E> {\n\
                      \tprintln!(\"{}\", hidden());\n\
                      \tlet c = |x| inner(x);\n\
                      \tc(1);\n\
                      \tlet v = Some(wrap());\n\
                      \tOk(())\n\
                      }\n";
        assert_eq!(
            edges("src/a.rs", source),
            [
                "crate.a.f -> inner @3",
                "crate.a.f -> c @4",
                "crate.a.f -> wrap @5",
            ]
        );
    }
}
