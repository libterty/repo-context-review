//! The optional Claude Code `PreToolUse` hook lives only in the README, as a bash block. These
//! tests run that block: a body that starts with `### PR summary` or `### Code review` needs a
//! passing `check-draft` of the same file in the same command, and every other body goes through
//! (#170). The Chinese README must carry the same script byte for byte.

// The hook runs under bash, and its body files are fixtures, which the crate bans in src/.
#![allow(clippy::disallowed_methods)]

use std::path::Path;

const ROOT: &str = env!("CARGO_MANIFEST_DIR");
const START: &str = "```bash\n#!/usr/bin/env bash\n# Claude Code PreToolUse hook";

/// The hook script in a README: the bash block that starts with the hook's shebang and comment.
fn hook_script(readme: &str) -> String {
    let text = std::fs::read_to_string(Path::new(ROOT).join(readme))
        .unwrap_or_else(|err| panic!("{readme}: {err}"))
        .replace("\r\n", "\n");
    let start = text
        .find(START)
        .unwrap_or_else(|| panic!("{readme}: no hook block"))
        + "```bash\n".len();
    let len = text[start..]
        .find("```\n")
        .unwrap_or_else(|| panic!("{readme}: hook block not closed"));
    text[start..start + len].to_owned()
}

#[test]
fn both_readmes_ship_the_same_hook() {
    assert_eq!(hook_script("README.md"), hook_script("README.zh-TW.md"));
}

#[cfg(unix)]
mod run {
    use std::io::Write;
    use std::path::Path;
    use std::process::{Command, Stdio};

    use super::hook_script;

    const SUMMARY: &str = "### PR summary\n\nAdds a hook.\n";
    const REVIEW: &str = "\n\n### Code review\n\n`🔴 High (0)`\n";
    const REPLY: &str = "Fixed in abc1234, thanks.\n";
    const REVIEW_JSON: &str = "{\"event\": \"COMMENT\", \"body\": \"\\n### Code review\\n\"}\n";
    const EVENT_JSON: &str = "{\"event\": \"APPROVE\"}\n";
    /// A GraphQL comment line that looks like a heading: a query is not a body.
    const QUERY: &str = "### PR summary\nquery { viewer { login } }\n";

    /// Commands as Claude Code sends them, with the exit code the hook must give (2 = blocked).
    const CASES: &[(i32, &str)] = &[
        // The six rows of the table in #170, decided by each body's content.
        (0, "gh pr comment 166 --body-file reply.md"),
        (2, "gh issue comment 166 --body-file summary.md"),
        (0, "gh api repos/o/r/issues/168/comments -F body=@note.md"),
        (2, "gh pr review 166 --comment --body-file review.md"),
        (
            0,
            "gh api repos/o/r/pulls/166/comments -f body=x -f path=a -F line=1",
        ),
        (
            0,
            "gh api repos/o/r/pulls/166/comments/123/replies -f body=ok",
        ),
        // A summary sent with gh issue comment needs the check, in the same command.
        (
            0,
            "repo-context-review check-draft --kind summary --head abc summary.md && gh issue comment 166 --body-file summary.md",
        ),
        (
            2,
            "repo-context-review check-draft --kind summary --head abc reply.md && gh issue comment 166 --body-file summary.md",
        ),
        (
            2,
            "repo-context-review check-draft --kind summary --head abc summary.md; gh issue comment 166 --body-file summary.md",
        ),
        (
            0,
            "repo-context-review check-draft --kind review --head abc review.md && gh api -X PUT repos/o/r/pulls/1/reviews/2 -F body=@review.md",
        ),
        (2, "gh pr comment 1 -F summary.md"),
        (2, "gh api repos/o/r/pulls/1/reviews --input review.md"),
        (
            2,
            "gh api graphql -F body=@review.md -f query='mutation($body:String!){addPullRequestReview(input:{body:$body}){clientMutationId}}'",
        ),
        (0, "gh pr comment 1 --body-file \"reply.md\""),
        // A body file written by the same command is judged by the heredoc in the command.
        (
            2,
            "cat > new.md <<'EOF'\n### PR summary\nEOF\ngh pr comment 1 --body-file new.md",
        ),
        // Inline bodies with either heading cannot be checked.
        (
            2,
            "gh pr comment 1 --body \"### Code review\n\n`🔴 High (0)`\"",
        ),
        (2, "gh pr comment 1 -b '### PR summary'"),
        (
            2,
            "gh api repos/o/r/issues/1/comments -f body='### PR summary'",
        ),
        (
            2,
            "gh pr comment 1 --body \"$(cat <<'EOF'\n\n### PR summary\nEOF\n)\"",
        ),
        (
            2,
            "gh pr comment 1 --body-file - <<'EOF'\n### Code review\nEOF",
        ),
        (
            2,
            "gh api graphql -f query='mutation{addComment(input:{subjectId:\"x\", body:\"### PR summary\"}){clientMutationId}}'",
        ),
        (
            0,
            "gh pr comment 1 --body \"Thanks, see the ### Code review above\"",
        ),
        // Editing a posted summary needs the check too.
        (
            2,
            "gh api -X PATCH repos/o/r/issues/comments/123 -F body=@summary.md",
        ),
        (
            0,
            "repo-context-review check-draft --kind summary --head abc summary.md && gh api -X PATCH repos/o/r/issues/comments/123 -F body=@summary.md",
        ),
        // A JSON request's body cannot be checked, with or without check-draft.
        (2, "gh api repos/o/r/pulls/1/reviews --input payload.json"),
        (
            2,
            "repo-context-review check-draft --kind review --head abc payload.json && gh api repos/o/r/pulls/1/reviews --input payload.json",
        ),
        (
            0,
            "gh api repos/o/r/pulls/1/reviews/2/events --input event.json",
        ),
        // The check must come before the post, joined by && all the way.
        (
            2,
            "gh issue comment 1 --body-file summary.md && repo-context-review check-draft --kind summary --head abc summary.md && cat summary.md",
        ),
        (
            2,
            "repo-context-review check-draft --kind summary --head abc summary.md && echo ok; gh issue comment 1 --body-file summary.md",
        ),
        // Quoted file names with spaces.
        (
            2,
            "gh pr review 1 --comment --body-file \"review draft.md\"",
        ),
        (
            0,
            "repo-context-review check-draft --kind review --head abc 'review draft.md' && gh pr review 1 --comment --body-file 'review draft.md'",
        ),
        (
            2,
            "repo-context-review check-draft --kind review --head abc review.md && gh pr review 1 --comment --body-file \"review draft.md\"",
        ),
        // Only a field named body is a body; a GraphQL query is not.
        (0, "gh api graphql -F query=@q.graphql -F owner=o"),
        (
            0,
            "gh api graphql -f query='### PR summary\nquery { viewer { login } }'",
        ),
        (0, "gh pr comment 1 --body-file - <<'EOF'\nthanks\nEOF"),
        // No body at all.
        (
            0,
            "gh api repos/o/r/pulls/1/reviews/2/events -f event=COMMENT",
        ),
        (0, "gh pr review 1 --approve"),
        (0, "gh pr view 1"),
        (0, "cat summary.md"),
        // A body file the hook cannot read is blocked unless the same chain checked it.
        (2, "f=summary.md; gh pr comment 1 --body-file \"$f\""),
        (2, "gh pr comment 1 --body-file ~/rcr-hook-test-missing.md"),
        (
            2,
            "printf 'ok' > fresh.md && gh pr comment 1 --body-file fresh.md",
        ),
        (2, "gh api repos/o/r/pulls/1/reviews --input missing.json"),
        (
            0,
            "repo-context-review check-draft --kind summary --head abc fresh.md && gh pr comment 1 --body-file fresh.md",
        ),
        // `--base SHA` before the file does not change which file is checked.
        (
            0,
            "repo-context-review check-draft --kind summary --head abc --base abc summary.md && gh pr comment 1 --body-file summary.md",
        ),
        // `--kb FILE` before the draft: the draft is still the last word, so it counts. After
        // the draft, the knowledge base file is the last word and the draft is not checked.
        (
            0,
            "repo-context-review check-draft --kind summary --head abc --kb /tmp/kb.json summary.md && gh pr comment 1 --body-file summary.md",
        ),
        (
            2,
            "repo-context-review check-draft --kind summary --head abc summary.md --kb kb.json && gh pr comment 1 --body-file summary.md",
        ),
        // A relative path is read from where `cd` left the command.
        (2, "cd sub && gh issue comment 1 --body-file reply.md"),
        (0, "cd sub && gh issue comment 1 --body-file ../reply.md"),
        (
            0,
            "cd sub && repo-context-review check-draft --kind summary --head abc reply.md && gh issue comment 1 --body-file reply.md",
        ),
        (
            2,
            "repo-context-review check-draft --kind summary --head abc reply.md && cd sub && gh issue comment 1 --body-file reply.md",
        ),
        (2, "(cd sub; gh issue comment 1 --body-file other.md)"),
        // A new line after && or a backslash continues the same chain.
        (
            0,
            "repo-context-review check-draft --kind summary --head abc summary.md && \\\n  gh issue comment 1 --body-file summary.md",
        ),
        (
            0,
            "repo-context-review check-draft --kind summary --head abc summary.md &&\n  gh issue comment 1 --body-file summary.md",
        ),
        (
            2,
            "repo-context-review check-draft --kind summary --head abc summary.md\ngh issue comment 1 --body-file summary.md",
        ),
        // A body read with $(cat FILE) or $(< FILE) is that file.
        (2, "gh pr comment 1 --body \"$(cat summary.md)\""),
        (2, "gh pr comment 1 --body \"$(< summary.md)\""),
        (
            2,
            "gh api repos/o/r/issues/1/comments -f body=\"$(cat 'review draft.md')\"",
        ),
        (0, "gh pr comment 1 --body \"$(cat reply.md)\""),
        (
            0,
            "repo-context-review check-draft --kind summary --head abc summary.md && gh pr comment 1 --body \"$(cat ./summary.md)\"",
        ),
        // Two spellings of the same path are the same file.
        (
            0,
            "repo-context-review check-draft --kind summary --head abc summary.md && gh issue comment 1 --body-file ./summary.md",
        ),
        (
            0,
            "repo-context-review check-draft --kind summary --head abc ./sub/../summary.md && gh issue comment 1 --body-file summary.md",
        ),
        // The forms the JSON message suggests for a review with inline comments.
        (
            0,
            "repo-context-review check-draft --kind review --head abc review.md && gh api repos/o/r/pulls/1/reviews -F body=@review.md -f event=COMMENT -f 'comments[][path]=src/a.rs' -F 'comments[][line]=3' -f 'comments[][body]=Fix this'",
        ),
        (
            0,
            "repo-context-review check-draft --kind review --head abc review.md && jq -n --rawfile body review.md '{body: $body, event: \"COMMENT\"}' | gh api repos/o/r/pulls/1/reviews --input -",
        ),
        // Only the gh command's own words are read: a grep or awk next to it is not a body.
        (0, "gh pr diff 1 | grep -F missing"),
        (0, "gh pr view 1 --json body | awk -F ' ' '{print $1}'"),
        (0, "gh api repos/o/r/pulls/1 | grep -F -e x"),
        (2, "echo hi | gh issue comment 1 --body-file summary.md"),
        (2, "GH_TOKEN=x gh issue comment 1 --body-file summary.md"),
        (2, "gh pr review 1 --comment -F review.md"),
        // Only check-draft's own file counts, and only when nothing masks its exit status.
        (
            2,
            "repo-context-review check-draft --kind summary --head abc summary.md | cat summary.md && gh issue comment 1 --body-file summary.md",
        ),
        (
            2,
            "true || repo-context-review check-draft --kind summary --head abc summary.md && gh issue comment 1 --body-file summary.md",
        ),
        (
            2,
            "echo repo-context-review check-draft --kind summary --head abc summary.md && gh issue comment 1 --body-file summary.md",
        ),
        // A ; inside quotes does not end the chain.
        (
            0,
            "repo-context-review check-draft --kind review --head abc 'a;b.md' && gh pr review 1 --comment --body-file 'a;b.md'",
        ),
        // A cd with an option cannot be followed, so a relative path after it is not read.
        (2, "cd -P sub && gh issue comment 1 --body-file reply.md"),
        // Neither can a cd whose folder has a substitution in it: `true` prints nothing, but
        // the hook does not run it.
        (2, "cd sub`true` && gh issue comment 1 --body-file other.md"),
        // Quotes and && in a heredoc's text are not shell, so they cannot hide the gh after it.
        (
            2,
            "cat > n.md <<'EOF'\nit's a 'draft' && more\nEOF\ngh issue comment 1 --body-file summary.md --title 'x'",
        ),
        (
            0,
            "cat > n.md <<'EOF'\nit's a 'draft' && more\nEOF\nrepo-context-review check-draft --kind summary --head abc summary.md && gh issue comment 1 --body-file summary.md",
        ),
        // $(cat FILE ) and $(cat -- FILE) are that file too.
        (2, "gh pr comment 1 --body \"$(cat summary.md )\""),
        (2, "gh pr comment 1 --body \"$(cat -- summary.md)\""),
        (2, "gh pr comment 1 --body \"$(< summary.md )\""),
        (
            0,
            "repo-context-review check-draft --kind summary --head abc summary.md && gh pr comment 1 --body \"$(cat -- summary.md )\"",
        ),
        // A gh that is not the first word of its part, such as one inside $( ) or after timeout,
        // if or xargs, is read with the whole part.
        (
            2,
            "id=$(gh api repos/o/r/issues/1/comments -F body=@summary.md --jq .id)",
        ),
        (
            2,
            "id=`gh api repos/o/r/issues/1/comments -F body=@summary.md --jq .id`",
        ),
        (2, "timeout 60 gh pr comment 1 --body-file summary.md"),
        (
            2,
            "if gh pr comment 1 --body-file summary.md; then echo ok; fi",
        ),
        (2, "printf summary.md | xargs gh pr comment 1 --body-file"),
        (
            0,
            "id=$(gh api repos/o/r/issues/1/comments -F body=@reply.md --jq .id)",
        ),
        (
            0,
            "repo-context-review check-draft --kind summary --head abc summary.md && id=$(gh api repos/o/r/issues/1/comments -F body=@summary.md --jq .id)",
        ),
        // A redirection such as 2>&1 does not cut the gh command in two.
        (2, "gh pr comment 1 2>&1 --body-file summary.md"),
        (
            0,
            "repo-context-review check-draft --kind summary --head abc summary.md && gh issue comment 1 --body-file summary.md 2>&1",
        ),
        // Only << outside quotes starts a heredoc, its delimiter is the whole word, and a heredoc
        // that never closes hides nothing.
        (
            2,
            "gh pr comment 1 --body \"use <<EOF here\nok\" && gh issue comment 1 --body-file summary.md",
        ),
        (
            2,
            "cat > n.md <<'END-DRAFT'\nx\nEND-DRAFT\ngh issue comment 1 --body-file summary.md",
        ),
        (
            2,
            "cat > n.md <<EOF\nx\ngh issue comment 1 --body-file summary.md",
        ),
        (
            0,
            "cat > n.md <<-'END-DRAFT'\n\tit's && gh pr comment 1 -F x\n\tEND-DRAFT\nrepo-context-review check-draft --kind summary --head abc summary.md && gh issue comment 1 --body-file summary.md",
        ),
        (
            0,
            "gh pr comment 1 --body \"$(cat <<'EOF'\nRun gh pr comment 1 -F x; it's fine\nEOF\n)\"",
        ),
        // A quoted delimiter may hold a space.
        (
            0,
            "cat > n.md <<'END DRAFT'\nRun gh pr comment 1 -F x; it's fine\nEND DRAFT",
        ),
        (
            2,
            "cat > n.md <<\"END DRAFT\"\nx\nEND DRAFT\ngh issue comment 1 --body-file summary.md",
        ),
        // Words inside quotes are text, except in $( ), backticks and what bash -c or eval runs.
        (
            0,
            "git commit -m \"docs: run gh pr comment 1 --body-file FILE\"",
        ),
        (
            0,
            "grep -n \"gh pr comment 1 --body-file summary.md\" README.md",
        ),
        (2, "bash -c \"gh pr comment 1 --body-file summary.md\""),
        (2, "bash -c 'gh pr comment 1 --body-file summary.md'"),
        (2, "eval \"gh pr comment 1 --body-file summary.md\""),
        (2, "echo \"id: $(gh pr comment 1 --body-file summary.md)\""),
        // The ) or backtick that closes $( ) or `` ` `` is not part of the file name before it.
        (0, "echo \"id: $(gh pr comment 1 --body-file reply.md)\""),
        (0, "echo \"id: `gh pr comment 1 --body-file reply.md`\""),
        (
            0,
            "repo-context-review check-draft --kind summary --head abc --base abc summary.md && echo \"id: $(gh pr comment 1 --body-file summary.md)\"",
        ),
        // A substitution that starts inside the word adds to the file name, so it cannot be read.
        (2, "gh pr comment 1 --body-file reply.md`printf .summary`"),
        (2, "gh pr comment 1 --body-file reply.md` printf .summary`"),
        (
            2,
            "gh pr comment 1 --body-file reply.md`true;printf .summary`",
        ),
        (2, "gh pr comment 1 --body-file reply$(printf .md)"),
        // A post after & runs whether or not the check passed; one before || still needs it.
        (
            2,
            "repo-context-review check-draft --kind summary --head abc summary.md && gh issue comment 1 --body-file summary.md & gh issue comment 1 --body-file summary.md",
        ),
        (
            0,
            "repo-context-review check-draft --kind summary --head abc summary.md && gh issue comment 1 --body-file summary.md || echo failed",
        ),
        (
            2,
            "repo-context-review check-draft --kind summary --head abc summary.md && echo ok || gh issue comment 1 --body-file summary.md",
        ),
        // $(cat < FILE) is that file too.
        (2, "gh pr comment 1 --body \"$(cat < summary.md)\""),
        (2, "gh pr comment 1 --body \"$(cat <summary.md)\""),
        (
            0,
            "repo-context-review check-draft --kind summary --head abc summary.md && gh pr comment 1 --body \"$(cat < summary.md)\"",
        ),
    ];

    fn has_jq() -> bool {
        Command::new("bash")
            .args(["-c", "command -v jq"])
            .stdout(Stdio::null())
            .status()
            .is_ok_and(|status| status.success())
    }

    fn run_hook(script: &Path, dir: &Path, command: &str) -> (Option<i32>, String) {
        let input = serde_json::json!({
            "tool_input": {"command": command},
            "cwd": dir.to_str().expect("utf-8 temp dir"),
        });
        let mut child = Command::new("bash")
            .arg(script)
            .current_dir(dir)
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::piped())
            .spawn()
            .expect("spawn bash");
        child
            .stdin
            .take()
            .expect("stdin")
            .write_all(input.to_string().as_bytes())
            .expect("write stdin");
        let out = child.wait_with_output().expect("wait");
        let stderr = String::from_utf8_lossy(&out.stderr).into_owned();
        (out.status.code(), stderr)
    }

    #[test]
    fn the_hook_decides_by_the_body_not_the_command() {
        if !has_jq() {
            eprintln!("skipped: the hook needs bash and jq");
            return;
        }
        let dir = tempfile::tempdir().expect("tempdir");
        let script = dir.path().join("rcr-check-draft.sh");
        std::fs::write(&script, hook_script("README.md")).expect("script");
        std::fs::create_dir(dir.path().join("sub")).expect("sub dir");
        // A directory named like cd's -P option, holding a reply: `cd -P sub` must not read it.
        std::fs::create_dir(dir.path().join("-P")).expect("-P dir");
        for (name, body) in [
            // Same name as a reply in the parent directory, but a summary.
            ("sub/reply.md", SUMMARY),
            ("sub/other.md", REPLY),
            ("summary.md", SUMMARY),
            ("review.md", REVIEW),
            ("reply.md", REPLY),
            ("note.md", REPLY),
            ("review draft.md", REVIEW),
            ("a;b.md", REVIEW),
            ("-P/reply.md", REPLY),
            ("payload.json", REVIEW_JSON),
            ("event.json", EVENT_JSON),
            ("q.graphql", QUERY),
        ] {
            std::fs::write(dir.path().join(name), body).expect("body file");
        }
        let mut wrong = Vec::new();
        for &(want, command) in CASES {
            let (got, stderr) = run_hook(&script, dir.path(), command);
            if got != Some(want) || (want == 2 && !stderr.contains("check-draft")) {
                wrong.push(format!("want {want}, got {got:?}: {command}\n{stderr}"));
            }
        }
        assert!(wrong.is_empty(), "{}", wrong.join("\n---\n"));
    }

    #[test]
    fn a_json_review_is_told_how_to_send_inline_comments() {
        if !has_jq() {
            eprintln!("skipped: the hook needs bash and jq");
            return;
        }
        let dir = tempfile::tempdir().expect("tempdir");
        let script = dir.path().join("rcr-check-draft.sh");
        std::fs::write(&script, hook_script("README.md")).expect("script");
        std::fs::write(dir.path().join("payload.json"), REVIEW_JSON).expect("body file");
        let command = "gh api repos/o/r/pulls/1/reviews --input payload.json";
        let (got, stderr) = run_hook(&script, dir.path(), command);
        assert_eq!(got, Some(2), "{stderr}");
        assert!(stderr.contains("comments[][path]="), "{stderr}");
        assert!(stderr.contains("jq -n --rawfile body"), "{stderr}");
        // Since #217 a review goes out with event COMMENT; without it the review stays pending.
        assert!(
            stderr.contains("-F body=@review.md -f event=COMMENT"),
            "{stderr}"
        );
        assert!(stderr.contains("event: \"COMMENT\""), "{stderr}");
    }

    #[test]
    fn an_unreadable_body_file_is_named_in_the_message() {
        if !has_jq() {
            eprintln!("skipped: the hook needs bash and jq");
            return;
        }
        let dir = tempfile::tempdir().expect("tempdir");
        let script = dir.path().join("rcr-check-draft.sh");
        std::fs::write(&script, hook_script("README.md")).expect("script");
        let command = "gh pr comment 1 --body-file missing.md";
        let (got, stderr) = run_hook(&script, dir.path(), command);
        assert_eq!(got, Some(2), "{stderr}");
        assert!(stderr.contains("Cannot read missing.md"), "{stderr}");
        assert!(stderr.contains("check-draft"), "{stderr}");
    }

    #[test]
    fn an_unchecked_summary_inside_a_substitution_is_blocked_for_its_heading() {
        if !has_jq() {
            eprintln!("skipped: the hook needs bash and jq");
            return;
        }
        let dir = tempfile::tempdir().expect("tempdir");
        let script = dir.path().join("rcr-check-draft.sh");
        std::fs::write(&script, hook_script("README.md")).expect("script");
        std::fs::write(dir.path().join("summary.md"), SUMMARY).expect("body file");
        for command in [
            "echo \"id: $(gh pr comment 1 --body-file summary.md)\"",
            "echo \"id: `gh pr comment 1 --body-file summary.md`\"",
        ] {
            let (got, stderr) = run_hook(&script, dir.path(), command);
            assert_eq!(got, Some(2), "{command}\n{stderr}");
            assert!(!stderr.contains("Cannot read"), "{command}\n{stderr}");
            assert!(
                stderr.contains("summary.md is a PR summary or code review"),
                "{command}\n{stderr}"
            );
        }
    }
}
