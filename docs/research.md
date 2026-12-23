# From a one-line diff to a cross-file regression

[繁體中文](research.zh-TW.md) · [Installation and commands](../README.md)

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

Requires Git 2.30+. Download the archive for your platform from [GitHub Releases](https://github.com/libterty/repo-context-review/releases), verify it with `SHA256SUMS` and `gh attestation verify`, unpack it and run `repo-context-review install user`. Or build it with `cargo install --git https://github.com/libterty/repo-context-review --tag v1.2.0 --locked`, which needs a Rust toolchain and a C compiler. The [README](../README.md#install) has the exact commands. Pick one of the two install scopes, so the same project does not end up with two copies of the skill.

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

The scopes, filters and limits work as described under Reading the JSON and in the contract below. The analyzer needs no Greptile account, model key or external service, and it does not send code to a model. Use a trusted Git checkout: Git itself may run external filters or fetch missing objects, depending on its configuration. Through an agent, what it reads is handled by the agent's model settings. For a client project, check the allowed models and data first.

## The payment example

A synthetic Git project contains an unrelated function with the same name, an import alias, staged notes and a local edit to the API. A branch review should exclude the local edits.

```diff
 def payable_cents(items):
-    return sum(items)
+    return round(sum(items) / 100, 2)
```

1. The payment ADR states that both order lines and gateway amounts use integer cents.
2. The API calls checkout, which imports payable_cents as due. The gateway receives the result directly as amount_cents. The analytics module defines its own function with the same name.
3. For [125, 75], the value changes from integer 200 to float 2.0. A strict gateway could reject the call. A permissive gateway interpreting the value as cents could charge 1% of the expected amount. The code alone cannot show what a real payment processor did.
4. The empty-order test still passes because 0.0 equals 0 in Python. Add a test at the gateway boundary asserting that amount_cents is 200 and its type is int.

The example was reviewed statically. The automated tests cover Git scopes, two-hop candidate discovery, renames, deletions, event searches across languages, fallback behavior, installation, mixed-stack detection and security review prompts. They do not measure defect recall on production projects.

## Reading the JSON

- Check the [component evidence](../references/evidence.md) in `project_context` before attributing a framework or data store to a service. The manifest pass has its own coverage counters.
- For a non-empty change, use [security review prompts](../references/security.md) to verify relevant controls and existing reports. The checks are pending until the reviewer examines the evidence.

- Check snapshot, old and changed first. Then inspect terms, other_file_hits, tests_or_docs and call_candidates_hop_1 and hop_2. A call candidate contains caller, callee, file and line. Prior commit IDs are starting points for research.
- Use --focus to prioritize a subtree and repeat --term for event names, SQL columns, routes or configuration keys. --limit changes the display count, not the scan budget.
- The binary extracts symbols from up to 60 changed files and uses up to 32 terms. It scans up to 5,000 candidate files, roughly 32 MiB and 512 KiB per file. Some generated files, common secret filenames, symlinks and binary files are skipped. Inspect coverage and verify blind spots separately.

## JSON and CLI contract (1.0.0)

This section applies to repo-context-review 1.0.0 onward. Releases before 1.0.0 were a Python script with different names for the call-candidate and parse-error keys. There is no compatibility layer.

Every key below is either a **contract** key, which the version policy protects, or an **informational** key, which may change in any release. A key that is not listed is not part of the output.

### Top-level keys

| Key | Type | Appears | Class |
|---|---|---|---|
| `snapshot` | string | Always. `WORKTREE`, `INDEX` or a commit ID | Contract |
| `head` | string | Always. The commit ID of `--head` (default HEAD) | Contract |
| `old` | string | `review` only. The merge base for `--base`, otherwise the head commit | Contract |
| `shallow` | boolean | Always | Contract |
| `plan` | string | `--plan` other than `basic`. Currently only `advanced`. A missing key means `basic` | Contract |
| `untracked_count` | integer | The snapshot is `WORKTREE`: `map` and `trace` without `--head`, and `review --worktree` | Contract |
| `changed` | list of paths | `review` only. Shows at least 50 items even when `--limit` is lower | Contract |
| `tickets` | object | `review` with `--ticket` | Contract |
| `project_context` | object | Every run except a `review` with an empty diff | Contract |
| `security_review` | object | `review` with at least one changed file | Contract |
| `documents` | list of paths | Same as `project_context` | Contract |
| `entry_candidates` | list of paths | Same as `project_context` | Contract |
| `coverage` | counters | Same as `project_context` | Contract |
| `hunks_old_new` | object | `review` with at least one changed file | Contract |
| `before_scan` | counters | Same as `hunks_old_new` | Contract |
| `after_scan` | counters | Same as `hunks_old_new` | Contract |
| `prior_commits_for_changed_paths` | list of strings | `review` when at least one changed file was read. Each item is `<short id> <date>` | Contract |
| `prior_reverts_for_changed_paths` | list of reverts | Appears: `--plan advanced`, `review` when at least one changed file was read. Can be empty. Commits at or before `old` that touched a file that was read, newest first, whose subject or body has a revert or incident word. At most the newest 1,000 such commits are searched | Contract |
| `terms` | list of strings | Same as `project_context`. Can be empty. At most 32 | Contract |
| `other_file_hits` | list of hits | At least one term | Contract |
| `tests_or_docs` | list of hits | At least one term | Contract |
| `changed_file_hits` | list of hits | At least one term | Contract |
| `call_candidates_hop_1` | list of edges | At least one term | Contract |
| `call_candidates_hop_2` | list of edges | At least one term | Contract |
| `call_candidates_hop_1_name_matched` | list of edges | At least one term | Contract |
| `call_candidates_hop_2_name_matched` | list of edges | At least one term | Contract |
| `areas` | list of `[name, files]` | Same as `project_context`. At most 20, most files first | Informational |
| `base_tip` | string | `review --base` only. The commit ID of the base ref | Informational |

A `review` whose diff is empty stops after `changed`, with `tickets` if requested. It has none of the scan keys.

`prior_reverts_for_changed_paths` comes from local `git log` only. It reads the same paths as `prior_commits_for_changed_paths`: a deleted file and both names of a renamed file are searched at `old`, without following renames further back. A message matches when it has `revert`, `rollback`, `incident`, `hotfix` or `This reverts commit` as a whole word in any case, so `hotfixes`, `reverted` and `001_rollback_users` do not match, while a `hotfix/cart` branch name or a `rollback.sql` file name does. A match is a lead, not a finding: read each commit. In a shallow clone (`shallow` is true) only the commits that are present are searched.

`call_candidates_hop_1` lists the calls whose callee or caller matches a term, and `call_candidates_hop_2` the calls whose callee matches a name from the first 200 edges of hop 1. A term that is the name of a changed function or class is matched by its full path, such as `crate.git.Git.run` or `orders.pricing.payable_cents`, so a function of the same name in another module is not listed. A plain callee is resolved against the scopes around its caller. A name that stands for no function or class in the files read, such as a method call on a variable (`cart.total`) or a call into another package, is matched by its last segment. A term you give with `--term` or `trace`, and any other term, is matched by its last segment. Hop 2 matches the names that hop 1 found in the same way. `call_candidates_hop_1_name_matched` and `call_candidates_hop_2_name_matched` list the edges of each hop that were matched by their last segment only, in the hop's order, so every such edge among a hop's `items` is also in its list. A hop 1 edge whose callee or caller matched by full path is not listed. Verify these edges before you report impact: the name may stand for a different function. In each list, calls from production code come first, then calls from tests and fixtures (a test path, a `fixtures`, `__fixtures__`, `__mocks__` or `testdata` directory, or a caller inside a `tests` or `test` module). Within each of those two groups, hop 2 lists the edges matched by full path first, then those matched by their last segment only. `total` counts both.

`project_context` has `languages` (a list of `{name: string, files: integer, example: string}`), `manifests` (a list of paths), `signals` (a list of objects with the strings `kind`, `name`, `path` and `evidence`, plus an optional integer `line`) and `coverage` (counters). `security_review` has `status` (string), `checks` (a list of strings), `dependency_changes` and `deployment_changes` (lists of paths). `tickets` has `status` and `source` (strings), `checks` (a list of strings) and `items` (the ticket URLs).

### Shapes

| Shape | Form |
|---|---|
| List | `{"total": integer, "items": [...]}`. `total` counts everything found. `items` holds the first `--limit` of them |
| Hit | `[path: string, line: integer, match: string]`. The line number is 1-based |
| Edge | `[caller: string, callee: string, path: string, line: integer]`. The line number is 1-based |
| Hunks | `{path: [[[lo, hi], ...], [[lo, hi], ...]]}`. The first list holds the old line ranges, the second the new ones. Only the first `--limit` files are listed |
| Revert | `[commit: string, date: string, match: string]`. A short commit ID, the committer date as `YYYY-MM-DD`, and the first word or phrase that matched, lowercased |
| Counters | An object of integers. A nested `parse_errors` object holds one integer per language |

### Counters

A counter key either always appears or appears only once the event happened. A missing key means zero.

| Key | Appears |
|---|---|
| `coverage.regular_files` | Always |
| `coverage.filtered` | Always |
| `coverage.omitted_terms` | Always. Terms dropped beyond 32 |
| `coverage.changed_skipped` | `review` with at least one changed file. Can be 0 |
| `coverage.file_budget_skips` | At least one term. Candidate files beyond the 5,000-file budget. Can be 0 |
| `coverage.omitted_hits` | At least one term. Matching lines beyond the 3,000 kept. Can be 0 |
| `coverage.match_lines` | A term matched at least one line |
| `coverage.bytes` | A file was read for the term search |
| `coverage.scanned` | A file was read for the term search |
| `coverage.missing_or_link` | The term search met a missing file or a symlink in the working tree |
| `coverage.oversize` | The term search skipped a file over 512 KiB |
| `coverage.binary` | The term search skipped a file with a NUL byte |
| `coverage.budget_skips` | The term search skipped files after reading about 32 MiB |
| `coverage.non_utf8_paths` | At least one path is not valid UTF-8. Such paths print as U+FFFD |
| `coverage.long_terms_skipped` | An inferred term was longer than 200 characters and was dropped |
| `coverage.hunks_name_collisions` | Two paths printed the same name in `hunks_old_new`. Only the first is kept |
| `coverage.parse_errors` | A file failed to parse during the term search |
| `project_context.coverage.manifest_count` | Always |
| `project_context.coverage.manifest_skips` | Always. Manifests beyond the first 100 |
| `project_context.coverage.bytes` | A manifest was read |
| `project_context.coverage.scanned` | A manifest was read |
| `project_context.coverage.missing_or_link` | A file is missing or a symlink in the working tree |
| `project_context.coverage.oversize` | A manifest is over 512 KiB |
| `project_context.coverage.binary` | A manifest contains a NUL byte |
| `project_context.coverage.budget_skips` | Manifests were skipped after about 32 MiB |
| `project_context.coverage.invalid_json` | A `package.json` is not valid JSON |
| `before_scan.bytes` | A changed file was read on the old side |
| `before_scan.scanned` | A changed file was read on the old side |
| `before_scan.oversize` | A changed file on the old side is over 512 KiB |
| `before_scan.binary` | A changed file on the old side contains a NUL byte |
| `before_scan.budget_skips` | Files were skipped after about 32 MiB |
| `before_scan.parse_errors` | A changed file on the old side failed to parse |
| `after_scan.bytes` | A changed file was read on the new side |
| `after_scan.scanned` | A changed file was read on the new side |
| `after_scan.missing_or_link` | A changed file is missing or a symlink in the working tree |
| `after_scan.oversize` | A changed file on the new side is over 512 KiB |
| `after_scan.binary` | A changed file on the new side contains a NUL byte |
| `after_scan.budget_skips` | Files were skipped after about 32 MiB |
| `after_scan.parse_errors` | A changed file on the new side failed to parse |

`parse_errors` is a nested object that exists only after a file failed. It lists only the languages that failed, each with a count of at least 1. The languages are:

| Key | Files |
|---|---|
| `parse_errors.python` | `.py` |
| `parse_errors.typescript` | `.ts`, `.tsx`, `.mts`, `.cts` |
| `parse_errors.javascript` | `.js`, `.jsx`, `.mjs`, `.cjs` |
| `parse_errors.go` | `.go` |
| `parse_errors.rust` | `.rs` |

`coverage`, `before_scan` and `after_scan` count on their own. `project_context.coverage` never has `parse_errors`. A file that fails to parse yields no call candidates and no symbols from its syntax tree.

### CLI

Commands are `map`, `trace NAME`, `review` with exactly one of `--base`, `--staged` or `--worktree`, `install user` or `install project`, `sync-profiles [DIR]`, and `diagram [FILE]`. `--help` and `--version` print to stdout and exit 0.

| Flag | Meaning and rules |
|---|---|
| `--base` | `review` only. A ref. Compares the merge base with the head. Cannot be combined with `--staged` or `--worktree` |
| `--staged` | `review` only. The index against HEAD. Cannot be combined with `--worktree` or `--head` |
| `--worktree` | `review` only. Tracked files in the working tree against HEAD. Cannot be combined with `--head` |
| `--head` | A commit to inspect, default HEAD |
| `--term` | A search term, repeatable. Each term is at most 200 characters |
| `--ticket` | `review` only. A ticket URL, repeatable. At most 10 distinct URLs, each at most 2048 characters |
| `--focus` | A directory to list and scan first |
| `--limit` | Items per list, an integer from 1 to 200, default 24. It changes what is shown, not what is scanned |
| `--ascii` | `diagram` only. Draw with ASCII characters instead of box-drawing characters |
| `--plan` | `basic` (default) or `advanced`. `basic` prints the same bytes as no flag. `advanced` only adds keys, and only local data feeds them; it never removes or reshapes a `basic` key and never lowers a limit. Today it adds `plan`, and `prior_reverts_for_changed_paths` to `review` |

`map` and `review` take no name. `trace` needs one, and it counts as a term. `install`, `sync-profiles` and `diagram` cannot be combined with any inspection flag, `--plan` included. `--ascii` applies only to `diagram`; with any other command it exits 2.

| Limit | Value |
|---|---|
| Changed files read for symbols and hunks | 60 |
| Search terms | 32 |
| Candidate files searched | 5,000 |
| Bytes read per scan | about 32 MiB |
| Bytes per file | 512 KiB |
| Manifests read | 100 |
| Hits kept | 3,000 |
| Characters per term you give | 200 |
| Ticket URLs (--ticket) | 10, each at most 2048 characters |
| Items per list (--limit) | 1 to 200, default 24. `changed` shows at least 50 |
| Directories in `areas` | 20 |
| Commits searched for `prior_reverts_for_changed_paths` | 1,000 |

| Exit code | Meaning |
|---|---|
| 0 | Success, including `--help` and `--version` |
| 1 | The run failed, for example outside a Git repository, an unknown ref or a Git error |
| 2 | Invalid arguments. A message goes to stderr and nothing to stdout |

A term you give that is over 200 characters exits 2. An inferred term over 200 characters is dropped and counted in `coverage.long_terms_skipped`.

#### `diagram`

`diagram [FILE]` reads FILE, or standard input when FILE is omitted or `-`, and prints text. It prints no JSON and is outside the JSON contract; its flags, limits and exit codes are part of the CLI contract. The input is one bare Mermaid diagram or a Markdown file with fenced `mermaid` blocks (a fence opened by a line that is exactly three backticks and `mermaid`, closed by three backticks; an unclosed fence runs to the end of the input; a `mermaid` fence line inside a fence of another language is text, not a block). With any fence present, only the fenced blocks are drawn, in order, separated by a blank line. A leading UTF-8 BOM is ignored. It reads only the input: no files are written, and there is no network access. Every failure exits 1 with a message on stderr and nothing on stdout, including an unreadable file, input that is not UTF-8, empty input, an unsupported kind, a diagram over a limit, and a renderer panic (caught, never shown as `panicked`). A limit rejects the whole input before any block is drawn.

Only `flowchart`/`graph`, `sequenceDiagram` and `erDiagram` are drawn. Syntax is parsed leniently: what the renderer can draw is printed, even when Mermaid itself would reject it. Sequence diagrams ignore the terminal width and can be wide. Counts come from the renderer's own parser, before layout.

| Limit | Value |
|---|---|
| Input size | 64 KiB (65,536 bytes) |
| Mermaid blocks per input | 10 |
| Flowchart nodes, edges, subgraphs | 40, 50, 12 |
| Sequence participants, messages plus notes | 20, 100 |
| ER entities, relationships | 30, 60 |

Raising a `diagram` limit is a minor change; lowering one is a major change.

### Version policy

- **Major.** Remove or rename a key. Change the field order or the type of a hit or edge, or any other type. Change an exit code. Remove a flag or change what it means. Remove or rename a `--plan` level. Lower a limit.
- **Minor.** Add a key, a counter, a flag, a `--plan` level or a language. Raise a limit.
- **Patch.** Fixes that change none of the above.

Not part of the contract: whitespace and indentation, key order, ASCII escaping of non-ASCII characters, and the informational keys `areas` and `base_tip`. The order of the items within a list is not part of the contract either, unless the key's row in the table above states an order; the field order inside each hit and edge always is. Parse the output as JSON and read keys by name.

## An example from a deployment configuration

The [akupara environment template](https://github.com/greptileai/akupara/blob/main/deploy/docker-compose/.env.example) sets HEADLESS_REVIEW_ENABLED. The [Compose file](https://github.com/greptileai/akupara/blob/main/deploy/docker-compose/docker-compose.yaml) passes .env to greptile-api. The [CLI documentation](https://www.greptile.com/docs/self-hosting/cli-reviews) also identifies that setting on the API. Changing the template alone does not establish that existing deployments picked up the setting. Verify the deployed version and effective flag without revealing unrelated secrets.
