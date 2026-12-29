//! The knowledge base guide exists in both languages, covers setup and removal, and is linked
//! from the documentation index and the README.

use std::path::Path;

const ROOT: &str = env!("CARGO_MANIFEST_DIR");

fn read(relative: &str) -> String {
    std::fs::read_to_string(Path::new(ROOT).join(relative))
        .unwrap_or_else(|err| panic!("{relative}: {err}"))
        .replace("\r\n", "\n")
}

/// Needles both guides carry word for word.
const GUIDE_NEEDLES: [&str; 21] = [
    "token=$(jq -r .token_file",
    "rm \"$token\"",
    "~/.config/repo-context-review/kb.json",
    "/etc/repo-context-review/kb.json",
    "chmod 600",
    "\"disabled\": true",
    "\"allowed_endpoints\"",
    "{\"enabled\": false}",
    "git remote set-head <remote> --auto",
    "eval \"home=~$(id -un)\"",
    "git remote get-url --all --push <remote>",
    "etckeeper",
    "env -u XDG_CONFIG_HOME",
    "admin_disabled",
    "find /tmp/ -maxdepth 1 -user \"$(id -un)\" \\( -name 'repo-context-review-kb-out.*' -o -name 'repo-context-review-kb-draft.*' -o -name 'repo-context-review-kb.*' \\) -exec rm -rf {} +",
    "git remote get-url --all <remote>",
    "repo-context-review-kb-draft.*",
    "--kb-request",
    "bin/repo-context-review-kb",
    "`bash <script>`",
    "references/kb.md",
];

#[test]
fn knowledge_base_guide_covers_setup_and_removal_in_both_languages() {
    for (file, own) in [
        (
            "docs/guides/knowledge-base.md",
            [
                "## Turn it off and remove it",
                "is not posted",
                "does not release them",
                "`kb.json` cannot move",
                "no inline comments",
                "not one that paraphrases them",
                "up to 50 changed file paths and names that already exist at that merge base",
            ],
        ),
        (
            "docs/guides/knowledge-base.zh-TW.md",
            [
                "## 關閉與移除",
                "不會發出",
                "不會讓已經暫停的草稿發出",
                "`kb.json` 不能搬",
                "沒有 inline comment",
                "改寫過的抓不到",
                "在那個 merge base 上已經存在的變更檔案路徑和名稱，最多 50 個",
            ],
        ),
    ] {
        let text = read(file);
        for needle in own.into_iter().chain(GUIDE_NEEDLES) {
            assert!(text.contains(needle), "{file} lacks {needle}");
        }
    }
}

/// SECURITY.md names the draft files among what an interrupted review can leave behind.
#[test]
fn security_md_lists_the_draft_files_in_both_languages() {
    let text = read("SECURITY.md");
    let (english, chinese) = text
        .split_once("## 繁體中文")
        .expect("both language halves");
    for (language, half) in [("English", english), ("Chinese", chinese)] {
        assert!(
            half.contains("/tmp/repo-context-review-kb-draft.*"),
            "SECURITY.md {language} half lacks the draft files"
        );
    }
}

/// The guide uses the script's own home lookup and a cleanup that works in zsh and on macOS,
/// and never hardcodes `origin`.
#[test]
fn knowledge_base_guide_avoids_fragile_commands() {
    for file in [
        "docs/guides/knowledge-base.md",
        "docs/guides/knowledge-base.zh-TW.md",
    ] {
        let text = read(file);
        for wrong in [
            "set-head origin",
            "get-url origin",
            "dscl",
            "getent",
            "rm -rf /tmp/",
        ] {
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
