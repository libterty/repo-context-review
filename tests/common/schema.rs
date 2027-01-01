// A small JSON Schema checker for the vendored knowledge platform contract. Included with
// #[path] by the tests that need it. It knows what the response schemas use: `$ref` (into
// `$defs` and across the vendored files), `const`, `type` (string, number, integer, boolean, null, array, object), `required`, `properties`, `items`,
// `oneOf`, `not`, `enum`, `minLength`, `maxLength`, `minimum`, `maximum`, `pattern` and `if`/`then`/
// `else`. Extra keys are allowed unless a schema says `additionalProperties: false`. A keyword it does not know is a panic, so
// a new contract version cannot pass unchecked.
#![allow(dead_code)]

use regex::Regex;
use serde_json::Value;

const KNOWN: [&str; 25] = [
    "$schema",
    "$id",
    "$ref",
    "$defs",
    "title",
    "description",
    "examples",
    "format",
    "const",
    "type",
    "required",
    "properties",
    "items",
    "oneOf",
    "enum",
    "minLength",
    "maxLength",
    "minimum",
    "maximum",
    "pattern",
    "if",
    "then",
    "else",
    "additionalProperties",
    "not",
];

/// A vendored file: the knowledge platform contract in `tests/data/kb`, else the baseline's
/// review output schema in `tests/data/kb-baseline`.
pub fn load(name: &str) -> Value {
    let data = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data");
    let kb = data.join("kb").join(name);
    let path = if kb.exists() {
        kb
    } else {
        data.join("kb-baseline").join(name)
    };
    serde_json::from_str(&std::fs::read_to_string(&path).expect("read vendored file"))
        .expect("vendored file is JSON")
}

/// Every error of `instance` against the vendored schema file `schema_file`.
pub fn validate(instance: &Value, schema_file: &str) -> Vec<String> {
    let root = load(schema_file);
    let mut errors = Vec::new();
    check(instance, &root, schema_file, "$", &mut errors);
    errors
}

fn resolve(reference: &str, current: &str) -> (String, Value) {
    let (file, pointer) = reference.split_once('#').unwrap_or((reference, ""));
    let file = if file.is_empty() { current } else { file };
    let mut node = load(file);
    for part in pointer.split('/').filter(|part| !part.is_empty()) {
        node = node
            .get(part)
            .unwrap_or_else(|| panic!("no {part} in {reference}"))
            .clone();
    }
    (file.to_owned(), node)
}

fn check(instance: &Value, node: &Value, file: &str, at: &str, errors: &mut Vec<String>) {
    let Some(map) = node.as_object() else {
        panic!("a schema node is not an object at {at}");
    };
    for key in map.keys() {
        assert!(KNOWN.contains(&key.as_str()), "unsupported keyword {key}");
    }
    if let Some(reference) = map.get("$ref").and_then(Value::as_str) {
        let (target_file, target) = resolve(reference, file);
        return check(instance, &target, &target_file, at, errors);
    }
    if let Some(constant) = map.get("const")
        && constant != instance
    {
        errors.push(format!("{at}: not {constant}"));
    }
    if let Some(forbidden) = map.get("not") {
        let mut inner = Vec::new();
        check(instance, forbidden, file, at, &mut inner);
        if inner.is_empty() {
            errors.push(format!("{at}: matches a schema it must not match"));
        }
    }
    if let Some(options) = map.get("enum").and_then(Value::as_array)
        && !options.contains(instance)
    {
        errors.push(format!("{at}: not one of the allowed values"));
    }
    if let Some(options) = map.get("oneOf").and_then(Value::as_array) {
        let matching = options
            .iter()
            .filter(|option| {
                let mut inner = Vec::new();
                check(instance, option, file, at, &mut inner);
                inner.is_empty()
            })
            .count();
        if matching != 1 {
            errors.push(format!("{at}: matches {matching} of oneOf"));
        }
    }
    match map.get("type").and_then(Value::as_str) {
        Some("string") => check_string(instance, map, at, errors),
        // A `not` with only a `pattern` (no `type`) still applies to a string.
        None if instance.is_string() => check_string(instance, map, at, errors),
        Some("number") => check_number(instance, map, at, errors),
        Some("integer") => check_integer(instance, map, at, errors),
        Some("boolean") if !instance.is_boolean() => errors.push(format!("{at}: not a boolean")),
        Some("null") if !instance.is_null() => errors.push(format!("{at}: not null")),
        Some("array") => match instance.as_array() {
            Some(items) => {
                for (i, item) in items.iter().enumerate() {
                    check(item, &map["items"], file, &format!("{at}[{i}]"), errors);
                }
            }
            None => errors.push(format!("{at}: not an array")),
        },
        Some("object") => check_object(instance, node, file, at, errors),
        _ => {}
    }
}

fn check_string(
    instance: &Value,
    map: &serde_json::Map<String, Value>,
    at: &str,
    e: &mut Vec<String>,
) {
    let Some(text) = instance.as_str() else {
        return e.push(format!("{at}: not a string"));
    };
    let length = text.chars().count();
    if map.get("minLength").is_some() && length == 0 {
        e.push(format!("{at}: empty"));
    }
    if let Some(max) = map.get("maxLength").and_then(Value::as_u64)
        && length as u64 > max
    {
        e.push(format!("{at}: longer than {max}"));
    }
    if let Some(pattern) = map.get("pattern").and_then(Value::as_str)
        && !Regex::new(pattern).expect("pattern").is_match(text)
    {
        e.push(format!("{at}: {text:?} does not match {pattern}"));
    }
}

fn check_number(
    instance: &Value,
    map: &serde_json::Map<String, Value>,
    at: &str,
    e: &mut Vec<String>,
) {
    let Some(number) = instance.as_f64() else {
        return e.push(format!("{at}: not a number"));
    };
    if map
        .get("minimum")
        .and_then(Value::as_f64)
        .is_some_and(|min| number < min)
    {
        e.push(format!("{at}: {number} out of range"));
    }
    if map
        .get("maximum")
        .and_then(Value::as_f64)
        .is_some_and(|max| number > max)
    {
        e.push(format!("{at}: {number} out of range"));
    }
}

fn check_integer(
    instance: &Value,
    map: &serde_json::Map<String, Value>,
    at: &str,
    e: &mut Vec<String>,
) {
    let Some(number) = instance.as_u64() else {
        return e.push(format!("{at}: not a non-negative integer"));
    };
    let bound = |key: &str| map.get(key).and_then(Value::as_u64);
    if bound("minimum").is_some_and(|min| number < min)
        || bound("maximum").is_some_and(|max| number > max)
    {
        e.push(format!("{at}: {number} out of range"));
    }
}

fn check_object(instance: &Value, node: &Value, file: &str, at: &str, errors: &mut Vec<String>) {
    let Some(map) = instance.as_object() else {
        return errors.push(format!("{at}: not an object"));
    };
    for required in node["required"].as_array().into_iter().flatten() {
        let key = required.as_str().expect("required name");
        if !map.contains_key(key) {
            errors.push(format!("{at}: missing {key}"));
        }
    }
    if let Some(properties) = node["properties"].as_object() {
        for (key, sub) in properties {
            if let Some(value) = map.get(key) {
                check(value, sub, file, &format!("{at}.{key}"), errors);
            }
        }
    }
    if node.get("additionalProperties") == Some(&Value::Bool(false)) {
        let declared = node["properties"].as_object();
        for key in map.keys() {
            if !declared.is_some_and(|d| d.contains_key(key)) {
                errors.push(format!("{at}: unexpected key {key}"));
            }
        }
    }
    if let Some(condition) = node.get("if") {
        let mut inner = Vec::new();
        check_object(instance, condition, file, at, &mut inner);
        let branch = if inner.is_empty() { "then" } else { "else" };
        if let Some(sub) = node.get(branch) {
            check_object(instance, sub, file, at, errors);
        }
    }
}
