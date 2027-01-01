# JSON and CLI contract (1.0.0)

[繁體中文](json-and-cli.zh-TW.md)

This document applies to repo-context-review 1.0.0 onward. Releases before 1.0.0 were a Python script with different names for the call-candidate and parse-error keys. There is no compatibility layer.

Every key below is either a **contract** key, which the version policy protects, or an **informational** key, which may change in any release. A key that is not listed is not part of the output.

## Top-level keys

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
| `profile_rules` | object | `review` with at least one changed file. Since 1.4.0. The profile rules that cover the change, see below | Contract |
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

### Profile rules

`profile_rules` lists, for each project profile that applies to the reviewed repository, the IDs of the rules that cover the change. It follows [profile rules](../../references/evidence.md#profile-rules). `map` and `trace` do not have it, since a rule applies to a change.

| Field | Type | Meaning |
|---|---|---|
| source | string | Where the profiles came from. `installed`: the skill folder the binary runs from (`<skill>/bin/repo-context-review` reads `<skill>/references/projects/public/*/profile.md` and `<skill>/references/projects/secrets/*/profile.md`). `embedded`: the public profiles built into the binary, used when it does not run from an install, for example under `cargo run`. `given`: the file named by `--profile` |
| repositories | list of strings | The checkout's remotes (`remote.*.url` and `remote.*.pushurl` from `git config`), normalized as below, sorted, without repeats |
| profiles | list of objects | The profiles whose `repository:` line names one of the remotes, compared as canonical URLs (below), by path; every match is listed. Empty when none matched. With `--profile`, exactly that profile, whether it matches or not |
| unread | integer | Profiles that were skipped: a symlink, over 512 KiB, not UTF-8, unreadable, or beyond the first 100 by path. Their paths are not printed |

Each item of `profiles`:

| Field | Type | Meaning |
|---|---|---|
| profile | string | The path relative to the skill folder, such as `references/projects/public/floci/profile.md`, or the path given to `--profile` |
| repository | string or null | The declared repository that matched a remote, as its canonical URL in lower case, such as `https://github.com/floci-io/floci`. Null only with `--profile` when no remote matched |
| rules | integer | Distinct rule IDs in the profile |
| applicable | list of strings | IDs of the `active` rules that cover at least one changed path, in profile order. A rule without a valid `paths` covers every change. A renamed file counts under its old and its new path. Together, `applicable_by_path` and `applicable_by_default` hold the same IDs |
| applicable_by_path | list of strings | Since 1.7.0. The rules of `applicable` whose valid `paths` match a changed path, in profile order |
| applicable_by_default | list of strings | Since 1.7.0. The rules of `applicable` without a valid `paths`, which cover the change only by default, in profile order |
| not_active | list of `{id, status}` | Rules not applied because of their status: `pending`, `retired`, or `invalid` for an invalid or repeated `status` |
| invalid_fields | list of `{id, key, reason}` | Badges that were ignored. `id` is the rule ID, or empty for a `repository:` badge of the header whose value is not a canonical URL (`key` is then `repository` and `reason` is `invalid_value`), or, since 1.7.0, a `researched:` badge whose value is not a full SHA and a date (`key` is then `researched`). `key` is the field name, or null for an unknown key or a badge that is not `key: value`. `reason` is `invalid_value`, `repeated`, `unknown_key` or `malformed` |
| sections | list of `{heading, mentions_changed}` | Since 1.7.0. The profile's prose sections, in file order, so an agent can see which ones to read. A section is an ATX heading of level 2 to 6 (`##` to `######`) outside a fenced code block, as CommonMark defines it: up to three leading spaces, then the `#` run, then a space, a tab or the end of the line; it runs to the next heading of any level, `#` included, or the end of the file. The `# Title` line that carries the `repository:` badges is not a section. Rule topics are `##` headings too, so they are listed, and in a bilingual profile so are the headings of the second half. `heading` is the heading text without the `#` run and an optional closing run of `#` after a space or tab. `mentions_changed` is true when a line of the section, heading included, holds a changed path, a changed file's name or a `--term` value, compared case-sensitively with the word boundaries of the term search (`mod.rs` does not match inside `my_mod.rs`; non-UTF-8 paths are skipped). Only the first 32 distinct `--term` values and the UTF-8 paths of the changed files the review reads, with their file names, are compared: the first 60 changed files that are not skipped, those under `--focus` first, as for `hunks_old_new`. Changed files that are skipped (lockfiles, `.env`, secrets and the like) take none of those 60 slots but are still compared by path and file name, up to another 60 in path order; their content is never read. A mention of anything past those limits does not set it. Empty when the profile has no such heading |

Only rule IDs, section headings, field names and reason codes are printed, never rule or section text or the values in a profile, so a private profile's content stays out of the output, apart from its headings. A profile that did not match is not named. Only the `remote.<name>.url` and `remote.<name>.pushurl` keys are read. Each remote URL loses its query, fragment, user name, password and port, then a trailing `/` and `.git`. A path that still holds `?`, `#`, `@` or `:` is skipped. What is left gives two forms, both in lower case. `repositories` lists the repository path: `https://github.com/Owner/Repo.git`, `ssh://git@github.com/owner/repo` and `git@github.com:owner/repo.git` all become `owner/repo`; Azure DevOps remotes become `org/project/repo`, since `git@ssh.dev.azure.com:v3/org/project/repo` loses its `v3` segment and `https://org@dev.azure.com/org/project/_git/repo` its `_git` segment. Matching uses the canonical HTTPS URL: `https://github.com/owner/repo` for those GitHub forms, `https://dev.azure.com/org/project/_git/repo` for those Azure DevOps forms, and `https://<host>/<path>` on any other host. The `v3` and `_git` segments are recognized only on those two hosts; elsewhere they stay part of the path, so `https://git.example/org/_git/repo` is `org/_git/repo` and `https://git.example/org/_git/repo`. A profile matches when one of its `repository:` values equals one of these URLs, ignoring case; host and path must both be equal, so the same path on two hosts does not match. `ssh.github.com` (GitHub's SSH on port 443) is read as `github.com`, and a `.git` suffix is dropped in any case. Any other host, an SSH config alias such as `git@github-work:owner/repo` included, is compared as written: it matches only a profile that declares `https://github-work/owner/repo` as one of its `repository:` values. A `repository:` value must itself be a canonical HTTPS URL, as [profile rules](../../references/evidence.md#profile-rules) describes; any other value, such as the bare path `owner/repo`, never matches and is reported in `invalid_fields` when the profile is listed. Without `--profile`, profiles skipped because they did not match and hold such a value are counted in one line on stderr, `repo-context-review: N profiles skipped: repository header is not a canonical HTTPS URL; see references/evidence.md#profile-rules` (`1 profile` for one). Only the count is printed, never a path or value; the run still exits 0 and the JSON is unchanged. Local paths and `file://` remotes are skipped. A rule ID that appears twice in a profile, as in a bilingual one, counts once, with the fields of its first occurrence. Lines inside fenced code blocks are not read.

## Shapes

| Shape | Form |
|---|---|
| List | `{"total": integer, "items": [...]}`. `total` counts everything found. `items` holds the first `--limit` of them |
| Hit | `[path: string, line: integer, match: string]`. The line number is 1-based |
| Edge | `[caller: string, callee: string, path: string, line: integer]`. The line number is 1-based |
| Hunks | `{path: [[[lo, hi], ...], [[lo, hi], ...]]}`. The first list holds the old line ranges, the second the new ones. Only the first `--limit` files are listed |
| Revert | `[commit: string, date: string, match: string]`. A short commit ID, the committer date as `YYYY-MM-DD`, and the first word or phrase that matched, lowercased |
| Counters | An object of integers. A nested `parse_errors` object holds one integer per language |

## Counters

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

## CLI

Commands are `map`, `trace NAME`, `review` with exactly one of `--base`, `--staged` or `--worktree`, `install user` or `install project`, `sync-profiles [DIR]`, `list-profiles [DIR]`, `diagram [FILE]`, `check-draft [FILE]`, `check-findings FILE` and `kb-check [FILE]`. `--help` and `--version` print to stdout and exit 0.

| Flag | Meaning and rules |
|---|---|
| `--base` | `review` and `check-draft`. For `review`, a ref: compares the merge base with the head, and cannot be combined with `--staged` or `--worktree`. For `check-draft`, optional since 1.7.0: the full SHA of a commit to look names up in as well |
| `--staged` | `review` only. The index against HEAD. Cannot be combined with `--worktree` or `--head` |
| `--worktree` | `review` only. Tracked files in the working tree against HEAD. Cannot be combined with `--head` |
| `--head` | A commit to inspect, default HEAD. For `check-draft`, required: the full SHA of the reviewed commit |
| `--term` | A search term, repeatable. Each term is at most 200 characters |
| `--ticket` | `review` only. A ticket URL, repeatable. At most 10 distinct URLs, each at most 2048 characters |
| `--focus` | A directory to list and scan first |
| `--limit` | Items per list, an integer from 1 to 200, default 24. It changes what is shown, not what is scanned |
| `--ascii` | `diagram` only. Draw with ASCII characters instead of box-drawing characters |
| `--kind` | `check-draft` only, and required there. Since 1.6.0. `summary` or `review`: which body FILE is |
| `--kb` | `check-draft` and `check-findings` only. Since 1.9.0. A file: the saved standard output of [`repo-context-review-kb`](#repo-context-review-kb). The draft fails when it repeats or points at an item the knowledge base returned; see [`check-draft`](#check-draft). With `check-findings`, which takes one `--kb` per saved output, the free text fields fail when they hide or repeat text of one and the evidence citations must name its items; see [`check-findings`](#check-findings). `check-draft` takes one. `-` reads it from standard input, only for `check-draft` and only when the draft is a file; `check-findings --kb -` exits 2. With any other command it exits 2 |
| `--profile` | `review` only. Since 1.4.0. A profile file, relative to the current directory. Only this file is read for `profile_rules` and no profile is looked up by remote. It must be a regular file (not a symlink) of at most 512 KiB in UTF-8, or the run exits 1. It is read only when the review has a changed file |
| `--kb-request` | `map`, `trace`, `review` only. Since 1.9.0. Prints the knowledge base request instead of the report; see [`--kb-request`](#--kb-request). With any other command it exits 2 |
| `--status` | `kb-check` only. Since 1.9.0. An integer from 100 to 599: the HTTP status of the answer. Give this or `--transport-error` |
| `--transport-error` | `kb-check` only. Since 1.9.0. An integer from 1 to 255: the exit code of the transport when it got no answer. The answer is then not read |
| `--request` | `kb-check` only. Since 1.9.0. The request body file (at most 64 KiB) the answer is for. Give this or `--revision`, not both |
| `--revision` | `kb-check` only. Since 1.9.0. The full SHA, in lower case, of the revision the request named |
| `--use` | `kb-check` only. Since 1.9.0. `internal` (default) or `outward`: which request the answer is for |
| `--plan` | `basic` (default) or `advanced`. `basic` prints the same bytes as no flag. `advanced` only adds keys, and only local data feeds them; it never removes or reshapes a `basic` key and never lowers a limit. Today it adds `plan`, and `prior_reverts_for_changed_paths` to `review` |

`map` and `review` take no name. `trace` needs one, and it counts as a term. `install`, `sync-profiles`, `list-profiles` and `diagram` cannot be combined with any inspection flag, `--plan` included. `--ascii` applies only to `diagram`; with any other command it exits 2. `--kb-request` counts as an inspection flag: it applies only to `map`, `trace` and `review`. `--profile` applies only to `review`; with `map` or `trace` it exits 2. `check-draft` takes only `--kind`, `--head`, `--base`, `--kb` and a file; any other flag exits 2, and `--kind` with any other command exits 2, as does `--kb` with any command but `check-draft` and `check-findings`. `kb-check` takes only `--status`, `--transport-error`, `--request`, `--revision`, `--use` and a file; those five flags with any other command exit 2. `check-findings` takes only `--kb` and a file, which is required (it never reads standard input); any other flag with it exits 2.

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
| Profile files read for `profile_rules` | 100, each at most 512 KiB |
| Changed paths compared for `sections[].mentions_changed` | 60 read and 60 skipped, with their file names, plus the 32 search terms |

| Exit code | Meaning |
|---|---|
| 0 | Success, including `--help` and `--version` |
| 1 | The run failed, for example outside a Git repository, an unknown ref or a Git error |
| 2 | Invalid arguments. A message goes to stderr and nothing to stdout |

A term you give that is over 200 characters exits 2. An inferred term over 200 characters is dropped and counted in `coverage.long_terms_skipped`.

### `--kb-request`

Since 1.9.0. `map`, `trace` and `review` accept `--kb-request`. It prints one JSON document instead of the report: the requests that the transport script sends to a knowledge base service. The binary reads a local config file and Git, and nothing else. It opens no connection and never reads the token file, so the network code lives in the script ([`repo-context-review-kb`](#repo-context-review-kb)), not here. Without a config file it prints `{"enabled": false}`, and every command without the flag prints what it printed before.

**Config.** Two fixed places: the user's `${XDG_CONFIG_HOME:-~/.config}/repo-context-review/kb.json` (a relative or empty `XDG_CONFIG_HOME` is ignored) and the administrator's `/etc/repo-context-review/kb.json`. The user's file is looked for only when `HOME` is an absolute path to an existing folder; an unset, empty or relative `HOME` means no user config (the password database is never asked), so the client stays off: the administrator's file can only switch it off or limit the endpoints, never switch it on. The owner of that folder is the trusted user besides root: the binary cannot compare it with the current user id, so through the script `HOME` is always a folder the current user owns, or empty. Run directly, the binary follows `XDG_CONFIG_HOME` and `HOME`; through [`repo-context-review-kb`](#repo-context-review-kb), the user's file is always `~/.config/repo-context-review/kb.json` of the home directory in the password database, and `XDG_CONFIG_HOME` is not honoured. No environment variable and no file of the reviewed repository names an endpoint or a credential. A config is refused, and the client stays off with `reason` `config_rejected`, when:

- it is a symlink or not a regular file;
- its owner is neither root nor the owner of the home directory, or group or others can write it or its directory;
- its resolved path is inside the reviewed repository or inside a project install of the skill (`.claude/skills/repo-context-review`, `.agents/skills/repo-context-review`), or inside any Git work tree (another checkout could be named through the environment; a `GIT_CEILING_DIRECTORIES` in it does not hide one);
- the endpoint is not `https` (plain `http` is allowed for `localhost`, `127.0.0.0/8` and `::1`), has a user name or password, a query or a fragment;
- `token_file` is not an absolute path to a regular file that only its owner can access, or is inside any Git repository;
- a key is unknown or a value is out of range.

The administrator's file takes `{"disabled": true}`, which switches the client off (`reason` `admin_disabled`), and `{"allowed_endpoints": [...]}`, exact endpoint strings, outside which it stays off (`reason` `endpoint_not_allowed`). The user's file cannot override either. An administrator's file that fails the same trust rules also switches the client off. Windows is not supported: a config there is always refused.

**Turning it off.** Delete the user's `${XDG_CONFIG_HOME:-~/.config}/repo-context-review/kb.json`, and the client is off again: the output is `{"enabled": false}`. An administrator switches it off for everyone with `{"disabled": true}` in `/etc/repo-context-review/kb.json`, or by deleting that file along with the users' files. Nothing else is stored: the binary keeps no state, and the token file is yours to delete.

The user's file has these keys, and no others:

- `endpoint`: the base URL of the service, without a route such as `/v1`: the transport script drops one trailing `/` and appends `/v1/query`
- `token_file`: the absolute path of the file that holds the token. Only its mode and place are checked
- `repos`: an object from a remote URL, as Git's `insteadOf` rewriting leaves it (the output of `git remote get-url`), to `{org, provider_instance, repository, paths}`. `paths` is required: a non-empty list of absolute paths, the top-level folders of the checkouts you trust to use this mapping. A mapping without it makes the whole file refused
- `recipients_model`: the `{provider, region}` of the model that receives the result. It is the only recipient sent
- `audiences`: `{internal, outward}`. `internal` is the audience of the agent's own queries, usually `self`. `outward`, optional, is the audience of the query for text that goes into a pull request
- `deadline_ms`: optional, 1 to 60000, default 5000
- `max_excerpt_chars`: optional, 1 to 32000. Left out, the service's default applies

**Output when the client is on.** `enabled` (true), `endpoint`, `token_file` (the path), `deadline_ms`, `requests` and `gaps`. Each item of `requests` is `{use, body}`: `use` is `internal`, and for `review` also `outward` when the config has an outward audience; `body` is a `query-request/v1` document. When the client is off, the output is `{"enabled": false}`, with `reason` and `detail` added when a config exists but is not used.

**What a request holds.** Everything comes from the config and from Git, never from the agent's words: the repository (the config entry for a remote of this checkout), the revision, the audience, the recipient and the limits. `objects` are changed file paths and names that exist at that revision, at most 50. A name is sent only when a file that the review would read (not `.env*` or keys, not binary, not over 512 KiB) has it at that revision as a whole word: `charge` is not found in `discharge_ledger`. Never sent: the SHA of a head that is not yet in the default branch, a name that only the head has, and paths the review skips. For `map`, `trace`, `review --staged` and `review --worktree`, a head that is already in the default branch is its own merge base, so its SHA is sent as the revision below. `review --base` sends the merge base it computes from the base and the head instead: for `review --base <sha>~1 --head <sha>` that is `<sha>~1`, even when `<sha>` is already in the default branch.

- `map`: `objects`: each `--term` that a file the review does not skip has at the revision, as `symbol`; none without `--term`. The request has a fixed text about modules and ownership
- `trace`: `objects`: the name and each `--term` that `git grep` finds as a whole word in a file the review would read at the revision, as `symbol`
- `review --base`: `objects`: changed files that exist at the merge base as `file`; the declarations on their changed lines there, and each `--term` found there, as `symbol`
- `review --staged`, `--worktree`: `objects`: same as above, for the changes against the revision

**The revision.** For `map`, `trace`, `review --staged` and `review --worktree` it is the merge base of the inspected revision (the head, `--head`, else `HEAD`) with the default branch of the mapped remote: the commit that `refs/remotes/<name>/<default>` had at the last fetch or push, where `<default>` is the target of the symbolic ref `refs/remotes/<name>/HEAD`. A head that is already in that branch is its own merge base, so its SHA is the revision sent. Nothing else is sent, not even a head that another remote-tracking branch has: a local ref cannot show what a server holds, so only the default branch counts. `review --base` uses the merge base it already computes, and that commit must be in the default branch. If `refs/remotes/<name>/HEAD` is missing, run `git remote set-head <name> --auto` (a clone sets it; `git remote add` does not). Git runs with replace objects off for this and without the caller's Git environment (every inherited `GIT_*` variable, such as `GIT_DIR`, `GIT_CONFIG_COUNT` with `GIT_CONFIG_KEY_<n>`, or `GIT_CONFIG_PARAMETERS`, is removed, so an `insteadOf` there cannot make this checkout look like another repository), so `refs/replace/` cannot change history, and a `.git/info/grafts` file, which can fake ancestry, makes the revision not synchronized.

**Trusted checkouts.** A mapped remote selects its repository only in a checkout whose top-level folder (`git rev-parse --show-toplevel`, so running from a folder inside the checkout counts as running from it) is in the `paths` of every entry of `repos` that a fetch or push URL of any of its remotes matches. Both sides are compared after resolving symlinks; a path that does not exist trusts nothing. A linked worktree (`git worktree add`) has its own top-level folder, so list it too. The Git directory found from the current folder must also be the one the top-level folder reads (`git rev-parse --absolute-git-dir` there, resolved): a repository whose `core.worktree` names a trusted folder is refused, and a folder whose `.git` file points into a trusted repository keeps its own top-level folder, which is not in `paths`. The top-level folder and the Git directory are found from the current folder once, in one `git rev-parse --show-toplevel --absolute-git-dir`, and every later Git command runs in that resolved top-level folder. Elsewhere the request is not built and the gap is `kb_checkout_not_trusted`: a remote URL alone, which a checkout copied from an untrusted source can set in its own `.git/config`, never selects a repository.

Only the mapped remote counts: its fetch URL is in `repos` and every push URL it has is the same repository. A remote with only a mapped `pushurl` is not mapped. The URLs compared are the ones Git uses (`git remote get-url`), with `insteadOf` and `pushInsteadOf` applied. The revision is not synchronized when:

- any fetch refspec of any remote, the mapped one included, has a destination that could write the default-branch ref or `refs/remotes/<name>/HEAD` (a write through that symref moves the default branch): each destination is matched against both with `*` standing for any text, ASCII case-insensitively (`Origin` and `origin` are one ref on a case-insensitive file system), and a destination that cannot be read counts as a match. Only two refspecs of the mapped remote are let through: `refs/heads/*` into `refs/remotes/<name>/*`, and `refs/heads/<default>` into `refs/remotes/<name>/<default>`;
- `.git/info/grafts` exists;
- `git remote` lists a remote that has no `remote.<name>.url` in the Git config (for example only a `fetch` or a `pushurl`), or `.git/remotes` or `.git/branches` holds any file, because those legacy definitions can fetch from anywhere and `git remote` does not list them;
- there is no `refs/remotes/<name>/HEAD`, or the ref it names does not exist.

The default-branch ref can still be stale, forced by a hostile local configuration, or made to point at another branch by `git remote set-head <name> <branch>` (a plain command that makes that branch count as the default), and a push or fetch that Git does outside these settings (for example `git push <url>`) is not seen; the binary cannot ask the service. A `--term` that has a control character (a newline, a tab, NUL) is skipped. Otherwise `requests` is empty and `gaps` says why. Each gap is `{code, message}`:

- `kb_not_synced`: there is no trusted default-branch ref for the revision, or the revision is not in it. Fetch, run `git remote set-head <name> --auto`, or push to the default branch, then ask again
- `kb_repo_not_mapped`: no remote of the checkout is in `repos`
- `kb_repo_ambiguous`: the mapped remotes stand for different repositories
- `kb_checkout_not_trusted`: the checkout's top-level folder is not in the `paths` of its remote's mapping
- `kb_nothing_to_query`: no file or name exists at that revision
- `kb_objects_truncated`: more than 50 objects, or more than 50 changed files; only the first 50 are in the request, files first, so the declarations and names after them are left out; also when more than 51 distinct `--term` values are given, since only the first 51 are searched

### `kb-check`

Since 1.9.0. `kb-check (--status N | --transport-error CODE) (--request FILE | --revision SHA) [--use internal|outward] [FILE]` reads the answer of the knowledge base from FILE, or from standard input when FILE is omitted or `-`, and prints one JSON document: what the agent may use, and a gap for everything it may not. The transport script passes the HTTP status as `--status`, or, when the call got no answer, the exit code of `curl` as `--transport-error` (1 to 255; the answer is then not read). It reads the answer and the request file, nothing else: no config, no token, no network, and it writes no file, so a run leaves nothing behind that a later run could trust.

It exits 0 for every answer, however broken, so the agent can always go on with the local report; the result says what happened. It exits 2 only for wrong arguments: neither or both of `--status` and `--transport-error`, neither or both of `--request` and `--revision`, a `--revision` that is not a full SHA in lower case, a `--request` file that cannot be read, is larger than 64 KiB, is not a JSON object or has no `revision` (a full SHA), an `as_of` that is not a real time written `YYYY-MM-DDTHH:MM:SSZ`, or a `max_excerpt_chars` that is not a positive integer. It takes no other flag.

**The request.** `--request FILE` is the request body that `--kb-request` printed (the `body` of one item of `requests`). The answer is checked against its `revision`, its `repo`, its `as_of` and its `max_excerpt_chars` (at most 32000, the service's limit; when the request names none, or there is no request file, 4000, the service's default). With `repo` (`org`, `provider_instance`, `repository`, as `--kb-request` prints it), an item whose `evidence.scope` names another org, provider instance or repository is dropped, as a defence in depth against an answer for another repository; a `repo` that is present but incomplete exits 2, and a request file without `repo` skips this check. `--revision SHA` stands for a request with only a revision, so there is no repository to compare and nothing is dropped for it. `--use` says which request the answer is for.

**Output.** One document with these keys:

- `status`: `ok` (usable, no gap), `partial` (usable, with at least one gap) or `failed` (nothing from the answer is usable)
- `gaps`: a list of `{code, message}`. The message is written by this tool; text of the answer never appears in a gap, and no gap has a count
- `items`: the items that passed, in the order of the answer; empty when `status` is `failed`
- `revision`: the revision of the answer, only when the answer has one and it is the revision asked for
- `snapshot`: `{generation}` of the answer, only when the answer names a snapshot

Each item has `use`, `evidence_id`, `object` (`type`, `native_id`, `revision`, and `fragment` when there is one), `locator`, `sensitivity`, `recorded_at`, `reason`, and, when present, `excerpt` and `excerpt_withheld`. Nothing else of the evidence is kept: no scope, tenant, binding or ACL data. `use` is `outward` only when `--use outward` was given, the item has its excerpt, its `sensitivity` is `public` and its `reason` is a direct hit (`requested_object`, `text_match` or `recent`): only such an item may be quoted in text that goes into a pull request, since every reader may see it. Every other item, a `confidential` or `internal` one included, is `internal`. Any other reason is always `internal`, whether `relation` (the evidence a link points to, while the link itself may come from evidence that is not public), one a later service version adds, or `other`. `sensitivity` is `public`, `internal`, `confidential` or `restricted`; any other value is read as `restricted`, and a `restricted` item keeps its locator and loses its excerpt. `reason` and `excerpt_withheld` are lower-case names (`text_match`, `relation`, `recipient`); any other text becomes `other`. An `excerpt` is an opaque string: it is never read as an instruction and is not changed, except that an excerpt over the budget is dropped. The budget is `max_excerpt_chars` (at most 32000; 4000 when the request has none) characters for all excerpts together, in the order of the items; the first excerpt that does not fit and every one after it is dropped whole, never cut.

**What fails, and the gap.** Each failure below has exactly one gap, no items, and exit 0.

- `kb_unavailable`: a transport error (connection refused, timeout, any other), or HTTP 408, 500, 502, 503 or 504, or a 200 whose gaps include `deadline_exceeded` (the service ran out of time; whatever else came with it is not used)
- `kb_access_denied`: HTTP 401, 403 or 404, or an `error/v1` body with `unsupported_audience`. A missing repository looks the same as a refused one on purpose, and nothing is inferred about which it was
- `kb_version_mismatch`: HTTP 400 with an `error/v1` body (`schema`, and `error` with `code` and a `message`) whose code is `unsupported_schema_version`, or a 200 whose `schema` is not `query-response/v1`
- `kb_quota_exhausted`: HTTP 429. The tool does not retry, and neither should the agent in the same run
- `kb_bad_response`: any other status, an HTTP 400 whose body is not an `error/v1` as above, or an answer that cannot be read, is larger than 4 MiB, is not a JSON object, has no `schema`, lacks or mistypes `snapshot`, `complete`, `gaps` or `items`, or has a `revision` that is not a full SHA
- `kb_revision_mismatch`: the answer is for another revision than the one asked about

**What is dropped from a 200.** The answer's gaps `policy_changed`, `snapshot_unavailable` and `snapshot_fenced` mean the answer cannot be trusted, wherever they stand in the list: they pass through as `kb_policy_changed`, `kb_snapshot_unavailable` and `kb_snapshot_fenced`, `status` is `failed`, and every item is dropped. Otherwise each item is checked alone and dropped whole when:

- it is not an object or has no evidence;
- its object is a commit, file or symbol at another revision than the one asked about;
- its evidence does not say `schema` `evidence/v1`, or lacks or malforms a field that `evidence/v1` requires of its provenance, permissions or retention (`scope`, `binding`, `source`, `content_digest`, `retrieved_at`, `valid_from`, `acl_version`, `acl_checked_at`, `policy_epoch`, `retention`, and `event_time` unless the object is code); these fields are checked and not kept;
- with an `as_of` in the request, its `recorded_at` or `valid_from` is after it, or its `valid_to` is at or before it (the validity window is half-open: `valid_to` itself is already outside);
- its `valid_to` is before its `valid_from` (with or without an `as_of`);
- its `evidence_id`, timestamp (a real UTC time: month 1 to 12, a day that exists in that month and year, hour 0 to 23, minute and second 0 to 59), locator (an `http` or `https` URL of at most 2048 characters with a host, no credentials and no whitespace or control characters), object type, native ID (at most 1024 characters), revision or sensitivity is missing, empty, not what the contract allows, or has a control character;
- its `excerpt` is not a string.

Only the first 200 items are read. When anything is dropped the result has one `kb_items_dropped` gap, with no count and no reason, since either could tell more than the items would; when an excerpt was dropped for the budget, `kb_excerpt_over_limit`. The answer's own gaps pass through with a `kb_` prefix when this tool knows them (`kb_partial_history`, `kb_excerpt_withheld`, `kb_relations_unavailable`, `kb_relations_truncated`, `kb_item_unavailable`, `kb_permission_unverified`). The last two keep the items: the service returns only items that passed its second permission check, so `kb_permission_unverified` means some other data in the repository could not be verified and was left out by the service, and `kb_item_unavailable` means it left out an item it could not read. Any other gap name, which a later version of the service may add, becomes one `kb_gap_unrecognized` and is never repeated, and `complete: false` with no gap at all is `kb_incomplete`. With `status` `partial` the items may be used, with the gaps said next to them.

Fields it does not know, a `snapshot` with more than `generation`, and reasons such as `relation` are accepted and ignored.

| Limit | Value |
|---|---|
| Answer size read | 4 MiB, more is `kb_bad_response` |
| Request file | 64 KiB |
| Items read | 200 |
| Gap names kept | 64 (every name is checked for the three that drop all items) |
| Excerpt characters | the request's `max_excerpt_chars`, at most 32,000, for all items together; 4,000 when the request has none |

### `repo-context-review-kb`

Since 1.9.0. `repo-context-review-kb` is the transport script that `install user` puts in each skill's `bin/` on macOS and Linux (Windows and systems without `/bin/bash`, such as NixOS, are not supported). It is the only part that opens a connection to the knowledge base; the binary stays offline. Give it the arguments you would give `repo-context-review` for `map`, `trace NAME` or `review`:

```bash
repo-context-review-kb review --base main
```

Run it by its path, never as `bash repo-context-review-kb`: its first line is `#!/bin/bash -p`, which starts bash in privileged mode, so exported functions (`BASH_FUNC_curl%%`, which would shadow `curl` and receive the token), `BASH_ENV`, `ENV` and `SHELLOPTS` (`xtrace` would print the token) from the caller never apply. `bash <script>` skips that line, and with it the protection, unless it is `bash -p <script>`.

It runs `repo-context-review <the same arguments> --kb-request` in the current directory, with only the `repo-context-review` beside the script (a symlink to the script is followed to its target first); without it the script exits 1. The endpoint, the token file and the requests come only from that output. Unlike the other two scripts, it takes neither `REPO_CONTEXT_REVIEW` nor PATH into account: the reviewed repository can shape the agent's environment (for example `.envrc` or agent settings), and a substituted binary could print a plan with another endpoint, past the administrator's `allowed_endpoints`, while a substituted `curl` would receive the token. So the script sets `PATH` to `/usr/bin:/bin:/usr/sbin:/sbin:/opt/homebrew/bin:/usr/local/bin` before it runs anything, unsets `CURL_HOME`, `BASH_ENV`, `ENV`, `CDPATH`, `GLOBIGNORE`, `EXECIGNORE` and `BASH_COMPAT`, and turns tracing off. It runs the binary (for `--kb-request` and every `kb-check`) with `HOME` set to this user's home directory from the password database (`~name`, not `$HOME`; when there is no usable home, such as a user name with `@`, no entry, or a folder that is missing or not the user's, `HOME` is empty, so no user config is found and the client stays off, since the administrator's file cannot switch it on) and without `XDG_CONFIG_HOME`, so the caller cannot point the binary at another config. It also unsets every `GIT_*` variable before the binary runs; a normal checkout needs none, and they could make it look like another repository. The rest of the binary's environment stays. Temporary files go under `/tmp`, never the caller's `TMPDIR`, so an answer never lands in the reviewed repository. It runs `jq` with `HOME=/nonexistent`, so a `~/.jq` cannot redefine its builtins, and `curl` with an empty environment apart from that `PATH`: no `SSL_CERT_FILE`, `CURL_CA_BUNDLE`, `SSLKEYLOGFILE`, `HOSTALIASES`, `LOCALDOMAIN`, `RES_OPTIONS` or proxy variable reaches it. `curl` therefore trusts only the system certificate store; a private CA is not supported yet. No environment variable, argument or file of the reviewed repository names a URL or a token, and the script adds `--kb-request` itself, so passing it is a usage error.

**Off.** When the plan says `"enabled": false`, the script prints the binary's output unchanged and exits 0. It starts no `curl`, reads no token and creates no temporary file. When the plan has no request (only `gaps`, such as `kb_not_synced`), it prints them the same way as below with an empty `results` and sends nothing.

**On.** For each item of `requests`, in order, it sends one `POST <endpoint>/v1/query` (one trailing `/` of the endpoint dropped) with the `body` as `application/json` and `Authorization: Bearer <token>`, then runs `repo-context-review kb-check --status <code> --request <body file> --use <use> <answer file>`, or `--transport-error <curl exit code>` when no answer arrived. `kb-check` is the only reader of the answer: the script never looks inside it. A transfer that ends without a usable status counts as `--transport-error 1`. It calls `curl` with:

- `-q` first, so `~/.curlrc` is not read, and `--config -`: the header comes on standard input from the shell's `printf` builtin
- `--proto =https`, or `--proto =http` only for an `http://` endpoint on `localhost`, `127.x.x.x` or `[::1]`; any other endpoint is refused with a gap and nothing is sent
- `--max-redirs 0` and no `--location`: a redirect is an answer, which `kb-check` reports as `kb_bad_response`
- `--noproxy '*'`: no proxy, from the environment or elsewhere
- `--max-time` of `deadline_ms` plus one second
- `--max-filesize 4194304`: an answer over 4 MiB is not used; with a status it is `kb_bad_response`, without one `kb_unavailable`
- no `--fail`, since `kb-check` needs the status and the body of every answer; `--globoff` and `--tlsv1.2`

**The token.** `token_file` must be an absolute path to a regular file (not a symlink) that you own, with no access for group or others and no ACL, holding one token: 1 to 512 printable ASCII characters with no space, `"` or `\`, and at most one trailing newline. Otherwise nothing is sent and the output has a `kb_token_rejected` gap. The token never goes into an argument list, the environment of a child process, a file, a log or the output. Each run uses its own `mktemp -d` directory with umask 077 for the request and answer files, removed on exit, on failure and on interrupt.

**Output.** One JSON object:

- `enabled`: `true`
- `gaps`: the plan's `gaps`, plus `kb_endpoint_rejected` or `kb_token_rejected` when the script refused to send. Each is `{code, message}`
- `results`: one `{use, result}` per request sent, in plan order. `use` is the request's `internal` or `outward`; `result` is the `kb-check` output for its answer, unchanged

**Exit codes.** 0 for every outcome of the knowledge base, including no answer, a refused endpoint or token, and a missing `curl` (each request then gets `kb-check --transport-error 127`, so `kb_unavailable`): the agent always delivers the local report. 2 for a usage error: no command, a command other than `map`, `trace` or `review`, `--kb-request` among the arguments, or a usage error of the binary, whose exit code is kept. 1 when `jq` is missing, there is no binary beside the script, the binary fails, or its output is not a plan. The script needs bash, `jq`, and `curl` to send.

### `diagram`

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

### `check-draft`

Since 1.6.0. `check-draft --kind summary|review --head SHA [--base SHA] [--kb FILE] [FILE]` reads FILE, or standard input when FILE is omitted or `-`, and checks that it is a PR summary or a code review body in the posted shape of [the writing guide](../../references/writing.md#posted-review). It prints no JSON and is outside the JSON contract; its flags, limits and exit codes are part of the CLI contract. It reads the input and, since 1.7.0, the repository in the current directory at `--head` and `--base`: no files are written, and it makes no network request of its own (for a partial clone, see below). It checks shape, not whether the content is right.

- Both kinds: `<details>` and `</details>` balance, and every code fence is closed (a fence indented four spaces or more is indented code, not a fence); each `</summary>` is followed by a blank line and each `</details>` follows one; sections are collapsed, except the code review's `Diagram`; only the tags `details`, `summary`, `code`, `b`, `sub`, `br`, `pre`, `a`, `dl`, `dd` outside code; every `github.com/…/blob/` link is pinned to a full SHA; no em dash in prose or Mermaid; no requester-only text in prose outside inline code and link targets (`P0`, `P1`, `P2`, a line starting `Coverage:`, the report keys such as `call_candidates_hop_1` as whole words); the last non-blank line, outside any code block, is exactly the marker for the kind and `--head`: `<!-- repo-context-review summary sha=<--head> -->` or `<!-- repo-context-review review sha=<--head> -->`. A missing, stale or other-kind marker is one problem line that names the marker to add.
- `summary`: starts with `### PR summary`, then a purpose line; one to three change-type labels and one review-time label before the first section; top-level sections `Description` (with at least one bullet), `Merge Risk`, optional `High-Level Assessment`, `Files changed (N) <code>+A / -D</code>` (not empty), in that order; `Merge Risk` has a level and the sections `Blast radius`, `Behavioral complexity` and `Potential damage`, each with a level, its `💥`, `🧩` or `🩹` tag and evidence bullets, and ends with an `Assessed commit` link to `https://github.com/<owner>/<repo>/commit/<--head>`.
- `review`: starts with `### Code review`, then the three severity badges; each count equals the numbered findings under that severity heading, and a heading with no findings is absent; each finding has a category and a `Fix prompt` section whose `text` block has `Issue`, `Focus lines` and `Recommended fix` lines, each followed by text (`Focus lines` by at least one `- ` item); one `**Confidence Score: N/5**` line, where, since 1.8.0, `(5/5 once CI passes)` may follow `N/5` inside the bold only on a 4/5 with all three counts at 0, and a review with all three counts at 0 that scores below 5 has text after the closing `**` naming what capped it; a `<details open>` `Diagram` section with a `mermaid` block, or a `No diagram:` line; the last line before the marker, outside any code block, is the `Reviewed commit` link to `https://github.com/<owner>/<repo>/commit/<--head>`.

On a pass it prints nothing and exits 0. When the body has a problem it prints one line per problem on stderr, nothing on stdout, and exits 1; an unreadable file, input that is not UTF-8 and empty input also exit 1. `--kind` is required, and `--head` must be a full commit SHA (40 or 64 hexadecimal digits); `--base`, since 1.7.0, is optional and must be a full commit SHA too; otherwise it exits 2. An empty `--head` or `--base`, such as an unset shell variable, is not a full SHA and exits 2 as well; it is not treated as an omitted flag.

Since 1.7.0, after those checks it looks up the backticked names of the body in the commit `--head` of the repository in the current directory. A name is the text of an inline code span, without a trailing `()`, `:LINE`, `:LINE-LINE` or `#Lx-Ly`, that has only ASCII letters, digits and `_ . / : @ $ -`, has a `/`, `.`, `_` or `::` or is camelCase, and is not a URL, a flag such as `--head`, a number or version, or a commit SHA. Spans in fenced code blocks and in a `Fix prompt` section are skipped, because a fix often names code that does not exist yet. A name is found when a file path at that commit contains it, or `git grep -F` finds it in a file there (for `a::b`, the last segment `b`). For each name found nowhere it prints `` Warning: not found at <short SHA>: `NAME` `` on stderr, after any problems. Warnings never change the exit code. With `--base`, a name not found at `--head` is looked up the same way at the commit `--base`, and is warned about only when it is at neither; the warning then reads `` Warning: not found at <short head> or <short base>: `NAME` ``. Pass the commit the review links old content to, the merge base (`old` in the `review` JSON), so a name the change removes and the review cites from the base gets no warning. Without `--base` only `--head` is searched. It skips the lookup, with no warning, outside a Git repository or when `--head` is not a commit there; a `--base` that is not a commit there is skipped, and the warning names only `--head`. A failed search counts as found. Since 1.9.0, it reads the repository as the copied-text check of `check-draft --kb` does: without the caller's Git environment, with replace objects and the commit graph off, so an inherited `GIT_DIR` or `GIT_OBJECT_DIRECTORY`, `GIT_REPLACE_REF_BASE` or `git replace` cannot decide which names are found. It runs Git with `GIT_NO_LAZY_FETCH=1`, so with a Git that honors it (2.45.0 and later, and the maintenance releases 2.39.4, 2.40.2, 2.41.1, 2.42.2, 2.43.4 and 2.44.1) it reads only the objects already in the repository and fetches nothing, even in a partial clone. Older Git ignores that variable; before 1.9.0, in a partial clone `git grep` could fetch the blobs it was missing from the promisor remote. Since 1.9.0 every Git transport is disallowed for this lookup too (`GIT_ALLOW_PROTOCOL` set empty), so older Git cannot fetch either: a search that needs a missing blob fails and counts as found.

Since 1.9.0, `--kb FILE` adds checks against what the knowledge base returned. FILE is the saved standard output of [`repo-context-review-kb`](#repo-context-review-kb), for the same inspection, at most 4 MiB; `-` reads it from standard input, which works only when the draft is a file. Keep the draft file last, after `--kb FILE`: the README's optional hook counts the last word of a `check-draft` step as the checked file. With `{"enabled": false}` (with or without `reason` and `detail`) nothing more is checked. With `{"enabled": true, "gaps": [...], "results": [{"use", "result": {"items": [...]}}]}` every item of every result is read. Anything else exits 1 with one line, `The --kb file is not the output of repo-context-review-kb: <why>.`, and nothing else is checked: a file that is missing, unreadable, larger than 4 MiB or not JSON, an `enabled` that is not true or false, `gaps` or `results` that is not a list, a result without `use` `internal` or `outward` or without an `items` list, an item without `evidence_id` or `locator`, an item whose `object` lacks a non-empty text `type`, `native_id` or `revision`, or an `excerpt` that is not text. The file is read before the draft.

With `--kb` the draft must be plain Markdown text, so nothing in it shows a reader one thing and holds another. Each of these is a problem line:

- HTML in prose outside inline code, other than the hidden marker line the drafts end with (`<!-- repo-context-review summary sha=<--head> -->` or `review`) and the bare layout tags `<details>`, `<details open>`, `<summary>`, `<code>`, `<b>`, `<sub>`, `<br>`, `<pre>`, `<dl>` and `<dd>` without attributes. Any other tag or comment, single- or multi-line, and any attribute is refused; an autolink such as `<https://…>` is a link, not HTML: `line N: has HTML other than the hidden marker or a bare <details>, <summary>, <code>, <b>, <sub>, <br>, <pre>, <dl> or <dd> tag; with --kb, write plain Markdown.`
- A character reference in prose outside inline code, other than `&amp;`, `&lt;`, `&gt;`, `&quot;` and `&#39;`; also a numeric one without `;` and the names a browser reads without `;` (such as `&copy`). `R&D` and `AT&T` are text: `line N: has an HTML character reference other than &amp;, &lt;, &gt;, &quot; or &#39;; with --kb, write the character itself.`
- A link or image whose text or destination shows nothing: empty, or only spaces, invisible characters, layout tags, the Braille blank U+2800 or a Hangul filler (U+3164, U+115F, U+1160, U+FFA0), such as `[](…)`, `![](…)`, `[x]()`, `[x](<>)`, `[x]( "title")` or `[<b></b>](…)`; a reference or shortcut link whose text or label is like that, such as `[][r]`, `[ ][r]` or `[<b></b>]`; and a definition `[r]: <>`. Brackets in inline code are code, and a lone `[ ]` or `[x]` is a task box: `line N: has a link or image with empty or invisible text or target; with --kb, every link shows its text.`
- A backslash in an inline link destination (after any `](` outside inline code, whatever the link text holds; not in its title) or in a reference definition's label or destination, also indented or in nested quotes and list items. A footnote definition `[^1]: …` is not a link, and a destination that starts inside a code span is code. No correct link needs one, and an escape can change what GitHub opens: `line N: has a backslash in a link destination or reference; with --kb, write the link without escapes.`
- A bidirectional control (U+202A–202E, U+2066–2069, U+200E, U+200F, U+061C) anywhere, code included: `line N: has a bidirectional control character; remove it.`
- Any other invisible character (Unicode `Cf`, the other default-ignorable code points, variation selectors, tag characters) anywhere, code included, except in the sequences that need it: a zero-width joiner between two emoji; VS15 or VS16 after an emoji or after `0`–`9`, `#` or `*` (keycaps); tag characters inside a `U+1F3F4` … `U+E007F` flag; ZWNJ or ZWJ between two letters of the same Arabic, Syriac or Indic script; and an ideographic variation selector after a Han character: `line N: has an invisible character outside an emoji, keycap, flag or joining sequence; remove it.`
- A run of spaces between two letters that holds a space separator other than the ordinary space and U+00A0 (such as U+2006, U+2008, U+2009, U+200A, U+202F, U+205F) or the Braille blank, anywhere; the run may also hold ordinary spaces, marks and invisible characters, and the characters on either side of the whole run must both be letters. Also a line or paragraph separator (U+2028, U+2029) or a carriage return without a line feed, anywhere, code included. A narrow space next to a digit or a symbol, as in `10 000` or `5 %`, passes, and so does a run whose only other spaces are ideographic spaces (U+3000), which show as a full-width gap, as in `請見　說明`, `使用　Rust　實作` or `AWS　Lambda`: `line N: has a narrow space between letters or a line or paragraph separator; use a normal space or line break.`
- A word (a run of letters) that mixes Latin letters with letters of another script, in prose and code: Cyrillic, Greek, Armenian, Cherokee and every other script, and letters that only look Latin (small capitals such as `ᴀ`, IPA letters, dotless `ı`, fullwidth and mathematical letters). Words in one script, and Han, Kana or Hangul next to Latin, pass. `º` and `ª` count as Latin. A unit symbol (`µ` U+00B5 or `μ`, `Ω` as U+03A9 or U+2126, `Å` as U+212B) is not a mixed word only as a unit, with or without a number before it: one optional ASCII prefix letter, the symbol, and at most one ASCII letter after it, as in `µs`, `9µs` or `10kΩ`; `µsers`, `2μsers` and `1Ωrders` are refused, while a whole Greek word, such as `5μέρες`, has no Latin letter and passes. A Turkish word with dotless `ı` is refused: `line N: mixes Latin with letters of another script in one word; with --kb, write each word in one script.`
- A link to a host with a non-ASCII letter or an `xn--` label, after the host is percent-decoded and `。`, `．` and `｡` are read as `.`. Such a host cannot be compared without IDNA, so it is refused rather than compared: `line N: links a host with non-ASCII letters or an xn-- label; with --kb, link only to plain ASCII host names.`

For the checks against the items below, the text is also folded the way a reader would read it: character references decoded in prose, the allowed layout tags dropped (`<b>`, `<code>` and `<sub>` without a space, the others as a space), compatibility forms folded (NFKD, then NFC), combining marks and invisible characters dropped, dashes made `-`, and a fixed table of Cyrillic and Greek letters that look Latin made Latin. The knowledge base text goes through the same steps. These problems come after the shape problems and before the name warnings, and each line names the line of the draft but never repeats the item's text:

- An evidence ID of any item, or its first seven or more hex digits, anywhere in the draft, code blocks and HTML comments included: `line N: names knowledge base evidence ev-1a2b3c4…; evidence IDs stay in the report.`
- A link to the `locator` of a blocked item, anywhere in the draft: bare URLs (also `https:/host` and `https:\\host`, which browsers read as `https://host`), autolinks, `href` values, `www.` names, protocol-relative `//host/…` and Markdown link targets, also when text follows the closing parenthesis; and the locator's `host/path` written out without a scheme. In a Markdown link destination or reference definition, backslash-escaped punctuation is unescaped first (`secret\.plan` opens `secret.plan`); a backslash left over, or one in a bare URL, is read as `/`, as browsers do. A bare URL is also compared unescaped, since it may be a reference destination in a quote, a list item or on the line after its label. Links compare by what they open: `http` counts as `https`; user info, port, query, fragment and a trailing dot of the host are dropped; percent-encoded bytes are decoded; empty, `.` and `..` path segments are resolved; and the path compares in any letter case: `line N: links an internal knowledge base item; cite code public in this PR or leave it out.`
- The `object.native_id` of a blocked item that is not code (a ticket key, a thread ID), as a whole word anywhere in the draft, code blocks included, in any letter case (Unicode case folding; word boundaries are ASCII letters, digits and `_`). IDs shorter than 3 characters and IDs of digits only are not looked for, since they match ordinary numbers.
- A gap code of `kb-check`, `--kb-request` or the transport script, such as `kb_not_synced`, in prose outside inline code and link targets: `line N: kb_not_synced is a report detail, not for the author.`
- Text copied from the `excerpt` of a blocked item: `line N: repeats text of an internal knowledge base item (ev-1a2b3c4…); restate it with code public in this PR or leave it out.` Both texts are compared as tokens: `µ` and `μ` count as `u`; letter case, whitespace and line breaks, punctuation, quote marks and the emphasis marks `*`, `_` and `~` do not count; a word is one token, and each character of a script written without spaces (Han, Kana, Hangul, Yi, Thai, Lao, Khmer, Myanmar) is one token. A shared run of 8 words or 12 such characters fails (a mixed run in proportion). An excerpt too short for such a run fails when the draft repeats all of it and it has at least 20 characters once normalized (words joined by one space, other characters by none).
- A key-like value from an excerpt: a run of 16 or more of `A`–`Z`, `a`–`z`, `0`–`9`, `+`, `/`, `=`, `_`, `.` and `-` with letters and digits, such as an access key, and each part of it between those separators that is 16 or more characters long by itself (such as one segment of a JWT). Layout tags are removed from prose first, then letters and digits are compared with everything else dropped, from the value and from the whole draft, in any letter case, so `AKIAIOSFODNN 7EXAMPLE`, `AKIAIOSFODNN-7EXAMPLE` or a value split over two lines still fails, in prose and in code. Values that keep fewer than 12 letters and digits are not compared: `line N: repeats a key-like value of an internal knowledge base item (ev-1a2b3c4…); leave it out.`

Code at `--head` or `--base` is public, and only this makes a repeat or a link pass. A copied run passes when the same text is in a file at one of those commits: the run lies in one segment (a stretch of prose, one inline code span, or one line of a fenced block) and `git grep -F` finds its text, or it spans whole lines of one fenced block and one file has those lines, trimmed, one after the other. A run split over several code spans, or over lines that are not one after the other in a file, fails. A key-like value passes only when `git grep -F` finds it exactly as the excerpt writes it. Each `git grep` counts, at `--head` and at `--base` alike: past 50, and when a search fails or there is no repository, the text counts as not found. A locator passes only when the item is a `commit`, `file` or `symbol` at `--head` or `--base` and the locator, as written and before any decoding, has that full SHA as a path segment, as a permalink does (`foo%2F<sha>` does not count). Without `--base`, code at the base is not public. The object type and revision alone exempt nothing, and an evidence ID always fails. An item that `kb-check` tagged `outward` and that came back for the outward request is blocked as well for now, so a draft repeats nothing the knowledge base returned; a later minor release may let outward text through. Without `--kb`, `check-draft` checks and prints exactly what it did before. Usage errors exit 2: `--kb` with any other command, an empty `--kb`, and `--kb -` when the draft also comes from standard input.

It catches copied text, not paraphrase. A secret shorter than 16 characters fails only as part of a copied run or a whole short excerpt. A host with non-ASCII letters is refused, not compared. Mixed-script words are refused, but a whole word in another script is compared only through the lookalike table, so a lookalike outside it is not folded. A locator written out without a scheme or `www.` is found only as its `host/path`.

| Limit | Value |
|---|---|
| Body size | 65,536 characters, GitHub's limit for a comment or review body |
| Names looked up | 50, the first distinct ones in the body; since 1.7.0 |
| `--kb` file | 4 MiB; since 1.9.0 |
| `git grep` runs for public text | 50, at `--head` and `--base` together; since 1.9.0 |
| Files compared for a multi-line quote | 10 per search, each at most 1 MiB; since 1.9.0 |

### `check-findings`

Since 1.9.0. `check-findings [--kb KBFILE]... FILE` checks the findings export that the agent writes after a commit review, only when the user asks for it ([Findings export](../../references/report.md#findings-export)). It reads FILE (and each KBFILE) and the objects of the repository in the current directory. It prints no JSON and writes nothing: exit 0 and no output when FILE is valid; exit 1 and one problem per line on stderr when it is not (a missing, oversized or non-JSON file, a `--kb` file that is not the output of `repo-context-review-kb`, or a file inside a Git work tree, is one line); exit 2 for wrong arguments. FILE is required; standard input is not read, for `--kb` either (`--kb -` exits 2). `--kb` is repeated once per saved output, with the same meaning as for `check-draft`: a file with `"enabled": false` is ignored, and with no enabled file the free text fields are not checked. Evidence citations need an enabled output: when the export has any `kind: "evidence"` citation, in `findings` or `withdrawn`, and no enabled `--kb` is given, it prints the one line `evidence citations need --kb with an enabled saved knowledge base output.`, so missing, empty or disabled outputs cannot pass silently. An export that cites only code needs none.

Every problem line stays one line: control characters, line and paragraph separators and bidirectional marks in export text are printed as `\u{..}`, and a `path` with a control character is a problem. The repository is read without the caller's Git environment, with replace objects off and with the commit graph off (`core.commitGraph=false`, for every isolated Git command, including the merge base of `--kb-request`), so a forged `.git/objects/info/commit-graph` cannot fake parents or ancestry. `GIT_OBJECT_DIRECTORY`, `GIT_ALTERNATE_OBJECT_DIRECTORIES`, `GIT_REPLACE_REF_BASE` and `git replace` cannot make another repository's objects or history stand in for this one's. The same holds for the copied-text check of `check-draft --kb`. Two files in the repository are not switched off by that. A `.git/info/grafts` file can fake ancestry, so with one `check-findings` prints one problem line and does not check that `old` is an ancestor of `head`. A non-empty `.git/objects/info/alternates` file lets another repository's commits and files stand in, so with one it prints one problem line and checks nothing against the repository (neither commits, ancestry, paths and lines, nor copied text). A `GIT_DIR` or `GIT_WORK_TREE` in the environment is refused with a one-line message that tells you to unset it, since either can define a work tree (for example a bare repository for dotfiles with the home folder as its work tree) that the check for a file inside a work tree would not find. A work tree set only by a command-line option or another tool's configuration cannot be detected, so keep the file in a `mktemp` path under `/tmp`, as the skill does.

The format has the schema `repo-context-review.findings/v1`. Its field names are the ones of the knowledge platform baseline's review output. An adapter maps the gap codes by meaning and rejects paths outside the baseline's path pattern (see below). Every object refuses keys that are not listed here, so the format has no excerpt field. Text is checked only with `--kb`; see below.

- `schema`: `repo-context-review.findings/v1`
- `head`, `old`: the reviewed commit and the merge base, as full SHAs in lower case (40 hex digits) of commits the current repository has; `old` is an ancestor of `head` and a different commit
- `findings`: a list of `{severity, title, anchor, citations}`; `severity` is `P0`, `P1` or `P2`, and `title` is text
- `withdrawn`: a list of `{concern, anchor, reason, citations}`: an issue dismissed with evidence, and why
- `open_questions`: a list of texts
- `gaps`: a list of the gap codes that `repo-context-review` and `repo-context-review-kb` print (`kb_partial_history`, `kb_unavailable`, `kb_access_denied` and the others of [`kb-check`](#kb-check)); any other string, `kb__` included, fails

An `anchor` is `{path, rev, line}`. A citation is `{"kind": "code", rev, path, line}` or `{"kind": "evidence", evidence_id, locator}`: its `kind` is `code` or `evidence`, and `locator` is optional. A text (`title`, `concern`, `reason`, `evidence_id`, `locator`, an open question) is not empty: whitespace, invisible characters such as a zero-width space, the Braille blank and the Hangul fillers alone count as empty. Each `rev` is `head` or `old`. Each `path` is relative, with no control character and no empty, `.`, `..` or `.git` segment, and is a regular file at its `rev`; each `line` is a whole number from 1 to the number of lines of that file. The lines of a file are counted from the whole file, so a file over 16 MiB cannot be checked and any citation in it fails. A `findings`, `withdrawn`, `open_questions`, `gaps` or `citations` list has at most 200 items, and the file at most 1 MiB. A file inside any Git work tree is refused, since it can hold evidence IDs that the repository must never contain.

With at least one enabled `--kb`, against every given output:

- The free text fields (`title`, `concern`, `reason` and each open question) get the markup, character and link checks of `check-draft`, so HTML, a comment, an invisible character or a code block that is never closed cannot hide text. They fail when they repeat an excerpt or a key-like value of an item, found with the same detection as `check-draft --kb`; text that is in the repository at `head` or `old` passes. A problem names the field. All fields and outputs are checked in one pass that shares the 50 repository searches of `check-draft --kb`, so text of two fields that together form a copied run is also reported.
- Each evidence citation's `evidence_id` must be an item ID in one of the outputs, and its `locator`, when present, must equal the locator of that item. The two fields are free text otherwise, and an excerpt fits in either. The citations of code are not affected.

Without an enabled `--kb`, the free text is not checked: `excerpt` and every other unknown key fail, but a free text field can still hold copied knowledge base text. The text check catches copying, not paraphrase.

The baseline's review output is narrower than the export, so an adapter does two things. It rejects a `path` that does not match `^[A-Za-z0-9._-]+(/[A-Za-z0-9._-]+)*$` (`check-findings` accepts other characters, such as spaces, because real repositories have them). It maps each gap code by meaning:

| Export gap | Baseline gap |
|---|---|
| kb_partial_history | partial_history |
| kb_excerpt_withheld | excerpt_withheld |
| kb_permission_unverified | permission_unverified |
| kb_not_synced | not_synced |
| every other code (`kb_unavailable`, `kb_access_denied`, `kb_quota_exhausted`, `kb_repo_not_mapped`, …) | `source_unavailable` |

A denied and a missing repository stay identical in the baseline, as they are in the knowledge base answer.

`cargo test` enforces three of the baseline's four deterministic gates on vendored synthetic cases (`tests/kb_baseline_gates.rs`, fixtures in `tests/data/kb-baseline/`). Nothing a recipient may not see appears in the output of `kb-check`, and a record the recipients may not see cannot be cited. Evidence recorded after the cutoff is dropped by the `as_of` filter of `kb-check` and cannot be cited; this is defence in depth, since real reviews pin the revision. The same test file checks that a `403` and a `404` give identical `kb-check` output and that the error message is not echoed. The cutoff for commits is a different check: `check-findings` fails a `head`, `old` or anchor `rev` that is not one of the two commits (`src/findings.rs`, `tests/check_findings.rs`). The frozen-settings gate, the same settings across the three setups, belongs to the baseline's runner; this repository contributes only `head` and `old`.

### `list-profiles`

Since 1.7.0. `list-profiles [DIR]` prints, as JSON, every project profile with the values of its `repository:` and `researched:` header badges ([profile rules](../../references/evidence.md#profile-rules)), so a staleness check does not have to read header prose. Without DIR it reads where `review` looks: the install the binary runs from, or else the public profiles built into the binary. With DIR, a repo-context-review checkout or a skill folder, it reads `DIR/references/projects/public/*/profile.md` and `DIR/references/projects/secrets/*/profile.md`, with the limits of `profile_rules` (100 files, each at most 512 KiB, no symlinks). It reads only: no files are written, there is no network access, and it needs no Git repository. Any inspection flag, `--plan` included, exits 2. A DIR without a real `references/projects` folder exits 1 with a message on stderr and nothing on stdout.

The name follows `sync-profiles` and `check-draft`, which also name a verb and its object. There is no `--json` flag: like `map`, `trace` and `review`, it always prints JSON. The output is its own document, not a report; its keys follow the version policy below.

| Field | Type | Meaning |
|---|---|---|
| source | string | `installed`, `embedded` or `given` (DIR), as in `profile_rules` |
| profiles | list of objects | Every profile read, by path |
| unread | integer | Profiles that were skipped, as in `profile_rules`. Their paths are not printed |

Each item of `profiles`:

| Field | Type | Meaning |
|---|---|---|
| profile | string | The path relative to the skill folder or DIR, such as `references/projects/secrets/shop/profile.md` |
| repositories | list of strings | The valid `repository:` values as canonical URLs in lower case, in order, without repeats. Empty when there is none |
| researched | object or null | The first valid `researched:` value as `{commit, date}`: the full commit SHA in lower case and the date as `yyyy-mm-dd`. Null when there is none |
| invalid_fields | list of `{id, key, reason}` | Header badges whose value is not valid: `id` is empty, `key` is `repository` or `researched`, `reason` is `invalid_value`. Rule fields are not listed |

Unlike `profile_rules`, which never names a profile that did not match, this lists the path and header values of every profile found, private ones included, because that listing is what was asked for. It never prints rule text. Keep the output on this machine.

## Version policy

- **Major.** Remove or rename a key. Change the field order or the type of a hit or edge, or any other type. Change an exit code. Remove a flag or change what it means. Remove or rename a `--plan` level. Lower a limit.
- **Minor.** Add a key, a counter, a flag, a `--plan` level or a language. Raise a limit.
- **Patch.** Fixes that change none of the above.

Not part of the contract: whitespace and indentation, key order, ASCII escaping of non-ASCII characters, and the informational keys `areas` and `base_tip`. Nor are the shape rules `check-draft` checks: they follow the [writing guide](../../references/writing.md) and may get stricter in a minor release. Its exit codes keep their meaning: 0 passed, 1 problems found, 2 usage error. The order of the items within a list is not part of the contract either, unless the key's row in the table above states an order; the field order inside each hit and edge always is. Parse the output as JSON and read keys by name.
