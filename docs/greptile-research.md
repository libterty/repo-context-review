# What Greptile's deeper reviews add, and what this skill can adopt

[繁體中文](greptile-research.zh-TW.md) · [Design notes](research.md) · [Installation and commands](../README.md)

Research for [#65](https://github.com/libterty/repo-context-review/issues/65), checked on 2026-12-23 against public sources only: Greptile's docs, blog and changelog, a public talk write-up, Anthropic's customer story, and public PR comments by `greptile-apps[bot]`. No private API, sign-up, login bypass or decompiling. Each claim is marked **Verified** (a public source says it, linked) or **Inferred** (our reading of the sources, not confirmed). Output formats (diagram, Confidence Score, P0 to P2) belong to [#64](https://github.com/libterty/repo-context-review/issues/64) and are covered here only where they show how the deeper reviews work.

## Conclusions

1. **Greptile does not publish how Plus and Apex differ inside.** The only technical statement is that higher tiers have "more time to run subagents and tasks in parallel". Agent counts, models and step limits are not public. Anything more is inference.
2. **Three ideas transfer to a local, read-only skill without a service:** split a review into hypotheses and verify each one separately; decide per change how deep to look; and read a repository's past reverts and incidents during every review. The first two need only SKILL.md changes. The third needs a small binary addition that stays local.
3. **The hosted parts do not transfer:** a prebuilt graph kept up to date by a service, learning from reactions, TREX running the app in a sandbox, and auto-approval. They need a server, uploaded code, executed code or write access to the PR. This project keeps them out.
4. **`--plan basic|advanced` is a good home for the binary side.** `basic` stays the default and its output stays byte for byte the same. `advanced` adds local-only keys. This is a minor version change under the [version policy](research.md#version-policy).
5. **Experiment A (hypothesis-split review) was not run.** It needs several reviews with a separate agent per hypothesis, outside this PR's scope. It is the first step of follow-up R3, so this PR uses `Refs #65`.

## Greptile features

| Feature | What public sources say | Status |
|---|---|---|
| Review tiers | Base 1 credit "Thorough code review with full codebase context", Plus 3 credits "A deeper review for PRs that need extra scrutiny", Apex 10 credits "Our most intensive review for large, complex PRs". Auto "picks a tier for each PR from its size, risk, and complexity". Set with `"effort"` in `.greptile/config.json` or by rules on label, target branch, file path or files changed (first match wins). A comment can raise the tier for one review but cannot lower it. Plus and Apex show their tier next to the Confidence Score | Verified: [review tiers](https://www.greptile.com/docs/code-review/review-tiers), [config reference](https://www.greptile.com/docs/code-review/greptile-config-reference) |
| What a higher tier does | "each review has more time to run subagents and tasks in parallel". Correct P0/P1 findings per PR, from 0 to 10 changed files up to 28+: Apex 0.67 to 2.55, Plus 0.57 to 1.67, Base 0.42 to 1.23. No sample size or method | Verified: [Plus and Apex](https://www.greptile.com/blog/introducing-plus-and-apex) |
| Auto tier routing | "Smarter Auto tier routing" (2026-11-23) chooses per review "based on PR scope and risk" | Verified: [changelog](https://www.greptile.com/changelog). The model behind it is not public |
| One agent per hypothesis | v5 "spins up a swarm of agents that each explore one hypothesis for a potential bug", narrowly scoped, run in parallel. A/B test over more than a million PRs: median review time 5:04 to 2:25, comments addressed 52% to 66% | Verified: [Greptile v5](https://www.greptile.com/blog/greptile-v5). How hypotheses are produced, and whether a separate verification step exists, is not described |
| Agent loop with tools | v3 runs "in a loop" with codebase search and learned rules, following nested calls across files ("multi-hop"). Built on the Claude Agent SDK; tools for codebase context, "semantically similar functions" and git history; can trace a commit back to its PR; a memory subagent reads coding standards, `claude.md` and Cursor rules; hooks make sure "every file in a pull request gets examined"; about 90% prompt cache hits | Verified: [v3](https://www.greptile.com/blog/greptile-v3-agentic-code-review), [Anthropic customer story](https://claude.com/customers/greptile) |
| Model routing | "the right-sized model, both frontier and open source, for each subtask". Reviewing with a different model family than the one that wrote the code ("model inversion") raises catch rate by about 10% | Verified: [how to build a code review agent](https://www.greptile.com/blog/how-to-build-a-code-review-agent) (from an AI Engineer talk, Oct 2026), [changelog](https://www.greptile.com/changelog) |
| Codebase graph | Built at sign-up: directories, files, functions, classes and variables, joined by calls, imports, dependencies and variable use. A review asks it for a function's dependencies, every caller, and similar functions | Verified: [graph-based context](https://www.greptile.com/docs/how-greptile-works/graph-based-codebase-context). Update method and language list are not given |
| Knowledge base | Per repository: an index (architecture, glossary, file map), one doc per module and flow (what it does, how it connects, risk areas, key files), and past revert, rollback and incident PRs. Read on every review; the team can edit it; kept up to date from changes | Verified: [knowledge base](https://www.greptile.com/docs/how-greptile-works/knowledge-bases), [changelog](https://www.greptile.com/changelog) (2026-08-25) |
| Learning from feedback | Team PR discussion, replies, 👍/👎 (only these two train it), first vs last commit to see what was addressed. A comment type ignored 3+ times is suppressed, but "Security issues (always flagged)" and "Logic errors (never suppressed)" | Verified: [memory and learning](https://www.greptile.com/docs/how-greptile-works/memory-and-learning), [reducing nitpicks](https://www.greptile.com/docs/how-greptile-works/nitpicks), [training](https://www.greptile.com/docs/code-review/training-the-learning-system) |
| Noise controls | `strictness` 1 to 3 (default 2); `commentTypes` from `logic`, `syntax`, `style`; `ignorePatterns` | Verified: [controlling nitpickiness](https://www.greptile.com/docs/code-review/controlling-nitpickiness) |
| Custom rules | `rules` with `rule`, `id`, `scope` globs, `severity` (`low`/`medium`/`high`), inherited by directory; `rules.md`; `files.json` lists repository files the reviewer should read | Verified: [config reference](https://www.greptile.com/docs/code-review/greptile-config-reference) |
| Cross-repo context | `context.repos` or a Repo Cluster: other repositories are cloned read-only for the reviewer | Verified: [cross-repo context](https://www.greptile.com/docs/code-review/cross-repo-context) |
| Security Review | Separate from code review; "uses a threat model to understand what each repository needs to protect"; threat models are built "in the background" and viewable per repository; Intelligent Routing can skip PRs "unlikely to introduce a security risk"; findings are P0 to P2. The Security Agent (2026-07-28) combines static scanning, dependency checks and AI exploit detection | Verified: [overview](https://www.greptile.com/docs/security-review/overview), [setup](https://www.greptile.com/docs/security-review/setup), [analytics](https://www.greptile.com/docs/security-review/analytics), [changelog](https://www.greptile.com/changelog). Threat model content and routing logic are not public |
| TREX | Finds the user flows a PR affects, starts the app in a sandbox, uses it like a user, posts results and a video. 3 credits per run | Verified: [TREX](https://www.greptile.com/docs/trex/overview) |
| Auto-approve | Approves only after a "clean 5/5" review, under a risk ceiling (`low` to `critical`), with path filters; the policy is read from the base branch | Verified: [auto-approve](https://www.greptile.com/docs/code-review/auto-approve-prs), [config reference](https://www.greptile.com/docs/code-review/greptile-config-reference) |

### Inferred

- **Inferred:** tiers differ mainly in time budget and the number of parallel agents (credits 1:3:10), and maybe in how many hops each hypothesis may follow. Only "more time" is stated.
- **Inferred:** hypotheses come from the diff plus graph lookups (for example "this caller still passes the old unit"), and each agent tries to prove or refute one. v5 says false positives went down but does not name a verification step.
- **Inferred:** "semantically similar functions" uses embeddings. The sources name the tool, not the technique.
- **Inferred:** Auto's "risk" uses at least the signals its rule builder exposes: target branch, paths and changed-file count.
- **Inferred:** the PR-level `[Low/Medium/High impact]` label rates how far the change reaches, independent of findings (see the survey below). No doc defines it.

### Searched for, not found

No public talk or interview explains how hypotheses are produced or checked. The AI Engineer talk ([video](https://www.youtube.com/watch?v=4UtrRVtUN_g), [write-up](https://www.startuphub.ai/ai-news/artificial-intelligence/2026/greptile-shows-how-not-to-build-review-bots)) covers sandboxes, a living wiki, model routing and cost ($3 to $25 per PR for a minimal loop), not the hypothesis step. The docs have no changelog entry or page on threat model contents.

## What public reviews show

`gh api search/issues` for public PRs that `greptile-apps[bot]` commented on between 2026-12-01 and 2026-12-22, first PR per repository with a summary comment: 20 PRs, plus [floci-io/floci#11924](https://github.com/floci-io/floci/pull/11924#issuecomment-7974347776). Only the last summary comment and the bot's inline comments were read.

| PR | Engine | Tier badge | Score | Impact | Diagram | Inline badges |
|---|---|---|---|---|---|---|
| [AmaraNecib/mizan#97](https://github.com/AmaraNecib/mizan/pull/97) | v5 | plus | 5 | Medium | - | - |
| [BerriAI/litellm#60759](https://github.com/BerriAI/litellm/pull/60759) | v5 | - | 4 | Medium | - | P2 |
| [BloomBooks/BloomDesktop#9447](https://github.com/BloomBooks/BloomDesktop/pull/9447) | v5 | - | none | Medium | - | 2 P1, 2 P2 |
| [Guck111/calm-calendar#405](https://github.com/Guck111/calm-calendar/pull/405) | v5 | - | 5 | Low | - | - |
| [Infisical/infisical#10809](https://github.com/Infisical/infisical/pull/10809) | v5 | plus | 4 | Medium | - | P2 |
| [Triad-Labs-Inc/zeke-desktop#560](https://github.com/Triad-Labs-Inc/zeke-desktop/pull/560) | v5 | - | 5 | High | - | P1 (earlier review) |
| [bitofbytes-io/bitofbytes#265](https://github.com/bitofbytes-io/bitofbytes/pull/265) | v5 | - | 5 | Low | - | - |
| [bitofbytes-io/dined#193](https://github.com/bitofbytes-io/dined/pull/193) | v5 | - | 5 | Low | - | - |
| [bruin-data/ingestr#1550](https://github.com/bruin-data/ingestr/pull/1550) | v6 | - | 5 | Medium | - | - |
| [cameri/nostream#1631](https://github.com/cameri/nostream/pull/1631) | v6 | - | 5 | Low | - | - |
| [chrisbanes/skills#517](https://github.com/chrisbanes/skills/pull/517) | v5 | - | 5 | Medium | - | - |
| [doop-design/doop#1027](https://github.com/doop-design/doop/pull/1027) | v5 | - | 4 | Medium | flowchart | 2 P2 |
| [elie222/rakazo#10338](https://github.com/elie222/rakazo/pull/10338) | v5 | - | 5 | Low | - | - |
| [jeremylongshore/intent-audit-harness#309](https://github.com/jeremylongshore/intent-audit-harness/pull/309) | v5 | - | 5 | Low | - | - |
| [jeremylongshore/j-rig-skill-binary-eval#540](https://github.com/jeremylongshore/j-rig-skill-binary-eval/pull/540) | v5 | - | 4 | Medium | flowchart | P2 |
| [karakeep-app/karakeep#3644](https://github.com/karakeep-app/karakeep/pull/3644) | v5 | - | 5 | Medium | - | - |
| [morluto/rea#23540](https://github.com/morluto/rea/pull/23540) | v5 | - | 5 | Low | - | - |
| [mulindwavictor727-star/football_glory#10](https://github.com/mulindwavictor727-star/football_glory/pull/10) | v5 | - | 4 | Medium | flowchart | P1, 3 P2 |
| [omacom/omarchy#24196](https://github.com/omacom/omarchy/pull/24196) | v5 | - | 5 | Medium | - | - |
| [paperclipai/paperclip#26865](https://github.com/paperclipai/paperclip/pull/26865) | v5 | - | 5 | Low | - | 3 P2 (earlier reviews) |
| [floci-io/floci#11924](https://github.com/floci-io/floci/pull/11924) | v5 | - | 5 | Medium | flowchart | P1 (earlier review) |

What the sample shows (Verified by the comments above; the pattern is Inferred from 21 PRs):

- **Impact and score are separate axes.** zeke-desktop is High impact with 5/5; most Medium PRs are also 5/5. Low impact goes with "documentation-only" or "test-only" changes. When open findings exist, the impact sentence says what the change reaches ("The change reaches AWS credential and region fields across several model-request routes") instead of a merge verdict.
- **Score is not a strict function of the worst severity.** football_glory has an open P1 and scores 4, while the docs map P1-type "implementation issues" to 3. No score below 4 appeared.
- **Tiers rarely show.** 2 of 21 carry a `Tier: plus` badge next to the score; no Apex. Base shows nothing, as the docs say.
- **Diagrams are uncommon and all flowcharts** (4 of 21). No sequence, ER or class diagram in the sample.
- **No P0 in the sample.** Inline badges: 5 P1, 13 P2.
- **Stated limits are not findings.** 4 summaries say the author documented a limitation, so it "was not reported" as a defect. This skill already has the same rule (an approach the linked issue settled is not a finding).
- **Machine-readable markers:** every summary starts with `<!-- greptile_summary -->`; 20 carry `<!-- greptile_confidence_score:N -->` (BloomDesktop has none). The footer shows the review count, last reviewed commit and engine version (`v5`, and `v6` on 2 PRs, which no public page mentions yet).

## Compared with this repository

| Greptile | Here | State | What it would take |
|---|---|---|---|
| Codebase graph (prebuilt, kept current) | Scanned on each run from diff hunks; tree-sitter call candidates for Python, TS/JS and Go, two hops (`call_candidates_hop_1`, `_hop_2`); 5,000 candidate files; `src/callgraph/` | Partial | A persistent index needs a cache on disk and an invalidation story; skip. More languages (Rust, Java) is a minor binary change per language in `src/callgraph/` |
| Similar functions | `git grep` by name; no shape or semantic search | Missing | Name and signature similarity could be computed locally in `src/callgraph/`; embeddings would need a model. Later |
| One agent per hypothesis | One agent; SKILL.md step 5 "Try to disprove each issue" | Partial | SKILL.md: list hypotheses first, verify each separately, use subagents when the host supports them. No binary change |
| Tier / effort | `--limit`, `--focus`; neither changes how deep the agent checks | Missing | Experiment B: an effort rule works from today's JSON; put it in SKILL.md. Binary side via `--plan` |
| Knowledge base | `map` returns leads; SKILL.md saves a map only when asked; `prior_commits_for_changed_paths`, `git log -S` | Partial | Fixed map format in a reference file, saved where the user says, with the revision it was built from. Revert and incident leads from local `git log` |
| Learning from feedback | `references/projects/*.md`, written by hand from public review threads (Floci profile) | Partial | Document the read-only procedure that produced the Floci profile so it can be repeated. Reaction-based learning needs a service: skip |
| Custom rules with scope and severity | Project profiles; trusted project rules (`AGENTS.md`, `CLAUDE.md`) | Partial | Profiles could tag rules with path scope and severity; doc-only |
| Cross-repo context | Single repository | Missing | Read sibling checkouts the user names, read-only. Later |
| Security Review with threat model | `security_review` (`status`, `checks`, `dependency_changes`, `deployment_changes`) and `references/security.md` | Partial | A short per-repository threat model section in project profiles (assets, trust boundaries, entry points). Doc-only |
| Intelligent Routing for security | `security_review.status` is `review_required` for every non-empty diff (Experiment B: 6 of 6, docs-only included) | Missing | Routing should key on `checks`, not `status`; doc-only rule first |
| TREX | Read-only by default; never runs the code under review | Out of scope | Running the change breaks the read-only default; leave out |
| Auto-approve | Never posts unless asked | Out of scope | Needs write access to the PR; leave out |
| Confidence Score, impact, diagram, P0 to P2 | Not yet | Missing | [#64](https://github.com/libterty/repo-context-review/issues/64) |

## Experiments

### A. Hypothesis-split review (not run)

Not run in this PR. Doing it properly means picking 3 public PRs that were later reverted, running the current skill once, then running "list hypotheses, then one agent per hypothesis" once, and comparing confirmed findings and false positives. That needs several full agent reviews, so it is the first task of R3 below, with its raw output kept in that issue. Nothing here claims a result.

### B. An effort rule from today's JSON

Method: build the binary from this branch and run `review --base C^ --head C` on six commits of this repository: `ef4564d` (docs), `f54fecb` (release), `eabff75` (feature), `eb960d4` (CI), `a78e86a` (Rust switch), `b43a798` (Go call candidates). Then apply this rule, using only keys in the 1.x contract:

```text
advanced if any of:
  changed.total >= 30
  security_review.deployment_changes.total > 0
  security_review.dependency_changes.total > 0
  a changed path under .github/workflows/, deploy/, infra/ or migrations/
basic if every changed path is documentation (.md, .svg, .txt)
otherwise basic
```

| Commit | Changed | Code files | `checks` | Rule |
|---|---|---|---|---|
| `ef4564d` docs | 1 | 0 | 3 | basic (docs only) |
| `f54fecb` release | 6 | 2 | 4, incl. `dependency_advisories` | advanced (lockfile) |
| `eabff75` feature | 19 | 11 | 4, incl. `deployment_permissions` | advanced (workflow) |
| `eb960d4` CI | 1 | 1 | 4, incl. `deployment_permissions` | advanced (workflow) |
| `a78e86a` Rust switch | 33 | 25 | 5 | advanced |
| `b43a798` Go candidates | 5 | 5 | 3 | basic |

Results:

- The rule needs nothing new from the binary. The Agent can apply it from SKILL.md.
- `security_review.status` is `review_required` for all six, docs included, so it cannot drive routing. The `checks` list can: `dependency_advisories` and `deployment_permissions` appear only when they apply.
- `coverage.omitted_terms` was above 0 in 3 of 6 (58 to 151 terms), so "coverage gap" is too common to trigger a deeper review. It is better used to cap a confidence score (as #64 proposes).
- The 1.1.0 release only bumped this crate's own version, yet `Cargo.toml` and `Cargo.lock` appear in `dependency_changes`, so it went to advanced. The rule should look at the manifest hunks and keep a version-only bump basic.
- This repository is Rust, so `call_candidates_hop_1` and `_hop_2` were 0 in every run. Hop counts cannot be a routing signal for unsupported languages.

### C. A saved repository map (partly run)

`map` on this repository returns 1.4 KB of leads: `areas`, five `entry_candidates`, ten `documents` and `project_context`. It is not a map by itself; SKILL.md step 2 has the Agent turn it into one. `git log --grep` for revert, rollback, incident or hotfix found no commits in this repository's 40, so the revert section would be empty here. What remains for R5: a fixed format, a save location chosen by the user (never inside the reviewed repository by default), the revision it was built from, and a staleness check (`git diff --stat REV..HEAD` on the mapped modules) before a review trusts it. No review was rerun with a saved map, so there is no before/after comparison.

### Raw data

Not committed: the survey stores third-party comment bodies, and review JSON is reproducible. To reproduce, run `gh api -X GET search/issues -f q='commenter:app/greptile-apps is:pr is:public updated:2026-12-01..2026-12-22'`, then for each PR `gh api repos/OWNER/REPO/issues/N/comments` and `gh api repos/OWNER/REPO/pulls/N/comments`, filtered to `greptile-apps[bot]`. Experiment B used the commands in its method paragraph.

## Binary or SKILL.md

| Change | Where |
|---|---|
| Effort rule, hypothesis workflow, threat model notes, map format, profile-mining procedure | SKILL.md (both languages) and `references/*.md`; no contract change |
| `--plan`, revert and incident leads, more languages, more hops, similar functions | Binary (`src/cli.rs`, `src/run.rs`, `src/output.rs`, `src/git.rs`, `src/callgraph/`); contract tables in both languages and `tests/json_contract.rs` |
| Persistent index, embeddings, reaction learning, cross-repo service | Need a service, a model or network access; out of scope |

## Plan levels

The [request in #65](https://github.com/libterty/repo-context-review/issues/65#issuecomment-7978744176) is a `--plan` option: `basic` is today's behavior and the default, `advanced` turns on the features this research finds workable, and more levels can follow. Everything stays local and network-free ([SECURITY.md](../SECURITY.md)).

| Item | Level | Binary output changes |
|---|---|---|
| Effort rule that suggests rerunning with `--plan advanced` (R2) | basic | No (SKILL.md only) |
| Threat model section in project profiles (R6) | basic | No |
| Output format from #64 | basic | No |
| Hypothesis-split verification (R3) | advanced | No; SKILL.md tells the Agent what to do when the plan is advanced |
| Revert and incident leads for changed paths (R4) | advanced | Yes, new key |
| Saved repository map read during review (R5) | advanced | No at first |
| Rust (and other) call candidates | later | Yes; arguably basic once added, since it is a language |
| Third hop, similar functions, local cross-repo reads | later | Yes |
| Persistent index, reaction learning, TREX, auto-approve | not planned | - |

### Proposed `--plan` design (R1)

- **Flag:** `--plan <basic|advanced>` on `map`, `trace` and `review`. Default `basic`. Any other value exits 2, like other bad arguments. Not valid with `install` or `sync-profiles`.
- **No change when omitted:** with no flag, or with `--plan basic`, output is byte for byte what 1.1.0 prints. `tests/json_contract.rs` gets a test that compares the two.
- **Showing the plan:** a top-level `plan` string appears only when the plan is not `basic`. An absent key means `basic`, the same "missing means default" rule the counters use.
- **What advanced adds:** only new keys, each listed in the contract table with "Appears: `--plan advanced`". It never removes or reshapes a basic key, so a consumer that ignores unknown keys keeps working.
- **Limits:** advanced may raise scan limits (raising a limit is minor). It must not lower any.
- **Contract impact:** a new flag and new keys are a **minor** change (1.2.0). Update both contract tables, the README option tables (`tests/docs_switch.rs` checks them against `--help`), SKILL.md in both languages, and `tests/json_contract.rs`.
- **Future levels:** a new value is a minor change. Removing or renaming a level is major.

## Recommendations

Ordered by value over cost. Each is sized as one issue. None needs network access or uploads code; R1, R4 and R7 change the binary, the rest are documentation.

| # | Item | Cost | Risk | Read-only / no network / no upload |
|---|---|---|---|---|
| R1 | Add `--plan basic\|advanced` as above, with only the `plan` key at first | Small: `src/cli.rs`, `src/output.rs`, contract docs, tests | Low; byte-identical default is tested | Kept |
| R2 | SKILL.md effort rule from Experiment B: when to suggest `--plan advanced`, keyed on `checks`, workflow and deploy paths, file count; a version-only bump stays basic | Small: SKILL.md both halves, `tests/skill_md.rs` if needed | Low; wrong routing only costs time | Kept |
| R3 | Run Experiment A on 3 reverted public PRs; if it helps, add the hypothesis workflow to SKILL.md for `--plan advanced`: list hypotheses with their file:line, verify each separately (subagent per hypothesis where the host allows), cap at about 8, keep only confirmed ones | Medium: mostly agent time for the experiment | Medium; more tokens per review; may raise false positives if verification is weak | Kept |
| R4 | `prior_reverts_for_changed_paths` under `--plan advanced`: commits touching changed paths whose subject or body matches `revert`, `rollback`, `incident`, `hotfix` or "This reverts commit" | Small to medium: `src/git.rs`, `src/run.rs`, contract | Low; local `git log` only. Matching words in messages is noisy, so the Agent must read each commit | Kept |
| R5 | Repository map format in a reference file: sections from the knowledge base (overview, glossary, file map, per-flow risk areas, reverts), the revision it was built from, and a staleness check. Saved only when asked, at a path the user picks; read during `--plan advanced` reviews if the user points to it | Medium: reference, SKILL.md | Medium; a stale map misleads, hence the revision check | Kept; saving stays opt-in |
| R6 | Optional "Threat model" section in project profiles (assets, trust boundaries, entry points), and a SKILL.md line to read it with `security_review` | Small | Low | Kept |
| R7 | Rust call candidates in `src/callgraph/` (this repository is Rust and gets none today) | Medium: new grammar, tests, `--help` and docs | Low; minor contract change | Kept |

Not recommended: a persistent graph or embedding index, learning from reactions, TREX-style execution and auto-approval. Each needs a service, a model call from the binary, running untrusted code or writing to the PR.

## Limits of this research

- Experiment A was not run. Experiment C was run only far enough to size the format.
- The survey is 21 recent PRs from one search window, mostly Base reviews. It shows output format, not quality, and no Apex review appeared.
- Greptile's numbers (tier chart, v5 A/B test) come from Greptile, without published method.
- Greptile ships fast (v6 already shows in comments); recheck the sources before acting on a detail.
