//! Reads a profile in the format of references/evidence.md#profile-rules: the `repository:`
//! and `researched:` badges under each `# Title`, then each rule's ID, status and path patterns. Rule text is
//! never kept. Lines inside fenced code blocks are skipped. A bilingual profile repeats each
//! rule ID in its second half; the first occurrence of an ID counts. Each heading of level 2
//! to 6 starts a section that runs to the next heading of any level; only its heading text and
//! line range are kept, never its body.

use std::collections::HashSet;
use std::ops::Range;

use super::researched::{self, RESEARCHED_KEY, Researched};
use super::{glob, remote};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Status {
    Active,
    Pending,
    Retired,
    /// Invalid or repeated `status`: the rule is not applied.
    Invalid,
}

impl Status {
    pub fn name(self) -> &'static str {
        match self {
            Status::Active => "active",
            Status::Pending => "pending",
            Status::Retired => "retired",
            Status::Invalid => "invalid",
        }
    }
}

/// A badge that was ignored. `id` is the rule ID, or empty for a `repository:` or `researched:`
/// header badge.
/// `key` is `None` when the key is unknown or the badge is not `key: value`, so text from the
/// profile never reaches the output.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize)]
pub struct InvalidField {
    pub id: String,
    pub key: Option<&'static str>,
    pub reason: &'static str,
}

#[derive(Debug, PartialEq, Eq)]
pub struct Rule {
    pub id: String,
    pub status: Status,
    /// `None`: no valid `paths` badge, so the rule covers every path.
    pub paths: Option<Vec<String>>,
}

/// A `##` to `######` heading outside a fenced code block and the lines it covers: from the
/// heading line to the next heading of any level, `#` included, or the end of the file.
#[derive(Debug, PartialEq, Eq)]
pub struct Section {
    pub heading: String,
    /// Indexes into the profile's `str::lines`.
    pub lines: Range<usize>,
}

#[derive(Debug, Default, PartialEq, Eq)]
pub struct Profile {
    /// Declared repositories as canonical HTTPS URLs, lower-cased, in order, without repeats.
    pub repositories: Vec<String>,
    /// The first valid `researched:` header badge.
    pub researched: Option<Researched>,
    pub rules: Vec<Rule>,
    pub invalid_fields: Vec<InvalidField>,
    /// In file order.
    pub sections: Vec<Section>,
}

const KEYS: [&str; 4] = ["severity", "paths", "status", "source"];
/// The header badge key that names the repository.
pub const REPOSITORY_KEY: &str = "repository";

pub fn parse(text: &str) -> Profile {
    let lines: Vec<&str> = text.lines().collect();
    let mut profile = Profile::default();
    let mut seen = HashSet::new();
    let mut fence: Option<(char, usize)> = None;
    for (index, line) in lines.iter().enumerate() {
        if let Some(open) = fence {
            if closes(line, open) {
                fence = None;
            }
            continue;
        }
        if let Some((marker, length, _)) = fence_run(line) {
            fence = Some((marker, length));
            continue;
        }
        let next = |offset: usize| lines.get(index + offset).copied().unwrap_or_default();
        if let Some(heading) = atx_heading(line) {
            section_boundary(&mut profile.sections, heading, index..lines.len());
        }
        if line.starts_with("# ") {
            let header = if next(1).trim().is_empty() {
                next(2)
            } else {
                next(1)
            };
            header_fields(header, &mut profile);
        } else if let Some(id) = rule_id(line)
            && seen.insert(id.to_owned())
        {
            let field_line = next(1)
                .strip_prefix("  ")
                .filter(|rest| rest.starts_with('`'));
            profile
                .rules
                .push(rule(id, field_line, &mut profile.invalid_fields));
        }
    }
    profile
}

/// A fence line as CommonMark defines it: at most three spaces, then three or more backticks
/// or tildes. Returns the character, the run length and the rest of the line. A backtick fence's
/// info string cannot contain a backtick.
fn fence_run(line: &str) -> Option<(char, usize, &str)> {
    let indent = line.len() - line.trim_start_matches(' ').len();
    if indent > 3 {
        return None;
    }
    let body = line.get(indent..)?;
    let marker = body.chars().next().filter(|c| *c == '`' || *c == '~')?;
    let rest = body.trim_start_matches(marker);
    let length = body.len() - rest.len();
    let valid = length >= 3 && !(marker == '`' && rest.contains('`'));
    valid.then_some((marker, length, rest))
}

/// Whether `line` closes a fence opened with `open`: the same character, at least as many,
/// and nothing after it but spaces.
fn closes(line: &str, open: (char, usize)) -> bool {
    fence_run(line).is_some_and(|(marker, length, rest)| {
        marker == open.0 && length >= open.1 && rest.trim().is_empty()
    })
}

const BLANK: [char; 2] = [' ', '\t'];

/// An ATX heading as CommonMark defines it: at most three spaces, one to six `#`, then a space,
/// a tab or the end of the line. Returns the level and the text, without the optional closing
/// run of `#` that follows a space or tab.
fn atx_heading(line: &str) -> Option<(usize, &str)> {
    let indent = line.len() - line.trim_start_matches(' ').len();
    if indent > 3 {
        return None;
    }
    let body = line.get(indent..)?;
    let rest = body.trim_start_matches('#');
    let level = body.len() - rest.len();
    let separated = rest.is_empty() || rest.starts_with(BLANK);
    if !(1..=6).contains(&level) || !separated {
        return None;
    }
    let text = rest.trim_matches(BLANK);
    let unclosed = text.trim_end_matches('#');
    let heading = if unclosed.is_empty() || unclosed.ends_with(BLANK) {
        unclosed.trim_end_matches(BLANK)
    } else {
        text
    };
    Some((level, heading))
}

/// Ends the open section at the heading that starts at `lines.start`, and opens a new one if
/// the heading is of level 2 or deeper.
fn section_boundary(sections: &mut Vec<Section>, heading: (usize, &str), lines: Range<usize>) {
    if let Some(open) = sections.last_mut() {
        open.lines.end = open.lines.end.min(lines.start);
    }
    let (level, text) = heading;
    if level >= 2 {
        sections.push(Section {
            heading: text.to_owned(),
            lines,
        });
    }
}

/// The ID of a rule line `- **ID** text`: upper-case ASCII letters, then digits.
fn rule_id(line: &str) -> Option<&str> {
    let rest = line.strip_prefix("- **")?;
    let (id, after) = rest.split_once("**")?;
    let letters = id.trim_end_matches(|c: char| c.is_ascii_digit());
    let valid = !letters.is_empty()
        && letters.len() < id.len()
        && letters.chars().all(|c| c.is_ascii_uppercase())
        && (after.is_empty() || after.starts_with(' '));
    valid.then_some(id)
}

/// The text inside each pair of backticks.
fn badges(line: &str) -> impl Iterator<Item = &str> {
    line.split('`').skip(1).step_by(2)
}

/// A rule with the defaults, changed by the valid badges of its field line. Ignored badges are
/// added to `invalid`.
fn rule(id: &str, field_line: Option<&str>, invalid: &mut Vec<InvalidField>) -> Rule {
    let mut rule = Rule {
        id: id.to_owned(),
        status: Status::Active,
        paths: None,
    };
    let mut flag = |key: Option<&'static str>, reason: &'static str| {
        invalid.push(InvalidField {
            id: id.to_owned(),
            key,
            reason,
        });
    };
    let pairs: Vec<Option<(&str, &str)>> = field_line
        .map(|line| badges(line).map(|badge| badge.split_once(": ")).collect())
        .unwrap_or_default();
    for (position, pair) in pairs.iter().enumerate() {
        let Some((key, value)) = *pair else {
            flag(None, "malformed");
            continue;
        };
        let Some(key) = KEYS.iter().copied().find(|known| *known == key) else {
            flag(None, "unknown_key");
            continue;
        };
        let count = pairs.iter().flatten().filter(|(k, _)| *k == key).count();
        if count > 1 {
            // Report a repeated key once, at its first badge.
            let first = pairs.iter().position(|p| p.is_some_and(|(k, _)| k == key));
            if first == Some(position) {
                flag(Some(key), "repeated");
                if key == "status" {
                    rule.status = Status::Invalid;
                }
            }
            continue;
        }
        if !apply(&mut rule, key, value) {
            flag(Some(key), "invalid_value");
        }
    }
    rule
}

/// Sets one field from a valid value. `false` when the value is not allowed: the field keeps
/// its default, except `status`, which makes the rule invalid.
fn apply(rule: &mut Rule, key: &str, value: &str) -> bool {
    match key {
        "severity" => ["High", "Medium", "Low"].contains(&value),
        "source" => ["doc", "review", "maintainer"].contains(&value),
        "status" => {
            rule.status = match value {
                "active" => Status::Active,
                "pending" => Status::Pending,
                "retired" => Status::Retired,
                _ => Status::Invalid,
            };
            rule.status != Status::Invalid
        }
        "paths" => {
            let patterns: Vec<String> = value.split(' ').map(str::to_owned).collect();
            let valid = patterns.iter().all(|pattern| glob::is_valid(pattern));
            if valid {
                rule.paths = Some(patterns);
            }
            valid
        }
        _ => false,
    }
}

/// Reads the `repository:` and `researched:` badges of a header line into `profile`. Each
/// valid repository is added once; the first valid `researched:` value counts. A value of
/// either key that is not valid is reported once per key in `invalid_fields` with an empty
/// `id`, since it belongs to no rule. Other badges in the header are ignored.
fn header_fields(line: &str, profile: &mut Profile) {
    if !line.starts_with('`') {
        return;
    }
    for badge in badges(line) {
        let Some((key, value)) = badge.split_once(": ") else {
            continue;
        };
        let (key, valid) = match key {
            REPOSITORY_KEY => (
                REPOSITORY_KEY,
                remote::header(value).map(|repository| {
                    if !profile.repositories.contains(&repository) {
                        profile.repositories.push(repository);
                    }
                }),
            ),
            RESEARCHED_KEY => (
                RESEARCHED_KEY,
                researched::parse(value).map(|found| {
                    profile.researched.get_or_insert(found);
                }),
            ),
            _ => continue,
        };
        if valid.is_none() {
            let field = InvalidField {
                id: String::new(),
                key: Some(key),
                reason: "invalid_value",
            };
            if !profile.invalid_fields.contains(&field) {
                profile.invalid_fields.push(field);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const PROFILE: &str = "# Shop profile\n\n\
`repository: https://github.com/Example-Org/Shop` `repository: https://github.com/example-org/shop-mirror`\n\nIntro.\n\n\
- **T1** No sleeps. ([#1](https://example.com))\n  \
`severity: Medium` `paths: src/test/**` `status: active` `source: review`\n  - Good: `x`\n\
- **C5** No em dashes.\n\
- **P1** Proposed.\n  `status: pending`\n\
- **R1** Old.\n  `status: retired`\n\
- **X1** Typo.\n  `status: draft`\n\
- **X2** Twice.\n  `status: active` `status: active`\n\
- **B1** Broken fields.\n  `severity: high` `paths: /src/**` `owner: me` `source:review`\n\
```markdown\n- **F1** Inside a fence.\n```\n\
# 商店設定檔\n`repository: https://github.com/example-org/shop`\n- **T1** 重複的 ID。\n  `status: retired`\n";

    #[test]
    fn reads_repositories_from_every_title() {
        assert_eq!(
            parse(PROFILE).repositories,
            [
                "https://github.com/example-org/shop",
                "https://github.com/example-org/shop-mirror"
            ]
        );
    }

    #[test]
    fn reads_ids_status_and_paths_with_defaults() {
        let profile = parse(PROFILE);
        let ids: Vec<&str> = profile.rules.iter().map(|r| r.id.as_str()).collect();
        assert_eq!(ids, ["T1", "C5", "P1", "R1", "X1", "X2", "B1"]);
        let get = |id: &str| profile.rules.iter().find(|r| r.id == id).expect(id);
        assert_eq!(get("T1").paths, Some(vec!["src/test/**".to_owned()]));
        assert_eq!(get("T1").status, Status::Active, "the first T1 counts");
        assert_eq!(
            (get("C5").status, &get("C5").paths),
            (Status::Active, &None)
        );
        assert_eq!(get("P1").status, Status::Pending);
        assert_eq!(get("R1").status, Status::Retired);
        assert_eq!(get("X1").status, Status::Invalid);
        assert_eq!(get("X2").status, Status::Invalid);
        assert_eq!(
            (get("B1").status, &get("B1").paths),
            (Status::Active, &None)
        );
    }

    #[test]
    fn reports_ignored_badges_without_their_text() {
        let fields: Vec<(String, Option<&str>, &str)> = parse(PROFILE)
            .invalid_fields
            .into_iter()
            .map(|f| (f.id, f.key, f.reason))
            .collect();
        let expected = [
            ("X1", Some("status"), "invalid_value"),
            ("X2", Some("status"), "repeated"),
            ("B1", Some("severity"), "invalid_value"),
            ("B1", Some("paths"), "invalid_value"),
            ("B1", None, "unknown_key"),
            ("B1", None, "malformed"),
        ]
        .map(|(id, key, reason)| (id.to_owned(), key, reason));
        assert_eq!(fields, expected);
    }

    #[test]
    fn a_fence_closes_only_on_its_own_marker_and_length() {
        let text = "- **A1** Before.\n\
````markdown\n\
~~~\n\
- **F1** Inside, after a tilde line.\n\
```\n\
- **F2** Inside, after a shorter backtick line.\n\
```` not a close\n\
- **F3** Inside, after a run with text.\n\
`````\n\
- **B1** After the fence.\n  `status: retired`\n\
~~~~\n- **F4** In a tilde fence.\n```\n- **F5** Still in it.\n~~~~~\n\
- **B2** After the tilde fence.\n";
        let profile = parse(text);
        let ids: Vec<&str> = profile.rules.iter().map(|r| r.id.as_str()).collect();
        assert_eq!(ids, ["A1", "B1", "B2"]);
        assert_eq!(
            profile.rules.get(1).map(|r| r.status),
            Some(Status::Retired)
        );
    }

    #[test]
    fn fence_lines_follow_commonmark() {
        assert_eq!(fence_run("```rust"), Some(('`', 3, "rust")));
        assert_eq!(fence_run("   ~~~~"), Some(('~', 4, "")));
        assert_eq!(
            fence_run("    ```"),
            None,
            "four spaces is code, not a fence"
        );
        assert_eq!(fence_run("``"), None);
        assert_eq!(fence_run("``` a`b"), None);
        assert!(closes("````  ", ('`', 3)));
        assert!(!closes("~~~", ('`', 3)));
        assert!(!closes("``` x", ('`', 3)));
    }

    #[test]
    fn a_header_that_is_not_a_canonical_url_is_reported_without_its_value() {
        let profile = parse(
            "# A\n\n`repository: example-org/shop` `repository: https://github.com/o/r`\n\n\
# B\n\n`repository: example-org/shop` `repository: https://github.com/o/r.git`\n",
        );
        assert_eq!(profile.repositories, ["https://github.com/o/r"]);
        assert_eq!(
            profile.invalid_fields,
            [InvalidField {
                id: String::new(),
                key: Some("repository"),
                reason: "invalid_value",
            }]
        );
    }

    #[test]
    fn reads_the_first_valid_researched_badge_and_reports_a_bad_one() {
        let sha = "0123456789abcdef0123456789abcdef01234567";
        let profile = parse(&format!(
            "# A\n\n`repository: https://github.com/o/r` `researched: abc 2026-12-25` \
`researched: {sha} 2026-12-01`\n\n# B\n\n`repository: https://github.com/o/r` \
`researched: {sha} 2026-12-24` `researched: x`\n"
        ));
        assert_eq!(
            profile.researched,
            Some(Researched {
                commit: sha.to_owned(),
                date: "2026-12-01".to_owned()
            })
        );
        assert_eq!(
            profile.invalid_fields,
            [InvalidField {
                id: String::new(),
                key: Some("researched"),
                reason: "invalid_value",
            }]
        );
        assert_eq!(
            parse("# A\n`repository: https://github.com/o/r`\n").researched,
            None
        );
    }

    #[test]
    fn sections_are_headings_of_level_two_and_deeper_in_file_order() {
        let text = "# Title\n`repository: https://github.com/o/r`\n\nIntro.\n\
## Architecture\nThe sidecar.\n### Consumers ###\n- infra\n\
```markdown\n## Not a heading\n```\n#hashtag\n####### seven\n\
# 標題\n## 架構 #\n說明。\n##\n";
        let profile = parse(text);
        let sections: Vec<(&str, Range<usize>)> = profile
            .sections
            .iter()
            .map(|s| (s.heading.as_str(), s.lines.clone()))
            .collect();
        assert_eq!(
            sections,
            [
                ("Architecture", 4..6),
                ("Consumers", 6..13),
                ("架構", 14..16),
                ("", 16..17)
            ]
        );
    }

    #[test]
    fn atx_headings_follow_commonmark() {
        assert_eq!(atx_heading("## Consumers"), Some((2, "Consumers")));
        assert_eq!(atx_heading("   ## Consumers"), Some((2, "Consumers")));
        assert_eq!(atx_heading("##\tConsumers"), Some((2, "Consumers")));
        assert_eq!(atx_heading("## Consumers\t###"), Some((2, "Consumers")));
        assert_eq!(atx_heading("## Consumers ##  "), Some((2, "Consumers")));
        assert_eq!(
            atx_heading("## C#"),
            Some((2, "C#")),
            "no blank before the #"
        );
        assert_eq!(atx_heading("### ###"), Some((3, "")));
        assert_eq!(atx_heading("#"), Some((1, "")));
        assert_eq!(atx_heading("    ## Code"), None, "four spaces is code");
        assert_eq!(atx_heading("\t## Code"), None, "a tab is four spaces");
        assert_eq!(atx_heading("##Consumers"), None);
        assert_eq!(atx_heading("####### seven"), None);
    }

    #[test]
    fn indented_and_tab_headings_end_the_previous_section() {
        let text = "## A\none\n   ## B\ntwo\n##\tC ##\nthree\n # Title\nfour\n    ## code\n";
        let profile = parse(text);
        let sections: Vec<(&str, Range<usize>)> = profile
            .sections
            .iter()
            .map(|s| (s.heading.as_str(), s.lines.clone()))
            .collect();
        assert_eq!(sections, [("A", 0..2), ("B", 2..4), ("C", 4..6)]);
    }

    #[test]
    fn a_profile_without_headings_has_no_sections() {
        assert!(parse(PROFILE).sections.is_empty());
    }

    #[test]
    fn a_detached_field_line_and_bad_ids_are_not_read() {
        let profile =
            parse("- **T1** Rule.\n\n  `status: retired`\n- **t2** lower.\n- **T** no number.\n");
        assert_eq!(profile.rules.len(), 1);
        assert_eq!(
            profile.rules.first().map(|r| r.status),
            Some(Status::Active)
        );
        assert!(profile.repositories.is_empty());
    }
}
