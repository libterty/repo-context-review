//! Path rules ported from scripts/repo_context.py: which files are skipped, documents, entry
//! points, tests, manifests, lockfiles, languages and CI/infrastructure platforms.
//!
//! Rules match the lossy text of a path (invalid UTF-8 becomes U+FFFD, which `.` matches, as
//! the surrogate escapes do in Python). Python's `$` also matches before a final newline, so a
//! file named `a.pem\n` is skipped like `a.pem`; the rules that use `$` drop one trailing `\n`
//! first to keep that. `MANIFEST` and `LOCK` are `fullmatch` there and see the name unchanged.

use std::borrow::Cow;
use std::sync::LazyLock;

use regex::Regex;

use crate::paths;

#[allow(clippy::expect_used)] // Every pattern is a literal below; the tests compile and exercise each.
fn rx(pattern: &str) -> Regex {
    Regex::new(pattern).expect("literal pattern")
}

// `\b` and `\w` are replaced by `[^\p{L}\p{N}_]` and `[\p{L}\p{N}_]`: Rust's `\w` also counts
// marks and connector punctuation, Python's does not.
static SKIP: LazyLock<Regex> = LazyLock::new(|| {
    rx(
        r"(?i)(^|/)(node_modules|\.venv|vendor|dist|build|coverage|__pycache__|\.terraform|target|\.next|\.agents/skills|\.claude/skills)(/|$)|(^|/)(\.env[^/]*|credentials[^/]*|secrets?([./_-].*)?)$|\.(pem|p12|pfx|key|tfstate|lock|map|png|jpg|zip|pdf|woff2?|tar|gz|exe|so|bin|jar)$|\.min\.js$",
    )
});
static DOC: LazyLock<Regex> = LazyLock::new(|| {
    rx(
        r"(?i)(^|/)(docs?|adr|rfcs?|decisions?|runbooks?|incidents?|postmortems?)/|(?:^|/)(README|AGENTS|CLAUDE|CONTEXT|ARCHITECTURE|CONTRIBUTING|CHANGELOG)(?:[^\p{L}\p{N}_]|$)",
    )
});
static ENTRY: LazyLock<Regex> = LazyLock::new(|| {
    rx(
        r"(?i)(^|/)(main|server|app|api|index|routes?|worker|consumer|manage|Dockerfile|Makefile|pyproject|package|go\.mod|deps\.edn|Cargo|compose|docker-compose|pom|settings|build\.gradle|\.github/workflows)([./]|$)",
    )
});
static TEST: LazyLock<Regex> =
    LazyLock::new(|| rx(r"(?i)(^|[/_.-])(test[s_]?|spec|__tests__)([/_.-]|$)|Test\."));
static MANIFEST: LazyLock<Regex> = LazyLock::new(|| {
    rx(
        r"(?i)\A(?:package\.json|pyproject\.toml|requirements(?:[-.][\p{L}\p{N}_-]+)?\.txt|Pipfile|go\.mod|deps\.edn|Cargo\.toml|pom\.xml|build\.gradle(?:\.kts)?|Gemfile|composer\.json|pubspec\.yaml|mix\.exs|Package\.swift|[^/]+\.(?:csproj|fsproj))\z",
    )
});
static LOCK: LazyLock<Regex> = LazyLock::new(|| {
    rx(
        r"(?i)\A(?:.*\.lock|package-lock\.json|npm-shrinkwrap\.json|pnpm-lock\.yaml|packages\.lock\.json|go\.sum|\.terraform\.lock\.hcl)\z",
    )
});
static CONTAINER: LazyLock<Regex> =
    LazyLock::new(|| rx(r"\A(?:dockerfile|containerfile)(?:\..+)?\z"));
static COMPOSE: LazyLock<Regex> =
    LazyLock::new(|| rx(r"\A(?:docker-)?compose(?:\.[\p{L}\p{N}_-]+)?\.ya?ml\z"));

static LETTER_OR_NUMBER: LazyLock<Regex> = LazyLock::new(|| rx(r"\A[\p{L}\p{N}]\z"));

/// Python's `str.isalnum()` for one character: a letter or a number (General Category L or N).
/// `char::is_alphanumeric` also counts combining vowel signs and circled letters, which Python
/// does not, so the category is asked for directly, the same way the patterns above spell it.
pub fn is_alnum(c: char) -> bool {
    if c.is_ascii() {
        return c.is_ascii_alphanumeric();
    }
    LETTER_OR_NUMBER.is_match(c.encode_utf8(&mut [0; 4]))
}

/// Python's `\w` for one character: `[\p{L}\p{N}_]`.
pub fn is_word(c: char) -> bool {
    c == '_' || is_alnum(c)
}

/// Signals are candidates for review, never claims about deployed software.
const LANGUAGES: [(&str, &str); 26] = [
    (".py", "Python"),
    (".js", "JavaScript"),
    (".jsx", "JavaScript"),
    (".mjs", "JavaScript"),
    (".ts", "TypeScript"),
    (".tsx", "TypeScript"),
    (".go", "Go"),
    (".rs", "Rust"),
    (".java", "Java"),
    (".kt", "Kotlin"),
    (".cs", "C#"),
    (".fs", "F#"),
    (".rb", "Ruby"),
    (".php", "PHP"),
    (".swift", "Swift"),
    (".dart", "Dart"),
    (".scala", "Scala"),
    (".c", "C"),
    (".cc", "C++"),
    (".cpp", "C++"),
    (".sql", "SQL"),
    (".sh", "Shell"),
    (".ex", "Elixir"),
    (".lua", "Lua"),
    (".clj", "Clojure"),
    (".vue", "Vue SFC"),
];

fn lossy(path: &[u8]) -> Cow<'_, str> {
    String::from_utf8_lossy(path)
}

/// The text a `$`-anchored rule sees: Python's `$` also matches before one final newline.
fn anchored(text: &str) -> &str {
    text.strip_suffix('\n').unwrap_or(text)
}

fn matches(rule: &Regex, path: &[u8]) -> bool {
    rule.is_match(anchored(&lossy(path)))
}

pub fn is_skipped(path: &[u8]) -> bool {
    matches(&SKIP, path)
}

pub fn is_doc(path: &[u8]) -> bool {
    matches(&DOC, path)
}

pub fn is_entry(path: &[u8]) -> bool {
    matches(&ENTRY, path)
}

pub fn is_test(path: &[u8]) -> bool {
    matches(&TEST, path)
}

/// `name` is a file name, not a path.
pub fn is_manifest(name: &[u8]) -> bool {
    MANIFEST.is_match(&lossy(name))
}

/// `name` is a file name, not a path.
pub fn is_lock(name: &[u8]) -> bool {
    LOCK.is_match(&lossy(name))
}

pub fn language(path: &[u8]) -> Option<&'static str> {
    let suffix = lossy(paths::suffix(path)).to_lowercase();
    LANGUAGES
        .iter()
        .find(|(known, _)| *known == suffix)
        .map(|(_, name)| *name)
}

/// CI, container and infrastructure tooling named by the file name alone.
pub fn platform_hint(path: &[u8]) -> Option<&'static str> {
    let name = lossy(paths::name(path)).to_lowercase();
    if path.starts_with(b".github/workflows/")
        && (name.ends_with(".yml") || name.ends_with(".yaml"))
    {
        return Some("GitHub Actions");
    }
    let exact = match name.as_str() {
        ".gitlab-ci.yml" => Some("GitLab CI"),
        "jenkinsfile" => Some("Jenkins"),
        "azure-pipelines.yml" => Some("Azure Pipelines"),
        "chart.yaml" => Some("Helm"),
        "kustomization.yaml" | "kustomization.yml" => Some("Kustomize"),
        "pulumi.yaml" | "pulumi.yml" => Some("Pulumi"),
        "cdk.json" => Some("AWS CDK"),
        _ => None,
    };
    if exact.is_some() {
        return exact;
    }
    if name.ends_with(".tf") || name.ends_with(".tf.json") || name.ends_with(".tfvars") {
        return Some("Terraform");
    }
    if CONTAINER.is_match(&name) || name.ends_with(".dockerfile") {
        return Some("Container build");
    }
    COMPOSE.is_match(&name).then_some("Docker Compose")
}

/// `--focus`: the directory (or file) listed first. Leading and trailing `/` and one `./` prefix go.
#[derive(Clone, Debug, Default)]
pub struct Focus(Vec<u8>);

impl Focus {
    pub fn parse(text: &str) -> Focus {
        let trimmed = text.trim_matches('/');
        Focus(
            trimmed
                .strip_prefix("./")
                .unwrap_or(trimmed)
                .as_bytes()
                .to_vec(),
        )
    }

    /// Whether `path` is the focus or lies below it. An empty focus matches nothing.
    pub fn contains(&self, path: &[u8]) -> bool {
        !self.0.is_empty()
            && (path == self.0.as_slice()
                || path
                    .strip_prefix(self.0.as_slice())
                    .is_some_and(|rest| rest.starts_with(b"/")))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // Expected values come from python3.13: str.isalnum() and re.match(r'\w', c).
    #[test]
    fn word_characters_are_letters_numbers_and_underscore_by_category() {
        for c in [
            'a', 'Z', '5', '_', 'é', '訂', '\u{663}', '\u{2160}', '\u{b2}',
        ] {
            assert!(is_word(c), "{c:?}");
        }
        for c in [
            ' ', '.', '$', '-', '\u{301}', '\u{e31}', '\u{93e}', '\u{24b6}', '\u{200d}', '\u{203f}',
        ] {
            assert!(!is_word(c), "{c:?}");
        }
        assert!(is_alnum('9') && is_alnum('é') && !is_alnum('_') && !is_alnum('\u{e31}'));
    }

    // Expected values come from python3.13 running scripts/repo_context.py's own regexes.
    fn table(rule: fn(&[u8]) -> bool, yes: &[&str], no: &[&str]) {
        for path in yes {
            assert!(rule(path.as_bytes()), "should match {path:?}");
        }
        for path in no {
            assert!(!rule(path.as_bytes()), "should not match {path:?}");
        }
    }

    #[test]
    fn skip_covers_secrets_vendored_and_generated_files() {
        table(
            is_skipped,
            &[
                "secrets.yaml",
                "secret",
                "src/secrets/x",
                ".env.prod",
                "a/.ENV",
                "credentials.json",
                "node_modules/x.js",
                "a/vendor/b.py",
                "build/x",
                ".claude/skills/x.md",
                "a.min.js",
                "k.PEM",
                "x.lock",
                "img.png",
                "a.pem\n",
                ".env\n",
            ],
            &[
                "src/app.py",
                "secretary.py",
                "builder/x.py",
                "docs/a.md",
                "a.js",
            ],
        );
    }

    #[test]
    fn doc_covers_directories_and_named_files() {
        table(
            is_doc,
            &[
                "docs/x",
                "a/adr/1.md",
                "README.md",
                "a/readme",
                "CHANGELOG",
                "README\u{301}",
            ],
            &["READMEs", "src/main.py", "docsx/a", "README_x.md"],
        );
    }

    #[test]
    fn entry_matches_well_known_names() {
        table(
            is_entry,
            &[
                "main.py",
                "a/Dockerfile",
                "Makefile",
                ".github/workflows/ci.yml",
                "x/main\n",
            ],
            &["domain.py", "maintenance.py", "src/util.py"],
        );
    }

    #[test]
    fn test_rule_keeps_the_latest_py_quirk() {
        // G11: "latest.py" contains "test." so it counts as a test file. Parity, not a goal.
        table(
            is_test,
            &[
                "latest.py",
                "test_a.py",
                "a/tests/b",
                "contest.py",
                "FooTest.java",
                "test\n",
            ],
            &["src/app.py", "a/attestation.md"],
        );
    }

    #[test]
    fn manifests_and_lockfiles_are_matched_by_whole_name() {
        for name in [
            "build.gradle.kts",
            "package.json",
            "Cargo.toml",
            "requirements-dev.txt",
            "requirements.dev.txt",
            "x.csproj",
            "PIPFILE",
        ] {
            assert!(is_manifest(name.as_bytes()), "{name}");
        }
        for name in [
            "a/b.csproj",
            "Cargo.toml\n",
            "package.json.bak",
            "requirements.in",
        ] {
            assert!(!is_manifest(name.as_bytes()), "{name}");
        }
        for name in [
            ".terraform.lock.hcl",
            "yarn.lock",
            "go.sum",
            "a.lock",
            "package-lock.json",
        ] {
            assert!(is_lock(name.as_bytes()), "{name}");
        }
        for name in ["x.lockx", "go.sum\n", "lock"] {
            assert!(!is_lock(name.as_bytes()), "{name}");
        }
    }

    #[test]
    fn languages_come_from_the_lowercased_suffix() {
        assert_eq!(language(b"a/b.PY"), Some("Python"));
        assert_eq!(language(b"x.tsx"), Some("TypeScript"));
        assert_eq!(language(b"x.vue"), Some("Vue SFC"));
        assert_eq!(language(b"x.cc"), Some("C++"));
        assert_eq!(language(b"py"), None);
        assert_eq!(language(b".py"), None);
        assert_eq!(language(b"a.custom"), None);
    }

    #[test]
    fn platform_hint_covers_every_branch() {
        let table: [(&str, Option<&str>); 24] = [
            (".github/workflows/a.yml", Some("GitHub Actions")),
            (".github/workflows/a.YAML", Some("GitHub Actions")),
            (".github/workflows/a.txt", None),
            ("x/.gitlab-ci.yml", Some("GitLab CI")),
            ("Jenkinsfile", Some("Jenkins")),
            ("azure-pipelines.yml", Some("Azure Pipelines")),
            ("a.tf", Some("Terraform")),
            ("a.tf.json", Some("Terraform")),
            ("a.tfvars", Some("Terraform")),
            ("Chart.yaml", Some("Helm")),
            ("kustomization.yml", Some("Kustomize")),
            ("Dockerfile", Some("Container build")),
            ("Dockerfile.dev", Some("Container build")),
            ("a.dockerfile", Some("Container build")),
            ("Containerfile", Some("Container build")),
            ("docker-compose.yml", Some("Docker Compose")),
            ("compose.prod.yaml", Some("Docker Compose")),
            ("docker-compose.override.yml", Some("Docker Compose")),
            ("pulumi.yml", Some("Pulumi")),
            ("Pulumi.yaml", Some("Pulumi")),
            ("cdk.json", Some("AWS CDK")),
            ("x.py", None),
            ("dockerfile.", None),
            ("a/.github/workflows/a.yml", None),
        ];
        for (path, want) in table {
            assert_eq!(platform_hint(path.as_bytes()), want, "{path}");
        }
    }

    #[test]
    fn rules_accept_invalid_utf8_without_panicking() {
        let path = b"\xff/secrets/\xfe.py";
        assert!(is_skipped(path));
        assert!(!is_doc(b"\xff/\xfe"));
        assert_eq!(language(b"\xff.py"), Some("Python"));
    }

    #[test]
    fn focus_matches_itself_and_children_only() {
        let focus = Focus::parse("./worker/");
        assert!(focus.contains(b"worker"));
        assert!(focus.contains(b"worker/job.go"));
        assert!(!focus.contains(b"workers/job.go"));
        assert!(!focus.contains(b"a/worker/x"));
        assert!(!Focus::parse("").contains(b"a"));
        assert!(!Focus::parse("//").contains(b"a"));
        assert!(Focus::parse("//a//").contains(b"a/b"));
    }
}
