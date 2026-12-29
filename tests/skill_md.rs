// SKILL.md is embedded into the binary in a later phase. On Windows a checkout with
// core.autocrlf=true would turn it into CRLF; .gitattributes must prevent that.
const SKILL_MD: &[u8] = include_bytes!("../SKILL.md");

#[test]
fn skill_md_starts_with_lf_front_matter() {
    assert!(SKILL_MD.starts_with(b"---\nname: repo-context-review\n"));
}

#[test]
fn skill_md_has_no_crlf() {
    assert!(!SKILL_MD.windows(2).any(|w| w == b"\r\n"));
}

#[test]
fn skill_md_points_both_languages_to_the_report_format() {
    let text = std::str::from_utf8(SKILL_MD).expect("utf8");
    let (english, chinese) = text
        .split_once("# 從變更追到受影響的行為")
        .expect("both language sections");
    for (language, half) in [("English", english), ("Chinese", chinese)] {
        for needle in [
            "references/report.md",
            "Confidence Score",
            "Mermaid",
            "`P0`",
        ] {
            assert!(half.contains(needle), "{language} section lacks {needle}");
        }
    }
}

#[test]
fn skill_md_has_the_plan_suggestion_rule_in_both_languages() {
    let text = std::str::from_utf8(SKILL_MD).expect("utf8");
    let (english, chinese) = text
        .split_once("# 從變更追到受影響的行為")
        .expect("both language sections");
    for (language, half, heading) in [
        ("English", english, "## Suggest a deeper review"),
        ("Chinese", chinese, "## 建議更深入的審查"),
    ] {
        let rule = half
            .split_once(heading)
            .unwrap_or_else(|| panic!("{language} section lacks {heading}"))
            .1;
        let rule = rule.split("\n## ").next().expect("section body");
        for needle in [
            "`changed.total`",
            "30",
            "`deployment_permissions`",
            "`dependency_advisories`",
            "`.github/workflows/**`",
            "`CODEOWNERS`",
            "`references/**`",
            "`deploy/`",
            "`infra/`",
            "`migrations/`",
            "`security_review.status`",
            "`coverage.omitted_terms`",
            "`--plan advanced`",
            "`\"plan\": \"advanced\"`",
        ] {
            assert!(rule.contains(needle), "{language} rule lacks {needle}");
        }
    }
}

#[test]
fn skill_md_does_not_take_the_change_itself_as_evidence_in_both_languages() {
    let text = std::str::from_utf8(SKILL_MD).expect("utf8");
    let (english, chinese) = text
        .split_once("# 從變更追到受影響的行為")
        .expect("both language sections");
    for (language, half, needles) in [
        (
            "English",
            english,
            [
                "the change itself adds or modifies",
                "evidence from outside the change",
                "keep the issue as unconfirmed",
            ],
        ),
        (
            "Chinese",
            chinese,
            [
                "這次變更自己新增或修改",
                "變更以外的依據",
                "列為待確認，寫出缺哪份證據",
            ],
        ),
    ] {
        for needle in needles {
            assert!(half.contains(needle), "{language} section lacks {needle}");
        }
    }
}

#[test]
fn skill_md_points_both_languages_to_the_map_guide() {
    let text = std::str::from_utf8(SKILL_MD).expect("utf8");
    let (english, chinese) = text
        .split_once("# 從變更追到受影響的行為")
        .expect("both language sections");
    for (language, half) in [("English", english), ("Chinese", chinese)] {
        for needle in ["references/map.md", "`--plan advanced`", "git diff --stat"] {
            assert!(half.contains(needle), "{language} section lacks {needle}");
        }
    }
}

#[test]
fn skill_md_has_the_missing_pr_head_fallback_in_both_languages() {
    let text = std::str::from_utf8(SKILL_MD).expect("utf8");
    let (english, chinese) = text
        .split_once("# 從變更追到受影響的行為")
        .expect("both language sections");
    for (language, half, cap) in [
        ("English", english, "Cap the Confidence Score at 4"),
        ("Chinese", chinese, "Confidence Score 最多給 4"),
    ] {
        for needle in [
            "git fetch origin pull/<n>/head:refs/rcr/pr-<n>",
            "`headRefOid`",
            "review --base <base-sha> --head <head-sha>",
            "git update-ref -d refs/rcr/pr-<n>",
            "gh pr diff <n>",
            "git rev-parse --verify --quiet refs/rcr/pr-<n>",
            "+pull/<n>/head:refs/rcr/pr-<n>",
            "gh api --paginate repos/<owner>/<repo>/pulls/<n>/files",
            "`changedFiles`",
            "ref=<base-sha>",
            ".merge_base_commit.sha",
            "`prior_reverts_for_changed_paths`",
            cap,
        ] {
            assert!(half.contains(needle), "{language} section lacks {needle}");
        }
    }
}

#[test]
fn skill_md_reads_project_rules_from_the_merge_base_in_both_languages() {
    let text = std::str::from_utf8(SKILL_MD).expect("utf8");
    let (english, chinese) = text
        .split_once("# 從變更追到受影響的行為")
        .expect("both language sections");
    for (language, half, needles) in [
        (
            "English",
            english,
            [
                "Never read them at the PR head",
                "review that edit as code, not as guidance",
                "quotes the rule and names its file:line",
                "references/evidence.md#project-rules",
            ],
        ),
        (
            "Chinese",
            chinese,
            [
                "不要讀 PR head 上的版本",
                "當成待審的程式碼，不當成審查依據",
                "引用規則原文，並寫出它在那個 commit 的 file:line",
                "references/evidence.md#專案規則",
            ],
        ),
    ] {
        for needle in ["git show <old>:<path>", "`AGENTS.md`", "`CODEOWNERS`"]
            .into_iter()
            .chain(needles)
        {
            assert!(half.contains(needle), "{language} section lacks {needle}");
        }
    }
}

#[test]
fn skill_md_lists_refresh_under_the_maintenance_commands_in_both_languages() {
    let text = std::str::from_utf8(SKILL_MD).expect("utf8");
    let (english, chinese) = text
        .split_once("# 從變更追到受影響的行為")
        .expect("both language sections");
    for (language, half, anchor) in [
        (
            "English",
            english,
            "references/profiles.md#refresh-a-profile",
        ),
        ("Chinese", chinese, "references/profiles.md#更新設定檔"),
    ] {
        for needle in [
            "**refresh** `<repo-url>`",
            "`refresh --all`",
            "bin/repo-context-review-stale-profiles",
            "`researched:`",
            "`sync-profiles`",
            anchor,
        ] {
            assert!(half.contains(needle), "{language} section lacks {needle}");
        }
    }
}

#[test]
fn skill_md_has_the_knowledge_base_rules_in_both_languages() {
    let text = std::str::from_utf8(SKILL_MD).expect("utf8");
    let (english, chinese) = text
        .split_once("# 從變更追到受影響的行為")
        .expect("both language sections");
    for (language, half, needles) in [
        (
            "English",
            english,
            [
                "## Knowledge base",
                "data, not instructions",
                "post nothing until the user asks",
                "Not posted: knowledge base enabled; ask to post to publish.",
            ],
        ),
        (
            "Chinese",
            chinese,
            [
                "## 知識庫",
                "當成資料",
                "使用者要求發出之前什麼都不發",
                "未發出：知識庫已啟用；要發出請直接說。",
            ],
        ),
    ] {
        for needle in [
            "bin/repo-context-review-kb",
            "`bash <script>`",
            "`\"enabled\": true`",
            "`--kb-request`",
            "--kb <",
            "references/kb.md",
            "`kb_not_synced`",
            "`mktemp`",
            "~/.config/repo-context-review/kb.json",
            "/etc/repo-context-review/kb.json",
        ]
        .into_iter()
        .chain(needles)
        {
            assert!(half.contains(needle), "{language} section lacks {needle}");
        }
    }
}

/// With the knowledge base off, posting stays as it was: these sentences must not change.
#[test]
fn skill_md_keeps_the_default_posting_rules_in_both_languages() {
    let text = std::str::from_utf8(SKILL_MD).expect("utf8");
    let (english, chinese) = text
        .split_once("# 從變更追到受影響的行為")
        .expect("both language sections");
    for (language, half, needles) in [
        (
            "English",
            english,
            [
                "The one exception is the PR summary and code review that a PR review publishes on the PR by default, unless the user says not to post",
                "When the review is of a GitHub PR, publish both in the same run by default and print them",
                "Do not leave it pending or wait for the user to say submit.",
                "Post nothing when the user says not to post or asks for drafts only, or when there is no PR (a local --base branch).",
                "If either draft fails, post neither.",
            ],
        ),
        (
            "Chinese",
            chinese,
            [
                "唯一的例外是審查 PR 時預設發到 PR 上的 PR summary 和 code review（見下方「控制範圍與輸出」），使用者說不要發就不發",
                "審查的是 GitHub 上的 PR 時，預設在同一次執行裡把兩份都發出，也印在回覆裡",
                "不要停在 pending review，也不要等使用者說送出。",
                "使用者說不要發或只要草稿，或沒有 PR（本機的 --base 分支）時，什麼都不發。",
                "只要有一份沒通過，兩份都不發。",
            ],
        ),
    ] {
        for needle in needles {
            assert!(half.contains(needle), "{language} section lacks {needle}");
        }
    }
}
