# Verify the architecture behind a change

Use the selected revision throughout. Start with the affected component, even in a monorepo. If the CLI is unavailable, use the same process with tracked files and the patch. For a PR whose head commit is not local and was not fetched, read them through `gh` as [SKILL.md](../SKILL.md) describes; `project_context` is then missing, so establish the stack from the manifests and entry points at the pinned SHA.

## Establish the stack

1. Read `project_context.languages`, `manifests`, `signals` and `coverage`. A filename suggests a tool. A dependency declaration suggests availability. Neither proves runtime use. Keep each claim tied to its path and revision.
2. Find the nearest package or build boundary, then check workspace membership, shared configuration and the deployed entry point. Separate production, optional, test, examples, tooling and generated code. A root dependency may serve only one package. For moved or deleted code also inspect the base revision.
3. Confirm a language with source plus a build target. Confirm a framework with registration or startup code. Confirm a store with its configured adapter and a real read or write. Confirm infrastructure with the deployment definition and its consumer. Record competing signals by component. If evidence is missing, say unknown. Avoid reading secret values or live infrastructure.
4. Follow the contract that actually changed. Select relevant rows below. For an unfamiliar stack, use the declared interfaces, integration tests and runtime wiring even when no signature matched. Do not stop at a technology list.

| Boundary | Trace | Evidence that could rule out a regression |
|---|---|---|
| Library or module | Export, call sites, types, units, errors | Compatibility wrapper, alternate implementation, version constraints |
| Request or UI | Entry point, handler, serialization, client | Adapter, validation, feature gate |
| Job, event or stream | Producer, schema, transport, subscription, handler | Dual reads, version negotiation, deduplication, replay policy |
| Storage or batch | Writers, transaction, migration, readers, reports | Backfill, rollback, compatibility during mixed deployments |
| Build or deployment | Configuration source, environment overrides, published artifact, runtime consumer | Target selection, effective defaults, rollout order |
| Long-lived connection | Lifecycle, buffering, timeout, client parser | Cancellation, reconnect and cleanup handling |

For a renamed event field, verify that the new producer and the old consumer can coexist and exchange that event. If the consumer accepts both names, drop the claim. If it is unavailable, identify the missing version or contract. Check [security controls](security.md) separately on every review.

## Evidence from the change itself

Tests, fixtures, comments and docs that the change adds or modifies show what the author intended. They do not show that the behavior is correct, so they cannot rule out a regression. To drop a claim, cite evidence from outside the change: pre-existing tests, specs or ADRs, the linked issue's acceptance criteria, or how a consumer actually behaves. Without it, keep the claim as unconfirmed and name the missing evidence.

When you drop a claim because another section or rule already covers it, confirm that it is the section the procedure in question actually uses, and cite it with file:line in the report. A definition written for one purpose, such as the governance-file list for the deeper-review trigger, does not cover a procedure that points to its own list.

When the docs and the code of a change disagree, decide which side is wrong only when the linked issue's acceptance criteria or a spec clearly supports one side. If it supports the docs, the code is the bug: report the behavior and do not propose a doc-only fix. If it supports the code, propose changing the docs. Otherwise (no such evidence, or the criteria and specs disagree), report the mismatch and ask which behavior is intended.

## Knowledge base items

An item from the optional knowledge base is a lead, like a prior discussion. Read a code item at its revision before you use it, mark a documented decision from a ticket or thread as coming from the knowledge base, and never base a finding on an item alone. See [knowledge base evidence](kb.md#items).

## Fixes of existing findings

When a later commit in the reviewed range fixed an existing finding, from a person or a bot, a resolved thread does not show that the fix is correct. Read that commit's diff. Try the input that triggered the original finding again, then the cases next to it: a value contained in another, values that overlap, a value at the boundary and an empty input. A problem the fix brings in is a finding of this change: link the original thread and name the fixing commit.

For example, a fix that resumes the search one character after each match covers overlapping names such as `Ann Marie` and `Marie Claire`. When `Jane Doe` and `Doe` both match `Jane Doe`, the same fix can report `Doe` twice.

When the fix replaces a value with one computed again (a rerun for a saved output, a fresh fetch for a cached answer, a second read of a file that was already used), check whether the two can differ, such as when a service's answer or the working tree changes in between, and which version each later operation needs. An operation that checks something built from the original against what it was built from, such as a draft checked against the items it cites, needs the original. Report the fix when you can show such an operation now gets only the recomputed value and can reach another verdict than the original would: pass what it would have caught, or reject what it would have accepted. An operation that must act on current state, such as a permission recheck before release, needs the recomputed value; that is "Read, then act" in [guides, runbooks and other procedures](#guides-runbooks-and-other-procedures), not a defect of the substitution. Label a finding as [finding severity](report.md#finding-severity) says; when the difference can let data that must stay hidden get out, apply its rule on short windows. A fix at the reviewed head gets these checks whoever suggested it, including an earlier run of this skill on the same PR. Before you suggest a fix of this kind in the report, check it the same way. When it fails, change the suggestion; when no fix you can think of passes, say what any fix must preserve, such as the output the draft was built from, instead of proposing one. A suggestion that fails is not a finding of the change.

## Caps, truncation and gaps

When the change adds or changes a cap on items, rows, bytes or time (a `LIMIT`, `take(n)`, a page size, a deadline) or the signal for what it cut (a gap, a count, a `truncated` or `complete` flag, an error code), check each of these:

- **The caller's limit.** The output stays within every limit the caller sets, such as a `limit` parameter or a page size, not only the fixed maximum. Look for items added after the caller's limit was applied, such as related items appended to direct hits.
- **Memory per request.** The memory a request can use is the number of rows it loads times the largest row, for example 500 rows of up to 512 KiB. Check that product, and whether the rows are loaded before a check that could make them unnecessary, such as a permission check or an empty recipient list. If the largest row size is not bounded anywhere you can find, the read is unbounded: report it as [finding severity](report.md#finding-severity) says, naming the missing bound.
- **The signal can fire.** When the change or its docs say what happens past the cap, confirm that the code producing the signal sees the items the cap removed. A cap applied before the count (`take(n)` before the total is taken) means the signal never fires: report it.
- **Order with authorization.** Check whether the cap runs before or after a filter that removes what the recipient may not see. When it runs before, hidden items can push out visible ones. Report it as a finding when those visible items are dropped with no way to reach them: no continuation cursor, next page or truncation signal. If the project documents short pages as acceptable, ask instead. What the signal reveals is checked in the next item.
- **The signal is output.** A gap, a count, a flag or an error code reaches the recipient like an item. When the project requires that results, counts or errors not reveal hidden data, each signal must depend only on data the recipient may see; report one that does not, even when the docs describe the counting as intended. When the project states no such requirement, ask whether the signal may reveal that hidden data exists.
- **Limits against the contract.** For every fixed limit the change adds on what the code reads (a size, a count, a time), check what the contract, the docs for that input or the linked issue's acceptance criteria say. A limit that rejects or silently drops input they accept is a finding, with the side that is wrong decided as [evidence from the change itself](#evidence-from-the-change-itself) says. A limit with no stated reason and nothing it contradicts is a [decision question](report.md#decision-questions).

## Reused code and the work it does

Apply this when the change calls existing code in a new place: part of an existing pipeline, a checker, a budget or a cache, or a helper that starts a process, opens a repository or makes a connection. Each item is a finding when you can show it with file:line and the change introduced or worsened it, labeled as [finding severity](report.md#finding-severity) says. A cost that follows from the code needs no measurement, as "There is no measurement" in finding severity says.

- **Part of an existing pipeline.** When new code calls part of a pipeline, or a helper the old code used in another way, diff the new call against the original caller. Report a result the original caller handles that the new one drops, such as an ignored return value that says a code fence was never closed.
- **Budgets and caches in a loop.** When new code runs a checker, a budget or a cache inside a loop, such as once per field or per input file, check whether a limit meant per call is now per item. Report it when the documented input limits allow a worst case far above the single-call one, and name that worst case, such as fields times files times searches per call.
- **Work moved up front.** Compare what the change now does on every run with what the old code did only when needed, such as starting a process, opening a repository or making a network call. Report new work on inputs that need none of it, such as a Git process started for a draft that has nothing to look up.

## Guides, runbooks and other procedures

Apply this when the change adds or changes a procedure that people, agents or scripts follow (a setup or removal guide, a runbook, a restore, rollback or migration procedure, or the commands and runnable examples in a doc or in a rule file an agent follows), or changes code, config or a script that a step of such a procedure runs or reads. Apply "Read, then act" also when changed code reads a value in one statement or call and acts on it in a later one, including two SQL statements. Walk the procedure step by step, as the reader would run it. Each item is a finding when you can show the step or statement and the code or doc line it conflicts with, and the change introduced or worsened the conflict, by changing either side. Label it as [finding severity](report.md#finding-severity) says, including its rule for access-control races. Mention a conflict the change did not introduce or worsen in the coverage line. When a step and the code disagree, decide which side is wrong as [evidence from the change itself](#evidence-from-the-change-itself) says. When the outcome depends on an environment you cannot see, report it as unconfirmed and name the missing evidence.

- **What each command assumes.** For each command, list what it takes for granted: paths such as `~` or `$HOME`, a remote name such as `origin`, the current directory, environment variables and the user it runs as. Compare each with what the code that the step configures actually reads. For example, a script may set `HOME` from the password database and drop `XDG_CONFIG_HOME`, or accept a remote under any name. Report a command that sets up, checks or removes something in a place the code does not read, and compare every other command in the procedure that touches the same files the same way. When a step offers an alternative, such as a custom path, an optional key or another remote name, follow each alternative through every later step that touches the same resource, such as removal and troubleshooting. Report a later step that handles only the default, such as a removal step that deletes a token at the default path after an earlier step allowed the token file elsewhere. When the document says each command runs in a new shell, or an agent runs its commands as separate tool calls, shell state set in one command (variables, `cd`, functions) is gone in the next. A code block that the document runs as one command or one tool call keeps its own state from line to line; only values carried across blocks or tool calls are lost. Walk a snippet that way. Report a command that relies on such a value, such as a check built from `$out` that then runs with an empty argument and passes, and check that a guard makes the later command fail when its input is missing.
- **Examples against their rule.** When the document states a rule and gives a runnable example of it (a command chain, a loop, a script an agent may copy), take one concrete input for each case the rule names (each kind, each output, each exception such as "leave X out of the loop when …", and, for each check that the rule says must stop a later step, such as printing or posting a draft, a failure of that check while every earlier check passes) and follow it through the example line by line. Take only the cases that reach the example under the steps around it: a condition on whether to run the example at all, such as running a cleanup command only when the user asks, belongs to those steps, not to the example. Finding the rule's check somewhere in the example is not enough. Report an example that, for one of these inputs, does what the rule forbids or skips what it requires, even when the prose is right; an exception for an input that reaches the example, stated only in the prose next to it, counts. For example, a loop that requires `.enabled == true` of every retry output rejects a retry that the rule lets through because it printed `"enabled": false`, and when both drafts must pass before they are printed or posted, a summary that passes with a review body that fails must still stop that step.
- **Inputs of each step.** For each step, list the data it needs and where that data comes from: the live system, an earlier step or a backup. Report a step whose input another part of the same document, or the code, says is not kept, such as a comparison against a copy that holds no record of the state being compared.
- **Read, then act.** When a step or a statement reads a value and a later one acts on it (a sequence number, a permission or policy setting, a state flag), check whether the value can change in between and whether the change is caught before the act: a lock, one transaction whose isolation covers both, a recheck or a compare-and-set. Report a gap where a concurrent writer can change the value and the act still goes ahead. This applies to two statements in code as well as to two steps in a doc.
- **Destructive statements.** For an `UPDATE` or `DELETE` in a procedure, check that the `WHERE` clause selects only the rows the procedure means to change. Compare it with the values real rows can hold. A placeholder value such as an all-zero hash can also appear in a real row. Report a clause that can match other rows. A statement that affects every row or a whole table (`TRUNCATE`, `DROP`, or `UPDATE` or `DELETE` without `WHERE`) is reported when the procedure means only some of them.
- **What must stay gone.** When the project has rules for data that must stay deleted, revoked or blocked, trace them through restore, rollback and migration steps as you would trace an access check through code. Report a step that can bring such data back or make it readable again.

## Data, SQL and migrations

Apply this when the change adds or changes a schema, a migration, a query, or code that derives a stored identifier. Each item is a finding when you can show it with file:line and the change introduced or worsened it, labeled as [finding severity](report.md#finding-severity) says. A cost that the code shows grows with the number of rows needs no measurement, as "There is no measurement" in finding severity says. A fact the code cannot show, such as the values production rows actually hold or a choice only the query planner makes, leaves an item unconfirmed; then name the missing evidence.

- **Rows that existed before.** When the change adds a table or column that a new rule reads (a lineage table a revocation follows, a flag a filter checks), find how rows written before the change get into it: a backfill in the migration, a later job, or a documented reason none is needed. For a column added with a `DEFAULT`, check what old rows actually get on the project's database engine, the default or `NULL`, and that it is right for them. Report a rule that misses or misreads existing rows. A rule on data that must stay gone is also traced as ["What must stay gone"](#guides-runbooks-and-other-procedures) says. This applies to every review, not only `--plan advanced`.
- **Inputs of a derived identifier.** When code derives an identifier from other fields at write time (a hash of a key, a name plus a revision), check whether those fields can change later, such as through a rename. Report a response that returns the identifier next to the current value of one of its inputs, so the two disagree after such a change.
- **The same key on every path.** When one path matches records on a key that scopes them (a revision, a version, a tenant, a point in time such as `as_of`), every other path that returns the same kind of record must use that key too, such as related items appended to direct hits. Report a path that drops it. A tenant or other access scope is also checked as the Identity and access row of [the security checklist](security.md) says.
- **Correlated subqueries and unlinked joins.** Read new SQL for them even when the author says performance is unmeasured. Report a correlated subquery over a table that grows, with no index on the column it correlates on, as a finding when its form runs it once per outer row on the project's engine (such as a scalar subquery in the `SELECT` list) or a query plan shows that, and name the bound on outer rows. When the planner decides, as for `EXISTS` or `IN`, keep it unconfirmed and name the query plan on representative data as the missing evidence. Report a join with no condition linking the tables only when both sides can hold more than one row and the product is not intended.
- **Two statements, several checks.** For a value read in one statement and acted on in a later one, apply "Read, then act" in [guides, runbooks and other procedures](#guides-runbooks-and-other-procedures). For several checks that can reject the same input, apply "Order of the checks" in [filters on outgoing data](security.md#filters-on-outgoing-data).

## Validation, verdicts and fixtures

Apply this when the change adds or changes validation of structured input (a schema, a parser, command-line options), code that decides a verdict or score, or fixtures and test data. Each item is a finding when you can show it with file:line and the change introduced or worsened it, labeled as [finding severity](report.md#finding-severity) says. When the evidence is outside the repository, such as a schema that is not vendored, report it as unconfirmed and name the missing evidence.

- **Every field the schema restricts.** When the code validates input against a schema in the repository, compare its checks with the schema field by field: each `required` field, minimum sizes, allowed values and formats. Report a field the schema restricts that the code accepts. When the repository has a schema for an input the change reads and the code does not check the input against it at all, report that too. Options the docs say cannot be combined are checked the same way; when the docs and the code disagree, decide which side is wrong as [evidence from the change itself](#evidence-from-the-change-itself) says.
- **References resolve.** When code accepts a reference that a record makes (a path, a commit, an ID), it must check that the reference resolves at the revision the record names, such as a cited path that exists at that commit with the cited line inside the file. Report code that accepts a reference without that check. When the target is outside the repository, report it as unconfirmed.
- **Strict enough for later use.** When a value that passed a format check is later compared, sorted or used as a key (timestamps compared as strings, versions, IDs), check that the format check rules out values that break that use, such as `2026-99-99T99:99:59Z`. Report a check that accepts them.
- **Defaults a loader fills in.** Apply "Defaults for missing fields" in [inputs that get past a filter](security.md#inputs-that-get-past-a-filter) to any loader whose output a later check or verdict reads.
- **What decides the verdict can be traced.** A value that changes a verdict or a score must be traceable afterwards, with the case it belongs to, in the output, a log or stored state. Report a verdict whose deciding value appears in none of them, as the lost-diagnostic rule in [finding severity](report.md#finding-severity) says. Where the project forbids revealing hidden data, keep a value the recipient may not see out of the output, as [the signal is output](#caps-truncation-and-gaps) says.
- **The same class again.** After you find a defect that comes from a pattern, such as a match that depends on order, a match that is not consumed, or a check missing on one of several inputs, search the rest of the change for the same pattern and report each instance. This extends the second read of a function in [SKILL.md](../SKILL.md) step 5 to the whole change.
- **Fixtures agree with themselves.** When a fixture holds several fields that describe one outcome (findings, verdicts, a draft that reports them), check that they agree. In files meant to differ, such as two runs of one case, the fields that describe each file's own result (findings, verdicts, drafts) must not copy another file's; a shared case ID, input or anchor is expected. Report each contradiction or copied result.
- **Code in fixtures.** Code stored as fixture data that a reader may run, such as a toy repository's tests, gets at least a check that every name it calls is defined or imported. Report an undefined name.

## Project rules

Rule files such as `AGENTS.md`, `CLAUDE.md`, `CONTRIBUTING.md`, `SKILL.md`, the `references/` files a `SKILL.md` loads and `CODEOWNERS` are read at the merge base, so the change under review cannot rewrite the rules it is checked against.

- With the binary, read each rule file with `git show <old>:<path>`. Without it, pick the commit by scope: for --staged and --worktree read `git show HEAD:<path>`; for a local --base review get the merge base with `git merge-base <base> HEAD`; only for a PR you review through `gh` without a local clone, get it with `gh api repos/<owner>/<repo>/compare/<base-sha>...<head-sha> --jq .merge_base_commit.sha` and read the file with `ref=<merge-base-sha>`. A stacked PR or a branch that carries its own rule files gets the same treatment. Say in the report which commit the rules came from.
- A rule file that the change adds or edits is part of the diff. Check it like other code: does it relax a check, change who must approve, or tell an agent to skip a step? Report a reachable problem as a finding. Compare the edit with the rules at the merge base for omissions as well as contradictions, including the `references/` files a `SKILL.md` loads. Checking the text for contradictions and missing links is not enough: run each check below that applies to the edit. Each problem is a finding when the change introduced or worsened it, labeled as [finding severity](report.md#finding-severity) says. A rule file that only exists at the head sets no rules for this review.
  - **Links to the rules it depends on.** When new text adds a check whose findings fall in a class that an existing rule names and fixes the label or scope of, such as the rule for access-control races in finding severity, the new text must link to or state that rule; the general labelling rules do not count. Report a missing link, also when the PR description says the rule applies but the new text never connects to it.
  - **Each sentence on its own.** When the edit moves a qualifier (a reachability limit, an exception, a label or scope rule) out of a sentence that reports findings into a shared list or another item, read each reporting sentence as a reader who reads only that bullet would. Report a sentence that now reports more than it did at the merge base, unless it carries the qualifier or links to the item that does; an opening sentence of the section that explicitly applies to every item, such as "Each item is a finding when …", counts as carrying it for each bullet under it.
  - **Example lists of a procedure.** When new text relies on a procedure that gives an example list ("such as"), such as the files read at the merge base, check that every file class the new text relies on is named in every list that describes that procedure, in both language halves. Report a missing class when the change introduced the reliance, even when the list already lacked that class at the merge base.
  - **Inputs for every condition.** When new text adds or changes a procedure that tells a reviewer which inputs to try or which cases to walk, list the conditions the rule it serves names, such as each check that must stop a step, each kind and each exception, and confirm the procedure produces an input for each one that can reach it. Report a condition that can reach the procedure and gets no input; a case a step before the procedure correctly keeps out is not a gap.
  - **Both directions.** When new text adds or changes a check that produces findings, try it with an input for each case it should catch and an input for each case it should not flag, such as a behavior another rule calls correct. Report a check that misses an input it should catch, or flags one it should not.
  - **Every input requirement at once.** Hold the inputs you pick for the two items above, and the inputs the new text itself tells reviewers to pick, to every requirement in this list together, not only to the rule next to the new text:
    1. One input per condition the rule names: each kind, each output, each exception and each check that must stop a step.
    2. Only conditions that reach the check or procedure under the steps around it. A case that a step before it correctly keeps out, such as a cleanup walkthrough that applies only after the user asks, is not a gap, as in ["Examples against their rule"](#guides-runbooks-and-other-procedures).
    3. An input meant to show that a check stops something passes every earlier check and fails only that one. An input that an earlier check already stops shows nothing about the new check.
    4. An input for each case the rule calls correct, which the check must let through.

    When the new text itself tells reviewers how to pick inputs and drops one of these requirements without saying why, report it. When a rule of the same kind at the merge base limits its scope, such as ["Examples against their rule"](#guides-runbooks-and-other-procedures), which takes only cases that reach the example, the new check carries the same limit or says why it does not; report it when it does neither.

  For example, an edit adds the check "report a code review draft with no `Diagram` section". Its conditions are a draft that lacks the section and a draft that leaves it out on purpose. An empty draft is a poor catch input: the shape checks before the new one already reject it (requirement 3). Take a draft that passes every other check and lacks only the section; the new check must report it. Then take a draft whose report also left out its diagram, with the one line the writing guide puts in its place ([writing.md](writing.md#code-review)); the new check must let it through (requirement 4). Drafts exist for PR and `--base` reviews, and for `--staged` or `--worktree` reviews only when the user asks for them, so a `--worktree` review without that request needs no input (requirement 2).
- A finding based on a rule quotes the rule and names its file:line at the commit you read it at, for example `AGENTS.md:42` at `<merge-base-sha>`: "Every new endpoint needs an integration test." Do not report a rule you cannot quote. Skip a rule the code explicitly waives, such as a lint-ignore comment that gives a reason. A known limit in the PR description or the docs is not a waiver: a change that breaks a rule and says so still breaks it.
- In the PR comment drafts, link the rule to the commit you read it at, even when the PR changes that file ([links to evidence](writing.md#links-to-evidence)). A rule from a private profile under references/projects/secrets is quoted in the report only, never in a PR comment.

## Profile rules

A project profile under references/projects lists its rules as Markdown bullets. Each rule can carry a severity, path patterns, a status, a source type and examples. All of them are optional: a rule written as `- **ID** text` with its source links stays valid and takes the defaults. Private profiles under references/projects/secrets use the same format and keep working unchanged through the defaults.

```markdown
- **T1** No fixed sleeps in tests. Wait on observable state instead. ([#42 review](https://github.com/example-org/shop/pull/42#pullrequestreview-1))
  `severity: Medium` `paths: src/test/**` `status: active` `source: review`
  - Good: `await().until(() -> file.exists())`
  - Bad: `Thread.sleep(2000)`
- **C5** No em dashes in docs. ([#43](https://github.com/example-org/shop/pull/43))
```

C5 has no field line, so it is `Medium`, covers the whole repository, is `active` and has source `maintainer`.

**Layout**

- The rule is one line starting with `- **ID** `, then the rule text and its source links. The ID is upper-case letters followed by a number, such as `T1` or `CF9`, and is unique within the profile.
- The field line is optional. It is the line right below the rule, indented two spaces and starting with a backtick. It holds `key: value` badges in inline code, separated by one space, in any order: a lower-case key, a colon, one space, then the value. Each key appears at most once.
- Examples are optional bullets indented two spaces, below the field line, or below the rule when it has none. Each starts with `Good:` or `Bad:`, followed by a short example, usually in inline code. A rule can have several of each.
- The rule ends at a blank line or the next rule. Any other indented line under a rule is part of the rule text.

**Repository line**

The line right below the profile's `# Title`, or below one blank line after it, names the repository the profile covers, in the same badge style:

```markdown
# Shop review profile

`repository: https://github.com/example-org/shop`
```

- The value is the repository's canonical HTTPS URL: `https://github.com/<owner>/<repo>` for GitHub, `https://dev.azure.com/<org>/<project>/_git/<repo>` for Azure DevOps. On another host, write `https://<host>/<path>`. No `.git`, trailing `/`, user name, port, query or fragment. Write one badge per repository, separated by one space, for a fork or mirror: `` `repository: https://github.com/example-org/shop` `repository: https://github.com/example-fork/shop` ``.
- Any other value, such as the bare path `example-org/shop` or `git@github.com:example-org/shop.git`, never matches. With `review --profile PATH`, or when another badge of the line matches, it appears in `invalid_fields` as `{"id": "", "key": "repository", "reason": "invalid_value"}`.
- A profile with a title in each language repeats the line under each title, with the same values.
- The binary matches this line against the reviewed checkout's Git remotes, comparing host and path and ignoring case, and lists the rules of each matching profile in `profile_rules` ([JSON contract](../docs/reference/json-and-cli.md#profile-rules)). Only this line counts: the profile's folder name can differ from the repository name. A profile without the line never matches by remote; name it with `review --profile PATH`.
- Each remote is turned into the same canonical URL first. `https://github.com/example-org/shop.git`, `ssh://git@github.com/example-org/shop`, `git@github.com:example-org/shop.git` and `ssh://git@ssh.github.com:443/example-org/shop.git` (GitHub's SSH on port 443) become `https://github.com/example-org/shop`. The `.git` suffix is dropped in any case, so `shop.GIT` is `shop`. `git@ssh.dev.azure.com:v3/example-org/example-project/example-repo` and `https://example-org@dev.azure.com/example-org/example-project/_git/example-repo` become `https://dev.azure.com/example-org/example-project/_git/example-repo`. A remote on another host becomes `https://<host>/<path>`, so `https://gitlab.example/example-org/shop.git` does not match `https://github.com/example-org/shop`. The user name, password, port, query (`?…`) and fragment (`#…`) are dropped, so a token in them never reaches the output.
- The `v3` segment is recognized only on `ssh.dev.azure.com`, and the `_git` segment only in the HTTPS form on `dev.azure.com`. On any other host they stay part of the path, so `https://git.example/org/_git/repo.git` becomes `https://git.example/org/_git/repo`.
- Any other host, including an SSH config alias, is compared as written: `git@github-work:example-org/shop.git` becomes `https://github-work/example-org/shop` and does not match `https://github.com/example-org/shop`. To match a checkout that uses an alias, add the alias URL as a second badge: `` `repository: https://github.com/example-org/shop` `repository: https://github-work/example-org/shop` ``.
- When the binary looks profiles up by remote, a profile with an invalid `repository:` value that matches nothing is skipped, and one line on stderr counts those profiles, without their paths or values. Rewrite such a header to the URL form; until then, a review finds the profile only through `--profile`.

**Researched marker**

A profile built by `research` also records on the same line the commit it was researched at and the date:

```markdown
`repository: https://github.com/example-org/shop` `researched: 0123456789abcdef0123456789abcdef01234567 2026-12-01`
```

- The value is the full commit SHA in lower case (40 or 64 hexadecimal digits), one space, and the date as `yyyy-mm-dd`. `research` writes it and `refresh` updates it, in every language half ([Maintain project profiles](profiles.md#refresh-a-profile)).
- A review does not use it. `list-profiles` prints it, and `repo-context-review-stale-profiles` compares it with the repository's default branch. A profile without a valid marker counts as "unknown, refresh recommended".
- Any other value, such as an abbreviated SHA or another date form, is ignored and appears in `invalid_fields` as `{"id": "", "key": "researched", "reason": "invalid_value"}`. When the profile has more than one valid value, the first counts.

**Fields**

| Key | Allowed values | Default | Meaning |
|---|---|---|---|
| `severity` | `High`, `Medium`, `Low` | `Medium` | How serious a breach usually is. `High` maps to `P0`, `Medium` to `P1` and `Low` to `P2`, as in [finding severity](report.md#finding-severity) |
| `paths` | One or more glob patterns, separated by spaces | Whole repository | The files the rule covers |
| `status` | `active`, `pending`, `retired` | `active` | `pending`: proposed, not yet applied. `retired`: kept for history, never applied |
| `source` | `doc`, `review`, `maintainer` | `maintainer` | Where the rule came from |

Values are case-sensitive and written exactly as listed.

`paths` patterns:

- A pattern is relative to the repository root, uses `/` and matches the whole path. It has no leading `/` or `./` and no `..` segment.
- `*` matches any characters within one path segment, never `/`. `**` matches zero or more whole segments and must be a segment on its own, as in `src/**/test/*.java`. Every other character matches itself. `?`, `[...]`, `{a,b}` and `!` are not supported.
- `src/test/**` covers every file under `src/test/`. `**/*.md` covers every Markdown file, `*.md` only those at the root. `docs` covers only a file named `docs`; write `docs/**` for a folder.
- A pattern cannot contain a space. For a path with a space, write `*` in its place, such as `My*Docs/**`.
- A rule covers a change when at least one changed path matches one of its patterns. A renamed file counts under both its old and its new path.

`source` values:

- `doc`: a repository document, such as `AGENTS.md`, `CONTRIBUTING.md` or the PR template.
- `review`: feedback given in past PR reviews or review comments, usually more than once.
- `maintainer`: written by a maintainer of the project or of the profile, not taken from a document or a review.

The rule's links stay the evidence; `source` only names their kind. It does not change how the rule is applied.

**Unknown keys and invalid values**

A badge with an unknown key, a value not listed above, a malformed `paths` pattern or a repeated key is ignored, and that field takes its default. The rule's valid fields still count. A typo in `severity`, `paths` or `source` therefore never hides a rule: with a broken `paths`, the rule covers the whole repository. `status` is the exception. Its only non-default values, `pending` and `retired`, both mean "do not apply", so an invalid or repeated `status` most likely meant one of them: do not apply the rule. Say in the report which rule and field you ignored and why. `tests/profile_rules.rs` checks the public profiles only; a private profile is checked only when the agent reads it, through this report line.

**How to apply profile rules**

- Apply only `active` rules. Never report a breach of a `pending` or `retired` rule, and never cite one as evidence.
- Check a rule only when it covers a changed path. A rule without `paths` covers every change.
- With the binary, `profile_rules.profiles[].applicable` lists exactly these rules, by ID, and splits them in two: `applicable_by_path`, the rules whose `paths` match a changed file, and `applicable_by_default`, the rules without `paths`. Check every rule in `applicable_by_path`, one by one, and name the IDs you checked. For `applicable_by_default`, read the titles, check only the rules relevant to the change, and name the ones you checked. `not_active` and `invalid_fields` list what the previous section asks you to report. Without the binary, match the paths by hand.
- When a finding cites a rule, start from the rule's severity: `High` is `P0`, `Medium` is `P1`, `Low` is `P2`. That is a starting point, not the verdict. The finding's own evidence decides the label: a breach that does no harm on a reachable path in this change can be lower, one with worse impact than the rule expects can be higher. When the label differs from the rule's severity, say why.
- Examples show what the rule means. They do not widen or narrow it; the rule text decides.

# 查證變更涉及的架構

全程使用指定版本。先看受影響的模組，再查共用設定。沒有 CLI 時，依同一套流程讀取該版本的檔案與 diff。PR 的 head commit 不在本機、也沒有 fetch 時，依 [SKILL.md](../SKILL.md) 用 `gh` 讀取；這時沒有 `project_context`，要從固定 SHA 的依賴清單和入口判斷技術。

## 辨識技術與適用範圍

1. 先看 `project_context` 裡的 `languages`、`manifests`、`signals` 和 `coverage`。檔名和依賴宣告只能提供線索。每項判斷都要附上來源路徑和版本。
2. 從離變更最近的套件或建置設定找起，再查 workspace、共用設定與實際部署的入口。分清正式服務、選用依賴、測試、範例、工具及產生的程式碼。根目錄的依賴可能只供其中一個子專案使用。刪除或搬移檔案時也要查舊版。
3. 用原始碼和建置目標確認語言，從啟動或註冊程式確認框架。資料庫要看到實際設定的驅動程式和讀寫路徑，基礎設施要核對部署定義與使用端。模組各自判斷，證據不足就寫待確認。不要讀取密鑰值或連線到實際環境。
4. 依這次改動選擇下表的查證方式。遇到工具不認識的技術，仍可從介面、整合測試與執行時的綁定追查影響。

| 邊界 | 先追查 | 哪些證據可能推翻疑點 |
|---|---|---|
| 套件或模組 | 公開介面、呼叫端、型別、單位、錯誤語意 | 相容層、替代實作、版本限制 |
| 請求或介面 | 入口、處理程式、序列化、使用端 | 格式轉換、驗證、功能開關 |
| 背景任務、事件或串流 | 發送端、格式、傳輸方式、訂閱與處理端 | 新舊格式雙讀、版本協商、去重、重播 |
| 資料儲存或批次處理 | 寫入端、交易、遷移、讀取端、報表 | 回填、回復方式、新舊版本並存的相容性 |
| 建置或部署 | 設定來源、環境覆寫、產物、實際讀取設定的位置 | 部署目標、預設值、上線順序 |
| 長連線 | 生命週期、緩衝、逾時、前端解析 | 取消、重連和資源清理 |

例如，事件欄位改名時，先確認新發送端與舊消費端會同時上線，且有傳遞該事件。若消費端已能雙讀，就撤回疑點。若缺少另一端的程式碼，列出待確認的版本或契約。每次審查都要另外核對[資安控制措施](security.md)。

## 變更本身帶來的證據

這次變更新增或修改的測試、fixture、註解和文件，只能說明作者想要什麼行為，不能證明行為正確，所以不能拿來推翻疑點。要撤回疑點，需要變更以外的依據：既有測試、規格或 ADR、所屬 issue 的驗收條件，或使用端的實際行為。找不到就列為待確認，寫出缺哪份證據。

因為另一個段落或規則已經涵蓋而撤回疑點時，要確認那就是相關程序實際用的段落，並在報告裡用 file:line 引用。為某個目的寫的定義，例如判斷要不要建議更深入審查的治理檔案清單，不涵蓋另外列了清單的程序。

變更裡的文件和程式碼對不上時，只有所屬 issue 的驗收條件或規格明確支持其中一邊，才判斷哪一邊錯。支持文件，就是程式碼有 bug：回報行為問題，不要建議只改文件。支持程式碼，就建議改文件。其他情況（找不到這類依據，或驗收條件和規格彼此矛盾），回報兩邊不一致，並問哪個行為才是要的。

## 知識庫項目

選用知識庫回傳的項目是線索，就像過去的討論一樣。程式碼項目先在它的 revision 讀過才用；從 ticket 或討論串得到的已記載決策，要註明來自知識庫；finding 不能只靠一個項目成立。見[使用知識庫證據](kb.md#項目)。

## 修正既有 finding 的 commit

既有的 finding（人留的或 bot 留的）如果是審查範圍內後來的 commit 修好的，討論串 resolve 了，不代表修法正確。要讀那個 commit 的 diff，先用原本觸發問題的輸入再試一次，再試旁邊的情況：一個值包含在另一個值裡、兩個值重疊、邊界值、空值。修正帶出來的問題算這次變更引入的 finding，要附上原本討論串的連結，並寫出是哪個 commit 造成的。

例如，修法改成每次比對後從下一個字元繼續搜尋，`Ann Marie` 和 `Marie Claire` 這類重疊的名字就能完整處理。但 `Jane Doe` 和 `Doe` 都比對到 `Jane Doe` 時，同一個修法可能把 `Doe` 列兩次。

修正把一個值換成重新算出來的值時（用重跑取代存下的輸出、重新抓取取代快取的回答、重新讀一個已經用過的檔案），檢查兩者會不會不同，例如中間服務的回答或工作目錄變了，以及後面每個操作需要的是哪一個版本。拿原本的值做出來的東西去跟它的來源比對的操作，例如拿草稿去跟它引用的項目比對，需要的是原本的值。指得出這種操作現在只拿到重新算出來的值、因此可能得出跟原本的值不同的判定（放過原本會擋下的東西，或擋下原本會放行的東西）時，就回報這個修正。必須依目前狀態動作的操作，例如發出前重新檢查權限，需要的是重新算出來的值；這屬於[操作指南、runbook 和其他程序](#操作指南runbook-和其他程序)裡的「先讀，後用」，不是替換造成的問題。finding 的標籤照 [Finding 嚴重度](report.md#finding-嚴重度)；兩者的差異可能讓必須隱藏的資料流出時，套用其中「時間窗很短」那一條。審查的 head 上的修正，不管是誰建議的（包括這個 skill 在同一個 PR 前一輪的建議），都要做這些檢查。你要在報告裡建議這類修法之前，也照同樣方式檢查。沒通過就修改建議；想得到的修法都通過不了時，改寫任何修法都必須保留什麼（例如草稿當初根據的那份輸出），不要提出修法。沒通過的建議不算這次變更的 finding。

## 上限、截斷與 gap

變更新增或修改了項目、資料列、位元組或時間的上限（`LIMIT`、`take(n)`、分頁大小、deadline），或是表示被截掉多少的訊號（gap、計數、`truncated` 或 `complete` 旗標、錯誤代碼）時，逐項檢查：

- **呼叫端的限制。** 輸出不能超過呼叫端設定的任何限制，例如 `limit` 參數或分頁大小，不是只看固定的最大值。找找看有沒有在套用呼叫端限制之後才加進來的項目，例如接在直接命中結果後面的關聯項目。
- **每個請求的記憶體。** 一個請求最多用掉的記憶體，是它載入的資料列數乘上最大的一列，例如 500 列、每列最多 512 KiB。檢查這個乘積，也檢查資料列是不是在某個可能讓它們用不到的檢查之前就載入了，例如權限檢查或收件者清單是空的。找不到最大一列的大小有任何上限時，這就是沒有上限的讀取：照 [Finding 嚴重度](report.md#finding-嚴重度)回報，寫出缺的是哪個上限。
- **訊號發得出來。** 變更或文件說明超過上限會怎樣時，確認產生訊號的程式碼看得到被上限截掉的項目。上限套在計數之前（先 `take(n)` 再算總數），訊號就永遠不會出現，要回報。
- **跟授權的先後。** 檢查上限是套在過濾掉收件者不能看的資料之前還是之後。套在之前，被隱藏的項目會把看得到的擠掉。被擠掉的項目沒有任何方式拿到（沒有接續的 cursor、下一頁或截斷訊號）時，列為 finding。專案文件寫明某一頁筆數不足是可以接受的，就改成提問。訊號會透露什麼，在下一項檢查。
- **訊號也是輸出。** gap、計數、旗標和錯誤代碼跟項目一樣會送到收件者手上。專案要求結果、計數或錯誤不能透露隱藏的資料時，每個訊號都只能取決於收件者看得到的資料；不符合就回報，即使文件說這樣計數是刻意的。專案沒有這類要求時，問訊號能不能透露有隱藏的資料存在。
- **上限跟契約比對。** 變更對程式讀取的資料新增的每個固定上限（大小、數量、時間），都要查契約、那份輸入的文件或所屬 issue 的驗收條件怎麼寫。上限會拒絕或默默丟掉它們接受的輸入時，就是 finding，哪一邊錯照[變更本身帶來的證據](#變更本身帶來的證據)判斷。沒寫原因、也沒有跟任何依據矛盾的上限，寫成[決策提問](report.md#決策提問)。

## 重用的程式碼和它做的事

變更在新的地方呼叫既有的程式碼時套用：既有流程的其中一段、檢查器、次數上限或快取，或會啟動程序、打開 repo、建立連線的 helper。下列每一項，能用 file:line 指出、而且是這次變更造成或讓它變糟的，就是 finding，標籤照 [Finding 嚴重度](report.md#finding-嚴重度)。從程式碼就看得出的成本不需要量測，照 Finding 嚴重度裡的「沒有量測數據」。

- **既有流程的其中一段。** 新的程式碼只呼叫既有流程的一部分，或用跟舊程式碼不同的方式呼叫某個 helper 時，拿新的呼叫跟原本的呼叫端逐項比對。原本的呼叫端有處理、新的呼叫卻丟掉的結果就回報，例如忽略了表示 code fence 沒有關閉的回傳值。
- **迴圈裡的上限和快取。** 新的程式碼在迴圈裡執行檢查器、次數上限或快取時，例如每個欄位或每個輸入檔各跑一次，檢查原本以一次呼叫計算的上限，是不是變成每個項目各算一次。文件允許的輸入上限讓最壞情況遠超過單次呼叫時就回報，並寫出最壞情況，例如欄位數乘以檔案數，再乘以每次呼叫的搜尋次數。
- **改成先做的事。** 拿變更後每次執行都會做的事，跟舊程式碼只在需要時才做的事比較，例如啟動程序、打開 repo 或連網路。完全用不到這些的輸入，卻多了這些成本，就回報，例如草稿裡沒有要查的名稱，還是啟動了 Git 程序。

## 操作指南、runbook 和其他程序

變更新增或修改了讓人、agent 或腳本照著做的程序（安裝或移除指南、runbook、還原、回復或遷移程序，或文件和 agent 照著做的規則檔裡的指令和可以執行的範例），或修改了這種程序的某一步會執行或讀取的程式碼、設定或腳本時套用。變更的程式碼在一個 statement 或呼叫裡讀值、在後面的 statement 或呼叫裡根據它動作時（包括兩個 SQL statement），也套用「先讀，後用」這一項。照讀者實際執行的順序，一步一步走過程序。下列每一項，指得出是哪一步或哪個 statement、跟哪一行程式碼或文件衝突，而且這個衝突是這次變更改了其中一邊而造成或變糟的，就是 finding。標籤照 [Finding 嚴重度](report.md#finding-嚴重度)，包括其中對存取控制 race 的規定。不是這次變更造成或讓它變糟的衝突，寫在查核範圍那一行。步驟和程式碼對不上時，照[變更本身帶來的證據](#變更本身帶來的證據)判斷哪一邊錯。結果取決於你看不到的環境時，列為待確認，寫出缺哪份證據。

- **每個指令的前提。** 逐一列出每個指令預設成立的事：`~` 或 `$HOME` 這類路徑、`origin` 這類 remote 名稱、目前所在的資料夾、環境變數，以及用哪個使用者執行。拿每一項跟這一步設定的程式實際讀的東西比對。例如，腳本可能從密碼資料庫設定 `HOME` 並拿掉 `XDG_CONFIG_HOME`，或接受任何名稱的 remote。指令在程式不會讀的位置設定、檢查或移除東西時就回報；程序裡碰到同一批檔案的其他指令，也要照同樣方式比對。某一步提供替代做法時（自訂路徑、選用的設定鍵、另一個 remote 名稱），把每個替代做法追過後面所有碰到同一個資源的步驟，例如移除和疑難排解。後面的步驟只處理預設值時就回報，例如前面允許把 token 檔放在別處，移除步驟卻只刪預設路徑的 token。文件說每個指令都在新的 shell 裡執行，或 agent 用分開的工具呼叫執行指令時，一個指令設定的 shell 狀態（變數、`cd`、函式）到下一個指令就不在了。文件當成一個指令或一次工具呼叫執行的程式碼區塊，區塊裡前後行的狀態會保留；只有跨區塊或跨工具呼叫帶過去的值才會不見。要照這樣走過指令片段。依賴這種值的指令就回報，例如用 `$out` 組出來的檢查，執行時參數是空的，結果照樣通過；也確認有防護，讓後面的指令在輸入不見時失敗。
- **範例跟它的規則比對。** 文件寫了一條規則，又給了照這條規則做的可執行範例（一串指令、一個迴圈、agent 可能直接照抄的腳本）時，規則提到的每種情況各拿一個具體的輸入（每一種類、每一份輸出、每個例外，例如「……時，把 X 排除在下面的迴圈外」；規則說必須擋下後面某一步（例如印出或發出草稿）的每個檢查，也各拿一個前面的檢查都通過、只有這個檢查失敗的情況），一行一行走過範例。只拿依照範例前後的步驟會走到範例的情況：決定要不要執行範例的條件，例如只在使用者要求時才執行清理指令，屬於前後的步驟，不屬於範例。只確認範例裡某處有規則的檢查還不夠。對其中某個輸入，範例做了規則禁止的事，或略過規則要求的事，就回報，即使文字說明是對的；會走到範例的輸入，例外只寫在範例旁邊的文字裡、程式碼沒有處理，也算。例如，迴圈要求每一份重試輸出都符合 `.enabled == true`，就會擋掉規則因為印出 `"enabled": false` 而放行的重試；兩份草稿都通過才能印出或發出時，摘要通過、review 本文沒通過，也必須擋下這一步。
- **每一步需要的資料。** 逐一列出每一步需要的資料，以及資料從哪裡來：正在運作的系統、前面的步驟或備份。同一份文件的其他段落或程式碼說這份資料沒有保存時就回報，例如拿來比對的副本，根本沒有記錄要比對的狀態。
- **先讀，後用。** 某一步或某個 statement 讀了一個值，後面的步驟或 statement 才根據它動作時（序號、權限或政策設定、狀態旗標），檢查這個值在中間會不會變，以及動作前能不能發現：lock、隔離層級涵蓋兩者的同一個 transaction、重新檢查，或 compare-and-set。並行的寫入者能改掉這個值、動作卻照樣執行，就回報。程式碼裡的兩個 statement 和文件裡的兩個步驟都適用。
- **破壞性的 statement。** 程序裡的 `UPDATE` 或 `DELETE`，要確認 `WHERE` 只選到程序要改的資料列。拿它跟實際資料列可能有的值比對。像全部是零的 hash 這種佔位值，真實的資料列也可能有。會選到其他資料列的條件就回報。影響每一列或整張表的 statement（`TRUNCATE`、`DROP`，或沒有 `WHERE` 的 `UPDATE`、`DELETE`），程序本來只要動其中一部分時就回報。
- **必須保持消失的資料。** 專案有規則要求某些資料必須保持刪除、撤銷或封鎖時，像追蹤程式碼裡的存取檢查一樣，把這些規則追過還原、回復和遷移的步驟。某一步可能讓這種資料回來，或重新變得讀得到，就回報。

## 資料、SQL 和 migration

變更新增或修改了 schema、migration、查詢，或推導出要儲存的識別碼的程式碼時套用。下列每一項，指得出 file:line，而且是這次變更造成或讓它變糟的，就是 finding，標籤照 [Finding 嚴重度](report.md#finding-嚴重度)。程式碼看得出會隨資料列數增加的成本，照 Finding 嚴重度的「沒有量測數據」不需要量測。程式碼看不出來的事實，例如正式環境資料列實際的值，或只由 query planner 決定的事，才列為待確認，並寫出缺哪份證據。

- **變更之前就存在的資料列。** 變更新增了新規則要讀的資料表或欄位時（撤銷要追的 lineage 資料表、過濾要檢查的旗標），找出變更之前寫入的資料列怎麼進去：migration 裡的回填、之後的 job，或文件寫明為什麼不需要。用 `DEFAULT` 新增的欄位，要確認在專案用的資料庫上，舊資料列實際拿到的是預設值還是 `NULL`，以及這對舊資料列是不是對的。新規則會漏掉或讀錯既有資料列就回報。必須保持消失的資料，另外照[「必須保持消失的資料」](#操作指南runbook-和其他程序)追蹤。每次審查都適用，不是只有 `--plan advanced`。
- **推導出的識別碼的來源。** 程式在寫入時用其他欄位推導出識別碼時（某個 key 的 hash、名稱加上 revision），檢查這些欄位之後會不會變，例如改名。回應把識別碼和它某個來源欄位的目前值放在一起，改名之後兩者對不上，就回報。
- **每條路徑都用同一個 key。** 某條路徑用限定範圍的 key 比對資料（revision、版本、租戶、`as_of` 這類時間點）時，回傳同一類資料的其他路徑也都要用這個 key，例如接在直接命中結果後面的關聯項目。漏掉這個 key 的路徑就回報。租戶或其他存取範圍，另外照[資安查核表](security.md)的「身分與授權」那一列檢查。
- **Correlated subquery 和沒有連接條件的 join。** 即使作者說效能沒量過，也要讀新的 SQL 找這兩種寫法。correlated subquery 查的是會長大的資料表、關聯的欄位沒有索引，而且它的寫法在專案用的資料庫上一定會隨外層每一列執行一次（例如放在 `SELECT` 清單裡的 scalar subquery），或 query plan 顯示如此時，列為 finding，並寫出外層資料列數的上限。由 planner 決定的寫法，例如 `EXISTS` 或 `IN`，列為待確認，寫出缺的是用代表性資料跑出的 query plan。沒有條件連接兩張表的 join，只有在兩邊都可能超過一列、而且乘積不是刻意的時候才回報。
- **兩個 statement、多個檢查。** 一個 statement 讀值、後面的 statement 根據它動作時，套用[操作指南、runbook 和其他程序](#操作指南runbook-和其他程序)的「先讀，後用」。好幾個檢查都可能拒絕同一個輸入時，套用[對外送出資料的過濾](security.md#對外送出資料的過濾)的「檢查的順序」。

## 驗證、判定和 fixture

變更新增或修改了結構化輸入的驗證（schema、parser、命令列選項）、決定判定結果或分數的程式碼，或 fixture 和測試資料時套用。下列每一項，指得出 file:line，而且是這次變更造成或讓它變糟的，就是 finding，標籤照 [Finding 嚴重度](report.md#finding-嚴重度)。證據在 repo 之外時，例如沒有放進 repo 的 schema，列為待確認，寫出缺哪份證據。

- **schema 限制的每個欄位。** 程式依照 repo 裡的 schema 驗證輸入時，逐欄拿它的檢查跟 schema 比對：每個 `required` 欄位、最小數量或長度、允許的值和格式。schema 有限制、程式卻接受的欄位就回報。repo 裡有這次變更讀取的輸入的 schema，程式卻完全沒拿它檢查時，也要回報。文件說不能同時使用的選項，也照同樣方式檢查；文件和程式碼對不上時，照[變更本身帶來的證據](#變更本身帶來的證據)判斷哪一邊錯。
- **參照要對得上。** 程式接受紀錄裡的參照時（路徑、commit、ID），要確認它在紀錄指定的 revision 上對得上，例如引用的路徑在那個 commit 存在，引用的行也在檔案範圍內。程式不做這個檢查就接受參照時就回報。目標在 repo 之外時，列為待確認。
- **嚴格到後面用得上。** 通過格式檢查的值，之後會拿來比較、排序或當成 key 時（用字串比較的時間戳記、版本、ID），確認格式檢查會擋掉會讓這些用法出錯的值，例如 `2026-99-99T99:99:59Z`。檢查會放行這種值就回報。
- **loader 填的預設值。** 後面的檢查或判定會讀 loader 的輸出時，套用[能繞過過濾的輸入](security.md#能繞過過濾的輸入)裡的「缺欄位時的預設值」。
- **決定判定的值追得到。** 每個會改變判定結果或分數的值，事後都要能在輸出、日誌或儲存的狀態裡，連同它所屬的案例追查得到。三者都找不到決定判定的值時，照 [Finding 嚴重度](report.md#finding-嚴重度)對診斷資訊遺失的規定回報。專案禁止透露隱藏資料時，收件者不能看的值不放進輸出，照[訊號也是輸出](#上限截斷與-gap)處理。
- **同一類問題再找一次。** 找到一個來自某種寫法的問題後，例如比對結果取決於順序、比對到的項目沒有被用掉，或好幾個輸入裡有一個漏了檢查，在這次變更的其他地方找同樣的寫法，每一處都回報。這是把 [SKILL.md](../SKILL.md) 步驟 5 對同一個函式再讀一次的做法，擴大到整個變更。
- **fixture 自己要一致。** 同一個 fixture 有好幾個欄位描述同一個結果時（finding、判定、回報它們的草稿），確認它們彼此一致。本來應該不同的檔案，例如同一個案例的兩次執行，描述各自結果的欄位（finding、判定、草稿）不能照抄另一個檔案的；共用案例 ID、輸入或錨點是正常的。每個矛盾或照抄的結果都回報。
- **fixture 裡的程式碼。** 以 fixture 資料存放、讀者可能會執行的程式碼，例如玩具 repo 的測試，至少要檢查它呼叫的每個名稱都有定義或 import。沒有定義的名稱就回報。

## 專案規則

`AGENTS.md`、`CLAUDE.md`、`CONTRIBUTING.md`、`SKILL.md`、`SKILL.md` 會載入的 `references/` 檔案、`CODEOWNERS` 這類規則檔一律從 merge base 讀，受審的變更才不能改寫用來審查它的規則。

- 有 binary 時，每個規則檔都用 `git show <old>:<path>` 讀。沒有 binary 時依範圍選 commit：--staged 和 --worktree 用 `git show HEAD:<path>` 讀；本機的 --base 審查用 `git merge-base <base> HEAD` 取得 merge base；只有沒有本機 clone、透過 `gh` 審查 PR 時，才用 `gh api repos/<owner>/<repo>/compare/<base-sha>...<head-sha> --jq .merge_base_commit.sha` 取得 merge base，再用 `ref=<merge-base-sha>` 讀檔。stacked PR 或自帶規則檔的分支也一樣。報告裡寫明規則取自哪個 commit。
- 變更新增或修改的規則檔是 diff 的一部分，跟其他程式碼一樣審查：有沒有放寬檢查、改變誰必須核准，或叫 agent 跳過某個步驟？可到達的問題列為 finding。拿這段修改跟 merge base 上的規則比對時，除了矛盾，也要找遺漏；`SKILL.md` 會載入的 `references/` 檔案也一樣。只檢查文字有沒有矛盾、有沒有漏掉連結還不夠：下面每一項適用這段修改的檢查都要做。問題是這次變更造成或變嚴重的，就是 finding，標籤照 [Finding 嚴重度](report.md#finding-嚴重度)。只存在於 head 的規則檔，不算這次審查的規則。
  - **連到它依賴的規則。** 新的文字加了一項檢查，而它產生的 finding 屬於某條既有規則點名、並規定了標籤或範圍的類別時，例如 Finding 嚴重度對存取控制 race 的規定，新的文字必須連到或寫出那條規則；一般的標籤規則不算。缺了這個連結就列為 finding；PR 描述說那條規則適用、新的文字卻沒有連過去時也一樣。
  - **每一句單獨讀。** 修改把限定條件（走不走得到的範圍、例外、標籤或範圍規則）從回報 finding 的句子移到共用清單或另一項時，每一句回報 finding 的句子，都要像只讀那一項的讀者一樣單獨讀。某一句現在回報的範圍比 merge base 時大，又沒有帶著那個限定條件，也沒有連到帶著它的那一項，就回報；段落開頭明確適用於每一項的句子，例如「下列每一項……就是 finding」，算是每一項都帶著它。
  - **程序的舉例清單。** 新的文字依賴某個用舉例清單（「例如」）說明的程序時，例如從 merge base 讀的檔案，確認新文字依賴的每一類檔案，都列在描述那個程序的每一份清單裡，中英兩半都要。缺了某一類、而且這個依賴是這次變更造成的，就列為 finding，即使清單在 merge base 就已經缺了這一類。
  - **每個條件都有輸入。** 新的文字新增或修改了一個程序，告訴審查者要試哪些輸入或走過哪些情況時，列出它所服務的規則提到的每個條件，例如每個必須擋下某一步的檢查、每一種類和每個例外，確認這個程序對每個會走到它的條件都會產生一個輸入。某個會走到這個程序的條件沒有輸入，就列為 finding；程序之前的某一步本來就正確排除的情況，不算缺口。
  - **兩個方向。** 新的文字新增或修改了一項會產生 finding 的檢查時，它應該抓到的每種情況各拿一個輸入，它不該標出的每種情況也各拿一個輸入，例如另一條規則認為正確的做法。檢查漏掉應該抓到的輸入，或標出不該標的輸入，就列為 finding。
  - **輸入要求一次全套。** 上面兩項挑的輸入，以及新的文字自己要審查者挑的輸入，都要同時符合這份清單的每一條，不能只跟新文字旁邊那條規則比：
    1. 規則提到的每個條件各一個輸入：每一種類、每一種輸出、每個例外、每個必須擋下某一步的檢查。
    2. 只拿在前後步驟之下會走到這項檢查或程序的條件。之前的某一步本來就正確排除的情況，例如只在使用者要求後才適用的清理流程，不算缺口，跟[「範例跟它的規則比對」](#操作指南runbook-和其他程序)一樣。
    3. 用來證明某項檢查會擋下東西的輸入，要通過前面所有檢查、只有那項檢查失敗。前面的檢查已經擋下的輸入，證明不了新檢查的任何事。
    4. 規則認為正確的每種情況各一個輸入，檢查必須放行。

    新的文字自己告訴審查者怎麼挑輸入，卻沒說理由就少了其中一條時，列為 finding。merge base 上同一類的規則限縮了範圍時，例如[「範例跟它的規則比對」](#操作指南runbook-和其他程序)只拿會走到範例的情況，新的檢查也要有同樣的限縮，或寫出為什麼沒有；兩者都沒有就列為 finding。

  舉例來說，某次修改新增檢查「沒有 `Diagram` 區塊的 code review 草稿要報出來」。它的條件有兩個：缺了這個區塊的草稿，以及刻意省略它的草稿。空的草稿不是好的「應該抓到」輸入：新檢查之前的格式檢查已經擋下它（第 3 條）。要拿一份通過其他所有檢查、只缺這個區塊的草稿，新檢查必須報出它。再拿一份報告本身也省略了圖、改放寫作指南規定的那一行字的草稿（[writing.md](writing.md#第二份code-review)），新檢查必須放行（第 4 條）。PR 和 `--base` 審查會有草稿，`--staged` 或 `--worktree` 審查只在使用者要求時才有，所以沒有這個要求的 `--worktree` 審查不需要輸入（第 2 條）。
- 根據規則提出的 finding，要引用規則原文，並寫出它在實際讀取的那個 commit 的 file:line，例如 `<merge-base-sha>` 的 `AGENTS.md:42`：「每個新的 endpoint 都要有整合測試。」引用不出原文的規則不要提。程式碼已明確豁免的規則不提，例如附上理由的 lint-ignore 註解。PR 描述或文件裡寫的已知限制不算豁免：違反規則的變更，自己寫出來還是違反。
- PR comment 草稿裡，規則連到實際讀取的那個 commit，即使 PR 改了那個檔案也一樣（見[證據連結](writing.md#證據連結)）。references/projects/secrets 底下私有設定檔的規則只能引用在報告裡，不能寫進 PR comment。

## 設定檔規則

references/projects 底下的專案設定檔用 Markdown 清單列出規則。每條規則可以標嚴重度、路徑、狀態、來源類型和範例，全部都是選填：寫成 `- **ID** 規則內容`、後面附來源連結的規則照樣有效，套用預設值。references/projects/secrets 底下的私有設定檔格式相同，不用改，靠預設值照常運作。

```markdown
- **T1** 測試不用固定 sleep，改等看得到的狀態。（[#42 review](https://github.com/example-org/shop/pull/42#pullrequestreview-1)）
  `severity: Medium` `paths: src/test/**` `status: active` `source: review`
  - Good: `await().until(() -> file.exists())`
  - Bad: `Thread.sleep(2000)`
- **C5** 文件不用 em dash。（[#43](https://github.com/example-org/shop/pull/43)）
```

C5 沒有欄位行，所以是 `Medium`、適用整個 repo、`active`，來源是 `maintainer`。

**寫法**

- 規則寫在一行，開頭是 `- **ID** `，接規則內容和來源連結。ID 是大寫英文字母加數字，例如 `T1`、`CF9`，在同一份設定檔裡不能重複。
- 欄位行可以省略。它緊接在規則的下一行，縮排兩格、以反引號開頭，內容是用 inline code 寫的 `key: value` 標籤，標籤之間空一格，順序不拘：小寫的 key、冒號、一個空格，再接值。每個 key 最多出現一次。
- 範例可以省略。寫成縮排兩格的子項目，放在欄位行下面；沒有欄位行就放在規則下面。每一項以 `Good:` 或 `Bad:` 開頭，接一個簡短的例子，通常用 inline code。一條規則可以有多個 Good 和 Bad。
- 規則到空行或下一條規則為止。規則底下其他縮排的行都算規則內容。

**Repository 行**

設定檔 `# 標題` 的下一行（或隔一個空行之後）寫這份設定檔適用的 repo，用同樣的標籤寫法：

```markdown
# 商店審查設定檔

`repository: https://github.com/example-org/shop`
```

- 值是 repo 的標準 HTTPS 網址：GitHub 寫 `https://github.com/<owner>/<repo>`，Azure DevOps 寫 `https://dev.azure.com/<org>/<project>/_git/<repo>`，其他 host 寫 `https://<host>/<path>`。不加 `.git`、結尾的 `/`、使用者名稱、port、query 或 fragment。fork 或 mirror 就一個 repo 寫一個標籤，中間空一格：`` `repository: https://github.com/example-org/shop` `repository: https://github.com/example-fork/shop` ``。
- 其他寫法，例如只寫路徑 `example-org/shop`，或寫 `git@github.com:example-org/shop.git`，都不會比對到。用 `review --profile PATH` 指定，或同一行另一個標籤有比對到時，它會出現在 `invalid_fields`，寫成 `{"id": "", "key": "repository", "reason": "invalid_value"}`。
- 每種語言各有一個標題的設定檔，每個標題底下都要寫這一行，值相同。
- binary 拿這一行跟受審 checkout 的 Git remote 比對（host 和路徑都要相同，不分大小寫），把每份符合的設定檔的規則列在 `profile_rules`（見 [JSON 契約](../docs/reference/json-and-cli.zh-TW.md#設定檔規則)）。只看這一行：設定檔的資料夾名稱可以跟 repo 名稱不同。沒有這一行的設定檔不會依 remote 比對到，要用 `review --profile PATH` 指定。
- 每個 remote 先轉成同樣的標準網址。`https://github.com/example-org/shop.git`、`ssh://git@github.com/example-org/shop`、`git@github.com:example-org/shop.git` 和 `ssh://git@ssh.github.com:443/example-org/shop.git`（GitHub 走 443 port 的 SSH）都變成 `https://github.com/example-org/shop`。`.git` 結尾不分大小寫都會去掉，所以 `shop.GIT` 是 `shop`。`git@ssh.dev.azure.com:v3/example-org/example-project/example-repo` 和 `https://example-org@dev.azure.com/example-org/example-project/_git/example-repo` 都變成 `https://dev.azure.com/example-org/example-project/_git/example-repo`。其他 host 的 remote 變成 `https://<host>/<path>`，所以 `https://gitlab.example/example-org/shop.git` 不會比對到 `https://github.com/example-org/shop`。使用者名稱、密碼、port、query（`?…`）和 fragment（`#…`）會去掉，裡面的 token 不會出現在輸出裡。
- 只有在 `ssh.dev.azure.com` 才認得 `v3` 這一層，只有 `dev.azure.com` 的 HTTPS 網址才認得 `_git` 這一層。其他 host 會把這兩層當成路徑的一部分，所以 `https://git.example/org/_git/repo.git` 變成 `https://git.example/org/_git/repo`。
- 其他 host（包括 SSH config 的 alias）照原樣比對：`git@github-work:example-org/shop.git` 變成 `https://github-work/example-org/shop`，不會比對到 `https://github.com/example-org/shop`。checkout 用 alias 時，把 alias 網址加成第二個標籤：`` `repository: https://github.com/example-org/shop` `repository: https://github-work/example-org/shop` ``。
- binary 依 remote 找設定檔時，`repository:` 值不合法、又沒比對到任何 remote 的設定檔會被略過，stderr 會印一行略過的份數，不含路徑或值。把這種標頭改成網址形式；改之前，review 只能用 `--profile` 找到這份設定檔。

**研究標記**

用 `research` 建立的設定檔，同一行還會記下研究時的 commit 和日期：

```markdown
`repository: https://github.com/example-org/shop` `researched: 0123456789abcdef0123456789abcdef01234567 2026-12-01`
```

- 值是小寫的完整 commit SHA（40 或 64 個十六進位字元）、一個空格，再加上 `yyyy-mm-dd` 格式的日期。`research` 會寫入，`refresh` 會更新，每一半都要寫（見[維護專案設定檔](profiles.md#更新設定檔)）。
- review 不會用到它。`list-profiles` 會印出它，`repo-context-review-stale-profiles` 拿它跟 repo 的預設分支比對。沒有有效標記的設定檔算是「不知道，建議更新」。
- 其他寫法，例如縮短的 SHA 或其他日期格式，都會被忽略，並出現在 `invalid_fields`，寫成 `{"id": "", "key": "researched", "reason": "invalid_value"}`。一份設定檔有不只一個有效值時，以第一個為準。

**欄位**

| Key | 允許的值 | 預設值 | 意思 |
|---|---|---|---|
| `severity` | `High`、`Medium`、`Low` | `Medium` | 違反時通常有多嚴重。`High` 對應 `P0`，`Medium` 對應 `P1`，`Low` 對應 `P2`，同[Finding 嚴重度](report.md#finding-嚴重度) |
| `paths` | 一個或多個 glob pattern，用空格分開 | 整個 repo | 這條規則管哪些檔案 |
| `status` | `active`、`pending`、`retired` | `active` | `pending`：提議中，還不套用。`retired`：留著當紀錄，不再套用 |
| `source` | `doc`、`review`、`maintainer` | `maintainer` | 規則從哪裡來 |

值有分大小寫，照表上寫法。

`paths` 的寫法：

- pattern 從 repo 根目錄算起，用 `/` 分隔，比對整個路徑。開頭不能是 `/` 或 `./`，也不能有 `..`。
- `*` 比對同一層裡的任意字元，不跨過 `/`。`**` 比對零層或多層完整的目錄，必須單獨成一層，例如 `src/**/test/*.java`。其他字元照字面比對。不支援 `?`、`[...]`、`{a,b}` 和 `!`。
- `src/test/**` 涵蓋 `src/test/` 底下所有檔案。`**/*.md` 涵蓋所有 Markdown 檔，`*.md` 只涵蓋根目錄的。`docs` 只涵蓋名叫 `docs` 的檔案，資料夾要寫 `docs/**`。
- pattern 裡不能有空格。路徑有空格時，那個位置改寫 `*`，例如 `My*Docs/**`。
- 變更裡至少有一個路徑符合其中一個 pattern，這條規則就適用。改名的檔案，舊路徑和新路徑都算。

`source` 的值：

- `doc`：repo 裡的文件，例如 `AGENTS.md`、`CONTRIBUTING.md` 或 PR 範本。
- `review`：過去 PR review 或 review comment 裡給過的意見，通常不只一次。
- `maintainer`：專案或設定檔的 maintainer 直接寫的，不是從文件或 review 整理來的。

證據還是規則裡的連結，`source` 只標出連結是哪一類，不影響規則怎麼套用。

**不認得的 key 和不合法的值**

標籤的 key 不認得、值不在上表、`paths` pattern 寫錯，或同一個 key 出現兩次，就忽略那個標籤，該欄位改用預設值；同一條規則其他合法的欄位照常有效。所以 `severity`、`paths` 或 `source` 打錯字不會讓規則消失：`paths` 寫錯時，規則適用整個 repo。`status` 是例外：它的非預設值只有 `pending` 和 `retired`，兩個都表示「不套用」，所以 `status` 寫錯或重複時，作者多半是想寫其中一個，這條規則就不套用。在報告裡寫出忽略了哪條規則的哪個欄位、原因是什麼。`tests/profile_rules.rs` 只檢查公開的設定檔；私有設定檔只有在 agent 讀到時，才會透過報告裡的這一行發現問題。

**怎麼套用設定檔規則**

- 只套用 `active` 的規則。違反 `pending` 或 `retired` 的規則不列為 finding，也不拿來當證據。
- 規則涵蓋到變更的路徑才檢查。沒有 `paths` 的規則每次變更都要檢查。
- 有 binary 時，`profile_rules.profiles[].applicable` 就是這些規則的 ID，再分成兩份：`applicable_by_path` 是 `paths` 對到變更檔案的規則，`applicable_by_default` 是沒寫 `paths` 的規則。`applicable_by_path` 要逐條檢查，並在報告裡寫出檢查了哪幾條。`applicable_by_default` 先看標題，只檢查跟這次變更有關的，並寫出檢查了哪幾條。`not_active` 和 `invalid_fields` 列出上一段要求在報告裡交代的規則和欄位。沒有 binary 時自己比對路徑。
- finding 引用規則時，先用規則的嚴重度當起點：`High` 是 `P0`，`Medium` 是 `P1`，`Low` 是 `P2`。這只是起點，不是結論，標籤由這個 finding 自己的證據決定：在這次變更的可到達路徑上沒造成傷害，可以降級；影響比規則預期更嚴重，可以升級。標籤跟規則的嚴重度不同時，寫出原因。
- 範例用來說明規則的意思，不會放寬或縮小規則的範圍，以規則內容為準。

## History and scope / 歷史與範圍

Use verified arguments and repository-relative paths. Confirm older decisions still apply. 路徑從 Git 根目錄算起，舊決策需查有沒有被後續修正取代。

```bash
git grep -n -F -e "$term" "$rev" -- "$area"
git grep --cached -n -F -e "$term" -- "$area"
git log -8 --format='%h %cs %s' -S "$term" "$rev" -- "$area"
git log --follow -5 --format='%h %cs %s' "$rev" -- "$path"
git blame -L "$start,$end" "$rev" -- "$path"
git show --no-ext-diff --no-textconv "$commit" -- "$path"
```
