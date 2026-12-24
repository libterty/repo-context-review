//! Call sites: the edge for a call or `new` whose callee is a chain of names.

use std::sync::Arc;

use tree_sitter::Node;

use crate::callgraph::Edge;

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

impl<'s, 't> super::Walker<'s, 't> {
    /// An edge for a call whose callee is a name, or a chain of members on a name. A call on
    /// anything else (`a().b()`, `x[0].m()`) has no edge of its own; its parts are still visited.
    pub(super) fn call(&mut self, node: Node<'_>, callee: Option<Node<'_>>) {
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

#[cfg(test)]
mod tests {
    use super::super::tests::edges;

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
}
