//! Functions and classes: their scope names and the lines they span.

use tree_sitter::{Node, TreeCursor};

use super::{Next, children};
use crate::callgraph::FunctionSpan;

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

impl<'s> super::Walker<'s> {
    /// A function or class. `outer` is the decorated definition around `inner`, or `inner`.
    /// Its calls go to the scope of its own name, including the decorators', defaults' and
    /// base classes'.
    pub(super) fn definition<'t>(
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
}

#[cfg(test)]
mod tests {
    use super::super::tests::{edges, run};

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
}
