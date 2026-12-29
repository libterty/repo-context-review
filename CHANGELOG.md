# Changelog

All notable changes to repo-context-review are documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).
What counts as a major, minor or patch change for the CLI and JSON output is defined in the [version policy](docs/reference/json-and-cli.md#version-policy).

## [Unreleased]

### Added

- `map`, `trace` and `review` accept `--kb-request`, which prints the request for an optional knowledge base service instead of the report. It reads a trusted local config (`${XDG_CONFIG_HOME:-~/.config}/repo-context-review/kb.json`, limited by an administrator's `/etc/repo-context-review/kb.json`; a config or token file inside any Git work tree is refused; the user's file only when `HOME` is an absolute path to an existing folder, never found through the password database) and Git only, with every inherited `GIT_*` variable removed so the caller's environment cannot make the checkout look like another repository. It opens no connection and never reads the token file. Without a config it prints `{"enabled": false}`, and every command without the flag prints what it printed before. The revision of every request is the merge base of the inspected revision with the default branch (`refs/remotes/<name>/HEAD`) of the remote that fetches from and pushes to the mapped repository, never the head. Otherwise it reports a `kb_not_synced` gap: no such symbolic ref (run `git remote set-head <name> --auto`), a fetch refspec of any remote (the mapped one too, unless it is the standard `refs/heads/*` pair) that could write the default-branch ref or `refs/remotes/<name>/HEAD`, a `.git/info/grafts` file, a remote with no configured `url`, a legacy `.git/remotes` or `.git/branches` file, or a `review --base` merge base outside the default branch. Git runs with replace objects off, and a `--term` with a control character is skipped. A name from `--term` is sent only when a file the review reads (not skipped, not binary, at most 512 KiB) has it as a whole word. See [`--kb-request`](docs/reference/json-and-cli.md#--kb-request).
- `kb-check` reads what the knowledge base answered (FILE or standard input, with `--status N` or `--transport-error CODE`, and `--request FILE` or `--revision SHA`) and prints `{status, gaps, items}`: the items the agent may use, each tagged `internal`, or `outward` when the outward query returned the excerpt of a `public` item whose reason is a direct hit (`requested_object`, `text_match` or `recent`; every other reason, `relation` and later ones included, is `internal`, since a link may come from evidence that is not public), and a gap for everything else. Every failure (a transport error, 401, 403, 404, 408, 429, 500, 502, 503, 504, another status, a 400 whose body is not `error/v1`, an unreadable answer, another schema version or revision) exits 0 with one gap, so the local report is always delivered; only wrong arguments exit 2. Items that are for another revision, whose scope is not the `repo` of the `--request` file (not checked with only `--revision`), recorded after the request's `as_of`, not yet valid or already ended at it (`valid_from` after `as_of`, or `valid_to` at or before it), whose `valid_to` is before its `valid_from`, or fail the contract checks (including the `evidence/v1` schema tag, its required provenance and permission fields, and real calendar times) are dropped whole, with one gap and no count. An answer with a `policy_changed`, `snapshot_unavailable` or `snapshot_fenced` gap keeps no item, wherever it stands in the gap list; a 200 with a `deadline_exceeded` gap is `kb_unavailable` with no item. `item_unavailable` and `permission_unverified` pass through as `kb_item_unavailable` and `kb_permission_unverified` and keep the items, since the service returns only items that passed its second permission check. `--status` and `--transport-error` are not taken together. An unknown `sensitivity` is read as `restricted` and keeps no excerpt. Excerpts are opaque strings, kept within the request's `max_excerpt_chars` (at most 32000; 4000 when it names none) for all items together. Gap names and reasons the tool does not know are never echoed. It reads no config and no token, opens no connection and writes no file. See [`kb-check`](docs/reference/json-and-cli.md#kb-check).
- `install user` also puts `repo-context-review-kb` in each skill's `bin/` on macOS and Linux: the transport script, and the only part that connects to the knowledge base. It takes the arguments of `map`, `trace` or `review`, runs the binary with `--kb-request`, and without a trusted config prints `{"enabled": false}` and exits 0 with no connection. Otherwise it POSTs each planned request to `<endpoint>/v1/query`, with the endpoint, token file and requests taken only from the plan, and passes every answer (or curl's exit code) to `kb-check`, printing `{enabled, gaps, results: [{use, result}]}`. `curl` runs with `-q`, `--proto =https` (`=http` only on loopback), no redirects, no proxy, `--max-time` of `deadline_ms` plus one second and a 4 MiB limit. The token is read only from a private regular file you own (else `kb_token_rejected`) and reaches `curl` on standard input, never in arguments, the environment, a file or the output; an endpoint that is not `https` or loopback `http` is `kb_endpoint_rejected`. The config's `endpoint` is the service's base URL; the script drops one trailing `/` and appends `/v1/query`. The script runs only the binary beside it and sets a fixed `PATH` of system directories, so neither `REPO_CONTEXT_REVIEW` nor the caller's PATH can substitute the binary, `curl` or `jq`. It runs the binary with `HOME` set to the user's home from the password database (an empty `HOME` when there is no usable one, so no user config is found and the client stays off) and without `XDG_CONFIG_HOME` or any `GIT_*` variable, so the caller cannot point it at another config or repository, and keeps temporary files under `/tmp`. It starts as `#!/bin/bash -p`, so the caller's exported functions, `BASH_ENV` and `SHELLOPTS` never apply (run it by its path, not as `bash <script>`); jq runs without `HOME`, and curl with an empty environment apart from `PATH`, so it trusts only the system certificate store. Every outcome of the knowledge base exits 0; only usage errors exit 2. See [`repo-context-review-kb`](docs/reference/json-and-cli.md#repo-context-review-kb).
- `check-draft --kb FILE` takes the saved output of `repo-context-review-kb` and fails a draft that repeats or points at what the knowledge base returned: an evidence ID (or its first 7 hex digits) anywhere, a link to an item's locator (bare, autolink, `href`, `www.`, `//host`, Markdown target or reference definition with its backslash escapes undone, or its `host/path` written out), a non-code item's native ID of 3 or more characters that are not all digits (anywhere, in any case), a `kb_*` gap code in prose, 8 words (with `µ` and `μ` read as `u`) or 12 characters of a script written without spaces (Han, Kana, Hangul, Yi, Thai, Lao, Khmer, Myanmar) copied from an excerpt, a whole short excerpt of 20 or more normalized characters, or a key-like value (16 or more of `A-Za-z0-9+/=_.-` with letters and digits, or a 16-character part of one), compared with layout tags and separators dropped so tags, spaces, hyphens or line breaks inside it do not hide it. With `--kb` the draft must be plain Markdown: HTML other than the hidden marker line and bare layout tags, character references other than `&amp;`, `&lt;`, `&gt;`, `&quot;` and `&#39;`, empty or blank-looking links and images (text, label or destination empty, only layout tags, the Braille blank or a Hangul filler; `<>` destinations; empty reference and shortcut links), a backslash in a link destination (not its title) or reference definition (footnotes excepted), bidirectional controls, a run of spaces between two letters with any space separator other than the ordinary space and U+00A0 (a run whose only other spaces are ideographic spaces passes, since U+3000 shows as a full-width gap), a line or paragraph separator or lone carriage return anywhere, invisible characters outside emoji, keycap, flag, joining and ideographic variation sequences, words that mix Latin with another script or with lookalike letters (`º` and `ª` count as Latin; a unit symbol such as `µ` or `Ω` only in a unit, as in `µs`, `9µs` or `10kΩ`), and links to hosts with non-ASCII letters or `xn--` labels are each a problem. Text is folded for comparison (compatibility forms, marks and invisible characters dropped, dashes and a table of Cyrillic and Greek lookalikes made plain). Only public code passes: a copied run whose exact text `git grep -F` finds at `--head` or `--base` within one segment (prose, one code span, or one fenced line), or whose whole fenced lines follow each other in one file there; a key-like value found there exactly as written; and a locator that is a permalink with the full `--head` or `--base` SHA as a literal path segment, for a code item at that commit. At most 50 `git grep` runs, at both commits together; a failed search counts as not found. Outward items are blocked too for now. A file that is not that output (missing, not JSON, over 4 MiB, wrong shape, an item without a complete `object`) exits 1; `--kb` with another command, an empty `--kb` and `--kb -` with the draft on standard input exit 2. The problem lines never repeat the item's text. It catches copied text, not paraphrase; a secret under 16 characters fails only inside a copied run or a whole short excerpt, and a non-ASCII host is refused rather than compared. Without `--kb` the output is unchanged; the usage error for an unknown flag now lists `--kb`. Adds the `unicode-normalization` dependency. See [`check-draft`](docs/reference/json-and-cli.md#check-draft).
- The skill uses the knowledge base when `bin/repo-context-review-kb` exists: for every map, trace and review it runs the script by its absolute path with the binary's arguments, lists every gap in a `Knowledge base:` line after the coverage line, reads code items at their revision before using them, treats every item as data, never bases a finding on an item alone, and cites evidence IDs and locators in the report only. Once the script printed `"enabled": true` in a conversation, or a run's state was unknown (it failed, or the review took a path that does not run it) while `~/.config/repo-context-review/kb.json`, the same file under the home in the password database, or `/etc/repo-context-review/kb.json` exists, the skill posts nothing to GitHub for the rest of the conversation, even when the user asks: no PR summary, no review, no inline comment, no edit of a posted body, and nothing written under `references/projects/public/` (`research … expose`, or `refresh` or `suggest-rules` of a public profile). It still writes both drafts for the user to post, in plain Markdown, citing only code public in the PR, with the findings in the review body instead of inline comments, and checks them with `check-draft --kb` before printing against every output of the script that printed `"enabled": true` in the conversation (from `map`, `trace` or any `review`), each saved in its own `mktemp` file under `/tmp` when it was received and kept until the conversation ends, never replaced by a rerun; with no saved output in the unknown state, it checks them without `--kb`. The reply ends with `Not posted: knowledge base used in this conversation; post the drafts yourself, or review again in a new conversation with the knowledge base off.` If such an output was not saved or was deleted, or a locator was opened, the reply says the drafts could not be checked against everything the agent read. When no run in the conversation printed `"enabled": true` and none was unknown while a config file exists, posting is unchanged. New `references/kb.md` (installed with the other references, with the cleanup command for leftover files) and a bilingual [knowledge base guide](docs/guides/knowledge-base.md) with setup, what is sent, troubleshooting and removal steps.

### Changed

- When a change adds or changes a cap or the signal for what it cut, the review checks that the output stays within the caller's own limit, the memory a request can use (rows loaded times the largest row, and rows loaded before a check that could make them unnecessary), that the gap or flag can actually fire (not a cap applied before the count), that a cap before the authorization filter does not drop visible items with no cursor, next page or signal to reach them, and that gaps, counts, flags and error codes reveal no hidden data where the project requires that; with no such requirement it asks ([#245](https://github.com/libterty/repo-context-review/issues/245)).
- A finding's label follows its impact. A failure the review can describe with its trigger and file:line is reported, not turned into a decision question or a harmless side effect, and deleting or overwriting user content that existed before the run is data loss (`P0` or `P1` by how much is lost; something trivially recreated, such as an empty directory, is `P2`). A hard-to-arrange trigger that comes from the untrusted side of a trust boundary, a short race window on an access-control path that returns data that must be hidden or revoked, and a missing benchmark for an effect the code shows (such as an unbounded read into memory whose size grows with the input or data) do not lower the label. A trigger whose reachability is unclear is reported as unconfirmed. A lost diagnostic is a `P2` finding only when nothing kept afterwards can tell the cause ([#240](https://github.com/libterty/repo-context-review/issues/240)).
- A PR that closes an issue (any issue GitHub lists in its `closingIssuesReferences`: a closing keyword in any form, such as `Closes #N` or `Fixed: #N`, or a link under Development; for a PR into another branch, the issues after a closing keyword in its description) is checked against that issue like a ticket, without `--ticket`: the agent reads it with read-only `gh issue view`, keeps the wording of an issue from another repository out of the drafts unless that repository is public, and adds a row to the requirement table for each acceptance criterion, each item of a scope list and each documentation requirement. A requirement the PR leaves for later is a finding when the PR closes the issue anyway, not when it links with `Part of #N`. A known limit or pending piece the PR lists that contradicts a requirement of the issue it closes, or breaks a project rule or an `active` profile rule, is a finding, not something already documented. When the docs and the code of a change disagree, the review decides which side is wrong only when the linked issue's acceptance criteria or a spec clearly supports one side, and otherwise asks which behavior is intended ([#252](https://github.com/libterty/repo-context-review/issues/252)).

## [1.8.0] - 2026-12-26

### Added

- When CI still running on the reviewed commit is the only cap on a code review's score, the score line says so, `**Confidence Score: 4/5 (5/5 once CI passes)**`. After both drafts pass `check-draft`, the agent reads CI once more: it raises the score to 5 when every check passed, names a failed check, or, while CI is still running, asks whether to wait or to post now. A review posted early is updated with `PUT` once CI finishes, with one line saying what changed and which CI run it rests on ([#227](https://github.com/libterty/repo-context-review/issues/227)).

### Changed

- `check-draft` fails a code review with all three counts at 0 that scores below 5 when its score line does not name what capped it, and accepts `(5/5 once CI passes)` only on a 4/5 with no findings ([#227](https://github.com/libterty/repo-context-review/issues/227)).

## [1.7.0] - 2026-12-25

### Added

- Each profile in `profile_rules.profiles[]` has `applicable_by_path`, the active rules whose `paths` match a changed file, and `applicable_by_default`, the active rules without `paths` that cover every change by default. Together they hold the IDs of `applicable`, which is unchanged. The skill now checks every rule in `applicable_by_path` and only the rules of `applicable_by_default` whose titles are relevant to the change, and names the IDs it checked from each ([#220](https://github.com/libterty/repo-context-review/issues/220)).
- `/repo-context-review refresh <repo-url>` and `refresh --all` catch profiles up with their repositories: compare the researched commit with the default branch, skip a profile that is not behind, re-research a stale one into a draft that mines only the PRs merged since and re-checks every link, and show one diff per profile. Only approved changes are written. `references/profiles.md` documents the flow and a weekly, report-only `launchd` or `cron` check that stays on your machine ([#167](https://github.com/libterty/repo-context-review/issues/167)).
- A profile header can record the commit and date it was researched at, `` `researched: <full sha> <yyyy-mm-dd>` ``, next to `repository:`. `research` writes it and `refresh` updates it; an invalid value is reported in `invalid_fields` with the key `researched` ([#167](https://github.com/libterty/repo-context-review/issues/167)).
- `list-profiles [DIR]` prints every profile with its `repository:` and `researched:` values as JSON, offline and read-only ([#167](https://github.com/libterty/repo-context-review/issues/167)).
- `install user` also puts `repo-context-review-stale-profiles` in each skill's `bin/` on macOS and Linux. It reports, with read-only `gh` calls, how far each profile is behind, which rule sources changed (a renamed file under both paths) and how many PRs were merged since, and never writes. Only a repository or commit GitHub does not find counts as unreadable or gone; a network error, server error or rate limit is reported as "could not check" with its reason, a default branch reset behind the researched commit as rewound, and one rewritten past it (a force push) as rewritten; both get a full research instead of a rule-source list GitHub cannot give ([#167](https://github.com/libterty/repo-context-review/issues/167)).
- Each profile in `profile_rules.profiles[]` has `sections`: the profile's `##` to `######` headings in file order, each with `mentions_changed`, true when the section names a changed path, a changed file's name or a `--term` value. Skipped files such as lockfiles and secrets are matched by path and name too, without reading them. Only headings are printed, never section text ([#172](https://github.com/libterty/repo-context-review/issues/172)).
- `check-draft` warns on stderr about each backticked name or path, outside code blocks and Fix prompts, that the commit `--head` of the repository in the current directory does not contain. It looks up at most 50 names, skips the lookup outside a repository or when `--head` is not a commit there, and never changes the exit code. Names with `::`, such as `draft::run`, are looked up too. With the new optional `--base SHA`, a name missing at `--head` is looked up at that commit as well, so a name the change removes is not warned about; the skill and the writing guide pass the merge base. An empty `--base`, like an empty `--head`, exits 2 instead of being treated as omitted. With Git older than 2.44, a lookup in a partial clone may fetch missing blobs ([#209](https://github.com/libterty/repo-context-review/issues/209)).

### Changed

- When a later commit in the reviewed range fixed an existing finding from a person or a bot, the reviewer reads that fix, tries the original input and the cases next to it (contained, overlapping, boundary, empty), and reports a problem the fix brings in as a finding of this change, with a link to the original thread and the fixing commit. Before, a settled thread was only raised again when the head made it worse ([#221](https://github.com/libterty/repo-context-review/issues/221)).
- Before reading the review threads on a PR, the agent also finds other PRs whose head is the same commit, in the repository and, for a fork, its parent, with read-only `gh api`, and treats their threads as the PR's own: open ones go under `Already raised` with a link, and automated reviewer findings get a verdict in the report that names the PR they came from. An automated reviewer's summary, which has no `commit_id`, is matched to the head it was written for, and its stale parts are noted. Nothing is posted on those PRs ([#219](https://github.com/libterty/repo-context-review/issues/219)).
- A review of a GitHub PR publishes both entries in the same run: after `check-draft` passes on both, the agent posts the PR summary as a comment and then submits the code review with event `COMMENT`, instead of leaving a pending review until you say submit. Say "don't post" to keep both in the reply. A transient `gh` failure (host name, TLS timeout, connection reset, HTTP 5xx) is retried up to 3 times, a 4xx never is; each body ends with a hidden `<!-- repo-context-review … sha=<head> -->` marker, and an entry whose marker is already on the PR from your account is not posted again, so a review you wrote by hand no longer counts as posted; if the re-read before a retry fails, the run stops and reports; a pending review of yours blocks only the code review, and the summary is still posted; and the run reads both back and ends with a status line and both links, or names the entry that is missing and the error ([#168](https://github.com/libterty/repo-context-review/issues/168)).
- Breaking for scripts and hooks that call `check-draft`: each body must now end with the hidden marker line for its kind and the `--head` SHA, `<!-- repo-context-review summary|review sha=<SHA> -->`. A body with the marker missing, stale or for the other kind fails with exit 1 and one line that names the marker to add ([#168](https://github.com/libterty/repo-context-review/issues/168)). The exit codes keep their meaning, so this is a minor release; the [version policy](docs/reference/json-and-cli.md#version-policy) now says the shape rules `check-draft` checks may get stricter in a minor release.
- A PR comment or finding opens with a concrete outcome, such as which file stops being written or which request fails, not with a characterization such as the blast radius, the severity or the category; those belong in the finding title and the severity label ([#208](https://github.com/libterty/repo-context-review/issues/208)).
- PR comments name files, types, functions and domain concepts the way the repository names them at the reviewed commit, or at the base for a name the change removes or renames, not with a shorter word the reviewer made up ([#207](https://github.com/libterty/repo-context-review/issues/207)).
- When a profile applies, the agent also reads its other sections (architecture, cross-repository relationships, checklists, review history), starting with those `sections` marks, and verifies the consumers, branches and files they name with read-only `gh api`. An Open question about something the profile locates is asked only after that lookup failed, and says what failed. The writing guide adds: if the evidence's location is known and readable, read it instead of asking ([#172](https://github.com/libterty/repo-context-review/issues/172)).

### Fixed

- The README's optional `check-draft` hook decides by the body a `gh` command sends, not by the command. A body that starts with `### PR summary` or `### Code review` needs a passing `check-draft` of that file in the same command, also when it goes out through `gh issue comment`; an inline one is blocked with a message to send it from a file. A body file the hook cannot read is blocked unless the same command checks it, a body read with `$(cat FILE)` counts as that file, a new line after `&&` keeps the chain, and `./FILE` matches `FILE`. Only the `gh` command's own words are read, so `gh pr diff N | grep -F x` goes through, and a `check-draft` piped into another command no longer counts as a check. A `gh` inside `$(…)` or after `timeout` or `if` is still read, a post after `&` no longer counts an earlier check, `check-draft … && gh … || echo failed` goes through, `$(cat < FILE)` counts as FILE, and a heredoc whose delimiter has a `-` or never closes, or a `<<` inside quotes, no longer hides a later post. A quoted heredoc delimiter with a space, such as `<<'END DRAFT'`, is read whole, and a `gh` that appears only inside quotes, as in `git commit -m "… gh pr comment …"` or a `grep` pattern, no longer blocks the command; one inside `$( )`, backticks, `bash -c` or `eval` is still read. A JSON review body is still blocked, with a message that shows how to send inline comments as `-f 'comments[][path]=…'` fields. Replies, issue comments and inline review comments are no longer blocked ([#170](https://github.com/libterty/repo-context-review/issues/170)).

## [1.6.1] - 2026-12-25

### Changed

- Internal refactor with no change in behavior: `src/` is split into smaller modules and shorter functions, and clippy now rejects functions over 50 lines. The CLI and the JSON output are byte-for-byte the same as in 1.6.0 ([#129](https://github.com/libterty/repo-context-review/issues/129)).
- The README opens with a demo video and GIF of a real review, followed by How to use, Why this repo and What you get ([#189](https://github.com/libterty/repo-context-review/pull/189)). Its workflow diagram now shows the Analyze and Deliver stages, including the pending review and when you decide ([#178](https://github.com/libterty/repo-context-review/pull/178)).

## [1.6.0] - 2026-12-24

### Added

- `check-draft --kind summary|review --head SHA [FILE]` checks a PR summary or code review draft against the posted format in `references/writing.md` before it is posted, offline. It exits 1 with one line per problem and 2 on a usage error. The skill posts only a body that passed, in the same command as the check, and the README has an optional Claude Code `PreToolUse` hook that enforces it on one machine ([#161](https://github.com/libterty/repo-context-review/pull/161)).
- The README lists the agent commands `upgrade`, `sync-profiles`, `suggest-rules` and `research` ([#156](https://github.com/libterty/repo-context-review/pull/156)).

### Changed

- A review of a PR or branch always ends with the PR summary and code review drafts, also when it has no findings. For a GitHub PR the agent creates the code review as a pending review by default, visible only to you; nothing is shown to others until you tell it to submit. Say "don't post" to keep everything in the reply ([#158](https://github.com/libterty/repo-context-review/pull/158)).
- The code review's diagram is reviewed by a separate subagent before it is posted, and checked on the rendered PR page after it is submitted. Posted flowcharts start with an `init` line that turns off Mermaid's HTML labels, because GitHub cut off labels of any length; the 25-character guideline is gone ([#162](https://github.com/libterty/repo-context-review/pull/162)).

## [1.5.0] - 2026-12-24

### Migration

This release changes how profiles are matched. A `repository:` header written as a bare path in 1.4.0, such as `` `repository: owner/repo` ``, no longer matches; review prints a count of skipped profiles on stderr. Rewrite each header to the repository's canonical HTTPS URL:

- GitHub: `` `repository: https://github.com/<owner>/<repo>` ``
- Azure DevOps: `` `repository: https://dev.azure.com/<org>/<project>/_git/<repo>` ``

Then run `repo-context-review sync-profiles` for private profiles. `suggest-rules` and `research` offer the rewrite when they find an old header.

### Changed

- A profile's `repository:` header is now the repository's canonical HTTPS URL, such as `https://github.com/<owner>/<repo>` or `https://dev.azure.com/<org>/<project>/_git/<repo>`. Matching turns each remote into the same form and compares host and path, so the same path on another platform no longer matches. `profiles[].repository` in the JSON shows the URL. A bare-path header from 1.4.0 is reported as invalid and no longer matches; rewrite it to the URL ([#152](https://github.com/libterty/repo-context-review/pull/152)).
- SSH config host aliases are compared as written. A profile can list the alias URL as a second `repository:` badge ([#152](https://github.com/libterty/repo-context-review/pull/152)).

### Fixed

- Remotes ending in `.GIT` and GitHub over SSH on port 443 (`ssh.github.com`) now match their profile ([#152](https://github.com/libterty/repo-context-review/pull/152)).
- When discovery skips profiles because of an invalid `repository:` header, stderr reports how many were skipped, without paths ([#152](https://github.com/libterty/repo-context-review/pull/152)).

## [1.4.0] - 2026-12-24

### Added

- `review` lists the profile rules that apply to the changed paths in a new `profile_rules` key: the matching profile, the `applicable` rule IDs, rules that are not active and fields that are invalid. Only IDs and codes are printed, never rule text. A profile is matched to the checkout by its `repository:` header against the Git remotes (GitHub and Azure DevOps forms), or named with the new `--profile PATH` flag. The binary reads installed profiles locally and stays network-free ([#147](https://github.com/libterty/repo-context-review/pull/147)).
- Profile rules can carry a field line with `severity`, `paths`, `status` and `source`, plus good and bad examples. Only `active` rules whose `paths` cover a changed file apply ([#143](https://github.com/libterty/repo-context-review/pull/143)).
- `research <repo-url> [expose]` maintenance command: researches a repository at a pinned commit and drafts its review profile, private by default, public with `expose` only for a public repository. Nothing is written before the user approves each rule ([#149](https://github.com/libterty/repo-context-review/pull/149)).
- `suggest-rules <repo-url> [count]` maintenance command: drafts `pending` profile rules from asks that were accepted in at least two merged PRs ([#146](https://github.com/libterty/repo-context-review/pull/146)).
- Reviews read the PR's existing review threads first, do not repeat an issue already raised, and mark each automated reviewer finding agree, partly agree or disagree in the report ([#141](https://github.com/libterty/repo-context-review/pull/141)).
- Decision questions: author choices with no stated reason (defaults, limits, permissions, failure behavior, new dependencies) are asked as trade-off questions, at most three, without a severity ([#138](https://github.com/libterty/repo-context-review/pull/138)).
- `CHANGELOG.md` ([#122](https://github.com/libterty/repo-context-review/pull/122)).

### Changed

- The posted review is split into a PR summary comment (description, Merge Risk across blast radius, behavioral complexity and potential damage, alternatives, files changed) and a code review with findings grouped by High, Medium and Low, a fix prompt per finding and a diagram that is open by default ([#133](https://github.com/libterty/repo-context-review/pull/133)).
- A Confidence Score of 5 also needs three merge checks: the base did not change the same files, CI that builds or tests the code passed on the reviewed commit, and every changed line of governance files was read. A failed or unreadable check caps the score at 4 ([#140](https://github.com/libterty/repo-context-review/pull/140)).
- Project rule files (`AGENTS.md`, `CLAUDE.md`, `CODEOWNERS` and similar) are read at the merge base, never at the PR head. A change to them is reviewed as code ([#139](https://github.com/libterty/repo-context-review/pull/139)).
- Governance files, such as `CODEOWNERS`, agent instruction files, review bot settings and CI workflows, trigger a deeper-review suggestion even when every changed path is Markdown ([#137](https://github.com/libterty/repo-context-review/pull/137)).
- Public profiles moved to `references/projects/public/<repo>/profile.md`, matching `secrets/<repo>/profile.md`. The Floci profile is now `references/projects/public/floci/profile.md` ([#145](https://github.com/libterty/repo-context-review/pull/145)).
- Contributors: issues without a label get one from their Conventional Commits title ([#131](https://github.com/libterty/repo-context-review/pull/131)).

## [1.3.1] - 2026-12-24

### Added

- Posted PR reviews carry a review summary above the inline comments: overview, Confidence Score, important files, a Mermaid diagram and open questions (`references/writing.md`) ([#105](https://github.com/libterty/repo-context-review/pull/105)).
- Every `file:line` in a posted review is a permalink pinned to a full commit SHA, and lines meant only for the requester stay out of the posted summary ([#111](https://github.com/libterty/repo-context-review/pull/111), [#115](https://github.com/libterty/repo-context-review/pull/115)).
- The agent posts a review as a pending review through the GitHub API, prints the summary in its reply, and submits only when the user says so ([#119](https://github.com/libterty/repo-context-review/pull/119)).
- The security checklist asks to confirm that the environment, branch or tag gate a CI trust policy names exists and is protected, using read-only API calls ([#106](https://github.com/libterty/repo-context-review/pull/106), [#115](https://github.com/libterty/repo-context-review/pull/115)).
- When the PR head commit is not in the local clone, the agent asks before fetching `pull/<n>/head`; without consent it reviews through read-only `gh`, lists what it could not check and caps the Confidence Score at 4 ([#110](https://github.com/libterty/repo-context-review/pull/110)).

### Changed

- `diagram` uses upstream mermaid-text pinned to a Git commit. Flowchart labels with matched `<b>`/`<i>` tags now render without the tags ([#104](https://github.com/libterty/repo-context-review/pull/104)).
- `docs/research*.md` is split into a documentation index (`docs/README.md`), the review guide (`docs/guides/review-workflow.md`) and the JSON and CLI contract (`docs/reference/json-and-cli.md`). The old pages redirect to the new headings; the old SVG URLs no longer resolve ([#113](https://github.com/libterty/repo-context-review/pull/113), [#117](https://github.com/libterty/repo-context-review/pull/117)).
- Contributors: every PR must close an issue in this repository (`Closes #N` in the description), reviewers and assignees are set automatically, and Qodo reviews after a code owner approves or adds the `qodo-review` label. See [CONTRIBUTING.md](CONTRIBUTING.md#pr-automation) ([#109](https://github.com/libterty/repo-context-review/pull/109), [#115](https://github.com/libterty/repo-context-review/pull/115)).

## [1.3.0] - 2026-12-23

### Added

- `diagram [FILE]` subcommand: draws the Mermaid flowchart, sequence and ER diagrams of a Markdown report (or stdin) as terminal text, with `--ascii` for plain characters. Input over the documented limits exits 1 ([#101](https://github.com/libterty/repo-context-review/pull/101)).
- `call_candidates_hop_1_name_matched` and `call_candidates_hop_2_name_matched` list the hop edges matched by name only, so the agent knows which edges to verify first ([#93](https://github.com/libterty/repo-context-review/pull/93)).
- Saved repository map format for `--plan advanced` reviews (`references/map.md`), with a staleness check before use ([#90](https://github.com/libterty/repo-context-review/pull/90)).

### Changed

- Tests, fixtures, comments and docs that the reviewed change itself adds no longer count as evidence that a suspicious behavior is intended ([#89](https://github.com/libterty/repo-context-review/pull/89)).

### Fixed

- Call candidates match a changed function by its full path instead of its last name segment, which drops same-name false matches; each hop lists production code before tests and fixtures. The order of `items` in `call_candidates_hop_*` changes ([#91](https://github.com/libterty/repo-context-review/pull/91)).
- Hop 2 lists full-path matches before name-only matches ([#95](https://github.com/libterty/repo-context-review/pull/95)).

## [1.2.0] - 2026-12-23

### Added

- `--plan basic|advanced` for `map`, `trace` and `review`. `basic` is the default and prints the same output as 1.1.0; `advanced` adds `"plan": "advanced"` ([#78](https://github.com/libterty/repo-context-review/pull/78)).
- `review --plan advanced` adds `prior_reverts_for_changed_paths`: commits on the changed paths whose message mentions revert, rollback, incident or hotfix, from local `git log` only ([#81](https://github.com/libterty/repo-context-review/pull/81)).
- Rust call candidates up to two hops, and `parse_errors.rust` ([#86](https://github.com/libterty/repo-context-review/pull/86)).
- Report format (`references/report.md`): a Mermaid diagram per mode, and for reviews a Confidence Score, an impact line and `P0`/`P1`/`P2` finding labels ([#69](https://github.com/libterty/repo-context-review/pull/69)).
- The agent suggests rerunning with `--plan advanced` when the review JSON shows deployment, dependency, CI or large changes ([#79](https://github.com/libterty/repo-context-review/pull/79)).
- Project profiles can add an optional threat model (assets, trust boundaries, entry points), read together with `security_review` ([#80](https://github.com/libterty/repo-context-review/pull/80), [#83](https://github.com/libterty/repo-context-review/pull/83)).

### Changed

- The writing guide (`references/writing.md`) applies to map, trace and review reports as well as comment drafts. Claims must match how far they were verified, and cited docs are quoted rather than screenshotted ([#67](https://github.com/libterty/repo-context-review/pull/67), [#68](https://github.com/libterty/repo-context-review/pull/68)).
- Contributors: pull requests are no longer tested on macOS. The macOS arm64 tests run in the `macOS` workflow after a change reaches `main` ([#82](https://github.com/libterty/repo-context-review/pull/82)).

## [1.1.0] - 2026-12-23

### Added

- `sync-profiles [DIR]` subcommand: copies the private profiles in `references/projects/secrets/` of a checkout into both user installs, and refuses a target that a Git repository would commit ([#60](https://github.com/libterty/repo-context-review/pull/60)).
- `install user` also writes `bin/repo-context-review-upgrade` on macOS and Linux. The script downloads a release with `gh`, verifies the checksum, attestation and `--version`, restores the old install on failure and carries private profiles over. The binary itself still never uses the network ([#60](https://github.com/libterty/repo-context-review/pull/60)).
- Floci review profile rules G13 to G16 ([#62](https://github.com/libterty/repo-context-review/pull/62)).

## [1.0.1] - 2026-12-22

### Changed

- Profiles under `references/projects/secrets/` are ignored by Git and never embedded in the binary. The agent applies them like any project profile but never quotes them in a PR comment, issue or external service ([#56](https://github.com/libterty/repo-context-review/pull/56)).
- The macOS arm64 release binary is cross-compiled on Linux. It still targets macOS 11.0 or later ([#59](https://github.com/libterty/repo-context-review/pull/59)).

## [1.0.0] - 2026-12-22

First release. The skill runs a Rust binary, and the JSON output and CLI are a stable contract from this version.

### Added

- `map`, `trace NAME` and `review` (`--base`, `--staged` or `--worktree`) commands, and `install user` / `install project` for Codex and Claude Code ([#53](https://github.com/libterty/repo-context-review/pull/53)).
- Call candidates up to two hops for Python, TypeScript, JavaScript and Go, parsed with tree-sitter ([#48](https://github.com/libterty/repo-context-review/pull/48), [#50](https://github.com/libterty/repo-context-review/pull/50), [#51](https://github.com/libterty/repo-context-review/pull/51)).
- `project_context` and `security_review` in the output, with the evidence and security checklists the agent follows ([#44](https://github.com/libterty/repo-context-review/pull/44)).
- `review --ticket URL` to check a change against ticket specs; the CLI never fetches the URL ([#39](https://github.com/libterty/repo-context-review/pull/39)).
- Floci review profile for floci-io/floci ([#38](https://github.com/libterty/repo-context-review/pull/38), [#54](https://github.com/libterty/repo-context-review/pull/54)).
- Frozen JSON and CLI contract with a version policy ([#52](https://github.com/libterty/repo-context-review/pull/52)).
- Release archives for four platforms with `SHA256SUMS` and build provenance attestations ([#46](https://github.com/libterty/repo-context-review/pull/46)).

[Unreleased]: https://github.com/libterty/repo-context-review/compare/v1.8.0...HEAD
[1.8.0]: https://github.com/libterty/repo-context-review/compare/v1.7.0...v1.8.0
[1.7.0]: https://github.com/libterty/repo-context-review/compare/v1.6.1...v1.7.0
[1.6.1]: https://github.com/libterty/repo-context-review/compare/v1.6.0...v1.6.1
[1.6.0]: https://github.com/libterty/repo-context-review/compare/v1.5.0...v1.6.0
[1.5.0]: https://github.com/libterty/repo-context-review/compare/v1.4.0...v1.5.0
[1.4.0]: https://github.com/libterty/repo-context-review/compare/v1.3.1...v1.4.0
[1.3.1]: https://github.com/libterty/repo-context-review/compare/v1.3.0...v1.3.1
[1.3.0]: https://github.com/libterty/repo-context-review/compare/v1.2.0...v1.3.0
[1.2.0]: https://github.com/libterty/repo-context-review/compare/v1.1.0...v1.2.0
[1.1.0]: https://github.com/libterty/repo-context-review/compare/v1.0.1...v1.1.0
[1.0.1]: https://github.com/libterty/repo-context-review/compare/v1.0.0...v1.0.1
[1.0.0]: https://github.com/libterty/repo-context-review/releases/tag/v1.0.0
