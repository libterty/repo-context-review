//! The field line under a profile rule follows references/evidence.md#profile-rules: only known
//! keys, only allowed values, each key once. Every `# Title` declares the same repositories in a
//! `repository:` line, and a rule repeated in the other language half has the same field line.
//! Every Markdown file under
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

/// Checks a `repository:` value: a canonical HTTPS URL, `https://github.com/<owner>/<repo>`,
/// `https://dev.azure.com/<org>/<project>/_git/<repo>` or `https://<host>/<path>` with at least
/// two path segments, none empty, `.` or `..`; no user name, port, query, fragment or `.git`.
fn check_repository(value: &str) -> Result<(), String> {
    let invalid = || Err(format!("repository {value:?} is not a canonical https URL"));
    let Some((host, path)) = value
        .strip_prefix("https://")
        .and_then(|rest| rest.split_once('/'))
    else {
        return invalid();
    };
    let host_ok = !host.is_empty()
        && host
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '.');
    let parts: Vec<&str> = path.split('/').collect();
    let parts_ok = parts.len() >= 2
        && !path.ends_with(".git")
        && parts.iter().all(|part| {
            !part.is_empty()
                && *part != "."
                && *part != ".."
                && !part.contains(|c: char| c.is_whitespace() || "`?#@:".contains(c))
        });
    let shape_ok = match host.to_ascii_lowercase().as_str() {
        "github.com" => parts.len() == 2,
        "dev.azure.com" => parts.len() == 4 && parts.get(2) == Some(&"_git"),
        _ => true,
    };
    if host_ok && parts_ok && shape_ok {
        Ok(())
    } else {
        invalid()
    }
}

/// The repositories declared under one title: the line right below it, or below one blank
/// line, holds only `` `repository: value` `` badges separated by one space.
fn header(lines: &[&str], title: usize) -> Result<BTreeSet<String>, String> {
    let at = |index: usize| lines.get(index).copied().unwrap_or_default();
    let line = if at(title + 1).is_empty() {
        at(title + 2)
    } else {
        at(title + 1)
    };
    let mut found = BTreeSet::new();
    let mut rest = line;
    loop {
        let badge = rest
            .strip_prefix("`repository: ")
            .ok_or_else(|| format!("expected a `repository: https://…` badge at {rest:?}"))?;
        let (value, after) = badge
            .split_once('`')
            .ok_or_else(|| format!("unclosed badge {rest:?}"))?;
        check_repository(value)?;
        if !found.insert(value.to_lowercase()) {
            return Err(format!("repository {value:?} repeated"));
        }
        if after.is_empty() {
            return Ok(found);
        }
        rest = after
            .strip_prefix(' ')
            .ok_or_else(|| format!("separate badges by one space: {after:?}"))?;
    }
}

/// Every `# Title` (outside code fences) declares the same repositories, and a rule ID that
/// appears in more than one half has the same field line in each.
fn check_titles_and_halves(text: &str) -> Vec<String> {
    let lines: Vec<&str> = text.lines().collect();
    let mut problems = Vec::new();
    let mut declared: Option<BTreeSet<String>> = None;
    let mut fields: std::collections::BTreeMap<String, String> = Default::default();
    let mut fenced = false;
    for (index, line) in lines.iter().enumerate() {
        if line.trim_start().starts_with("```") {
            fenced = !fenced;
        }
        if fenced {
            continue;
        }
        if line.starts_with("# ") {
            match (header(&lines, index), &declared) {
                (Err(err), _) => problems.push(format!("line {}: {err}", index + 1)),
                (Ok(found), Some(first)) if found != *first => problems.push(format!(
                    "line {}: repositories {found:?} differ from {first:?}",
                    index + 1
                )),
                (Ok(found), _) => declared = Some(found),
            }
        } else if let Some((id, _)) = line
            .strip_prefix("- **")
            .and_then(|rest| rest.split_once("**"))
        {
            let next = lines.get(index + 1).copied().unwrap_or_default();
            let field = if next.starts_with("  `") { next } else { "" };
            match fields.get(id) {
                Some(earlier) if earlier != field => problems.push(format!(
                    "line {}: {id} has field line {field:?}, the other half {earlier:?}",
                    index + 1
                )),
                Some(_) => {}
                None => {
                    fields.insert(id.to_owned(), field.to_owned());
                }
            }
        }
    }
    if declared.is_none() {
        problems.push("no `# Title` with a repository line".to_owned());
    }
    problems
}

#[test]
fn public_profiles_declare_their_repository_in_every_half() {
    let mut profiles = Vec::new();
    public_profiles(
        &Path::new(env!("CARGO_MANIFEST_DIR")).join(PROFILES),
        &mut profiles,
    );
    for path in profiles {
        let text = std::fs::read_to_string(&path).expect("read profile");
        let problems = check_titles_and_halves(&text.replace("\r\n", "\n"));
        assert!(problems.is_empty(), "{}: {problems:#?}", path.display());
    }
}

#[test]
fn the_header_checker_accepts_the_documented_examples_and_rejects_others() {
    for text in [
        "# Shop\n\n`repository: https://github.com/example-org/shop`\n",
        "# Shop\n`repository: https://github.com/example-org/shop` `repository: https://github.com/example-org/shop-mirror`\n",
        "# Shop\n\n`repository: https://dev.azure.com/example-org/example-project/_git/example-repo`\n",
        "# Shop\n\n`repository: https://gitlab.example/example-org/sub/shop`\n",
        "# A\n\n`repository: https://github.com/o/r`\n\n- **T1** x\n  `status: active`\n\n# B\n\n`repository: https://github.com/o/r`\n\n- **T1** y\n  `status: active`\n",
    ] {
        assert_eq!(
            check_titles_and_halves(text),
            Vec::<String>::new(),
            "{text}"
        );
    }
    for text in [
        "# Shop\n\nNo header.\n",
        "# Shop\n\n`repository: shop`\n",
        "# Shop\n\n`repository: example-org/shop`\n",
        "# Shop\n\n`repository: example-org/example-project/example-repo`\n",
        "# Shop\n\n`repository: http://github.com/o/r`\n",
        "# Shop\n\n`repository: git@github.com:o/r.git`\n",
        "# Shop\n\n`repository: https://github.com/o/r.git`\n",
        "# Shop\n\n`repository: https://github.com/o/r/`\n",
        "# Shop\n\n`repository: https://github.com/o/r/tree`\n",
        "# Shop\n\n`repository: https://user@github.com/o/r`\n",
        "# Shop\n\n`repository: https://github.com/o/r?x=1`\n",
        "# Shop\n\n`repository: https://dev.azure.com/org/project/repo`\n",
        "# Shop\n\n`repository: https://github.com/o/r`  `repository: https://github.com/o/s`\n",
        "# Shop\n\n`owner: https://github.com/o/r`\n",
        "# A\n\n`repository: https://github.com/o/r`\n\n# B\n\n`repository: https://github.com/o/s`\n",
        "# A\n\n`repository: https://github.com/o/r`\n- **T1** x\n# B\n\n`repository: https://github.com/o/r`\n- **T1** y\n  `status: retired`\n",
    ] {
        assert!(!check_titles_and_halves(text).is_empty(), "accepted {text}");
    }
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
