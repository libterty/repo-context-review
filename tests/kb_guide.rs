//! The knowledge base guide exists in both languages, covers setup and removal, and is linked
//! from the documentation index and the README.

use std::path::Path;

const ROOT: &str = env!("CARGO_MANIFEST_DIR");

fn read(relative: &str) -> String {
    std::fs::read_to_string(Path::new(ROOT).join(relative))
        .unwrap_or_else(|err| panic!("{relative}: {err}"))
        .replace("\r\n", "\n")
}

#[test]
fn knowledge_base_guide_covers_setup_and_removal_in_both_languages() {
    for (file, heading) in [
        (
            "docs/guides/knowledge-base.md",
            "## Turn it off and remove it",
        ),
        ("docs/guides/knowledge-base.zh-TW.md", "## 關閉與移除"),
    ] {
        let text = read(file);
        for needle in [
            heading,
            "~/.config/repo-context-review/kb.json",
            "/etc/repo-context-review/kb.json",
            "chmod 600",
            "\"disabled\": true",
            "\"allowed_endpoints\"",
            "{\"enabled\": false}",
            "git remote set-head <remote> --auto",
            "NFSHomeDirectory",
            "getent passwd",
            "env -u XDG_CONFIG_HOME",
            "admin_disabled",
            "/tmp/repo-context-review-kb.*",
            "--kb-request",
            "bin/repo-context-review-kb",
            "`bash <script>`",
            "references/kb.md",
        ] {
            assert!(text.contains(needle), "{file} lacks {needle}");
        }
        for wrong in ["set-head origin", "get-url origin"] {
            assert!(!text.contains(wrong), "{file} hardcodes {wrong}");
        }
    }
}

#[test]
fn knowledge_base_guide_is_linked_from_the_index_and_the_readme() {
    for (file, link) in [
        ("docs/README.md", "guides/knowledge-base.md"),
        ("docs/README.zh-TW.md", "guides/knowledge-base.zh-TW.md"),
        ("README.md", "docs/guides/knowledge-base.md"),
        ("README.zh-TW.md", "docs/guides/knowledge-base.zh-TW.md"),
    ] {
        assert!(read(file).contains(link), "{file} does not link {link}");
    }
}
