//! `list-profiles [DIR]`: every profile with its `repository:` and `researched:` header values,
//! from the embedded profiles, the install the binary runs from, or a folder named on the
//! command line. Every profile here is synthetic.

// The tests copy the built binary into a fake install, write fixture files and run them.
#![allow(clippy::disallowed_methods)]

mod common;

use std::path::{Path, PathBuf};
use std::process::Command;

use common::{BIN, Fixture};
use serde_json::{Value, json};

const SHA: &str = "0123456789abcdef0123456789abcdef01234567";

fn shop() -> String {
    format!(
        "# Shop profile\n\n`repository: https://github.com/Example-Org/Shop` `researched: {SHA} 2026-12-01`\n\n\
Researched on 2026-12-01.\n\n- **T1** Never print this rule text.\n  `paths: src/test/**`\n\n\
# 商店設定檔\n\n`repository: https://github.com/example-org/shop` `researched: {SHA} 2026-12-01`\n"
    )
}

const LEGACY: &str = "# Legacy\n\n`repository: example-org/legacy` `researched: abc1234 yesterday`\n\n\
- **L1** x\n  `status: nope`\n";

const UNMARKED: &str = "# Unmarked\n\n`repository: https://dev.azure.com/example-org/example-project/_git/example-repo`\n\n- **A1** x\n";

/// `<tempdir>/<name>` holding `references/projects/{public,secrets}` with three profiles.
fn layout(fx: &Fixture, name: &str) -> PathBuf {
    let root = fx.tempdir().join(name);
    let write = |relative: &str, text: &str| {
        let path = root.join(relative);
        std::fs::create_dir_all(path.parent().expect("parent")).expect("mkdir");
        std::fs::write(path, text).expect("write");
    };
    write("references/projects/public/shop/profile.md", &shop());
    write("references/projects/secrets/legacy/profile.md", LEGACY);
    write("references/projects/secrets/unmarked/profile.md", UNMARKED);
    write(
        "references/projects/secrets/empty/notes.txt",
        "not a profile\n",
    );
    root
}

fn expected(source: &str, unread: usize) -> Value {
    json!({
        "source": source,
        "profiles": [
            {
                "profile": "references/projects/public/shop/profile.md",
                "repositories": ["https://github.com/example-org/shop"],
                "researched": {"commit": SHA, "date": "2026-12-01"},
                "invalid_fields": []
            },
            {
                "profile": "references/projects/secrets/legacy/profile.md",
                "repositories": [],
                "researched": null,
                "invalid_fields": [
                    {"id": "", "key": "repository", "reason": "invalid_value"},
                    {"id": "", "key": "researched", "reason": "invalid_value"}
                ]
            },
            {
                "profile": "references/projects/secrets/unmarked/profile.md",
                "repositories": [
                    "https://dev.azure.com/example-org/example-project/_git/example-repo"
                ],
                "researched": null,
                "invalid_fields": []
            }
        ],
        "unread": unread
    })
}

fn names(dir: &Path) -> Vec<PathBuf> {
    let mut out: Vec<PathBuf> = walkdir(dir);
    out.sort();
    out
}

fn walkdir(dir: &Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    for entry in std::fs::read_dir(dir).expect("read_dir").flatten() {
        let path = entry.path();
        out.push(path.clone());
        if entry.file_type().is_ok_and(|t| t.is_dir()) {
            out.extend(walkdir(&path));
        }
    }
    out
}

#[test]
fn a_binary_outside_an_install_lists_the_embedded_profiles() {
    // Not a Git repository: listing needs none.
    let fx = Fixture::plain("plain");
    let report = fx.call(&["list-profiles"]);
    assert_eq!(report["source"], "embedded");
    assert_eq!(report["unread"], 0);
    let floci = report["profiles"]
        .as_array()
        .expect("profiles")
        .iter()
        .find(|p| p["profile"] == "references/projects/public/floci/profile.md")
        .expect("floci");
    assert_eq!(
        floci["repositories"],
        json!(["https://github.com/floci-io/floci"])
    );
    assert!(floci.get("researched").is_some(), "{floci}");
}

#[test]
fn a_given_folder_lists_its_profiles_and_writes_nothing() {
    let fx = Fixture::plain("plain");
    let root = layout(&fx, "checkout");
    #[cfg(unix)]
    std::os::unix::fs::symlink(
        root.join("references/projects/public/shop"),
        root.join("references/projects/public/linked"),
    )
    .expect("symlink");
    let before = names(&root);
    let given = root.to_str().expect("utf8");
    let out = fx.run(&["list-profiles", given]);
    assert_eq!(
        out.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let stdout = String::from_utf8(out.stdout).expect("utf8");
    assert!(stdout.is_ascii(), "{stdout}");
    let report: Value = serde_json::from_str(&stdout).expect("JSON");
    assert_eq!(report, expected("given", usize::from(cfg!(unix))));
    // Header values only: no rule text, no prose.
    assert!(!stdout.contains("Never print") && !stdout.contains("Researched on"));
    assert_eq!(names(&root), before, "list-profiles must not write");
}

#[test]
fn a_folder_without_a_profiles_layout_fails() {
    let fx = Fixture::plain("plain");
    for missing in [fx.tempdir().join("missing"), fx.tempdir().to_path_buf()] {
        let out = fx.call_fail(&["list-profiles", missing.to_str().expect("utf8")]);
        assert_eq!(out.code, Some(1), "{out:?}");
        assert!(out.stdout.is_empty(), "{out:?}");
        assert!(out.stderr.contains("No profiles folder at"), "{out:?}");
    }
}

#[test]
fn an_installed_binary_lists_the_profiles_beside_it() {
    let fx = Fixture::plain("plain");
    let skill = layout(&fx, "skill");
    std::fs::write(skill.join("SKILL.md"), "synthetic\n").expect("skill");
    std::fs::create_dir_all(skill.join("bin")).expect("bin");
    let name = Path::new(BIN).file_name().expect("binary name");
    std::fs::copy(BIN, skill.join("bin").join(name)).expect("copy binary");
    let mut cmd = Command::new(skill.join("bin").join(name));
    cmd.arg("list-profiles").current_dir(&fx.repo);
    fx.configure(&mut cmd);
    let out = cmd.output().expect("run installed binary");
    assert_eq!(
        out.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let report: Value = serde_json::from_slice(&out.stdout).expect("JSON");
    assert_eq!(report, expected("installed", 0));
}
