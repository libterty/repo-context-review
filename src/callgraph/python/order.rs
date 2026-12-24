//! The order `ast` visits the parts of a parameter list in.

use tree_sitter::Node;

/// The pieces of a parameter list that `ast.arguments` visits, in its order: annotations of
/// positional parameters, of `*args`, of keyword-only parameters, then the defaults of
/// keyword-only parameters, the annotation of `**kwargs`, and the defaults of the positional ones.
pub(super) fn parameter_parts(parameters: Vec<Node<'_>>) -> Vec<Node<'_>> {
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
    use super::super::tests::edges;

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
}
