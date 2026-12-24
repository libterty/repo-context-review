//! `project_context`: languages, manifests and technology signals read from one snapshot.
//! Signals are leads for review, never claims about deployed software, and carry no raw
//! manifest values.

use std::collections::{HashMap, HashSet};
use std::sync::LazyLock;

use serde::Serialize;
use serde_json::Value;

use crate::blobs::{self, Source};
use crate::output::{Counter, Shown};
use crate::paths::{self, RepoPath};
use crate::rules::{self, Focus};

/// A tracked file: its path and the blob id the snapshot lists for it.
pub type Entry = (RepoPath, String);

/// At most this many manifests are read.
const PROFILE_FILES: usize = 100;

#[derive(Debug, PartialEq, Eq)]
pub struct Hint {
    pub kind: &'static str,
    pub name: &'static str,
    pub evidence: &'static str,
    pub line: Option<usize>,
}

/// Dependency names per technology, matched only inside manifests.
const PACKAGES: [(&str, &str, &[&str]); 21] = [
    ("framework", "Django", &["django"]),
    ("framework", "FastAPI", &["fastapi"]),
    ("framework", "Flask", &["flask"]),
    ("framework", "Express", &["express"]),
    ("framework", "NestJS", &["@nestjs/core"]),
    ("framework", "React", &["react"]),
    ("framework", "Next.js", &["next"]),
    ("framework", "Vue", &["vue"]),
    ("framework", "Angular", &["@angular/core"]),
    (
        "framework",
        "Spring Boot",
        &["spring-boot-starter", "org.springframework.boot"],
    ),
    ("framework", "Gin", &["github.com/gin-gonic/gin"]),
    ("framework", "Rails", &["rails"]),
    ("framework", "Laravel", &["laravel/framework"]),
    ("framework", "Axum", &["axum"]),
    ("framework", "Flutter", &["flutter"]),
    (
        "framework",
        "ASP.NET Core",
        &["microsoft.aspnetcore", "microsoft.net.sdk.web"],
    ),
    (
        "data_store",
        "PostgreSQL",
        &[
            "pg",
            "psycopg",
            "psycopg2",
            "asyncpg",
            "postgresql",
            "github.com/jackc/pgx",
            "github.com/lib/pq",
            "npgsql",
            "tokio-postgres",
        ],
    ),
    (
        "data_store",
        "MySQL",
        &[
            "mysql",
            "mysql2",
            "mysqlclient",
            "pymysql",
            "github.com/go-sql-driver/mysql",
        ],
    ),
    (
        "data_store",
        "Redis",
        &[
            "redis",
            "ioredis",
            "github.com/redis/go-redis",
            "stackexchange.redis",
        ],
    ),
    (
        "data_store",
        "MongoDB",
        &[
            "mongodb",
            "pymongo",
            "mongoose",
            "go.mongodb.org/mongo-driver",
        ],
    ),
    (
        "data_store",
        "SQLite",
        &[
            "sqlite3",
            "better-sqlite3",
            "aiosqlite",
            "rusqlite",
            "microsoft.data.sqlite",
        ],
    ),
];

const SECTIONS: [&str; 4] = [
    "dependencies",
    "devDependencies",
    "optionalDependencies",
    "peerDependencies",
];

/// Words that may follow a hyphen after a name: `spring-boot-starter-web`.
const SUFFIXES: [&str; 5] = ["starter", "binary", "web", "jdbc", "connector"];

type Key = (&'static str, &'static str, &'static str);

/// Every `(key, kind, name)`, longest key first, so `psycopg2` is tried before `psycopg`.
static KEYS: LazyLock<Vec<Key>> = LazyLock::new(|| {
    let mut keys: Vec<Key> = PACKAGES
        .iter()
        .flat_map(|(kind, name, keys)| keys.iter().map(move |key| (*key, *kind, *name)))
        .collect();
    keys.sort_by_key(|(key, _, _)| std::cmp::Reverse(key.len()));
    keys
});

/// ASCII `[A-Za-z0-9_]`: what `\w` means under `re.ASCII`.
fn is_word(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || byte == b'_'
}

/// Bytes that may not directly precede a name: `[\w./@-]`.
fn blocks_before(byte: u8) -> bool {
    is_word(byte) || matches!(byte, b'.' | b'/' | b'@' | b'-')
}

/// The lookahead after a name: the end, a byte outside `[\w.-]`, or `-starter` and friends
/// ending at a word boundary.
fn may_follow(after: &[u8]) -> bool {
    match after.first() {
        None => true,
        Some(b'-') => after.get(1..).is_some_and(|rest| {
            SUFFIXES.iter().any(|word| {
                rest.get(..word.len())
                    .is_some_and(|head| head.eq_ignore_ascii_case(word.as_bytes()))
                    && !rest.get(word.len()).copied().is_some_and(is_word)
            })
        }),
        Some(byte) => !(is_word(*byte) || *byte == b'.'),
    }
}

/// The first key that starts at `at` and passes the lookahead: `(length, kind, name)`.
fn key_at(line: &[u8], at: usize) -> Option<(usize, &'static str, &'static str)> {
    let rest = line.get(at..)?;
    KEYS.iter().find_map(|(key, kind, name)| {
        let head = rest.get(..key.len())?;
        (head.eq_ignore_ascii_case(key.as_bytes()) && may_follow(rest.get(key.len()..)?))
            .then_some((key.len(), *kind, *name))
    })
}

/// Dependency names found by the `PACKAGE_TOKEN` scan of one line: `(kind, name)` pairs.
///
/// Python uses a lookbehind and a lookahead; neither exists in the `regex` crate. Scanning
/// bytes is exact here because every key is ASCII: a match starts on a character boundary and a
/// non-ASCII neighbour is outside both blocked classes.
pub fn package_names(line: &[u8]) -> Vec<(&'static str, &'static str)> {
    let mut found = Vec::new();
    let mut at = 0;
    while at < line.len() {
        let blocked = at
            .checked_sub(1)
            .and_then(|before| line.get(before))
            .is_some_and(|byte| blocks_before(*byte));
        match (!blocked).then(|| key_at(line, at)).flatten() {
            Some((length, kind, name)) => {
                found.push((kind, name));
                at += length;
            }
            None => at += 1,
        }
    }
    found
}

/// Python's `str.isspace`: Unicode white space plus the separators `\x1c`-`\x1f`.
fn is_space(c: char) -> bool {
    c.is_whitespace() || ('\u{1c}'..='\u{1f}').contains(&c)
}

/// Hints from one manifest. `package.json` is parsed and only its four dependency sections are
/// read; anything that is not an object counts as `invalid_json`. Other formats are scanned line
/// by line and report the line number.
pub fn manifest_hints(path: &[u8], source: &str, stats: &mut Counter) -> Vec<Hint> {
    let name = String::from_utf8_lossy(paths::name(path)).to_lowercase();
    if name == "package.json" {
        return package_json_hints(source, stats);
    }
    let mut hints = Vec::new();
    for (index, line) in source.split_terminator('\n').enumerate() {
        let trimmed = line.trim_start_matches(is_space);
        if ["#", "//", "<!--", "-r ", "--"]
            .iter()
            .any(|prefix| trimmed.starts_with(prefix))
        {
            continue;
        }
        let code = line.split('#').next().unwrap_or_default();
        hints.extend(
            package_names(code.as_bytes())
                .into_iter()
                .map(|(kind, name)| Hint {
                    kind,
                    name,
                    evidence: "manifest_text",
                    line: Some(index + 1),
                }),
        );
    }
    hints
}

fn package_json_hints(source: &str, stats: &mut Counter) -> Vec<Hint> {
    // serde_json stops at 128 levels of nesting with an error instead of overflowing the stack.
    let Some(Value::Object(doc)) = serde_json::from_str(source).ok() else {
        stats.add("invalid_json", 1);
        return Vec::new();
    };
    let mut hints = Vec::new();
    for section in SECTIONS {
        let Some(Value::Object(dependencies)) = doc.get(section) else {
            continue;
        };
        for key in dependencies.keys() {
            if let Some((_, kind, name)) = KEYS.iter().find(|(known, _, _)| known == key) {
                hints.push(Hint {
                    kind,
                    name,
                    evidence: section,
                    line: None,
                });
            }
        }
    }
    hints
}

#[derive(Debug, Serialize)]
pub struct Language {
    pub name: &'static str,
    pub files: usize,
    pub example: RepoPath,
}

#[derive(Debug, Serialize)]
pub struct Signal {
    pub kind: &'static str,
    pub name: &'static str,
    pub path: RepoPath,
    pub evidence: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub line: Option<usize>,
}

#[derive(Debug, Serialize)]
pub struct ProjectContext {
    pub languages: Vec<Language>,
    pub manifests: Shown<RepoPath>,
    pub signals: Shown<Signal>,
    pub coverage: Counter,
}

/// Sort key: focus first, then files the change touches, then their directories and parents
/// (deepest first), then the path.
#[derive(PartialEq, Eq, PartialOrd, Ord)]
struct Rank {
    outside_focus: bool,
    unchanged: bool,
    other_directory: bool,
    not_ancestor: bool,
    depth: i64,
    path: Vec<u8>,
}

struct Ranker<'a> {
    focus: &'a Focus,
    changed: HashSet<&'a [u8]>,
    directories: HashSet<Vec<u8>>,
    ancestors: HashSet<Vec<u8>>,
}

impl<'a> Ranker<'a> {
    fn new(focus: &'a Focus, changed: &'a [RepoPath]) -> Self {
        let directories: HashSet<Vec<u8>> = changed
            .iter()
            .map(|path| paths::parent(path.as_bytes()))
            .collect();
        let ancestors = directories
            .iter()
            .flat_map(|folder| std::iter::once(folder.clone()).chain(paths::parents(folder)))
            .collect();
        Ranker {
            focus,
            changed: changed.iter().map(RepoPath::as_bytes).collect(),
            directories,
            ancestors,
        }
    }

    fn rank(&self, path: &RepoPath) -> Rank {
        let bytes = path.as_bytes();
        let directory = paths::parent(bytes);
        let ancestor = self.ancestors.contains(&directory);
        Rank {
            outside_focus: !self.focus.contains(bytes),
            unchanged: !self.changed.contains(bytes),
            other_directory: !self.directories.contains(&directory),
            not_ancestor: !ancestor,
            depth: if ancestor {
                -i64::try_from(paths::parts(&directory).len()).unwrap_or(i64::MAX)
            } else {
                0
            },
            path: bytes.to_vec(),
        }
    }
}

/// One signal per `(kind, name, directory)`; the best-ranked file wins, first seen on a tie.
struct Signals<'a> {
    ranker: &'a Ranker<'a>,
    items: Vec<Signal>,
    index: HashMap<(&'static str, &'static str, Vec<u8>), usize>,
}

impl Signals<'_> {
    fn add(&mut self, hint: &Hint, path: &RepoPath) {
        let key = (hint.kind, hint.name, paths::parent(path.as_bytes()));
        let signal = Signal {
            kind: hint.kind,
            name: hint.name,
            path: path.clone(),
            evidence: hint.evidence,
            line: hint.line,
        };
        match self
            .index
            .get(&key)
            .and_then(|at| Some((*at, self.items.get(*at)?)))
        {
            Some((at, old)) => {
                if self.ranker.rank(path) < self.ranker.rank(&old.path)
                    && let Some(slot) = self.items.get_mut(at)
                {
                    *slot = signal;
                }
            }
            None => {
                self.index.insert(key, self.items.len());
                self.items.push(signal);
            }
        }
    }
}

/// Reads a bounded manifest sample from the same snapshot as the source files. In the working
/// tree, files that are gone or linked are counted in `missing_or_link` and left out entirely.
pub fn project_context(
    source: &Source<'_>,
    allowed: &[&Entry],
    changed: &[RepoPath],
    focus: &Focus,
    limit: usize,
) -> Result<ProjectContext, String> {
    let ranker = Ranker::new(focus, changed);
    let mut stats = Counter::new();
    let mut languages: Vec<Language> = Vec::new();
    let mut signals = Signals {
        ranker: &ranker,
        items: Vec::new(),
        index: HashMap::new(),
    };
    let mut manifests: Vec<&Entry> = Vec::new();
    for entry in allowed {
        let (path, _) = entry;
        let bytes = path.as_bytes();
        let language = rules::language(bytes);
        let infrastructure = rules::platform_hint(bytes);
        let manifest = rules::is_manifest(paths::name(bytes));
        if language.is_none() && infrastructure.is_none() && !manifest {
            continue;
        }
        if let Source::Worktree(root) = source
            && !blobs::is_plain_file(root, path)
        {
            stats.add("missing_or_link", 1);
            continue;
        }
        if let Some(name) = language {
            match languages.iter_mut().find(|row| row.name == name) {
                Some(row) => row.files += 1,
                None => languages.push(Language {
                    name,
                    files: 1,
                    example: path.clone(),
                }),
            }
        }
        if let Some(name) = infrastructure {
            let hint = Hint {
                kind: "infrastructure",
                name,
                evidence: "filename",
                line: None,
            };
            signals.add(&hint, path);
        }
        if manifest {
            manifests.push(entry);
        }
    }
    manifests.sort_by_cached_key(|(path, _)| ranker.rank(path));
    stats.set("manifest_count", manifests.len());
    stats.set(
        "manifest_skips",
        manifests.len().saturating_sub(PROFILE_FILES),
    );
    let sample = manifests
        .iter()
        .take(PROFILE_FILES)
        .map(|(path, id)| (path, id.as_str()));
    blobs::scan(source, sample, &mut stats, |path, text, stats| {
        for hint in manifest_hints(path.as_bytes(), text, stats) {
            signals.add(&hint, path);
        }
    })?;
    let mut candidates = signals.items;
    candidates.sort_by_cached_key(|signal| ranker.rank(&signal.path));
    languages.sort_by_key(|row| std::cmp::Reverse(row.files));
    Ok(ProjectContext {
        languages,
        manifests: Shown::new(
            manifests.iter().map(|(path, _)| path.clone()).collect(),
            limit,
        ),
        signals: Shown::new(candidates, limit),
        coverage: stats,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names(line: &str) -> Vec<&'static str> {
        package_names(line.as_bytes())
            .into_iter()
            .map(|(_, name)| name)
            .collect()
    }

    #[test]
    fn package_tokens_follow_the_python_pattern() {
        // Expected values come from python3.13 running PACKAGE_TOKEN.finditer.
        let table: [(&str, &[&str]); 20] = [
            ("psycopg[binary]==2", &["PostgreSQL"]),
            ("spring-boot-starter-web", &["Spring Boot"]),
            ("mysqlclient-foo", &[]),
            ("mysqlclient-connector", &["MySQL"]),
            ("xpg", &[]),
            ("a.pg", &[]),
            ("@pg", &[]),
            ("PG==1", &["PostgreSQL"]),
            ("Flask==1.0", &["Flask"]),
            ("psycopg2-binary", &["PostgreSQL"]),
            ("django.contrib", &[]),
            ("django-rest", &[]),
            ("react react-dom", &["React"]),
            ("redis,pymongo", &["Redis", "MongoDB"]),
            ("github.com/gin-gonic/gin v1.0.0", &["Gin"]),
            ("x_redis", &[]),
            ("redis_", &[]),
            ("redis\u{e9}", &["Redis"]),
            ("", &[]),
            ("REDIS", &["Redis"]),
        ];
        for (line, want) in table {
            assert_eq!(names(line), want, "{line:?}");
        }
    }

    #[test]
    fn package_tokens_do_not_panic_on_arbitrary_bytes() {
        // A non-ASCII neighbour is not in the blocked class, so the name still matches.
        assert_eq!(package_names(b"\xff\xfepg\xff").len(), 1);
        assert_eq!(names("\u{1f600}pg"), ["PostgreSQL"]);
        assert_eq!(package_names(b"pg\xff").len(), 1);
    }

    fn text_hints(source: &str) -> Vec<(&'static str, usize)> {
        let mut stats = Counter::new();
        manifest_hints(b"api/requirements.txt", source, &mut stats)
            .into_iter()
            .map(|hint| {
                assert_eq!(hint.evidence, "manifest_text");
                (hint.name, hint.line.unwrap_or(0))
            })
            .collect()
    }

    #[test]
    fn text_manifests_report_names_with_one_based_line_numbers() {
        assert_eq!(
            text_hints("# Django\nflask==1\npsycopg[binary]==2\n"),
            [("Flask", 2), ("PostgreSQL", 3)]
        );
    }

    #[test]
    fn comments_and_option_lines_are_skipped_whole() {
        let source =
            "-r base.txt\n--index-url redis\n//flask\n<!--django-->\n  # redis\n flask # django\n";
        assert_eq!(text_hints(source), [("Flask", 6)]);
        // Not skipped: "-r" followed by a tab, and a hash right after the name.
        assert_eq!(
            text_hints("-r\tredis\nredis#x\n"),
            [("Redis", 1), ("Redis", 2)]
        );
    }

    #[test]
    fn only_a_newline_ends_a_line() {
        // Python's splitlines would also break at \x0c, \x1c-\x1e, \x85,  ,   and a lone \r.
        assert_eq!(text_hints("a\u{c}b\nflask\n"), [("Flask", 2)]);
        assert_eq!(text_hints("a\rb\nflask\n"), [("Flask", 2)]);
        assert_eq!(text_hints("a\u{2028}b\u{85}c\nflask"), [("Flask", 2)]);
        assert_eq!(
            text_hints("flask==1\r\nredis\r\n"),
            [("Flask", 1), ("Redis", 2)]
        );
        assert_eq!(text_hints("\n\nflask"), [("Flask", 3)]);
    }

    type JsonHint = (&'static str, &'static str, Option<usize>);

    fn json_hints(source: &str) -> (Vec<JsonHint>, usize) {
        let mut stats = Counter::new();
        let hints = manifest_hints(b"web/package.json", source, &mut stats)
            .into_iter()
            .map(|hint| (hint.name, hint.evidence, hint.line))
            .collect();
        (hints, stats.get("invalid_json"))
    }

    #[test]
    fn package_json_reads_four_sections_in_fixed_order() {
        let source = r#"{"peerDependencies":{"vue":"1"},"devDependencies":{"vue":"2","react":"1"},
            "dependencies":{"pg":"1","unknown":"1","react":"1"},"optionalDependencies":{"redis":"1"}}"#;
        let (hints, invalid) = json_hints(source);
        assert_eq!(invalid, 0);
        assert_eq!(
            hints,
            [
                ("PostgreSQL", "dependencies", None),
                ("React", "dependencies", None),
                ("Vue", "devDependencies", None),
                ("React", "devDependencies", None),
                ("Redis", "optionalDependencies", None),
                ("Vue", "peerDependencies", None),
            ]
        );
    }

    #[test]
    fn package_json_ignores_names_descriptions_scripts_and_odd_sections() {
        let source = r#"{"name":"express","description":"Django Redis","scripts":{"dev":"echo DO_NOT_EMIT redis"},
            "dependencies":["react"],"devDependencies":"vue","peerDependencies":null,"Dependencies":{"react":1}}"#;
        assert_eq!(json_hints(source), (vec![], 0));
        // Key matching is exact, unlike the case-insensitive scan of text manifests.
        assert_eq!(json_hints(r#"{"dependencies":{"React":"1"}}"#), (vec![], 0));
    }

    #[test]
    fn package_json_file_name_is_matched_case_insensitively_by_name_only() {
        let mut stats = Counter::new();
        let hints = manifest_hints(
            b"a/Package.JSON",
            r#"{"dependencies":{"vue":"1"}}"#,
            &mut stats,
        );
        assert_eq!(hints.len(), 1);
        let hints = manifest_hints(b"a/package.json.txt", "vue", &mut stats);
        assert_eq!(hints[0].evidence, "manifest_text");
    }

    #[test]
    fn invalid_json_is_counted_and_never_panics() {
        let deep = format!(
            "{{\"dependencies\":{{\"react\":1}},\"x\":{}{}}}",
            "[".repeat(10_000),
            "]".repeat(10_000)
        );
        let cases = [
            "invalid json",
            "",
            "[1,2]",
            "\"react\"",
            "null",
            "{\"dependencies\":{\"react\":NaN}}",
            "{\"dependencies\":{\"react\":1}",
            &deep,
            &"[".repeat(10_000),
        ];
        for source in cases {
            let (hints, invalid) = json_hints(source);
            assert_eq!((hints.len(), invalid), (0, 1), "{:.40}", source);
        }
    }

    #[test]
    fn duplicate_keys_yield_one_hint() {
        let (hints, _) = json_hints(r#"{"dependencies":{"pg":"1","pg":"2"}}"#);
        assert_eq!(hints.len(), 1);
    }

    fn hint(line: usize) -> Hint {
        Hint {
            kind: "framework",
            name: "Flask",
            evidence: "flask",
            line: Some(line),
        }
    }

    /// `(path, line)` of every signal, in output order.
    fn added(changed: &[&str], adds: &[(&str, usize)]) -> Vec<(String, Option<usize>)> {
        let focus = Focus::default();
        let changed: Vec<RepoPath> = changed
            .iter()
            .map(|path| RepoPath::from_bytes(path.as_bytes()))
            .collect();
        let ranker = Ranker::new(&focus, &changed);
        let mut signals = Signals {
            ranker: &ranker,
            items: Vec::new(),
            index: HashMap::new(),
        };
        for (path, line) in adds {
            signals.add(&hint(*line), &RepoPath::from_bytes(path.as_bytes()));
        }
        signals
            .items
            .iter()
            .map(|signal| (signal.path.display().into_owned(), signal.line))
            .collect()
    }

    #[test]
    fn a_better_ranked_manifest_in_the_same_directory_replaces_the_first() {
        // The changed manifest ranks first, so it wins although it is seen second.
        let kept = added(
            &["svc/requirements.txt"],
            &[("svc/pyproject.toml", 1), ("svc/requirements.txt", 2)],
        );
        assert_eq!(kept, [("svc/requirements.txt".to_owned(), Some(2))]);
        // A worse-ranked manifest seen second does not replace it.
        let kept = added(
            &["svc/requirements.txt"],
            &[("svc/requirements.txt", 1), ("svc/pyproject.toml", 2)],
        );
        assert_eq!(kept, [("svc/requirements.txt".to_owned(), Some(1))]);
    }

    #[test]
    fn the_path_breaks_a_tie_and_the_first_seen_wins_an_exact_tie() {
        // Neither file is changed, so the rank comes down to the path.
        let kept = added(&[], &[("svc/setup.py", 1), ("svc/pyproject.toml", 2)]);
        assert_eq!(kept, [("svc/pyproject.toml".to_owned(), Some(2))]);
        // The same path twice ranks the same: the first one stays.
        let kept = added(&[], &[("svc/pyproject.toml", 1), ("svc/pyproject.toml", 2)]);
        assert_eq!(kept, [("svc/pyproject.toml".to_owned(), Some(1))]);
    }

    #[test]
    fn each_directory_keeps_its_own_signal_in_first_seen_order() {
        let kept = added(
            &[],
            &[
                ("web/pyproject.toml", 1),
                ("api/pyproject.toml", 2),
                ("pyproject.toml", 3),
            ],
        );
        assert_eq!(
            kept,
            [
                ("web/pyproject.toml".to_owned(), Some(1)),
                ("api/pyproject.toml".to_owned(), Some(2)),
                ("pyproject.toml".to_owned(), Some(3)),
            ]
        );
    }
}
