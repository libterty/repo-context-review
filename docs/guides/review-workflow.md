# From a one-line diff to a cross-file regression

[繁體中文](review-workflow.zh-TW.md) · [Installation and commands](../../README.md)

2026-12-21 | Notes on Greptile's public design and the local implementation

Ask which consumers rely on the old behavior. Then determine whether they can actually receive the changed value. This project uses Git snapshots, syntax and repository documents to answer that question on demand.

## What Greptile documents

| Source | Publicly described technique | Local implementation |
|---|---|---|
| [Codebase graph](https://www.greptile.com/docs/how-greptile-works/graph-based-codebase-context) | A prebuilt graph connects definitions, references, imports and callers. | Start at diff hunks. Extract identifiers and tree-sitter call candidates for Python, TypeScript/JavaScript, Go and Rust. Check each link against imports and code. |
| [Knowledge base](https://www.greptile.com/docs/how-greptile-works/knowledge-bases) | Maintained descriptions of architecture, flows and past reverts. | Look for ADRs, tests, runbooks and relevant history. Recheck documents against the reviewed revision. |
| [Learning from feedback](https://www.greptile.com/docs/how-greptile-works/memory-and-learning) | Review discussions and reactions inform team preferences. | Use documented rules and visible discussion. No persistent learning or automatic preference tracking. |
| [Review agent](https://www.greptile.com/blog/how-to-build-a-code-review-agent) | Agents gather context and validate potential defects. | Check guards and adapters. Default to read-only review. Run tests separately only when authorized. |

The [public Greptile skills](https://github.com/greptileai/skills) invoke review tools and handle PR discussions. Their contents do not establish the private engine's parser or ranking strategy. This project has no persistent index and does not call Greptile.

## Install and use

Requires Git 2.30+. Download the archive for your platform from [GitHub Releases](https://github.com/libterty/repo-context-review/releases), verify it with `SHA256SUMS` and `gh attestation verify`, unpack it and run `repo-context-review install user`. Or build it with `cargo install --git https://github.com/libterty/repo-context-review --tag v1.3.0 --locked`, which needs a Rust toolchain and a C compiler. The [README](../../README.md#install) has the exact commands. Pick one of the two install scopes, so the same project does not end up with two copies of the skill.

```bash
# For you, in every project. Run it from any directory.
repo-context-review install user

# Or inside the target Git project, for that project only.
repo-context-review install project
```

The installer creates a repo-context-review folder under [.agents/skills](https://developers.openai.com/codex/skills) and [.claude/skills](https://code.claude.com/docs/en/skills) of the chosen scope. Each folder holds SKILL.md and its references. `install user` also copies the binary into each folder's `bin/`. `install project` only writes documents, so the agent runs the `repo-context-review` on your PATH. It stops if a destination already exists. Project mode adds files to the project and does not commit them. To uninstall, remove only the folders you installed. To update, back up and move the old ones first.

### Use it in a conversation

These are Codex examples. In Claude Code use /repo-context-review. Replace origin/main with the branch you will merge into.

```text
$repo-context-review map Start from an API entry point and trace one write to the database. List the modules, data units and evidence. Do not write files.

$repo-context-review trace order.created Find the producers, consumers, schema and retry behavior. Point out which links are not confirmed.

$repo-context-review review --base origin/main Compare this branch. Check first whether changed APIs, database columns and events have consumers that were not updated.

$repo-context-review review --staged Review only the index and find the input that best reproduces the problem.

$repo-context-review review --worktree Check the tracked local changes. Report the number of untracked files separately.
```

### Collect leads from the terminal

You can run the binary without installing the skill. Change into the project first. The JSON is a set of leads. Reading the source is still up to you or the agent.

```bash
repo-context-review map
repo-context-review trace "order.created" --head HEAD
repo-context-review review --base origin/main --head HEAD
repo-context-review review --staged
repo-context-review review --worktree --focus services/orders --term order_id --limit 60
```

The scopes, filters and limits work as described under [Reading the JSON](#reading-the-json) and in the [JSON and CLI contract](../reference/json-and-cli.md). The analyzer needs no Greptile account, model key or external service, and it does not send code to a model. Use a trusted Git checkout: Git itself may run external filters or fetch missing objects, depending on its configuration. Through an agent, what it reads is handled by the agent's model settings. For a client project, check the allowed models and data first.

## The payment example

A synthetic Git project contains an unrelated function with the same name, an import alias, staged notes and a local edit to the API. A branch review should exclude the local edits.

```diff
 def payable_cents(items):
-    return sum(items)
+    return round(sum(items) / 100, 2)
```

1. **Start from the data definition.** docs/adr/004-payment.md line 1 states that both order lines and gateway amounts use integer cents.
2. **Confirm the path.** orders/api.py line 4 passes the order lines to checkout. orders/checkout.py line 1 imports payable_cents as due, and lines 4–5 send the result straight to the gateway as amount_cents. analytics/report.py defines its own function with the same name and is excluded.
3. **Prove the difference with an input.** For [125, 75], the value changes from integer 200 to float 2.0. A strict gateway could reject the call. A permissive gateway interpreting the value as cents could charge 1% of the expected amount. The code alone cannot show what a real payment processor did.
4. **Find the test gap.** The empty-order test still passes because 0.0 equals 0 in Python. Add a test at the gateway boundary asserting that amount_cents is 200 and its type is int.

The example was reviewed statically. The automated tests cover Git scopes, two-hop candidate discovery, renames, deletions, event searches across languages, fallback behavior, installation, mixed-stack detection and security review prompts. They do not measure defect recall on production projects.

## Reading the JSON

- Check the [component evidence](../../references/evidence.md) in `project_context` before attributing a framework or data store to a service. The manifest pass has its own coverage counters.
- For a non-empty change, use [security review prompts](../../references/security.md) to verify relevant controls and existing reports. The checks are pending until the reviewer examines the evidence.

- Check snapshot, old and changed first. Then inspect terms, other_file_hits, tests_or_docs and call_candidates_hop_1 and hop_2. A call candidate contains caller, callee, file and line. Prior commit IDs are starting points for research.
- Use --focus to prioritize a subtree and repeat --term for event names, SQL columns, routes or configuration keys. --limit changes the display count, not the scan budget.
- The binary extracts symbols from up to 60 changed files and uses up to 32 terms. It scans up to 5,000 candidate files, roughly 32 MiB and 512 KiB per file. Some generated files, common secret filenames, symlinks and binary files are skipped. Inspect coverage and verify blind spots separately.

## An example from a deployment configuration

The [akupara environment template](https://github.com/greptileai/akupara/blob/main/deploy/docker-compose/.env.example) sets HEADLESS_REVIEW_ENABLED. The [Compose file](https://github.com/greptileai/akupara/blob/main/deploy/docker-compose/docker-compose.yaml) passes .env to greptile-api. The [CLI documentation](https://www.greptile.com/docs/self-hosting/cli-reviews) also identifies that setting on the API. Changing the template alone does not establish that existing deployments picked up the setting. Verify the deployed version and effective flag without revealing unrelated secrets.
