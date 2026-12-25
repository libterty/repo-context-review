//! `profile_rules` in the review JSON: which rules of the matching profiles cover the change.
//! A profile matches when one of its `repository:` badges, a canonical HTTPS URL, equals the
//! canonical URL of one of the checkout's remotes (see `remote`), comparing host and path, or
//! when it was named with `--profile`. Only rule IDs and section headings are written, never
//! rule or section text, and the paths of profiles that did not match are never written.

pub mod discover;
pub mod glob;
pub mod list;
pub mod parse;
pub mod remote;
pub mod researched;

use std::collections::HashSet;
use std::path::Path;

use serde::Serialize;

use crate::git::Git;
use crate::paths::RepoPath;
use crate::terms::TermMatcher;
use parse::{InvalidField, Profile, Rule, Status};

#[derive(Debug, Serialize)]
pub struct ProfileRules {
    /// `installed`, `embedded` or `given`.
    pub source: &'static str,
    /// The checkout's remotes as repository paths, sorted, without repeats.
    pub repositories: Vec<String>,
    /// The matching profiles; empty when none matched.
    pub profiles: Vec<ProfileEntry>,
    /// Profiles that could not be read; their paths are not written.
    pub unread: usize,
}

#[derive(Debug, Serialize)]
pub struct ProfileEntry {
    pub profile: String,
    /// The declared repository URL that matched a remote; `None` only for `--profile`.
    pub repository: Option<String>,
    /// Distinct rule IDs in the profile.
    pub rules: usize,
    /// Active rules that cover at least one changed path, in profile order: the union of
    /// `applicable_by_path` and `applicable_by_default`.
    pub applicable: Vec<String>,
    /// Active rules whose valid `paths` match a changed path, in profile order.
    pub applicable_by_path: Vec<String>,
    /// Active rules without a valid `paths`, which cover every change by default.
    pub applicable_by_default: Vec<String>,
    /// Rules not applied because of their status.
    pub not_active: Vec<NotActive>,
    pub invalid_fields: Vec<InvalidField>,
    /// The profile's `##` to `######` headings, in file order. Never the section text.
    pub sections: Vec<SectionEntry>,
}

#[derive(Debug, PartialEq, Eq, Serialize)]
pub struct SectionEntry {
    pub heading: String,
    /// Whether the section names a changed path, a changed file's name or a `--term` value.
    pub mentions_changed: bool,
}

#[derive(Debug, PartialEq, Eq, Serialize)]
pub struct NotActive {
    pub id: String,
    /// `pending`, `retired` or `invalid`.
    pub status: &'static str,
}

/// The `profile_rules` value for a review of `changed` in the checkout of `git`. `read` are the
/// changed files the review reads, and `terms` the `--term` values; they, and the paths of the
/// skipped changed files, mark the sections that mention them.
pub fn profile_rules(
    git: &Git,
    given: Option<&Path>,
    changed: &[RepoPath],
    read: &[&RepoPath],
    terms: &[String],
) -> Result<ProfileRules, String> {
    let mentions = TermMatcher::new(&mention_needles(read, changed, terms))?;
    let remotes: Vec<remote::Remote> = git
        .remote_urls()?
        .iter()
        .filter_map(|url| remote::from_url(url))
        .collect();
    let mut repositories: Vec<String> = remotes.iter().map(|r| r.path.clone()).collect();
    repositories.sort();
    repositories.dedup();
    let urls: Vec<String> = remotes.into_iter().map(|r| r.url).collect();
    let (source, loaded, unread, require_match) = match given {
        Some(path) => ("given", vec![discover::given(path)?], 0, false),
        None => {
            let found = discover::discover();
            (found.source, found.profiles, found.unread, true)
        }
    };
    let mut invalid_headers = 0;
    let profiles = loaded
        .iter()
        .filter_map(|profile| {
            let parsed = parse::parse(&profile.text);
            let repository = matched(&parsed, &urls);
            if repository.is_none() && require_match && has_invalid_header(&parsed) {
                invalid_headers += 1;
            }
            (repository.is_some() || !require_match).then(|| {
                let sections = sections(&parsed, &profile.text, &mentions);
                entry(&profile.name, repository, parsed, changed, sections)
            })
        })
        .collect();
    if let Some(warning) = invalid_header_warning(invalid_headers) {
        eprintln!("{warning}");
    }
    Ok(ProfileRules {
        source,
        repositories,
        profiles,
        unread,
    })
}

/// Whether a `repository:` badge of the profile was not a canonical HTTPS URL.
fn has_invalid_header(profile: &Profile) -> bool {
    profile
        .invalid_fields
        .iter()
        .any(|field| field.key == Some(parse::REPOSITORY_KEY))
}

/// The stderr line for profiles that discovery skipped and whose `repository:` header is not a
/// canonical HTTPS URL, such as a bare `owner/repo` written before 1.4.1. Only the count is
/// printed: a private profile's path and values stay out of the output.
fn invalid_header_warning(count: usize) -> Option<String> {
    let noun = if count == 1 { "profile" } else { "profiles" };
    (count > 0).then(|| {
        format!(
            "{}: {count} {noun} skipped: repository header is not a canonical HTTPS URL; \
             see references/evidence.md#profile-rules",
            crate::cli::PROGRAM
        )
    })
}

/// The first declared repository URL that is also the canonical URL of a remote.
fn matched(profile: &Profile, remotes: &[String]) -> Option<String> {
    profile
        .repositories
        .iter()
        .find(|declared| remotes.contains(declared))
        .cloned()
}

/// At most this many changed paths, with their file names, mark sections: the files a review
/// reads for hunks, which leave out skipped files and put the `--focus` first. Skipped files,
/// which the review does not read, take none of these slots and are matched by path and name
/// only, up to the same number again. The `--term` values are capped at `terms::MAX_TERMS`, as
/// in the search.
pub const MENTION_PATHS: usize = 60;

/// What a section is checked for: the first `MAX_TERMS` distinct `--term` values, and the
/// UTF-8 paths of `mention_paths` and their file names, without repeats. Matching is
/// case-sensitive and follows the term search's word boundaries, so `mod.rs` does not match
/// inside `my_mod.rs`.
fn mention_needles(read: &[&RepoPath], changed: &[RepoPath], terms: &[String]) -> Vec<String> {
    let mut seen = HashSet::new();
    let terms: Vec<&str> = terms
        .iter()
        .map(String::as_str)
        .filter(|term| !term.is_empty() && seen.insert(*term))
        .take(crate::terms::MAX_TERMS)
        .collect();
    let paths = mention_paths(read, changed);
    let names = paths
        .iter()
        .map(|path| path.rsplit('/').next().unwrap_or(path));
    let mut seen = HashSet::new();
    terms
        .iter()
        .chain(&paths)
        .copied()
        .chain(names)
        .filter(|needle| !needle.is_empty() && seen.insert(*needle))
        .map(str::to_owned)
        .collect()
}

/// The first `MENTION_PATHS` UTF-8 paths of `read`, the files the review reads, then the first
/// `MENTION_PATHS` UTF-8 paths of `changed` that are skipped, in path order whatever order Git
/// listed them in. A skipped file's content is never read; only its path and name are compared.
fn mention_paths<'p>(read: &[&'p RepoPath], changed: &'p [RepoPath]) -> Vec<&'p str> {
    let utf8 = |path: &'p RepoPath| std::str::from_utf8(path.as_bytes()).ok();
    let mut skipped: Vec<&str> = changed
        .iter()
        .filter(|path| crate::rules::is_skipped(path.as_bytes()))
        .filter_map(utf8)
        .collect();
    skipped.sort_unstable();
    skipped.truncate(MENTION_PATHS);
    read.iter()
        .filter_map(|path| utf8(path))
        .take(MENTION_PATHS)
        .chain(skipped)
        .collect()
}

/// The headings of `profile`, read from `text`, each marked when one of its lines holds a match
/// of `mentions`. Only the heading text is kept.
fn sections(profile: &Profile, text: &str, mentions: &TermMatcher) -> Vec<SectionEntry> {
    let lines: Vec<&str> = text.lines().collect();
    profile
        .sections
        .iter()
        .map(|section| SectionEntry {
            heading: section.heading.clone(),
            mentions_changed: lines
                .get(section.lines.clone())
                .is_some_and(|body| body.iter().any(|line| mentions.find(line).is_some())),
        })
        .collect()
}

pub fn entry(
    name: &str,
    repository: Option<String>,
    profile: Profile,
    changed: &[RepoPath],
    sections: Vec<SectionEntry>,
) -> ProfileEntry {
    let active_ids = |keep: &dyn Fn(&Rule) -> bool| -> Vec<String> {
        profile
            .rules
            .iter()
            .filter(|rule| rule.status == Status::Active && keep(rule))
            .map(|rule| rule.id.clone())
            .collect()
    };
    let applicable = active_ids(&|rule| covers(rule, changed));
    let applicable_by_path = active_ids(&|rule| rule.paths.is_some() && covers(rule, changed));
    let applicable_by_default = active_ids(&|rule| rule.paths.is_none());
    let not_active = profile
        .rules
        .iter()
        .filter(|rule| rule.status != Status::Active)
        .map(|rule| NotActive {
            id: rule.id.clone(),
            status: rule.status.name(),
        })
        .collect();
    ProfileEntry {
        profile: name.replace('\\', "/"),
        repository,
        rules: profile.rules.len(),
        applicable,
        applicable_by_path,
        applicable_by_default,
        not_active,
        invalid_fields: profile.invalid_fields,
        sections,
    }
}

/// A rule without `paths` covers every change; otherwise one changed path must match one
/// pattern. `changed` lists a renamed file under both names, since the diff has no renames.
fn covers(rule: &Rule, changed: &[RepoPath]) -> bool {
    match &rule.paths {
        None => true,
        Some(patterns) => changed.iter().any(|path| {
            patterns
                .iter()
                .any(|pattern| glob::matches(pattern, path.as_bytes()))
        }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn paths(items: &[&str]) -> Vec<RepoPath> {
        items
            .iter()
            .map(|p| RepoPath::from_bytes(p.as_bytes()))
            .collect()
    }

    fn refs(paths: &[RepoPath]) -> Vec<&RepoPath> {
        paths.iter().collect()
    }

    const PROFILE: &str = "# P\n`repository: https://github.com/example-org/shop`\n\
- **T1** Tests.\n  `paths: src/test/**`\n\
- **D1** Docs.\n  `paths: docs/** *.md`\n\
- **C1** Everything.\n\
- **P1** Pending.\n  `status: pending`\n\
- **R1** Retired.\n  `status: retired` `paths: src/test/**`\n\
- **X1** Bad status.\n  `status: on`\n\
- **B1** Bad paths cover everything.\n  `paths: [ab]/*`\n";

    #[test]
    fn only_active_rules_covering_a_changed_path_apply() {
        let got = entry(
            "p.md",
            None,
            parse::parse(PROFILE),
            &paths(&["src/test/A.java"]),
            Vec::new(),
        );
        assert_eq!(got.applicable, ["T1", "C1", "B1"]);
        assert_eq!(got.rules, 7);
        let statuses: Vec<(&str, &str)> = got
            .not_active
            .iter()
            .map(|n| (n.id.as_str(), n.status))
            .collect();
        assert_eq!(
            statuses,
            [("P1", "pending"), ("R1", "retired"), ("X1", "invalid")]
        );
        assert_eq!(got.invalid_fields.len(), 2);
    }

    #[test]
    fn rules_without_paths_apply_to_any_change() {
        let got = entry(
            "p.md",
            None,
            parse::parse(PROFILE),
            &paths(&["README.md"]),
            Vec::new(),
        );
        assert_eq!(got.applicable, ["D1", "C1", "B1"]);
    }

    #[test]
    fn applicable_splits_into_rules_matched_by_path_and_rules_by_default() {
        let profile = "# P\n\
- **M1** Matches.\n  `paths: src/**`\n\
- **N1** Does not match.\n  `paths: docs/**`\n\
- **A1** No paths.\n";
        let got = entry(
            "p.md",
            None,
            parse::parse(profile),
            &paths(&["src/main.rs"]),
            Vec::new(),
        );
        assert_eq!(got.applicable, ["M1", "A1"]);
        assert_eq!(got.applicable_by_path, ["M1"]);
        assert_eq!(got.applicable_by_default, ["A1"]);
    }

    #[test]
    fn invalid_paths_count_as_default_and_inactive_rules_are_in_neither_split() {
        let got = entry(
            "p.md",
            None,
            parse::parse(PROFILE),
            &paths(&["src/test/A.java"]),
            Vec::new(),
        );
        assert_eq!(got.applicable_by_path, ["T1"]);
        assert_eq!(got.applicable_by_default, ["C1", "B1"]);
    }

    const PROSE: &str = "# P\n`repository: https://github.com/example-org/shop`\n\
- **T1** Tests.\n\
## Architecture\nThe API lives in `src/api/server.py`.\n\
## Cross-repository consumers\nexample-org/infra wires the sidecar in `modules/app/locals.tf`.\n\
## Checklist\nConsumers add a healthCheck after the release.\n\
## Review history\nNothing relevant. Secret body text.\n";

    fn listed(changed: &[&str], terms: &[&str]) -> Vec<(String, bool)> {
        let terms: Vec<String> = terms.iter().map(|t| (*t).to_owned()).collect();
        let changed = paths(changed);
        let matcher =
            TermMatcher::new(&mention_needles(&refs(&changed), &changed, &terms)).expect("matcher");
        sections(&parse::parse(PROSE), PROSE, &matcher)
            .into_iter()
            .map(|s| (s.heading, s.mentions_changed))
            .collect()
    }

    #[test]
    fn sections_are_listed_in_order_and_marked_by_a_changed_path_or_its_file_name() {
        let expected = |marks: [bool; 4]| {
            [
                "Architecture",
                "Cross-repository consumers",
                "Checklist",
                "Review history",
            ]
            .into_iter()
            .zip(marks)
            .map(|(heading, mark)| (heading.to_owned(), mark))
            .collect::<Vec<_>>()
        };
        assert_eq!(
            listed(&["src/api/server.py"], &[]),
            expected([true, false, false, false])
        );
        // Only the file name appears in the profile.
        assert_eq!(
            listed(&["infra/modules/app/locals.tf"], &[]),
            expected([false, true, false, false])
        );
        assert_eq!(
            listed(&["docs/other.md"], &[]),
            expected([false, false, false, false])
        );
    }

    #[test]
    fn a_term_marks_the_sections_that_contain_it_as_a_word() {
        let marks = |terms: &[&str]| -> Vec<bool> {
            listed(&["x.txt"], terms)
                .into_iter()
                .map(|(_, m)| m)
                .collect()
        };
        assert_eq!(marks(&["healthCheck"]), [false, false, true, false]);
        assert_eq!(marks(&["sidecar", ""]), [false, true, false, false]);
        // Case-sensitive, and a term inside a longer word does not count.
        assert_eq!(marks(&["HEALTHCHECK", "health"]), [false; 4]);
    }

    #[test]
    fn mentions_are_bounded_to_the_first_terms_and_changed_paths() {
        let many_terms: Vec<String> = (0..500).map(|i| format!("unused{i}")).collect();
        let late = |extra: &str| {
            let mut terms = many_terms.clone();
            terms.insert(0, "healthCheck".to_owned());
            terms.push(extra.to_owned());
            terms
        };
        let mut changed: Vec<String> = (0..5000).map(|i| format!("gen/f{i}.txt")).collect();
        changed.insert(0, "src/api/server.py".to_owned());
        changed.push("modules/app/locals.tf".to_owned());
        changed.extend((0..5000).map(|i| format!("vendor/v{i}.js")));
        let changed: Vec<&str> = changed.iter().map(String::as_str).collect();
        let changed = paths(&changed);
        let read: Vec<&RepoPath> = refs(&changed)
            .into_iter()
            .filter(|path| !crate::rules::is_skipped(path.as_bytes()))
            .collect();
        let needles = mention_needles(&read, &changed, &late("sidecar"));
        assert_eq!(
            needles.len(),
            crate::terms::MAX_TERMS + 4 * MENTION_PATHS,
            "terms, read paths, skipped paths and their file names are capped"
        );
        assert!(needles.iter().any(|n| n == "vendor/v0.js"));
        assert!(!needles.iter().any(|n| n == "vendor/v60.js"));
        let matcher = TermMatcher::new(&needles).expect("matcher");
        let marks: Vec<bool> = sections(&parse::parse(PROSE), PROSE, &matcher)
            .into_iter()
            .map(|s| s.mentions_changed)
            .collect();
        // Within the bound: the first path and the first term. Past it: the last path and term.
        assert_eq!(marks, [true, false, true, false]);
    }

    #[test]
    fn skipped_paths_are_taken_in_path_order() {
        // Git's output order can differ from path order, as under `diff.orderFile`.
        let names: Vec<String> = (0..MENTION_PATHS + 10)
            .rev()
            .map(|i| format!("vendor/v{i:03}.js"))
            .collect();
        let names: Vec<&str> = names.iter().map(String::as_str).collect();
        let changed = paths(&names);
        let got = mention_paths(&[], &changed);
        let expected: Vec<String> = (0..MENTION_PATHS)
            .map(|i| format!("vendor/v{i:03}.js"))
            .collect();
        assert_eq!(got, expected);
    }

    #[test]
    fn a_profile_entry_has_headings_only() {
        let matcher = TermMatcher::new(&["Secret".to_owned()]).expect("matcher");
        let parsed = parse::parse(PROSE);
        let found = sections(&parsed, PROSE, &matcher);
        let got = entry("p.md", None, parsed, &paths(&["a"]), found);
        let json = serde_json::to_string(&got).expect("json");
        assert!(json.contains(r#"{"heading":"Review history","mentions_changed":true}"#));
        assert!(
            !json.contains("body text") && !json.contains("locals.tf"),
            "{json}"
        );
        let plain = entry(
            "p.md",
            None,
            parse::parse(PROFILE),
            &[],
            sections(&parse::parse(PROFILE), PROFILE, &matcher),
        );
        assert!(plain.sections.is_empty());
    }

    #[test]
    fn a_renamed_file_counts_under_both_names() {
        // `git diff --no-renames` lists the old and the new name.
        let got = entry(
            "p.md",
            None,
            parse::parse(PROFILE),
            &paths(&["src/test/Old.java", "src/main/New.java"]),
            Vec::new(),
        );
        assert!(got.applicable.iter().any(|id| id == "T1"));
    }

    #[test]
    fn the_invalid_header_warning_prints_only_a_count() {
        assert_eq!(invalid_header_warning(0), None);
        assert_eq!(
            invalid_header_warning(1).as_deref(),
            Some(
                "repo-context-review: 1 profile skipped: repository header is not a canonical \
                 HTTPS URL; see references/evidence.md#profile-rules"
            )
        );
        assert!(invalid_header_warning(2).is_some_and(|w| w.contains(": 2 profiles skipped:")));
        assert!(has_invalid_header(&parse::parse(
            "# A\n`repository: o/r`\n"
        )));
        assert!(!has_invalid_header(&parse::parse(PROFILE)));
    }

    #[test]
    fn matching_needs_a_declared_repository_among_the_remotes() {
        let profile = parse::parse(PROFILE);
        let url = |remote: &str| remote::from_url(remote).map(|r| r.url).expect(remote);
        assert_eq!(
            matched(&profile, &[url("git@github.com:Example-Org/shop.git")]).as_deref(),
            Some("https://github.com/example-org/shop")
        );
        assert_eq!(
            matched(&profile, &[url("git@github.com:example-org/other.git")]),
            None
        );
        // The same path on another host is another repository.
        assert_eq!(
            matched(
                &profile,
                &[url("https://gitlab.example/example-org/shop.git")]
            ),
            None
        );
        assert_eq!(
            matched(&parse::parse("- **A1** x\n"), &[url("git@github.com:a/b")]),
            None
        );
    }
}
