//! Manifest scanning: which technologies a manifest names, and on which line.

use std::sync::LazyLock;

use serde_json::Value;

use crate::output::Counter;
use crate::paths;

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
}
