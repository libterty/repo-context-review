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
const GUIDE_NEEDLES: [&str; 26] = [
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
    "find /tmp/ -maxdepth 1 -user \"$(id -un)\" \\( -name 'repo-context-review-kb-out.*' -o -name 'repo-context-review-kb-draft.*' -o -name 'repo-context-review-kb.*' -o -name 'repo-context-review-findings.*' \\) -exec rm -rf {} +",
    "git remote get-url --all <remote>",
    "repo-context-review-kb-draft.*",
    "repo-context-review-findings.*",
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
                "posts nothing to GitHub for the rest of that conversation, even when you ask",
                "Not posted: knowledge base used in this conversation; post the drafts yourself, or review again in a new conversation with the knowledge base off.",
                "`kb.json` cannot move",
                "no inline comments",
                "not one that paraphrases them",
                "A head that is already in the default branch is its own merge base",
                "could not be checked against everything it read",
                "writes nothing to a public profile",
            ],
        ),
        (
            "docs/guides/knowledge-base.zh-TW.md",
            [
                "## 關閉與移除",
                "這段對話接下來都不會在 GitHub 上發任何東西，就算你要求也一樣",
                "未發出：這段對話用過知識庫；請自己發出草稿，或關閉知識庫後在新的對話裡重新審查。",
                "`kb.json` 不能搬",
                "沒有 inline comment",
                "改寫過的抓不到",
                "已經在預設分支上的 head，merge base 就是它自己",
                "沒辦法和讀過的所有內容比對",
                "不會寫公開的設定檔",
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
            "ask to post to publish",
            "要發出請直接說",
            "does not release them",
            "不會讓已經暫停的草稿發出",
            "since they used no item",
            "因為草稿沒有用到任何項目",
            "after posting",
            "發出後",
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

/// The changelog names all three config files of the unknown-state fallback and the no-post rule
/// that replaced the post-later flow.
#[test]
fn changelog_lists_the_three_fallback_files_and_the_no_post_rule() {
    let text = read("CHANGELOG.md");
    let unreleased = text.split("## [1.8.0]").next().expect("unreleased section");
    for needle in [
        "`~/.config/repo-context-review/kb.json`, the same file under the home in the password database, or `/etc/repo-context-review/kb.json` exists",
        "posts nothing to GitHub for the rest of the conversation, even when the user asks",
        "`research … expose`",
        "until the conversation ends",
        "Not posted: knowledge base used in this conversation",
    ] {
        assert!(unreleased.contains(needle), "CHANGELOG lacks {needle}");
    }
    for wrong in [
        "ask to post to publish",
        "may instead print `\"enabled\": false`",
        "a posted body is never edited",
        "non-empty `results`",
    ] {
        assert!(!unreleased.contains(wrong), "CHANGELOG keeps {wrong}");
    }
}

/// Phrases of removed rules: outputs deleted at the end of a run, the head never sent, and drafts
/// held until the user asks.
const REMOVED_GUIDE_RULES: [&str; 12] = [
    "at the end of the run",
    "at the end of each run",
    "only review files kept on disk",
    "never the head itself",
    "這次執行結束時全部刪掉",
    "每次執行結束時刪掉",
    "審查唯一留在磁碟上的檔案",
    "一定不是 head 本身",
    "posts nothing until you ask",
    "要等你要求才發出",
    "drafts held",
    "暫停的草稿",
];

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
            [
                "until the conversation ends",
                "cleanup command",
                "posts nothing to GitHub",
            ],
        ),
        (
            "SECURITY.md Chinese",
            security_zh,
            ["留到這段對話結束", "清理指令", "不在 GitHub 上發任何東西"],
        ),
        (
            "guide English",
            guide_en.as_str(),
            [
                "until the conversation ends",
                "cleanup command",
                "posts nothing to GitHub",
            ],
        ),
        (
            "guide Chinese",
            guide_zh.as_str(),
            ["留到這段對話結束", "清理指令", "在 GitHub 上發任何東西"],
        ),
    ] {
        for needle in needles {
            assert!(text.contains(needle), "{file} lacks {needle}");
        }
        for wrong in REMOVED_GUIDE_RULES {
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

/// The README notices say that a conversation that used the knowledge base posts nothing.
#[test]
fn readme_notices_say_nothing_is_posted() {
    for (file, needle, wrong) in [
        (
            "README.md",
            "the agent posts nothing on the PR for the rest of that conversation",
            "posted only when you ask",
        ),
        (
            "README.zh-TW.md",
            "Agent 在同一段對話裡不會再在 PR 上發任何東西",
            "要等你要求才會發出",
        ),
    ] {
        let text = read(file);
        assert!(text.contains(needle), "{file} lacks {needle}");
        assert!(!text.contains(wrong), "{file} keeps {wrong}");
    }
}

/// Where the head-on-the-default-branch case is stated, and how, in each language.
const HEAD_REVISION_NEEDLES: [(&str, &str); 7] = [
    (
        "SECURITY.md",
        "For `map`, `trace` and staged or worktree reviews, a head that is already in the default branch is its own merge base, so its SHA is sent as the revision.",
    ),
    (
        "SECURITY.md",
        "head 已經在預設分支上時，merge base 就是它自己，所以它的 SHA 會當成 revision 送出。",
    ),
    (
        "docs/reference/json-and-cli.md",
        "Never sent: the SHA of a head that is not yet in the default branch",
    ),
    (
        "CHANGELOG.md",
        "for `map`, `trace` and staged or worktree reviews, a head that is already in it is its own merge base",
    ),
    (
        "docs/reference/json-and-cli.zh-TW.md",
        "不會送出：還不在預設分支上的 head SHA",
    ),
    (
        "docs/guides/knowledge-base.md",
        "A head that is already in the default branch is its own merge base",
    ),
    (
        "docs/guides/knowledge-base.zh-TW.md",
        "已經在預設分支上的 head，merge base 就是它自己",
    ),
];

/// Earlier wording that said the head is never sent.
const HEAD_NEVER_SENT: [&str; 6] = [
    "Never sent: the head commit's SHA",
    "so no head SHA and no name that only the head has is sent",
    "never the head itself",
    "不會送出：head commit SHA",
    "所以不會送出 head SHA",
    "一定不是 head 本身",
];

/// The contract, SECURITY.md and the guide say in both languages that only a head not yet in
/// the default branch stays unsent, and that a head already in it is sent as its own merge base.
#[test]
fn a_head_on_the_default_branch_is_sent_as_its_own_merge_base() {
    for (file, needle) in HEAD_REVISION_NEEDLES {
        let text = read(file);
        assert!(text.contains(needle), "{file} lacks {needle}");
        for wrong in HEAD_NEVER_SENT {
            assert!(!text.contains(wrong), "{file} keeps {wrong}");
        }
    }
}

/// The `find` lines of a document, whole, in order.
fn cleanup_lines(text: &str) -> Vec<&str> {
    text.lines()
        .filter(|line| line.starts_with("find /tmp/ "))
        .collect()
}

/// The cleanup command is the same in the guide and in kb.md, in both languages, keeps the
/// slash after `/tmp`, and removes the findings files with the rest.
#[test]
fn guide_cleanup_command_matches_kb_md() {
    let kb = read("references/kb.md");
    let guide_en = read("docs/guides/knowledge-base.md");
    let guide_zh = read("docs/guides/knowledge-base.zh-TW.md");
    let in_kb = cleanup_lines(&kb);
    assert_eq!(in_kb.len(), 2, "one per language in kb.md");
    assert_eq!(in_kb[0], in_kb[1], "kb.md languages differ");
    for (file, text) in [("English guide", &guide_en), ("Chinese guide", &guide_zh)] {
        assert_eq!(cleanup_lines(text), [in_kb[0]], "{file} differs from kb.md");
    }
    assert!(in_kb[0].contains("-name 'repo-context-review-findings.*'"));
    assert!(in_kb[0].starts_with("find /tmp/ -maxdepth 1 "));
}
