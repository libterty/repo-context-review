# repo-context-review

**English** · [繁體中文](README.zh-TW.md)

Trace a change from the diff to the code that depends on it. This skill helps Claude Code and Codex review existing Git projects, explain call paths, and check design decisions against the implementation.

A one-line change can turn `200` cents into `2.0` while the checkout still sends the result as `amount_cents`. The reviewer follows that value through an import alias, checks the payment contract, and explains why an empty-cart test still passes. [See the worked example](docs/research.md#the-payment-example).

## Install

Requires Python 3.9+ and Git 2.30+. No extra Python packages, indexing service, or Greptile account required.

```bash
git clone https://github.com/libterty/repo-context-review.git
cd repo-context-review
python3 -I -B scripts/repo_context.py install user
```

This installs the skill under both `~/.agents/skills/repo-context-review` and `~/.claude/skills/repo-context-review`. To install for one project instead, run the following from the cloned directory, replacing the target path.

```bash
S="$PWD/scripts/repo_context.py"
cd /path/to/your/project
python3 -I -B "$S" install project
```

Project installs use the same two paths under the target Git root. The installer stops if either destination exists. To update, back up and move the two installed directories first. To uninstall, remove only those two directories.

## Try it in an existing project

In **Claude Code** use `/repo-context-review`. In **Codex** use `$repo-context-review`. Ask in English or Traditional Chinese.

```text
/repo-context-review map Trace one request from the API to the database.
$repo-context-review trace order.created Find producers, consumers and retry behavior.
$repo-context-review review --base origin/main Check whether unchanged callers still work.
```

Use the actual target branch. For a local review, use `review --staged` or `review --worktree`.

## How the review works

```mermaid
flowchart TD
    A["Git diff"] --> B["Identify changed symbols and contracts"]
    B --> C["Trace dependencies"]
    C --> D["Upstream callers"]
    C --> E["Downstream dependencies"]
    C --> F["Cross-service data flow"]
    D --> G["Check the affected paths"]
    E --> G
    F --> G
    H["Git history and ADRs"] --> I["Check project context"]
    J["Tests and architecture docs"] --> I
    K["AGENTS.md and CLAUDE.md"] --> I
    G --> L["Compare old and new behavior"]
    I --> L
    L --> M["Test the hypothesis against guards and counterexamples"]
    M --> N["Report findings with evidence"]
```

## Inspect a snapshot from the terminal

Run these inside the target repository. The CLI returns JSON evidence for the agent or a human reviewer to verify.

```bash
S="$HOME/.agents/skills/repo-context-review/scripts/repo_context.py"
python3 -I -B "$S" map
python3 -I -B "$S" trace "order.created" --head HEAD
python3 -I -B "$S" review --base origin/main --head HEAD
python3 -I -B "$S" review --staged
python3 -I -B "$S" review --worktree --focus services/orders --term order_id
```

| Mode | What it inspects |
|---|---|
| `map` | Top-level areas, likely entry points and documents |
| `trace NAME` | Matching references and Python call candidates |
| `review --base REF` | Merge base with REF through the chosen head, excluding local edits |
| `review --staged` | HEAD to the index |
| `review --worktree` | HEAD to tracked files on disk, including staged edits |

Map and trace default to tracked working files. Use `--head REF` for a committed snapshot. The CLI excludes untracked content. It does not update local refs.

## Limits and data handling

The Python AST pass follows up to two candidate hops. Other languages use text and declaration hints. Verify aliases, dynamic dispatch, event bindings and runtime configuration before reporting impact. Look at `coverage`, `shallow` and each result's `total` before drawing conclusions. [Research notes and scan limits](docs/research.md).

The analyzer runs locally without a model API. Use a trusted Git checkout. Git filters or missing objects can involve external programs or network access. Your agent may send the context it reads to its configured model. Treat the filename exclusions as a convenience, not a secret scanner.

## Test

From the cloned directory, run `python3 -I -B tests/smoke.py`. The checks create temporary Git repositories and use an isolated home directory.
