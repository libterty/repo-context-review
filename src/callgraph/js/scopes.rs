//! Scopes: functions, classes and methods, the variables and exports that name them, and
//! the decorators credited to them.

use tree_sitter::{Node, TreeCursor};

use super::{Next, children, plain};
use crate::callgraph::FunctionSpan;

/// A value that is a function or a class, which a variable or a default export names.
fn is_definition_value(node: Node<'_>) -> bool {
    matches!(
        node.kind(),
        "function_expression" | "generator_function" | "arrow_function" | "class"
    )
}

/// The `export` statement around a declaration, or the declaration itself.
pub(super) fn enclosing_export(node: Node<'_>) -> Node<'_> {
    node.parent()
        .filter(|parent| parent.kind() == "export_statement")
        .unwrap_or(node)
}

impl<'s, 't> super::Walker<'s, 't> {
    /// The name a method or class goes by; a computed key has none worth showing.
    pub(super) fn member_name(&self, name: Node<'_>) -> &'s str {
        match name.kind() {
            "computed_property_name" => "<computed>",
            _ => self.name_text(name),
        }
    }

    /// `export default <function or class>` is a scope called `default`. Decorators written
    /// before `export` go to the declaration they decorate.
    pub(super) fn export(&mut self, node: Node<'t>, cursor: &mut TreeCursor<'t>) -> Next<'t> {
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
    pub(super) fn variable(&mut self, node: Node<'t>, cursor: &mut TreeCursor<'t>) -> Next<'t> {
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
    pub(super) fn members(&mut self, body: Node<'t>, cursor: &mut TreeCursor<'t>) -> Vec<Node<'t>> {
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
    pub(super) fn definition(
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
}

#[cfg(test)]
mod tests {
    use super::super::tests::{edges, spans};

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
}
