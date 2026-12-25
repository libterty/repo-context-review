//! `scripts/repo-context-review-stale-profiles`: the report it prints from `list-profiles` and
//! a fake `gh`, and that it writes nothing. macOS and Linux only, like the script; it needs bash
//! and jq. Every profile and every `gh` answer here is synthetic.
#![cfg(unix)]
// The tests write fixture files and a fake `gh`, then run the script.
#![allow(clippy::disallowed_methods)]

use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::Command;

const BIN: &str = env!("CARGO_BIN_EXE_repo-context-review");
const SCRIPT: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/scripts/repo-context-review-stale-profiles"
);
const OLD: &str = "1111111111111111111111111111111111111111";
const TIP: &str = "2222222222222222222222222222222222222222";

/// Answers the read-only calls the script makes and logs every call. Each answer is a GitHub
/// JSON body run through the script's own `--jq` filter. Failures print to stderr the way `gh`
/// does: `gone` is not found, `flaky` and `offline` fail for a while, `forced` lost its
/// researched commit and `limited` hits the rate limit on compare. Like GitHub, a `behind`
/// compare lists no files: they are on the researched side, not on the default branch. A
/// `diverged` compare (`rewritten`, after a force push) lists only the files changed on the
/// default branch since the two split, never those the rewrite dropped.
const FAKE_GH: &str = r#"#!/usr/bin/env bash
printf '%s\n' "$*" >> "$GH_LOG"
filter="" prev=""
for arg in "$@"; do
  if [ "$prev" = --jq ]; then filter=$arg; fi
  prev=$arg
done
answer() { jq -r "$filter"; }
fail() { echo "$1" >&2; exit 1; }
compare() {
  printf '{"status":"%s","ahead_by":%s,"behind_by":%s,"files":%s}' "$1" "$2" "$3" "$4" | answer
}
case "$*" in
  "auth status") exit 0 ;;
  *"r=gone"*) fail "GraphQL: Could not resolve to a Repository with the name 'example-org/gone'. (repository)" ;;
  *"r=flaky"*) fail "gh: Bad Gateway (HTTP 502)" ;;
  *"r=offline"*) fail "error connecting to api.github.com" ;;
  "api graphql"*)
    echo '{"data":{"repository":{"defaultBranchRef":{"name":"main","target":{"oid":"2222222222222222222222222222222222222222"}}}}}' | answer ;;
  *"repos/example-org/fresh/compare/"*) compare identical 0 0 '[]' ;;
  *"repos/example-org/forced/compare/"*) fail "gh: No commit found for SHA: 1111111111111111111111111111111111111111 (HTTP 404)" ;;
  *"repos/example-org/limited/compare/"*) fail "gh: API rate limit exceeded for user ID 1. (HTTP 403)" ;;
  *"repos/example-org/rewound/compare/"*) compare behind 0 2 '[]' ;;
  *"repos/example-org/rewritten/compare/"*) compare diverged 4 3 '[{"filename":"src/main.rs"},{"filename":"AGENTS.md"}]' ;;
  *"compare/"*) compare ahead 3 0 '[{"filename":"AGENTS.md"},{"filename":"src/lib.rs"},
      {"filename":"docs/agent-rules.md","previous_filename":"CLAUDE.md"},
      {"filename":".github/workflows/ci.yml"},{"filename":".pr_agent.toml"},
      {"filename":"tools/review/SKILL.md"},{"filename":".claude/settings.json"},
      {"filename":"prompts/fix.prompt.md"}]' ;;
  *"search/issues"*) echo '{"total_count":5}' | answer ;;
  *) fail "unexpected gh call: $*" ;;
esac
"#;

const EXPECTED: &str = "repo-context-review profiles: 11 found (given)

references/projects/public/fresh/profile.md
  repository: https://github.com/example-org/fresh
  researched: 222222222222 on 2026-12-01
  up to date with main; nothing to refresh

references/projects/public/limited/profile.md
  repository: https://github.com/example-org/limited
  researched: 111111111111 on 2026-12-01
  could not check (rate limited); run the check again later

references/projects/public/rewound/profile.md
  repository: https://github.com/example-org/rewound
  researched: 111111111111 on 2026-12-01
  rewound: main is 2 commits behind the researched commit, which is not on it any more
  rule sources changed: cannot be listed for a rewound or rewritten branch; refresh the whole profile
  merged PRs since 2026-12-01: 5
  next: /repo-context-review refresh https://github.com/example-org/rewound

references/projects/public/rewritten/profile.md
  repository: https://github.com/example-org/rewritten
  researched: 111111111111 on 2026-12-01
  rewritten: main has 4 commits since it split from the researched commit, which is not on it any more
  rule sources changed: cannot be listed for a rewound or rewritten branch; refresh the whole profile
  merged PRs since 2026-12-01: 5
  next: /repo-context-review refresh https://github.com/example-org/rewritten

references/projects/public/stale/profile.md
  repository: https://github.com/example-org/stale
  researched: 111111111111 on 2026-12-01
  behind: 3 commits on main
  rule sources changed: AGENTS.md, CLAUDE.md, .github/workflows/ci.yml, .pr_agent.toml, tools/review/SKILL.md, .claude/settings.json, prompts/fix.prompt.md
  merged PRs since 2026-12-01: 5
  next: /repo-context-review refresh https://github.com/example-org/stale

references/projects/secrets/azure/profile.md
  skipped: no GitHub repository in its repository: header

references/projects/secrets/flaky/profile.md
  repository: https://github.com/example-org/flaky
  could not check (HTTP 502); run the check again later

references/projects/secrets/forced/profile.md
  repository: https://github.com/example-org/forced
  researched: 111111111111 on 2026-12-01
  unknown: the researched commit is not on GitHub any more; refresh recommended
  next: /repo-context-review refresh https://github.com/example-org/forced

references/projects/secrets/gone/profile.md
  repository: https://github.com/example-org/gone
  unreadable: GitHub does not find this repository, or gh has no access to it; it cannot be refreshed

references/projects/secrets/offline/profile.md
  repository: https://github.com/example-org/offline
  could not check (network error); run the check again later

references/projects/secrets/unmarked/profile.md
  repository: https://github.com/example-org/unmarked
  researched: unknown, no researched: marker; refresh recommended
  next: /repo-context-review refresh https://github.com/example-org/unmarked
";

fn write(path: &Path, text: &str) {
    std::fs::create_dir_all(path.parent().expect("parent")).expect("mkdir");
    std::fs::write(path, text).expect("write");
}

fn profile(root: &Path, group: &str, name: &str, header: &str) {
    let path = root
        .join("references/projects")
        .join(group)
        .join(name)
        .join("profile.md");
    write(&path, &format!("# {name}\n\n{header}\n\n- **T1** x\n"));
}

fn tree(dir: &Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    for entry in std::fs::read_dir(dir).expect("read_dir").flatten() {
        out.push(entry.path());
        if entry.file_type().is_ok_and(|t| t.is_dir()) {
            out.extend(tree(&entry.path()));
        }
    }
    out.sort();
    out
}

fn has(program: &str) -> bool {
    Command::new("sh")
        .args(["-c", &format!("command -v {program}")])
        .output()
        .is_ok_and(|out| out.status.success())
}

/// A checkout with eleven profiles: stale, fresh, rewound, rewritten, unreadable, unmarked, not on GitHub, and
/// four whose check fails in a different way.
fn checkout(dir: &Path) -> PathBuf {
    let root = dir.join("checkout");
    let marker = |repo: &str, commit: &str| {
        format!(
            "`repository: https://github.com/example-org/{repo}` `researched: {commit} 2026-12-01`"
        )
    };
    profile(&root, "public", "stale", &marker("stale", OLD));
    profile(&root, "public", "fresh", &marker("fresh", TIP));
    profile(&root, "public", "rewound", &marker("rewound", OLD));
    profile(&root, "public", "rewritten", &marker("rewritten", OLD));
    profile(&root, "public", "limited", &marker("limited", OLD));
    profile(&root, "secrets", "gone", &marker("gone", OLD));
    profile(&root, "secrets", "flaky", &marker("flaky", OLD));
    profile(&root, "secrets", "offline", &marker("offline", OLD));
    profile(&root, "secrets", "forced", &marker("forced", OLD));
    profile(
        &root,
        "secrets",
        "unmarked",
        "`repository: https://github.com/example-org/unmarked`",
    );
    // An empty first field must not shift the others.
    profile(
        &root,
        "secrets",
        "azure",
        &format!("`repository: https://dev.azure.com/o/p/_git/r` `researched: {OLD} 2026-12-01`"),
    );
    root
}

#[test]
fn reports_each_profile_and_writes_nothing() {
    if !has("jq") || !has("bash") {
        eprintln!("skipped: the script needs bash and jq");
        return;
    }
    let dir = tempfile::tempdir().expect("tempdir");
    let root = checkout(dir.path());
    let fake = dir.path().join("fake-bin");
    write(&fake.join("gh"), FAKE_GH);
    std::fs::set_permissions(fake.join("gh"), std::fs::Permissions::from_mode(0o755))
        .expect("chmod");
    let log = dir.path().join("gh.log");
    let before = tree(&root);
    let path = format!(
        "{}:{}",
        fake.display(),
        std::env::var("PATH").unwrap_or_default()
    );
    let out = Command::new("bash")
        .arg(SCRIPT)
        .arg(&root)
        .env("PATH", path)
        .env("GH_LOG", &log)
        .env("REPO_CONTEXT_REVIEW", BIN)
        .output()
        .expect("run script");
    let stdout = String::from_utf8_lossy(&out.stdout);
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert_eq!(out.status.code(), Some(0), "{stdout}\n{stderr}");
    assert_eq!(stdout, EXPECTED, "{stderr}");
    assert_eq!(tree(&root), before, "the script must not write");
    // Only read-only calls: graphql queries, compare and search, never a write method.
    let calls = std::fs::read_to_string(&log).expect("log");
    for call in calls.lines() {
        assert!(
            call == "auth status" || call.starts_with("api "),
            "unexpected call: {call}"
        );
        assert!(
            !call.contains("mutation") && !call.contains("POST") && !call.contains("PATCH"),
            "{call}"
        );
    }
    assert!(calls.contains(&format!("compare/{OLD}...{TIP}")), "{calls}");
}

#[test]
fn is_an_executable_bash_script() {
    let text = std::fs::read_to_string(SCRIPT).expect("script");
    assert!(text.starts_with("#!/usr/bin/env bash\n"));
    assert!(text.contains("set -euo pipefail"));
    let mode = std::fs::metadata(SCRIPT)
        .expect("meta")
        .permissions()
        .mode();
    assert_eq!(mode & 0o755, 0o755, "mode {mode:o}");
}
