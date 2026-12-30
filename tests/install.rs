//! `install user` and `install project`: embedded docs, the copied binary, and every refusal.
//! A `test-kb-config` build refuses `install user` (tested in `kb_test_config.rs`), so these
//! run only in the default build.
#![cfg(not(feature = "test-kb-config"))]
// Tests spawn the binary and write fixture files, which the crate bans in src/.
#![allow(clippy::disallowed_methods)]

mod common;

use std::path::{Path, PathBuf};
use std::process::Output;

use common::{BIN, Fixture};

const SKILL_DIR: &str = "skills/repo-context-review";
/// Local-only profiles: ignored by git and never embedded in the public binary.
const PRIVATE_PROFILES: &str = "references/projects/secrets";
const DOCS: [&str; 10] = [
    "SKILL.md",
    "references/evidence.md",
    "references/security.md",
    "references/writing.md",
    "references/tickets.md",
    "references/report.md",
    "references/map.md",
    "references/profiles.md",
    "references/kb.md",
    "references/projects/public/floci/profile.md",
];

fn package_file(relative: &str) -> Vec<u8> {
    std::fs::read(Path::new(env!("CARGO_MANIFEST_DIR")).join(relative)).expect("package file")
}

fn targets(base: &Path) -> [PathBuf; 2] {
    // Join segment by segment: a "/" inside one join stays "/" on Windows, unlike the binary's output.
    [".agents", ".claude"].map(|dir| {
        SKILL_DIR
            .split('/')
            .fold(base.join(dir), |path, part| path.join(part))
    })
}

fn assert_docs(dest: &Path) {
    for relative in DOCS {
        assert_eq!(
            std::fs::read(dest.join(relative)).expect(relative),
            package_file(relative),
            "{} differs",
            dest.join(relative).display()
        );
    }
}

/// Runs `binary` (not necessarily the built one) in `cwd` with the fixture's environment.
fn run_binary(fx: &Fixture, binary: &Path, cwd: &Path, args: &[&str]) -> Output {
    let mut cmd = std::process::Command::new(binary);
    cmd.args(args).current_dir(cwd);
    fx.configure(&mut cmd);
    cmd.output().expect("spawn binary")
}

fn stderr(out: &Output) -> String {
    String::from_utf8_lossy(&out.stderr).into_owned()
}

/// Every path under `dir` (not following symlinks) with its kind, sorted.
fn tree(dir: &Path) -> Vec<String> {
    fn walk(dir: &Path, out: &mut Vec<String>) {
        let mut entries: Vec<_> = std::fs::read_dir(dir)
            .expect("read_dir")
            .map(|e| e.expect("entry"))
            .collect();
        entries.sort_by_key(|e| e.file_name());
        for entry in entries {
            let kind = entry.file_type().expect("type");
            out.push(format!("{} {}", entry.path().display(), kind.is_dir()));
            if kind.is_dir() {
                walk(&entry.path(), out);
            }
        }
    }
    let mut out = Vec::new();
    walk(dir, &mut out);
    out
}

fn assert_refused(fx: &Fixture, out: &Output, before: &[String]) {
    assert_eq!(out.status.code(), Some(1), "stderr: {}", stderr(out));
    assert!(
        out.stdout.is_empty(),
        "nothing may be reported as installed"
    );
    assert_eq!(tree(fx.home()), before, "install must not write anything");
}

#[test]
fn install_user_writes_docs_and_binary_to_both_targets() {
    let fx = Fixture::event();
    let out = fx.run(&["install", "user"]);
    assert_eq!(out.status.code(), Some(0), "stderr: {}", stderr(&out));
    let expected = targets(fx.home());
    let stdout = String::from_utf8(out.stdout).expect("utf8");
    let lines: Vec<&str> = stdout.lines().collect();
    assert_eq!(
        lines,
        expected
            .iter()
            .map(|p| p.to_str().expect("utf8 path"))
            .collect::<Vec<_>>()
    );
    let binary = std::fs::read(BIN).expect("built binary");
    for dest in &expected {
        assert_docs(dest);
        let installed = dest.join(format!(
            "bin/repo-context-review{}",
            std::env::consts::EXE_SUFFIX
        ));
        assert_eq!(std::fs::read(&installed).expect("bin"), binary);
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = std::fs::metadata(&installed)
                .expect("meta")
                .permissions()
                .mode();
            assert_eq!(mode & 0o755, 0o755, "mode {mode:o}");
        }
    }
}

/// `install user` ships the upgrade, stale-profiles and transport scripts beside the binary on macOS and
/// Linux. Windows has no bash by default, so it gets no script.
#[test]
fn install_user_writes_the_scripts_outside_windows() {
    let fx = Fixture::event();
    assert_eq!(fx.run(&["install", "user"]).status.code(), Some(0));
    let scripts = [
        "repo-context-review-upgrade",
        "repo-context-review-stale-profiles",
        "repo-context-review-kb",
    ];
    for (dest, name) in targets(fx.home())
        .into_iter()
        .flat_map(|dest| scripts.map(|name| (dest.clone(), name)))
    {
        let script = dest.join("bin").join(name);
        if cfg!(windows) {
            assert!(!script.exists(), "{}", script.display());
            continue;
        }
        assert_eq!(
            std::fs::read(&script).expect("script"),
            package_file(&format!("scripts/{name}"))
        );
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = std::fs::metadata(&script)
                .expect("meta")
                .permissions()
                .mode();
            assert_eq!(mode & 0o755, 0o755, "mode {mode:o}");
        }
    }
}

#[test]
fn install_project_writes_at_toplevel_without_bin() {
    let fx = Fixture::event();
    let sub = fx.mkdir("nested");
    let out = fx.run_in(&sub, &["install", "project"]);
    assert_eq!(out.status.code(), Some(0), "stderr: {}", stderr(&out));
    for dest in targets(&fx.repo) {
        assert_docs(&dest);
        assert!(!dest.join("bin").exists(), "project install has no bin/");
    }
    assert!(!sub.join(".agents").exists());
    assert_eq!(tree(fx.home()), Vec::<String>::new(), "HOME untouched");
}

#[test]
fn install_project_outside_a_repository_fails_and_writes_nothing() {
    let fx = Fixture::plain("plain");
    let out = fx.run(&["install", "project"]);
    assert_eq!(out.status.code(), Some(1), "stderr: {}", stderr(&out));
    assert!(tree(&fx.repo).is_empty());
    assert!(tree(fx.home()).is_empty());
}

#[test]
fn installed_binary_runs() {
    let fx = Fixture::event();
    assert_eq!(fx.run(&["install", "user"]).status.code(), Some(0));
    let installed = targets(fx.home())[1].join(format!(
        "bin/repo-context-review{}",
        std::env::consts::EXE_SUFFIX
    ));
    let version = run_binary(&fx, &installed, &fx.repo, &["--version"]);
    assert_eq!(version.status.code(), Some(0));
    assert_eq!(
        String::from_utf8_lossy(&version.stdout).trim_end(),
        format!("repo-context-review {}", env!("CARGO_PKG_VERSION"))
    );
    let map = run_binary(&fx, &installed, &fx.repo, &["map"]);
    assert_eq!(map.status.code(), Some(0), "stderr: {}", stderr(&map));
    let json: serde_json::Value = serde_json::from_slice(&map.stdout).expect("json");
    assert!(json.get("project_context").is_some());
    // Python smoke check "local adapter": the installed copy finds the event outside the changed files.
    let trace = run_binary(&fx, &installed, &fx.repo, &["trace", "order.created"]);
    assert_eq!(trace.status.code(), Some(0), "stderr: {}", stderr(&trace));
    let json: serde_json::Value = serde_json::from_slice(&trace.stdout).expect("json");
    assert_eq!(json["other_file_hits"]["total"], 2);
}

#[test]
fn install_from_a_copied_binary_uses_that_binary() {
    let fx = Fixture::event();
    let outside = fx.tempdir().join("elsewhere");
    std::fs::create_dir(&outside).expect("dir");
    let copy = outside.join(format!("copy{}", std::env::consts::EXE_SUFFIX));
    std::fs::copy(BIN, &copy).expect("copy");
    let out = run_binary(&fx, &copy, &fx.repo, &["install", "user"]);
    assert_eq!(out.status.code(), Some(0), "stderr: {}", stderr(&out));
    for dest in targets(fx.home()) {
        assert_docs(&dest);
        let installed = dest.join(format!(
            "bin/repo-context-review{}",
            std::env::consts::EXE_SUFFIX
        ));
        assert_eq!(
            std::fs::read(installed).expect("bin"),
            std::fs::read(&copy).expect("copy")
        );
    }
}

#[test]
fn installed_skill_is_bilingual_and_describes_review_output() {
    let fx = Fixture::event();
    assert_eq!(fx.run(&["install", "project"]).status.code(), Some(0));
    let text = std::fs::read_to_string(targets(&fx.repo)[0].join("SKILL.md")).expect("skill");
    assert!(text.contains("# Trace a change to its observable effects"));
    assert!(text.contains("# 從變更追到受影響的行為"));
    assert!(text.contains("security_review") && text.contains("project_context"));
}

#[test]
fn installed_skill_explains_the_binary_lookup_in_both_languages() {
    let fx = Fixture::event();
    assert_eq!(fx.run(&["install", "project"]).status.code(), Some(0));
    let text = std::fs::read_to_string(targets(&fx.repo)[0].join("SKILL.md")).expect("skill");
    let (english, chinese) = text
        .split_once("# 從變更追到受影響的行為")
        .expect("both sections");
    for half in [english, chinese] {
        assert!(half.contains("bin/repo-context-review") && half.contains("PATH"));
    }
}

#[test]
fn embedded_skill_front_matter_is_lf() {
    let fx = Fixture::event();
    assert_eq!(fx.run(&["install", "project"]).status.code(), Some(0));
    let bytes = std::fs::read(targets(&fx.repo)[0].join("SKILL.md")).expect("skill");
    assert!(bytes.starts_with(b"---\nname: repo-context-review\n"));
}

#[test]
fn every_reference_document_is_embedded() {
    fn walk(dir: &Path, root: &Path, out: &mut Vec<String>) {
        for entry in std::fs::read_dir(dir).expect("read_dir") {
            let path = entry.expect("entry").path();
            if path == root.join(PRIVATE_PROFILES) {
                continue;
            }
            if path.is_dir() {
                walk(&path, root, out);
            } else if path.extension().is_some_and(|e| e == "md") {
                let rel = path.strip_prefix(root).expect("prefix");
                out.push(rel.to_str().expect("utf8").replace('\\', "/"));
            }
        }
    }
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let mut found = vec!["SKILL.md".to_owned()];
    walk(&root.join("references"), root, &mut found);
    found.sort();
    let mut embedded: Vec<String> = DOCS.iter().map(|s| (*s).to_owned()).collect();
    embedded.sort();
    assert_eq!(
        found, embedded,
        "update DOCS in tests and the list in src/install.rs"
    );
    // And the binary really installs each of them.
    let fx = Fixture::event();
    assert_eq!(fx.run(&["install", "project"]).status.code(), Some(0));
    for name in &found {
        assert!(
            targets(&fx.repo)[0].join(name).is_file(),
            "{name} not installed"
        );
    }
}

/// Private profiles stay on the maintainer's machine: git ignores them and the binary never embeds them.
#[test]
fn private_profiles_are_ignored_and_never_embedded() {
    let source = String::from_utf8(package_file("src/install.rs")).expect("utf8");
    assert!(
        !source.contains(PRIVATE_PROFILES),
        "src/install.rs must not embed {PRIVATE_PROFILES}"
    );
    assert!(
        DOCS.iter().all(|doc| !doc.starts_with(PRIVATE_PROFILES)),
        "DOCS must not list {PRIVATE_PROFILES}"
    );
    let gitignore = String::from_utf8(package_file(".gitignore")).expect("utf8");
    assert!(
        gitignore
            .lines()
            .any(|line| line == format!("{PRIVATE_PROFILES}/")),
        ".gitignore must ignore {PRIVATE_PROFILES}/"
    );
}

#[test]
fn existing_claude_target_blocks_both_targets() {
    let fx = Fixture::event();
    let existing = targets(fx.home())[1].clone();
    std::fs::create_dir_all(&existing).expect("existing");
    let before = tree(fx.home());
    let out = fx.run(&["install", "user"]);
    assert_refused(&fx, &out, &before);
    assert!(
        stderr(&out).contains("Nothing installed"),
        "{}",
        stderr(&out)
    );
    assert!(!fx.home().join(".agents").exists());
}

#[test]
fn existing_regular_file_target_is_refused() {
    let fx = Fixture::event();
    let target = targets(fx.home())[0].clone();
    std::fs::create_dir_all(target.parent().expect("parent")).expect("dirs");
    std::fs::write(&target, "mine").expect("file");
    let before = tree(fx.home());
    let out = fx.run(&["install", "user"]);
    assert_refused(&fx, &out, &before);
    assert_eq!(std::fs::read(&target).expect("kept"), b"mine");
}

#[cfg(unix)]
mod symlinks {
    use super::*;
    use std::os::unix::fs::symlink;

    fn elsewhere(fx: &Fixture) -> PathBuf {
        let dir = fx.tempdir().join("elsewhere");
        std::fs::create_dir_all(&dir).expect("elsewhere");
        dir
    }

    #[test]
    fn agents_symlink_is_refused() {
        let fx = Fixture::event();
        let dir = elsewhere(&fx);
        symlink(&dir, fx.home().join(".agents")).expect("symlink");
        let before = tree(fx.home());
        let out = fx.run(&["install", "user"]);
        assert_refused(&fx, &out, &before);
        assert!(tree(&dir).is_empty(), "symlink target must stay empty");
    }

    #[test]
    fn skills_symlink_is_refused() {
        let fx = Fixture::event();
        let dir = elsewhere(&fx);
        std::fs::create_dir(fx.home().join(".claude")).expect("dir");
        symlink(&dir, fx.home().join(".claude/skills")).expect("symlink");
        let before = tree(fx.home());
        let out = fx.run(&["install", "user"]);
        assert_refused(&fx, &out, &before);
        assert!(tree(&dir).is_empty());
        assert!(
            !fx.home().join(".agents").exists(),
            "first target must not be written"
        );
    }

    #[test]
    fn dangling_target_symlink_is_refused() {
        let fx = Fixture::event();
        let target = targets(fx.home())[0].clone();
        std::fs::create_dir_all(target.parent().expect("parent")).expect("dirs");
        symlink(fx.tempdir().join("missing"), &target).expect("symlink");
        let before = tree(fx.home());
        let out = fx.run(&["install", "user"]);
        assert_refused(&fx, &out, &before);
        assert!(!fx.tempdir().join("missing").exists());
    }

    #[test]
    fn home_symlink_is_followed() {
        let fx = Fixture::event();
        let real = elsewhere(&fx);
        let link = fx.tempdir().join("home-link");
        symlink(&real, &link).expect("symlink");
        let mut cmd = std::process::Command::new(BIN);
        cmd.args(["install", "user"]).current_dir(&fx.repo);
        fx.configure(&mut cmd)
            .env("HOME", &link)
            .env("USERPROFILE", &link);
        let out = cmd.output().expect("spawn");
        assert_eq!(out.status.code(), Some(0), "stderr: {}", stderr(&out));
        for dest in targets(&real) {
            assert_docs(&dest);
        }
    }
}

#[test]
fn agents_regular_file_fails_cleanly() {
    let fx = Fixture::event();
    std::fs::write(fx.home().join(".agents"), "not a directory").expect("file");
    let before = tree(fx.home());
    let out = fx.run(&["install", "user"]);
    assert_refused(&fx, &out, &before);
    let message = stderr(&out);
    assert!(!message.contains("panicked"), "{message}");
    assert!(message.contains(".agents"), "{message}");
}

#[test]
fn second_project_install_fails_and_keeps_files() {
    let fx = Fixture::event();
    assert_eq!(fx.run(&["install", "project"]).status.code(), Some(0));
    let skill = targets(&fx.repo)[0].join("SKILL.md");
    std::fs::write(&skill, "edited").expect("edit");
    let before = tree(&fx.repo);
    let out = fx.run(&["install", "project"]);
    assert_eq!(out.status.code(), Some(1));
    assert!(out.stdout.is_empty());
    assert!(stderr(&out).contains("Nothing installed"));
    assert_eq!(std::fs::read(&skill).expect("kept"), b"edited");
    assert_eq!(tree(&fx.repo), before);
}
