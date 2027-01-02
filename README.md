# repo-context-review

**English** · [繁體中文](README.zh-TW.md) · [Documentation](docs/README.md)

Trace a change from the diff to the code that depends on it. This skill helps Claude Code and Codex review existing Git projects, explain call paths, and check design decisions against the implementation.

A one-line change can turn `200` cents into `2.0` while the checkout still sends the result as `amount_cents`. The reviewer follows that value through an import alias, checks the payment contract, and explains why an empty-cart test still passes. [See the worked example](docs/guides/review-workflow.md#the-payment-example).

![A review of PR #183 on GitHub: the PR summary, its Merge Risk section rated Low on all three dimensions, the code review with zero findings and Confidence Score 4/5, the rendered Mermaid diagram, and the passing checks.](docs/assets/demo-pr-review.gif)

A real review of this repository's [PR #183](https://github.com/libterty/repo-context-review/pull/183), as posted: the [PR summary](https://github.com/libterty/repo-context-review/pull/183#issuecomment-8034209016) and the [code review](https://github.com/libterty/repo-context-review/pull/183#pullrequestreview-6496676627).

The same run in the terminal, cut from about 10 minutes to 55 seconds: the command, `check-draft` on both drafts, the drafts with their diagram, and the submit, including one retried network timeout.

https://github.com/user-attachments/assets/5a3167c5-ddc3-4915-a176-00a54e6f9b10

## How to use

1. Install a release. See [Install](#install).
2. In a clone of the project, ask Claude Code for `/repo-context-review review <PR URL>`, or Codex for `$repo-context-review review <PR URL>`.
3. Read the report and the two drafts. In the same run, once `check-draft` passes on both, the agent posts the PR summary and submits the code review as a comment, then ends with a status line and both links. If CI still running on the reviewed commit is the only thing keeping the score below 5, it first asks whether to wait for CI or to post now and update the score once CI finishes. Add "don't post" to the request to keep both in the reply. See [Try it](#try-it-in-an-existing-project).

## Why this repo

- **Local and read-only by default.** The binary runs on your machine and never uses the network. There is no upload service; an optional [knowledge base](docs/guides/knowledge-base.md) is off until you configure it. The agent reads the code it needs and sends that only to its configured model; once you configure the knowledge base, the script also sends file paths, declaration names and terms, not code or the diff, to your endpoint. [Limits and data handling](#limits-and-data-handling), [SKILL.md](SKILL.md)
- **Traces the change, not just the diff.** It follows callers up to two hops, reads the project's rule files at the merge base and never at the PR head, and with `--plan advanced` lists earlier reverts of the changed paths. [Limits and data handling](#limits-and-data-handling), [Identify the component](SKILL.md#identify-the-component-and-its-controls), [Options](#options)
- **Drafts are checked before they are posted.** `check-draft` fails a PR summary or code review that does not match the posted format. [Check a draft before posting](#check-a-draft-before-posting)
- **One run publishes both, or nothing if you say so.** The PR summary and the code review go on the PR in the same run. The agent retries network errors, never posts the same entry twice, reads both back and says which one is missing if a step fails. Say "don't post" to keep them in the reply. In a conversation that used the [knowledge base](docs/guides/knowledge-base.md), nothing is posted, even when you ask. [Publish the summary and the review](references/writing.md#publish-the-summary-and-the-review)

## What you get

- **PR summary**, a PR comment: what the change does, its type and review time, Merge Risk rated on blast radius, behavioral complexity and potential damage with linked evidence, and the changed files by kind.
- **Code review**, a review submitted as a comment: the finding counts by severity, each finding with its file:line, what goes wrong and a `Fix prompt` to paste into your coding agent, one short inline comment per finding, a Confidence Score with its reason, and a Mermaid diagram of the verified path.
- **Report**, in your reply: the evidence, the `P0`/`P1`/`P2` labels and what is still unverified.

PR #183 is a move-only refactor, so its [code review](https://github.com/libterty/repo-context-review/pull/183#pullrequestreview-6496676627) has zero findings and a score of 4/5, and its [PR summary](https://github.com/libterty/repo-context-review/pull/183#issuecomment-8034209016) rates Merge Risk Low on all three dimensions. See the [writing guide](references/writing.md#posted-review) for every section.

## Install

Requires Git 2.30+. No Python, indexing service, or Greptile account required.

**From a release.** Download the archive for your platform and `SHA256SUMS` from [GitHub Releases](https://github.com/libterty/repo-context-review/releases). Verify both, unpack the archive and run `install user`. This example uses the macOS arm64 archive of 1.9.0. Pick your own file name. On Linux, use `sha256sum -c` in place of `shasum -a 256 -c`.

```bash
shasum -a 256 -c SHA256SUMS --ignore-missing
gh attestation verify repo-context-review-1.9.0-aarch64-apple-darwin.tar.gz \
  --repo libterty/repo-context-review \
  --signer-workflow libterty/repo-context-review/.github/workflows/release.yml
tar -xzf repo-context-review-1.9.0-aarch64-apple-darwin.tar.gz
./repo-context-review-1.9.0-aarch64-apple-darwin/repo-context-review install user
```

`install user` installs the skill under both `~/.agents/skills/repo-context-review` and `~/.claude/skills/repo-context-review`, and copies the binary into each skill's `bin/` folder. The agent uses that copy.

**Upgrade.** On macOS and Linux, `install user` also puts `repo-context-review-upgrade` in each skill's `bin/`. Ask your agent for `/repo-context-review upgrade`, or run it yourself. It needs the GitHub CLI (`gh`). It downloads the latest release, checks `SHA256SUMS`, the attestation and `--version`, then reinstalls both skills. The old skill folders are put back if the install fails. Pass a tag such as `v1.2.0` to pick a release, or `--force` to reinstall the same version. The binary itself never uses the network; only this script does, when you run it. On Windows, repeat the steps above.

```bash
~/.claude/skills/repo-context-review/bin/repo-context-review-upgrade
```

**From source.** This needs a Rust toolchain and a C compiler. `cargo install` puts the binary in `~/.cargo/bin`. Make sure that folder is on your PATH.

```bash
cargo install --git https://github.com/libterty/repo-context-review --tag v1.9.0 --locked
repo-context-review install user
```

To install for one project instead, run the following inside the target project.

```bash
cd /path/to/your/project
repo-context-review install project
```

`install project` writes only the documents under the target Git root. It does not copy the binary, so the agent runs the `repo-context-review` on your PATH. Keep that binary installed.

The installer stops if a destination exists. To update, back up and move the installed directories first. To uninstall, remove only those directories.

**Optional knowledge base.** Since 1.9.0, a review installed with `install user` on macOS or Linux can ask your team's knowledge base service for decisions, tickets and incidents. It is off until you write a config file. Once it was on in a conversation, the agent posts nothing on the PR for the rest of that conversation and prints the drafts for you to post. See [Use an optional knowledge base](docs/guides/knowledge-base.md) for setup and removal.

## Try it in an existing project

In **Claude Code** use `/repo-context-review`. In **Codex** use `$repo-context-review`. Ask in English or Traditional Chinese.

```text
/repo-context-review map Trace one request from the API to the database.
$repo-context-review trace order.created Find producers, consumers and retry behavior.
$repo-context-review review --base origin/main Check whether unchanged callers still work.
```

Use the actual target branch. For a local review, use `review --staged` or `review --worktree`.

When you review a PR or a branch (a PR link or `--base`), you get the review report first, then two drafts, even when there are no findings: a PR summary comment and a code review with one short inline comment per finding, each with its file:line. The report keeps the evidence and anything still unverified. The comments only say what breaks, why and how to fix it. For a GitHub PR, the agent publishes both in the same run by default: after `check-draft` passes on both, it posts the PR summary as a comment, then submits the code review as a review with event `COMMENT`. It does not wait for you to say submit. It retries a transient `gh` failure, posts only what is not already on the PR for the reviewed commit, reads both back, and ends with a status line and both links. Say "don't post" to keep everything in the reply. Local reviews (`--staged`, `--worktree`) return only the report unless you ask for drafts. Map, trace and review reports and the drafts all follow the [writing guide](references/writing.md).

When the PR's head commit is not in your clone (the usual case for someone else's PR), the agent asks before fetching it into a separate ref and runs the CLI on the pinned SHAs. You can also fetch it yourself first:

```bash
git fetch origin pull/<n>/head:refs/rcr/pr-<n>
# after the review
git update-ref -d refs/rcr/pr-<n>
```

If you decline, the agent reads the PR through `gh` instead. That review has no CLI JSON, its coverage line says so and its Confidence Score is at most 4.

Every report includes a small Mermaid diagram of the verified path, with unverified edges dashed and marked `?`. A review opens with `Confidence Score: N/5` and a High, Medium or Low impact line, and labels each finding `P0`, `P1` or `P2`. The score drops with the severity of the findings and is capped at 4 when coverage shows unchecked areas. See [report format](references/report.md).

Ask the agent to save a `map` when you plan to review the same repository again. It writes the map only to a path you pick, outside the reviewed repository by default. In a later `review --plan advanced`, point the agent to that file. It first checks which mapped paths changed since the map's revision, re-verifies those parts, and still cites the reviewed code for every claim. See [the map guide](references/map.md).

## Check a change against its tickets

Pass the tickets the change must follow, such as Jira, GitHub Issues, Linear or internal tracker pages. Repeat `--ticket` for each URL.

```text
/repo-context-review review Review PR #57 --ticket https://tracker.example.com/browse/APP-17 --ticket https://tracker.example.com/browse/APP-18
```

The agent opens each ticket in a browser tool such as Claude in Chrome, using your signed-in session, and only reads it. The report adds a table with one row per requirement marked `implemented`, `partial`, `missing`, `conflicts` or `unverified`, with file:line evidence, then lists behavior no ticket asks for. A requirement the change claims to deliver but misses becomes a finding with a draft comment that quotes the ticket. If a ticket does not load, the agent asks you to paste it or marks it unverified. The CLI only validates the URLs and never fetches them.

A GitHub issue the PR closes (with any closing keyword, such as `Closes #N` or `Fixed: #N`, or a link under Development) is checked the same way without `--ticket`: the agent reads it with read-only `gh issue view`. A pending piece or known limit the PR lists that contradicts a requirement of the issue it closes, or a project rule, is a finding too. [Ticket review guide](references/tickets.md)

## How the review works

![Review workflow in two stages. Analyze: from the diff at pinned SHAs, trace dependencies and check project context, then verify behavior and try to disprove each finding. Deliver: report with evidence, check the drafts and the diagram, then post the PR summary and submit the code review in the same run, unless you say don't post.](docs/assets/review-flow.svg)

## Project detection and security review

Use the existing commands. No extra flags are required.

```text
/repo-context-review review --base origin/main Verify each component's stack, access changes and existing dependency advisories. Separate open questions from confirmed regressions.
```

- **Identify the affected component.** `map`, `trace` and non-empty `review` results include `project_context`. The CLI counts languages by extension and lists candidate frameworks, data stores and infrastructure with source paths from manifests and deployment filenames. The agent checks startup code and actual consumers. A React dependency in the frontend says nothing about a worker in the same repository. [Evidence guide](references/evidence.md)
- **Report security coverage.** Every non-empty `review` includes `security_review` prompts for access control, data handling and input/output. Changes to recognized manifests, lockfiles or deployment files add prompts for advisory triage or deployment permissions. The agent separates supported regressions from open questions and redacts sensitive values in its response. [Security checklist and sources](references/security.md)
- **Apply project profiles.** When the reviewed repository is floci-io/floci, the agent also checks the change against the [Floci review profile](references/projects/public/floci/profile.md): what the maintainer and review bots have repeatedly asked for, each rule linked to its public review. A profile can also add an optional threat model (assets, trust boundaries, entry points), which the agent reads together with `security_review`. [Threat model format](references/security.md#threat-model-in-project-profiles)
- **Interpret results.** `review_required` means verification is pending. The CLI does not run a vulnerability scanner or query CVE feeds. Give the agent an approved report path if available. A package name or requested version range alone cannot establish exposure. Empty diffs return only revision and change metadata.

Detection is heuristic. Common Python, JavaScript, Go, Rust, JVM and .NET projects have hints. The agent can verify other stacks manually. A separate pass reads up to 100 manifests, 512 KiB per file and roughly 32 MiB total. Use `--focus` to prioritize a directory. Check `project_context.coverage` and `signals.total` for omissions.

## CLI reference

Run these commands inside the repository you want to inspect. The CLI returns JSON. The examples assume `repo-context-review` is on your PATH. Otherwise use the full path of the copy in the skill's `bin/` folder, such as `~/.agents/skills/repo-context-review/bin/repo-context-review`.

```bash
repo-context-review review --worktree --focus src/fim --term retarget
```

This reviews tracked changes since HEAD, checks `src/fim` first, and adds `retarget` to the search terms inferred from the diff. Callers outside `src/fim` can still appear. If the diff is empty, use `trace` to search the current code directly.

```bash
repo-context-review trace retarget --focus src/fim
repo-context-review review --base origin/main --head HEAD --focus src/fim --term retarget --term retarget_id --limit 60
```

### Commands

| Command | Purpose |
|---|---|
| `map` | List top-level areas, likely entry points and documents. |
| `trace NAME` | Find references to a symbol, event or field and potential callers in Python, TypeScript, JavaScript, Go and Rust. |
| `review` | Compare changes. Choose exactly one of `--base REF`, `--staged` or `--worktree`. |
| `install user` | Install for both Codex and Claude Code under your home directory. |
| `install project` | Install for both tools under the current Git root. |
| `diagram [FILE]` | Draw the Mermaid diagrams of a report as text in the terminal. See [Draw a diagram](#draw-a-diagram). |
| `check-draft [FILE]` | Check a PR summary or code review draft against the posted format before it is posted. See [Check a draft before posting](#check-a-draft-before-posting). |
| `kb-check [FILE]` | Check what an optional knowledge base service answered (FILE or standard input) and print what the agent may use, with a gap for every failure. Offline: it reads no config and no token. See the [CLI contract](docs/reference/json-and-cli.md#kb-check). |
| `list-profiles [DIR]` | Print every profile with its `repository:` and `researched:` values as JSON, offline. Reads where `review` looks, or `DIR/references/projects`. See the [CLI contract](docs/reference/json-and-cli.md#list-profiles). |
| `sync-profiles [DIR]` | Copy the private profiles in `references/projects/secrets/` of a repo-context-review checkout (default: the current Git root) into both user installs. See [Contributing](CONTRIBUTING.md#documentation). |

### Agent commands

Ask your agent for these, for example `/repo-context-review research https://github.com/owner/repo`. They are not binary subcommands: the agent runs them, and they are the only requests that change files. The binary stays network-free; `upgrade` and the read-only `gh` calls of `suggest-rules`, `research` and `refresh` are the only network use, besides `bin/repo-context-review-kb`, which queries the knowledge base on each map, trace and review once you configure it.

| Command | Purpose |
|---|---|
| `upgrade [TAG] [--force]` | Install the latest release, or the tagged one. See **Upgrade** under [Install](#install). |
| `sync-profiles [DIR]` | Run the `sync-profiles` subcommand above. |
| `suggest-rules <repo-url> [count]` | Read the review comments on the 150 most recently opened merged PRs (or `count`), and draft a `pending` rule for each ask accepted in at least two PRs that no rule covers yet. Adds to an existing profile only, and writes only the rules you accept. |
| `research <repo-url> [expose]` | Build a new profile from the repository's rule files, a map of a temporary clone and its review history. The profile is private (`references/projects/secrets/`) unless you pass `expose`, which needs a public repository. Writes only what you approve and never overwrites an existing profile. The profile's header records the researched commit and date in a `researched:` badge. |
| `refresh <repo-url>` or `refresh --all` | Catch one profile, or all of them, up with its repository: compare the `researched:` commit with the default branch, skip what is not behind, re-research a stale profile into a draft that mines only the PRs merged since and re-checks every link, and show one diff per profile. Writes only the changes you approve, then updates `researched:`. To check on a schedule, run `bin/repo-context-review-stale-profiles` weekly with `launchd` or `cron` on your own machine, never as a cloud service: see [Check on a schedule](references/profiles.md#check-on-a-schedule). |

The steps the agent follows are in [Maintain project profiles](references/profiles.md).

### Options

| Option | Applies to | Behavior |
|---|---|---|
| `--focus PATH` | `map`, `trace`, `review` | Prioritize one file or directory relative to the Git root. Other paths remain eligible. |
| `--term TEXT` | `map`, `trace`, `review` | Add a case-sensitive literal search term. Repeat for multiple terms. For example, `retarget` does not match `retarget_id` on its own. |
| `--limit N` | `map`, `trace`, `review` | Show up to N items in most lists. Default 24, range 1–200. The changed-file list has a minimum cap of 50. This does not increase the scan budget. |
| `--plan LEVEL` | `map`, `trace`, `review` | `basic` (default) or `advanced`. `basic` prints the same output as no flag. `advanced` adds `"plan": "advanced"` and, for `review`, `prior_reverts_for_changed_paths` from local `git log`; later releases add more local-only checks to it. |
| `--ticket URL` | `review` | Add a ticket the change must follow. Repeat for each URL, up to 10. Only `http` and `https` URLs without credentials are accepted. The agent reads it in a browser. The CLI does not fetch it. |
| `--profile PATH` | `review` | Read this one profile file and list its rules that cover the change, instead of finding profiles whose `repository:` line matches a Git remote. The path is relative to the current directory. |
| `--kb-request` | `map`, `trace`, `review` | Print the request for an optional knowledge base service instead of the report. Without a trusted config file it prints `{"enabled": false}`. The binary never connects to anything and never reads the token file. See [`--kb-request`](docs/reference/json-and-cli.md#--kb-request). |
| `--status N` | `kb-check` | The HTTP status of the answer. |
| `--transport-error CODE` | `kb-check` | The exit code of the transport (1 to 255) when it got no answer. The answer is then not read. |
| `--request FILE` | `kb-check` | The request body the answer is for. Its `revision`, `repo`, `as_of` and `max_excerpt_chars` are what the answer is checked against: an item of another repository is dropped (a `repo` that is present but incomplete exits 2), and with `as_of` an item must be recorded and valid by then (`recorded_at` and `valid_from` not after it, `valid_to` after it when present); an item whose `valid_to` is before its `valid_from` is always dropped. Give this or `--revision`. |
| `--revision SHA` | `kb-check` | The full SHA of the revision the request named, instead of `--request`. |
| `--use AUDIENCE` | `kb-check` | `internal` (default) or `outward`: which request the answer is for. |
| `--base REF` | `review`, `check-draft` | Compare the merge base of REF and the selected head to that head. Excludes local edits. Replace `origin/main` with the actual target branch. `check-draft` takes the full SHA of the merge base and also looks names up there. |
| `--head REF` | `map`, `trace`, `review --base`, `check-draft` | Choose a branch, tag or commit. Map and trace default to tracked working files. Branch reviews default to HEAD. `check-draft` requires the full SHA of the reviewed commit. |
| `--staged` | `review` | Compare HEAD to the index. Excludes unstaged edits. |
| `--worktree` | `review` | Compare HEAD to tracked files on disk, including staged and unstaged edits. |
| `--ascii` | `diagram` | Draw with plain ASCII characters instead of box-drawing characters. |
| `--kind KIND` | `check-draft` | Required. `summary` or `review`: which body the file is. See [Check a draft before posting](#check-a-draft-before-posting). |
| `--kb FILE` | `check-draft` | The saved output of `repo-context-review-kb`. The draft fails when it repeats or links an item the knowledge base returned. Put it before the draft file, which stays last. |
| `-h`, `--help` | All commands | Print usage and exit. |
| `-V`, `--version` | All commands | Print the version and exit. |

Do not combine `--head` with `--staged` or `--worktree`. The CLI excludes untracked content and does not fetch remote refs. Each search term can contain up to 200 characters. The first 32 distinct terms are used, including the trace name, explicit terms and terms inferred from the diff.

### Draw a diagram

`diagram` draws the Mermaid diagrams of a report as text, so you can read them in a terminal without a Markdown previewer. It reads FILE, or standard input when FILE is omitted or `-`. The input is either one bare diagram or a Markdown file with fenced `mermaid` blocks; every block is drawn in order. It reads the input and prints; it writes no files and needs no network or Git repository.

```bash
repo-context-review diagram report.md
printf 'graph LR\n  A[Start] --> B[End]\n' | repo-context-review diagram --ascii
```

Only `flowchart`/`graph`, `sequenceDiagram` and `erDiagram` are drawn; any other kind exits 1. The renderer slows down sharply on large diagrams, so the CLI counts first and rejects anything above these limits with a message on stderr and exit 1: a flowchart of more than 40 nodes, 50 edges or 12 subgraphs; a sequence diagram of more than 20 participants or 100 messages and notes; an ER diagram of more than 30 entities or 60 relationships; input over 64 KiB; more than 10 mermaid blocks. Syntax is parsed leniently: whatever the renderer can draw is printed, even if Mermaid itself would reject it. Sequence diagrams ignore the terminal width and can be wide, so they wrap in a narrow terminal.

### Check a draft before posting

`check-draft` checks a PR summary or code review body against the posted shape in the [writing guide](references/writing.md#posted-review) before the agent posts it. It prints nothing and exits 0 when the body passes, and prints one problem per line and exits 1 when it does not. `--head` is the full SHA of the reviewed commit, which the Assessed commit and Reviewed commit links must point at. Each body must end with the hidden marker line for its kind and that SHA, `<!-- repo-context-review summary sha=<SHA> -->` or `<!-- repo-context-review review sha=<SHA> -->`, and a body without it fails. In a PR review, also pass `--base` with the full SHA of the merge base (`old` in the review JSON), so a name the change removes is looked up there too. It checks shape, not whether the content is right. It also warns, without failing, about each backticked name or path outside the Fix prompts that the reviewed commit of the repository you run it in does not contain. With `--kb FILE`, the saved output of `repo-context-review-kb`, it also fails a draft that names a knowledge base evidence ID or gap code, links or names an item, or copies its text (8 words, 12 Chinese characters, or a key-like value); only the same text at `--head` or `--base` passes. The draft must then be plain Markdown: HTML other than the hidden marker and bare layout tags, most character references, empty links, invisible and bidirectional control characters, words that mix Latin with another script, and links to non-ASCII hosts are refused. It catches copied text, not paraphrase. See [`check-draft`](docs/reference/json-and-cli.md#check-draft).

```bash
repo-context-review check-draft --kind summary --head 3f1c9a7e5b2d4f6081a3c5e7b9d1f3a5c7e9b1d3 --base 9c2e4a6b8d0f1e3a5c7b9d2f4a6c8e0b1d3f5a7c summary.md
repo-context-review check-draft --kind review --head 3f1c9a7e5b2d4f6081a3c5e7b9d1f3a5c7e9b1d3 --base 9c2e4a6b8d0f1e3a5c7b9d2f4a6c8e0b1d3f5a7c review.md
```

The skill tells the agent to post only a body that passed, in the same command as the check. To have Claude Code enforce that on your machine, you can add this optional `PreToolUse` hook. It looks at the body a `gh` command sends, whichever command sends it (`gh pr comment`, `gh issue comment`, `gh pr review`, `gh api` with `-F body=@FILE`, `--input FILE` or a GraphQL `body:`), and decides by what the body starts with. A body whose first non-blank line starts with `### PR summary` or `### Code review` is blocked unless an earlier step of the same `&&` chain runs `repo-context-review check-draft` on that same file. A new line after `&&`, or a backslash at the end of a line, keeps the chain going, and `summary.md` and `./summary.md` count as the same file. The hook reads only the words of the `gh` command, not those of a `grep -F` or `awk -F` in the same pipeline; when `gh` is not the first word, as in `id=$(gh api …)`, `timeout 60 gh …` or `if gh …; then`, it reads that whole command. A `gh` that appears only inside quotes, as in a commit message or a `grep` pattern, is text and is not read, but one inside `$( )`, backticks, or the string that `bash -c` or `eval` runs is. The check counts only when `repo-context-review check-draft` is the whole step before `&&`: piped into another command, its failure would not stop the post. A post after `;`, `||`, `&` or a new line does not count an earlier check, but a fallback after the post, as in `check-draft … FILE && gh … FILE || echo failed`, is fine. A body read with `"$(cat FILE)"`, `"$(cat < FILE)"` or `"$(< FILE)"` counts as sent from FILE. Relative paths are read from where a leading `cd DIR &&` leaves the command. A body file the hook cannot read, such as a path in a variable, a file the same command writes first, or a relative path after a `cd` it cannot follow, is blocked too unless the chain checks it; run `gh` from the repository root with a path the hook can read. Such a body sent inline (`--body`, `-b`, `-f body=…` or a heredoc), or as the `body` of a JSON `--input` file, is blocked with a message to send it from a Markdown file with `-F body=@FILE`, because `check-draft` reads only Markdown. For a review with inline comments, the message shows how to send them as `-f 'comments[][path]=…'` fields, or how to build the JSON from the checked file with `jq --rawfile`. Other fields, such as a GraphQL `query`, are not bodies. A body piped to `--body-file -` without a heredoc, as in `printf … | gh pr comment 1 --body-file -`, cannot be read and goes through. Every other body goes through: replies, issue comments, inline review comments, and a submit that sends only `event`. It needs bash and `jq`; without `jq` it lets every command through. Save it as `~/.claude/hooks/rcr-check-draft.sh` and make it executable:

```bash
#!/usr/bin/env bash
# Claude Code PreToolUse hook (matcher: Bash). A gh command whose body starts with
# `### PR summary` or `### Code review` must send it from a Markdown file that the same command
# checks first: `repo-context-review check-draft ... FILE && gh ... FILE`. A body file the hook
# cannot read is blocked unless the same command checks it. Other bodies go through.
set -euo pipefail
command -v jq >/dev/null || exit 0
input=$(cat)
cmd=$(jq -r '.tool_input.command // ""' <<<"$input")
dir=$(jq -r '.cwd // ""' <<<"$input")
gh_re='(^|[^[:alnum:]_.-])gh[[:space:]]'
[[ $cmd =~ $gh_re ]] || exit 0
nl=$'\n'
# Where relative paths start, or `?N` after a cd the hook cannot follow.
base=$PWD
if [[ -n $dir ]]; then
  if cd "$dir" 2>/dev/null; then base=$PWD; else base='?0'; fi
fi
lost=0
# A backslash before a new line joins the two lines.
cmd=${cmd//"\\$nl"/ }
cd_re="(^|[;|&({$nl])[[:space:]]*(cd|pushd|popd)([[:space:]]|\$)"

# Splits $1 into $pieces at each | ; & and new line outside quotes; $seps[i] is the character
# between $pieces[i] and $pieces[i+1]. The & of a redirection such as 2>&1 or &> does not split.
# An unclosed quote counts as a plain character.
split() {
  local t=$1 tok cur=
  local re="^([^\"'\\\\<>|;&$nl]+|\\\\.|'[^']*'|\"([^\"\\\\]|\\\\.)*\"|[<>]&|&>)"
  pieces=()
  seps=()
  while [[ -n $t ]]; do
    if [[ $t =~ $re ]]; then
      tok=${BASH_REMATCH[0]}
    else
      tok=${t:0:1}
      if [[ "|;&$nl" == *"$tok"* ]]; then
        pieces+=("$cur")
        seps+=("$tok")
        cur=
        t=${t:1}
        continue
      fi
    fi
    cur+=$tok
    t=${t:${#tok}}
  done
  pieces+=("$cur")
}

# Whether the simple command $1 runs gh; its arguments go into $args.
gh_args() {
  local t=$1
  while :; do
    t=${t#"${t%%[![:space:]\(\{\!]*}"}
    read_word "$t"
    case $word in
      [[:alpha:]_]*=* | command | env | exec | time) t=$after ;;
      gh | */gh)
        args=$after
        return 0
        ;;
      *) return 1 ;;
    esac
  done
}

# Whether $pieces[$1] starts a new command whose run does not depend on what came before it in
# the step: it follows ; & || or a new line, not a pipe.
starts_anew() {
  local i=$1
  ((i > 0)) || return 1
  [[ ${seps[i - 1]} != '|' || -z ${pieces[i - 1]//[[:space:]]/} ]]
}

# Counts FILE as checked when $1 is `repo-context-review check-draft ... FILE` itself, so that
# its exit status decides whether the chain goes on.
credit() {
  read_word "${1#"${1%%[![:space:]]*}"}"
  [[ $word == repo-context-review || $word == */repo-context-review ]] || return 0
  read_word "${after#"${after%%[![:space:]]*}"}"
  [[ $word == check-draft ]] || return 0
  last_word "$after"
  [[ -z $last ]] || checked+=$(norm "$last")$nl
}

heading() { [[ $1 == '### PR summary'* || $1 == '### Code review'* ]]; }

# $cmd with each heredoc's text left out, so quotes and separators in it are not read as shell.
# Only a first line that starts with a heading stays, for the inline check. A << inside quotes
# is text, except inside "$( )". A heredoc whose closing line never comes hides nothing.
code_of() {
  local t=$cmd tok d p
  local re="^([^\"'\\\\<)$nl]+|\\\\.|'[^']*'|\"([^\"\\\\]|\\\\.)*\"|<<-?[[:blank:]]*('[^']*'|\"[^\"]*\"|[^[:space:];&|<>()\"'])*)"
  local -a delims=()
  code=$cmd
  [[ $cmd == *'<<'* ]] || return 0
  code=
  while [[ -n $t ]]; do
    case $t in
      \"\$\(* | \)\"*) tok=${t:0:2} ;;
      *) if [[ $t =~ $re ]]; then tok=${BASH_REMATCH[0]}; else tok=${t:0:1}; fi ;;
    esac
    t=${t:${#tok}}
    code+=$tok
    if [[ $tok == '<<'* ]]; then
      # <<-WORD is kept as -WORD; quotes in WORD only stop expansion and may hold spaces.
      d=${tok#<<}
      d=${d//[\"\'\\]/}
      p=
      if [[ $d == -* ]]; then p=- d=${d#-}; fi
      d=$p${d#"${d%%[![:blank:]]*}"}
      [[ -z ${d#-} ]] || delims+=("$d")
    elif [[ $tok == "$nl" ]]; then
      if ((${#delims[@]})); then
        for d in "${delims[@]}"; do skip_heredoc "$d" || break; done
        delims=()
      fi
      if [[ $t != *'<<'* ]]; then
        code+=$t
        return 0
      fi
    fi
  done
}

# $1 with quoted text left out as _, so a gh in a message or a grep pattern is not read as a
# command. A string that can run, one with $( ) or ` or one after -c or eval, stays. Sets $bare.
unquoted() {
  local t=$1 tok prev=
  local re="^([^\"'\\\\[:space:]]+|[[:space:]]+|\\\\.|'[^']*'|\"([^\"\\\\]|\\\\.)*\")"
  bare=
  while [[ -n $t ]]; do
    if [[ $t =~ $re ]]; then tok=${BASH_REMATCH[0]}; else tok=${t:0:1}; fi
    t=${t:${#tok}}
    case $tok in
      [[:space:]]*) ;;
      \'?* | \"?*)
        [[ $prev == -*c || $prev == eval || $tok == \"*\$\(* || $tok == \"*\`* ]] || tok=_
        prev=$tok
        ;;
      *) prev=$tok ;;
    esac
    bare+=$tok
  done
}

# Moves $t past the heredoc text that closes with the line $1 (-WORD: tab-indented WORD),
# keeping in $code only a heading on its first non-blank line and the closing line.
skip_heredoc() {
  local d=${1#-} n=0 first=true line pad
  while IFS= read -r line; do
    n=$((n + ${#line} + 1))
    [[ $1 != -* ]] || line=${line#"${line%%[!$'\t']*}"}
    if [[ $line == "$d" ]]; then
      code+=$d$nl
      t=${t:n}
      return 0
    fi
    pad=${line%%[![:space:]]*}
    if $first && ((${#pad} < ${#line})); then
      first=false
      line=${line:${#pad}}
      if heading "$line"; then code+=${line%%[\"\'\\]*}$nl; fi
    fi
  done <<<"$t"
  return 1
}

# Drops what comes before inline body text: quotes, $(, blank lines and a `cat <<EOF` line.
lead() {
  local t=$1
  while [[ -n $t ]]; do
    case $t in
      '\n'*) t=${t:2} ;;
      [[:space:]\\\"\'\$\(]*) t=${t:1} ;;
      cat*) [[ ${t%%"$nl"*} == *'<<'* && $t == *"$nl"* ]] || break; t=${t#*"$nl"} ;;
      *) break ;;
    esac
  done
  printf '%s' "$t"
}

# Reads the shell word at the start of $1 into $word, quotes removed and nothing evaluated,
# and what follows it into $after. An unquoted ) or backtick that closes the $( ) or backticks
# the word is in ends the word and stays in $after; an odd $ticks means the word is inside
# backticks. A $( or backtick that opens a substitution stays in the word, which then has $ or `
# in it and cannot be read as a file.
read_word() {
  local t=$1 part
  word=
  while [[ -n $t ]]; do
    case $t in
      [[:space:]]*) break ;;
      [\"\']*)
        part=${t:0:1}
        t=${t:1}
        word+=${t%%"$part"*}
        if [[ $t == *"$part"* ]]; then t=${t#*"$part"}; else t=; fi
        ;;
      \`*)
        ((ticks % 2 == 0)) || break
        word+=\`
        t=${t:1}
        ;;
      *)
        part=${t%%[[:space:]\"\'\)\`]*}
        word+=$part
        t=${t:${#part}}
        [[ $t != \)* ]] || break
        ;;
    esac
  done
  after=$t
}

# Sets $ticks to the number of backticks in $1 that open or close a substitution: not escaped
# and not inside single quotes.
count_ticks() {
  local t=$1 tok dq=false
  local re="^([^\"'\\\\\`]+|\\\\.)" sq="^'[^']*'"
  ticks=0
  while [[ -n $t ]]; do
    if [[ $t =~ $re ]] || { ! $dq && [[ $t =~ $sq ]]; }; then
      tok=${BASH_REMATCH[0]}
    else
      tok=${t:0:1}
    fi
    case $tok in
      \") if $dq; then dq=false; else dq=true; fi ;;
      \`) ticks=$((ticks + 1)) ;;
    esac
    t=${t:${#tok}}
  done
}

# The last word of $1, quotes removed.
last_word() {
  local t=$1
  last=
  while :; do
    t=${t#"${t%%[![:space:]\)\`]*}"}
    [[ -n $t ]] || return 0
    read_word "$t"
    last=$word
    t=$after
  done
}

# The path $1 names, made absolute from $base with . and .. removed. Nothing is evaluated.
norm() {
  local p=$1 part r=
  local -a parts
  case $p in
    \~) p=${HOME:-} ;;
    \~/*) p=${HOME:-}/${p#\~/} ;;
    /*) ;;
    *) p=$base/$p ;;
  esac
  IFS=/ read -r -a parts <<<"$p"
  for part in "${parts[@]}"; do
    case $part in
      '' | .) ;;
      ..) r=${r%/*} ;;
      *) r+=/$part ;;
    esac
  done
  printf '%s' "${r:-/}"
}

# Follows a `cd DIR` that starts the segment. After any other cd, such as one with an option,
# relative paths cannot be read.
follow_cd() {
  local s=$1
  if [[ $s == cd[[:space:]]* ]]; then
    s=${s#cd}
    read_word "${s#"${s%%[![:space:]]*}"}"
    if [[ -n $word && $word != -* && $word != *[\$\`*?]* && ! $after =~ $cd_re ]]; then
      base=$(norm "$word")
      return
    fi
  fi
  if [[ $1 =~ $cd_re ]]; then
    lost=$((lost + 1))
    base="?$lost"
  fi
}

# Reads the FILE of an inline body `"$(cat FILE)"`, `"$(cat -- FILE )"`, `"$(cat < FILE)"` or
# `"$(< FILE)"` into $word.
subst_file() {
  local t=${1#\"} c=false
  case $t in
    \$\(cat[[:space:]]*) t=${t#\$\(cat} c=true ;;
    \$\(\<*) t=${t#\$\(\<} ;;
    *) return 1 ;;
  esac
  t=${t#"${t%%[![:space:]]*}"}
  if $c && [[ $t == '<'[!\<]* ]]; then
    t=${t#\<}
    t=${t#"${t%%[![:space:]]*}"}
  fi
  [[ $t != '<'* ]] || return 1
  read_word "$t"
  if $c && [[ $word == -- ]]; then read_word "${after#"${after%%[![:space:]]*}"}"; fi
  t=${after#"${after%%[![:space:]]*}"}
  [[ -n $word && $t == ')'* ]]
}

# The first character that is not blank in the file.
first_char() {
  local line
  while IFS= read -r line || [[ -n $line ]]; do
    line=${line#"${line%%[![:space:]]*}"}
    if [[ -n $line ]]; then
      printf '%s' "${line:0:1}"
      return
    fi
  done <"$1"
}

# Whether the first non-blank line of the file starts with one of the headings.
file_heading() {
  local line
  while IFS= read -r line || [[ -n $line ]]; do
    line=${line%$'\r'}
    [[ $line =~ ^[[:space:]]*$ ]] && continue
    heading "$line"
    return
  done <"$1"
  return 1
}

# Looks at every body the arguments $1 of one gh command send. $2 is true for `gh pr` and
# `gh issue`, where a bare `-F FILE` is the body file; for gh api, -F always has name=value.
scan() {
  local s=$1 flag file value path b byfile ticks
  local re='(^|[[:space:]{,(])((--body-file|--input|--body|-b|-F|-f|--field|--raw-field)([[:space:]]*=|[[:space:]]+|$)|body:)'
  while [[ $s =~ $re ]]; do
    flag=${BASH_REMATCH[3]:-body:}
    s=${s#*"${BASH_REMATCH[0]}"}
    count_ticks "${1:0:${#1}-${#s}}"
    read_word "$s"
    file=
    byfile=true
    value=$s
    case $flag in
      --body-file | --input) file=$word ;;
      --body | -b | body:) byfile=false ;;
      *)
        if [[ $word != *=* ]]; then
          [[ $flag == -F && $2 == true ]] || continue
          file=$word
        elif [[ ${word%%=*} != body ]]; then
          continue
        elif [[ ${word#*=} == @* && ($flag == -F || $flag == --field) ]]; then
          file=${word#*=@}
        else
          byfile=false
          value=${s#*=}
        fi
        ;;
    esac
    if ! $byfile; then
      if subst_file "$value"; then
        file=$word
      else
        if heading "$(lead "$value")"; then inline=true; fi
        continue
      fi
    fi
    if [[ -z $file ]]; then
      # No file name in the command, as with xargs.
      unreadable+=("the file after $flag")
      continue
    fi
    if [[ $file == - ]]; then
      # The body comes from stdin: only a heredoc in the command can be read.
      if [[ $cmd == *'<<'*"$nl"* ]]; then
        value=${cmd#*<<}
        if heading "$(lead "${value#*"$nl"}")"; then inline=true; fi
      fi
      continue
    fi
    path=$(norm "$file")
    if [[ $path == '/?'* || ! -r $path ]]; then
      # A variable, a cd the hook cannot follow, or a file the command writes first.
      [[ $checked == *"$nl$path$nl"* ]] || unreadable+=("$file")
      continue
    fi
    if [[ $flag == --input && $(first_char "$path") == '{' ]]; then
      b=$(jq -r '.body // empty' "$path" 2>/dev/null || true)
      if heading "${b#"${b%%[![:space:]]*}"}"; then json=true; fi
      continue
    fi
    file_heading "$path" || continue
    [[ $checked == *"$nl$path$nl"* ]] || unchecked+=("$file")
  done
}

ticks=0
inline=false
json=false
unchecked=()
unreadable=()
checked=$nl
code_of
rest=$code
while :; do
  seg=${rest%%&&*}
  # A new line right after && still belongs to the chain.
  seg=${seg#"${seg%%[![:space:]]*}"}
  follow_cd "$seg"
  split "$seg"
  n=${#pieces[@]}
  for ((i = 0; i < n; i++)); do
    # After ; & || or a new line outside quotes, a post no longer depends on an earlier check.
    if starts_anew "$i"; then checked=$nl; fi
    el=${pieces[i]}
    # Only gh's own words are read, not those of a grep or awk in the same pipeline. A part
    # with gh further in, as in $(gh ...), timeout 60 gh or if gh, is read whole, unless that
    # gh is only text inside quotes.
    if gh_args "$el"; then
      issue=false
      if [[ $args =~ ^[[:space:]]*(pr|issue)[[:space:]] ]]; then issue=true; fi
      scan "$args" "$issue"
    elif [[ $el =~ $gh_re ]] && unquoted "$el" && [[ $bare =~ $gh_re ]]; then
      issue=false
      if [[ $bare =~ ${gh_re}[[:space:]]*(pr|issue)[[:space:]] ]]; then issue=true; fi
      scan "$el" "$issue"
    fi
  done
  # The check counts only as the whole command right before &&, not after a pipe or ||.
  if ((n == 1)) || [[ ${seps[n - 2]} != '|' ]]; then credit "${pieces[n - 1]}"; fi
  [[ $rest == *'&&'* ]] || break
  rest=${rest#*&&}
done

fix="repo-context-review check-draft --kind summary|review --head <SHA> --base <SHA> FILE && gh ... FILE"
if $inline; then
  echo "A PR summary or code review sent inline cannot be checked. Save it to a file and send it with:" >&2
  echo "$fix" >&2
  exit 2
fi
if $json; then
  echo "A PR summary or code review inside a JSON request cannot be checked. Send the body from the checked Markdown file and inline comments as fields:" >&2
  echo "repo-context-review check-draft --kind review --head <SHA> --base <SHA> review.md && gh api repos/OWNER/REPO/pulls/N/reviews -F body=@review.md -f event=COMMENT -f 'comments[][path]=PATH' -F 'comments[][line]=LINE' -f 'comments[][body]=TEXT'" >&2
  echo 'or build the JSON from the checked file:' >&2
  echo "repo-context-review check-draft --kind review --head <SHA> --base <SHA> review.md && jq -n --rawfile body review.md '{body: \$body, event: \"COMMENT\", comments: [...]}' | gh api repos/OWNER/REPO/pulls/N/reviews --input -" >&2
  exit 2
fi
if ((${#unchecked[@]})); then
  echo "${unchecked[0]} is a PR summary or code review. Check it first, then && send it:" >&2
  echo "$fix" >&2
  exit 2
fi
if ((${#unreadable[@]})); then
  echo "Cannot read ${unreadable[0]}, so the hook cannot tell whether it is a PR summary or code review. Run gh from the repository root with a path the hook can read, or check the file first:" >&2
  echo "$fix" >&2
  exit 2
fi
```

Then register it in `~/.claude/settings.json`:

```json
{
  "hooks": {
    "PreToolUse": [
      { "matcher": "Bash",
        "hooks": [{ "type": "command", "command": "~/.claude/hooks/rcr-check-draft.sh" }] }
    ]
  }
}
```

The hook is a guard rail for one machine, not a security control. It reads the command as text and only the first line of the body file, so it catches the usual mistake of posting without a check, but it does not prove that the posted text is the checked file. `check-draft` and the skill's rule are what every install gets.

### More examples

```bash
repo-context-review map
repo-context-review trace "order.created" --head HEAD
repo-context-review review --staged
repo-context-review review --worktree --focus services/orders --term order_id
```

## Limits and data handling

Python, TypeScript, JavaScript, Go and Rust use tree-sitter to find call candidates, up to two hops (`call_candidates_hop_1` and `call_candidates_hop_2`). Other languages use text and declaration hints. Rust paths resolve `use` aliases and `crate::`, `self::`, `super::` and `Self::`; calls inside macros (`println!`, `assert_eq!`) and trait dispatch through generics or `dyn` are not followed. Files that fail to parse are counted in `parse_errors`. Verify aliases, dynamic dispatch, event bindings and runtime configuration before reporting impact. Look at `coverage`, `shallow` and each result's `total` before drawing conclusions. [Research notes and scan limits](docs/guides/review-workflow.md). The JSON keys and flags follow the [versioned contract](docs/reference/json-and-cli.md).

The analyzer runs locally without a model API. Use a trusted Git checkout. Git filters or missing objects can involve external programs or network access. Your agent may send the context it reads, including ticket pages opened with `--ticket`, to its configured model. Do not pass ticket URLs that carry tokens in the query string. Treat the filename exclusions as a convenience, not a secret scanner.

## Test

From the cloned directory, run `make check`. It runs `cargo test --locked`, `cargo fmt --check`, clippy and `cargo deny check`. The tests create temporary Git repositories and use an isolated home directory.

## Contributing

See [CONTRIBUTING.md](CONTRIBUTING.md) to run the checks and send a change. Report vulnerabilities as described in [SECURITY.md](SECURITY.md). This project follows the [Code of Conduct](CODE_OF_CONDUCT.md) and is released under the [MIT License](LICENSE).
