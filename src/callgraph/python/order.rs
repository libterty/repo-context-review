//! The children `ast` visits, in its order, for the nodes where that is not simply every named
//! child in source order, and the level each child of a statement sits at.

use tree_sitter::Node;

/// A call's function, then its arguments.
pub(super) fn call_parts(call: Node<'_>) -> Vec<Node<'_>> {
    [
        call.child_by_field_name("function"),
        call.child_by_field_name("arguments"),
    ]
    .into_iter()
    .flatten()
    .collect()
}

/// A call's arguments in the order `ast.Call` visits them: positional ones and `*args` before
/// keywords and `**kwargs`.
pub(super) fn argument_parts(arguments: Vec<Node<'_>>) -> Vec<Node<'_>> {
    let (keywords, positional): (Vec<_>, Vec<_>) = arguments
        .into_iter()
        .partition(|c| matches!(c.kind(), "keyword_argument" | "dictionary_splat"));
    positional.into_iter().chain(keywords).collect()
}

/// A dict in the order `ast.Dict` visits it: all keys, then all values, where `**d` is a value.
pub(super) fn dictionary_parts(items: Vec<Node<'_>>) -> Vec<Node<'_>> {
    let keys = items
        .iter()
        .filter(|c| c.kind() == "pair")
        .filter_map(|c| c.child_by_field_name("key"));
    let values = items.iter().filter_map(|c| match c.kind() {
        "pair" => c.child_by_field_name("value"),
        _ => Some(*c),
    });
    keys.chain(values).collect()
}

/// `body if test else orelse` in the order `ast.IfExp` visits it: test, body, orelse.
pub(super) fn conditional_parts(parts: Vec<Node<'_>>) -> Vec<Node<'_>> {
    match parts.as_slice() {
        [body, test, orelse] => vec![*test, *body, *orelse],
        _ => parts,
    }
}

/// The children of a `kind` node at `level`, each with the level an `ast` statement in it would
/// have: the module's statements, a block and an `except` are one deeper, each `elif` one deeper
/// than the one before it, and `else` at the last `elif`'s level.
pub(super) fn child_levels<'t>(
    kind: &str,
    children: Vec<Node<'t>>,
    level: usize,
) -> Vec<(Node<'t>, usize)> {
    let mut elifs = 0;
    children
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
        .collect()
}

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
        match (parameter.kind(), typed_splat(parameter)) {
            ("keyword_separator" | "list_splat_pattern", _) => after_star = true,
            ("typed_parameter", Some("list_splat_pattern")) => {
                after_star = true;
                vararg.extend(annotation);
            }
            ("typed_parameter", Some("dictionary_splat_pattern")) => kwarg.extend(annotation),
            ("typed_parameter", _) => annotations.extend(annotation),
            ("default_parameter" | "typed_default_parameter", _) => {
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

/// The first part of a parameter: `list_splat_pattern` for `*args: T`,
/// `dictionary_splat_pattern` for `**kwargs: T`.
fn typed_splat<'t>(parameter: Node<'t>) -> Option<&'t str> {
    parameter.named_child(0).map(|n| n.kind())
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
