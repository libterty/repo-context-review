//! The user documents describe the Rust binary, not the retired Python helper, and they stay in
//! step with `--help` and with the way the skill finds the binary.

// The help test has to run the built binary, which the crate bans in src/.
#![allow(clippy::disallowed_methods)]

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

const ROOT: &str = env!("CARGO_MANIFEST_DIR");

/// Local-only profiles: ignored by git, absent in CI, so no test may depend on them.
const PRIVATE_PROFILES: &str = "references/projects/secrets";

/// Spelled in pieces so that a grep for the retired names finds only the historical plan.
const RETIRED: [&str; 5] = [
    concat!("repo_context", ".py"),
    concat!("python3 -I", " -B"),
    concat!("python_", "candidates"),
    concat!("python_", "parse_errors"),
    concat!("smoke", ".py"),
];

fn read(relative: &str) -> String {
    std::fs::read_to_string(Path::new(ROOT).join(relative))
        .unwrap_or_else(|err| panic!("{relative}: {err}"))
        .replace("\r\n", "\n")
}

/// Every regular file under `dir` (relative to the package root), sorted.
fn files_under(dir: &Path, out: &mut Vec<PathBuf>) {
    let mut entries: Vec<_> = std::fs::read_dir(dir)
        .unwrap_or_else(|err| panic!("{}: {err}", dir.display()))
        .map(|entry| entry.expect("entry").path())
        .collect();
    entries.sort();
    for path in entries {
        if path == Path::new(ROOT).join(PRIVATE_PROFILES) {
            continue;
        }
        if path.is_dir() {
            files_under(&path, out);
        } else {
            out.push(path);
        }
    }
}

fn user_documents() -> Vec<String> {
    let mut found: Vec<PathBuf> = Vec::new();
    for dir in ["references", ".github/ISSUE_TEMPLATE"] {
        files_under(&Path::new(ROOT).join(dir), &mut found);
    }
    let mut names: Vec<String> = found
        .iter()
        .map(|path| {
            path.strip_prefix(ROOT)
                .expect("under root")
                .to_string_lossy()
                .replace('\\', "/")
        })
        .collect();
    for name in [
        "SKILL.md",
        "README.md",
        "README.zh-TW.md",
        "CONTRIBUTING.md",
        "CONTRIBUTING.zh-TW.md",
        "SECURITY.md",
        "CODE_OF_CONDUCT.md",
    ] {
        names.push(name.to_owned());
    }
    for entry in std::fs::read_dir(Path::new(ROOT).join("docs")).expect("docs") {
        let path = entry.expect("entry").path();
        let name = path
            .file_name()
            .expect("name")
            .to_string_lossy()
            .into_owned();
        // The port plan is the historical record of the Python version.
        if name.ends_with(".md") && name != "rust-port-plan.md" {
            names.push(format!("docs/{name}"));
        }
    }
    names
}

#[test]
fn user_documents_do_not_mention_the_python_helper() {
    let documents = user_documents();
    assert!(
        documents.len() >= 15,
        "document list too short: {documents:?}"
    );
    for file in documents {
        let text = read(&file);
        for needle in RETIRED {
            assert!(!text.contains(needle), "{file} still mentions {needle}");
        }
    }
}

/// The `--flags` in the first column of the option tables, without `--help` and `--version`.
fn readme_flags(file: &str) -> BTreeSet<String> {
    let flags: BTreeSet<String> = read(file)
        .lines()
        .filter(|line| line.starts_with("| `-"))
        .filter_map(|line| line.split('|').nth(1))
        .flat_map(|cell| {
            cell.split('`')
                .skip(1)
                .step_by(2)
                .map(str::to_owned)
                .collect::<Vec<_>>()
        })
        .flat_map(|code| {
            code.split_whitespace()
                .map(str::to_owned)
                .collect::<Vec<_>>()
        })
        .filter(|word| word.starts_with("--"))
        .collect();
    without_meta(flags)
}

fn help_flags() -> BTreeSet<String> {
    let out = std::process::Command::new(env!("CARGO_BIN_EXE_repo-context-review"))
        .arg("--help")
        .output()
        .expect("run --help");
    assert_eq!(out.status.code(), Some(0));
    let text = String::from_utf8(out.stdout).expect("utf8");
    let flags = text
        .lines()
        .filter(|line| line.starts_with(' '))
        .flat_map(|line| line.split(|c: char| c.is_whitespace() || c == ','))
        .filter(|word| word.starts_with("--"))
        .map(str::to_owned)
        .collect();
    without_meta(flags)
}

fn without_meta(mut flags: BTreeSet<String>) -> BTreeSet<String> {
    flags.remove("--help");
    flags.remove("--version");
    flags
}

#[test]
fn readme_option_tables_match_help() {
    let help = help_flags();
    assert!(help.len() >= 8, "help flags: {help:?}");
    for file in ["README.md", "README.zh-TW.md"] {
        assert_eq!(readme_flags(file), help, "{file}");
    }
}

#[test]
fn skill_md_explains_how_to_find_the_binary_in_both_languages() {
    let text = read("SKILL.md");
    let (english, chinese) = text
        .split_once("# 從變更追到受影響的行為")
        .expect("both language sections");
    for (language, half) in [("English", english), ("Chinese", chinese)] {
        for needle in [
            "bin/repo-context-review",
            "bin/repo-context-review.exe",
            "PATH",
            "call_candidates_hop_1",
            "parse_errors",
            "tree-sitter",
            "2.30",
        ] {
            assert!(half.contains(needle), "{language} section lacks {needle}");
        }
    }
}
