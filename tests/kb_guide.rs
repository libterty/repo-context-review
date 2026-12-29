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
const GUIDE_NEEDLES: [&str; 25] = [
    "token=$(jq -er .token_file \"$home/.config/repo-context-review/kb.json\") || token=",
    "[ -n \"$token\" ] && rm \"$token\"",
    "`needs jq`",
    "`no repo-context-review binary beside this script`",
    "`^[A-Za-z0-9_][A-Za-z0-9._-]*$`",
    "`user@domain`",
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
                "A head that is already in the default branch is its own merge base",
                "any result failed",
                "since they used no item",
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
                "已經在預設分支上的 head，merge base 就是它自己",
                "有任何結果失敗",
                "因為草稿沒有用到任何項目",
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
            "token=$(jq -r ",
            "knowledge base off, reviews and posting",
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

/// The changelog names all three config files of the unknown-state fallback and the retry that
/// releases an unknown run when it is off.
#[test]
fn changelog_lists_the_three_fallback_files_and_the_unknown_retry() {
    let text = read("CHANGELOG.md");
    let unreleased = text.split("## [1.8.0]").next().expect("unreleased section");
    for needle in [
        "`~/.config/repo-context-review/kb.json`, the same file under the home in the password database, or `/etc/repo-context-review/kb.json` exists",
        "each run that first printed `\"enabled\": true`",
        "a run that first printed `\"enabled\": false`, or an unknown run, may instead print `\"enabled\": false`",
        "until the conversation ends",
        "a posted body is never edited",
    ] {
        assert!(unreleased.contains(needle), "CHANGELOG lacks {needle}");
    }
}

/// The guide and SECURITY.md say, in both languages, that saved outputs stay until the
/// conversation ends and that the cleanup command removes them; none says they are deleted at
/// the end of a run or that the head is never sent as the revision.
#[test]
fn guide_and_security_keep_outputs_until_the_conversation_ends() {
    let security = read("SECURITY.md");
    let (security_en, security_zh) = security
        .split_once("## 繁體中文")
        .expect("both language halves");
    let guide_en = read("docs/guides/knowledge-base.md");
    let guide_zh = read("docs/guides/knowledge-base.zh-TW.md");
    for (file, text, needles) in [
        (
            "SECURITY.md English",
            security_en,
            ["until the conversation ends", "cleanup command"],
        ),
        (
            "SECURITY.md Chinese",
            security_zh,
            ["留到這段對話結束", "清理指令"],
        ),
        (
            "guide English",
            guide_en.as_str(),
            ["until the conversation ends", "cleanup command"],
        ),
        (
            "guide Chinese",
            guide_zh.as_str(),
            ["留到這段對話結束", "清理指令"],
        ),
    ] {
        for needle in needles {
            assert!(text.contains(needle), "{file} lacks {needle}");
        }
        for wrong in [
            "at the end of the run",
            "at the end of each run",
            "only review files kept on disk",
            "never the head itself",
            "這次執行結束時全部刪掉",
            "每次執行結束時刪掉",
            "審查唯一留在磁碟上的檔案",
            "一定不是 head 本身",
        ] {
            assert!(!text.contains(wrong), "{file} keeps {wrong}");
        }
    }
}

/// The guide says per command what a request names: map and trace send only names, review sends
/// changed files and names.
#[test]
fn guide_says_what_each_command_sends() {
    for (file, needles) in [
        (
            "docs/guides/knowledge-base.md",
            [
                "`map`: each `--term`",
                "`trace`: the traced name and each `--term`",
                "`review`: changed file paths",
            ],
        ),
        (
            "docs/guides/knowledge-base.zh-TW.md",
            [
                "`map`：每個 `--term`",
                "`trace`：追的名稱和每個 `--term`",
                "`review`：變更檔案的路徑",
            ],
        ),
    ] {
        let text = read(file);
        for needle in needles {
            assert!(text.contains(needle), "{file} lacks {needle}");
        }
    }
}
