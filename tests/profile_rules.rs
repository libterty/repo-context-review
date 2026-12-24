//! The field line under a profile rule follows references/evidence.md#profile-rules: only known
//! keys, only allowed values, each key once. Every Markdown file under
//! references/projects is checked, wherever it sits; private profiles in
//! references/projects/secrets are local-only and never read here.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

const PROFILES: &str = "references/projects";
const PRIVATE_PROFILES: &str = "secrets";

/// Every `.md` file under `dir`, skipping the private profiles folder.
fn public_profiles(dir: &Path, out: &mut Vec<PathBuf>) {
    for entry in std::fs::read_dir(dir).expect("read profiles folder") {
        let path = entry.expect("entry").path();
        if path.is_dir() {
            if !(dir.ends_with(PROFILES) && path.ends_with(PRIVATE_PROFILES)) {
                public_profiles(&path, out);
            }
        } else if path.extension().is_some_and(|ext| ext == "md") {
            out.push(path);
        }
    }
}

/// Checks one `paths` pattern: relative, `/`-separated, `**` only as a whole segment, no
/// unsupported glob syntax.
fn check_pattern(pattern: &str) -> Result<(), String> {
    if pattern.starts_with('/') || pattern.starts_with("./") {
        return Err(format!("pattern {pattern:?} must be relative to the root"));
    }
    if let Some(c) = pattern.chars().find(|c| "?[]{}!\\".contains(*c)) {
        return Err(format!("pattern {pattern:?} uses unsupported {c:?}"));
    }
    for segment in pattern.split('/') {
        if segment.is_empty() || segment == "." || segment == ".." {
            return Err(format!("pattern {pattern:?} has an empty, . or .. segment"));
        }
        if segment.contains("**") && segment != "**" {
            return Err(format!("pattern {pattern:?}: ** must be a whole segment"));
        }
    }
    Ok(())
}

fn check_badge(key: &str, value: &str) -> Result<(), String> {
    let allowed: &[&str] = match key {
        "severity" => &["High", "Medium", "Low"],
        "status" => &["active", "pending", "retired"],
        "source" => &["doc", "review", "maintainer"],
        "paths" => {
            if value.is_empty() || value.split(' ').any(str::is_empty) {
                return Err(format!("paths {value:?}: separate patterns by one space"));
            }
            return value.split(' ').try_for_each(check_pattern);
        }
        _ => return Err(format!("unknown key {key:?}")),
    };
    if allowed.contains(&value) {
        Ok(())
    } else {
        Err(format!("{key} {value:?} is not one of {allowed:?}"))
    }
}

/// Checks a field line without its two-space indent: `` `key: value` `` badges separated by one
/// space.
fn check_field_line(line: &str) -> Result<(), String> {
    let mut seen = BTreeSet::new();
    let mut rest = line;
    loop {
        let body = rest
            .strip_prefix('`')
            .ok_or_else(|| format!("expected a badge at {rest:?}"))?;
        let (badge, after) = body
            .split_once('`')
            .ok_or_else(|| format!("unclosed badge {rest:?}"))?;
        let (key, value) = badge
            .split_once(": ")
            .ok_or_else(|| format!("badge {badge:?} is not `key: value`"))?;
        if !seen.insert(key) {
            return Err(format!("key {key:?} repeated"));
        }
        check_badge(key, value)?;
        if after.is_empty() {
            return Ok(());
        }
        rest = after
            .strip_prefix(' ')
            .ok_or_else(|| format!("separate badges by one space: {after:?}"))?;
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Previous {
    Rule,
    Field,
    Example,
    Other,
}

/// Every problem in one profile's text, as `line N: message`.
fn check_profile(text: &str) -> Vec<String> {
    let mut problems = Vec::new();
    let mut previous = Previous::Other;
    for (index, line) in text.lines().enumerate() {
        let number = index + 1;
        let current = if line.starts_with("- **") {
            Previous::Rule
        } else if let Some(fields) = line.strip_prefix("  `") {
            if previous != Previous::Rule {
                problems.push(format!(
                    "line {number}: a field line goes right below its rule"
                ));
            } else if let Err(err) = check_field_line(&format!("`{fields}")) {
                problems.push(format!("line {number}: {err}"));
            }
            Previous::Field
        } else if let Some(example) = line.strip_prefix("  - ") {
            if previous == Previous::Other {
                Previous::Other
            } else {
                if !example.starts_with("Good: ") && !example.starts_with("Bad: ") {
                    problems.push(format!(
                        "line {number}: an example under a rule starts with Good: or Bad:"
                    ));
                }
                Previous::Example
            }
        } else {
            Previous::Other
        };
        previous = current;
    }
    problems
}

#[test]
fn public_profile_rule_fields_are_valid() {
    let mut profiles = Vec::new();
    public_profiles(
        &Path::new(env!("CARGO_MANIFEST_DIR")).join(PROFILES),
        &mut profiles,
    );
    assert!(
        !profiles.is_empty(),
        "no public profile found in {PROFILES}"
    );
    for path in profiles {
        let text = std::fs::read_to_string(&path).expect("read profile");
        let problems = check_profile(&text.replace("\r\n", "\n"));
        assert!(problems.is_empty(), "{}: {problems:#?}", path.display());
    }
}

#[test]
fn the_checker_accepts_the_documented_example() {
    let text = "- **T1** No fixed sleeps in tests. ([#42 review](https://example.com))\n  \
                `severity: Medium` `paths: src/test/** docs/*.md` `status: active` `source: review`\n  \
                - Good: `await().until(() -> file.exists())`\n  \
                - Bad: `Thread.sleep(2000)`\n\
                - **C5** No em dashes in docs.\n";
    assert_eq!(check_profile(text), Vec::<String>::new());
}

#[test]
fn the_checker_rejects_unknown_keys_and_invalid_values() {
    for field_line in [
        "  `severity: high`",
        "  `status: draft`",
        "  `source: bot`",
        "  `owner: me`",
        "  `severity: Low` `severity: High`",
        "  `paths: /src/**`",
        "  `paths: src/**.java`",
        "  `paths: src/../x`",
        "  `paths: a/**,  b/**`",
        "  `paths: src/[ab]/*`",
        "  `severity:Low`",
        "  `severity: Low`  `status: active`",
    ] {
        let text = format!("- **T1** Rule.\n{field_line}\n");
        assert_eq!(check_profile(&text).len(), 1, "accepted {field_line:?}");
    }
    let detached = "- **T1** Rule.\n\n  `severity: Low`\n";
    assert_eq!(
        check_profile(detached).len(),
        1,
        "accepted a detached field line"
    );
    let example = "- **T1** Rule.\n  - Maybe: `x`\n";
    assert_eq!(
        check_profile(example).len(),
        1,
        "accepted a bad example label"
    );
}
