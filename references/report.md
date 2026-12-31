# Shape the report: diagram, confidence and impact

Every map, trace and review report carries a diagram. A review also opens with a Confidence Score and an impact line, and labels each finding `P0`, `P1` or `P2`. All three summarize evidence you already gathered. They never add certainty the evidence does not have. The CLI produces none of them: write them from the verified file:line evidence and the JSON counters.

## Report order

| Mode | Order |
|---|---|
| `map` | Revision, diagram, entry points, module responsibilities, external boundaries, invariants, evidence |
| `trace` | Impact, diagram, verified path, unknown boundaries |
| `review` | `Confidence Score: N/5` with a one-sentence reason, impact line, summary (2 or 3 bullets), diagram, ticket table if any, findings by severity, [existing findings](#existing-findings) for a PR, decision questions if any, coverage line, then the PR summary draft and the code review draft with its comments |

A review of an empty diff has no score, impact line or diagram. Say the diff is empty.

When the knowledge base was enabled, off with a `reason`, or unknown, put its `Knowledge base:` line right after the coverage line, or at the end of a map or trace ([knowledge base evidence](kb.md#report)).

## Diagram

Use Mermaid in a fenced `mermaid` block. GitHub, most IDE previews and PR comments render it.

| Mode | Diagram | Content |
|---|---|---|
| `map` | `flowchart LR` | Entry points, then main modules, then data stores and external services. Nodes are modules or directories. Edges are verified calls or data flow. Put external systems in a `subgraph` |
| `trace` | `sequenceDiagram` | From the real entry point to the first observable effect, one step per verified file:line. Mark asynchronous hops, events and queues |
| `review` | `flowchart` for control flow or business logic, `sequenceDiagram` across services or APIs, `erDiagram` for schema changes | The flow after the change. Mark changed nodes and nodes with a finding |

Rules:

- Every node maps to a file:line in the report. Put the location in the label: `B["checkout.py:41 charge()"]`.
- The code review posted on the PR is the one exception. Its diagram is required (item 5 of the [code review layout](writing.md#code-review)), but its labels stay short and leave out file:line. The file:line goes in the findings and inline comments instead. A flowchart there starts with an `init` line that turns off HTML labels, because GitHub can cut off the end of a label even when it is short ([For the diagram](writing.md#code-review)). The diagram in the requester's report keeps file:line in every label.
- Draw an unverified edge dashed and label it `?`: `A -.->|?| B` in a flowchart. In a sequence diagram use a dashed arrow with a label starting `?`, such as `A-->>B: ? report reads total`. Never draw a call candidate or a text hit as a solid edge until you have checked it.
- Mark changed nodes and nodes with a finding in the node text, such as `B["billing.py:7 changed"]` or `C["checkout.py:41 P1"]`, so the diagram reads without color. A `classDef` style may add color on top. In a sequence diagram add `Note over X: changed` or `Note over X: P1`.
- In a flowchart label asynchronous edges `async`. In a sequence diagram use `-)` for a fire-and-forget message.
- Keep it small: about 12 nodes at most. Draw the path the report is about, not the whole system. Split a larger map into one diagram per flow.
- Quote flowchart labels that contain parentheses, brackets, colons or non-ASCII text. Do not use HTML or click links.
- Skip the diagram in a review only when the change is documentation, formatting or a single constant with no consumers to draw. Write one line instead: `No diagram: the change is too small to draw.` Never omit it silently.
- Use only `flowchart`, `sequenceDiagram` or `erDiagram`: `repo-context-review diagram report.md` draws these as text in a terminal and rejects other kinds. It also rejects a flowchart over 40 nodes, 50 edges or 12 subgraphs, a sequence diagram over 20 participants or 100 messages and notes, an ER diagram over 30 entities or 60 relationships, and a report with more than 10 diagrams. The 12-node rule keeps you far below these.

## Finding severity

Order findings by these labels, highest first. Only supported regressions introduced or worsened by the change get a label. Open questions stay unlabeled and name the missing evidence.

| Label | Meaning | Examples |
|---|---|---|
| `P0` | Must fix before merge | Security control bypass, data loss or corruption, crash on a main path, wrong money movement |
| `P1` | Should fix | Wrong behavior, broken consumer, unhandled edge case on a reachable path |
| `P2` | Consider | Quality or maintainability issue with no wrong behavior today |

For a security finding, follow [the security checklist](security.md): the label is your assessment of this change's impact, separate from any advisory or scanner severity you cite.

The label follows the impact. These do not lower it:

- **You named the failure.** A failure you can describe with its trigger and file:line is a finding, not a decision question or a harmless side effect. Give it the label its impact warrants, `P2` if the impact is small. Deleting or overwriting user content that existed before the change or the run is data loss, `P0` or `P1` by how much is lost; removing something the user can trivially recreate, such as an empty directory, is `P2`.
- **The trigger is unusual input from the untrusted side.** When the input comes across a trust boundary (a request, an uploaded file, fixture or repository content the tool reads, a model or service response), its author can arrange it. "Needs a specially crafted input" does not lower the label of a leak or bypass it triggers.
- **The window is short.** A race on an access-control path that can return data that must already be hidden, revoked or fenced keeps its label however short the window.
- **There is no measurement.** An effect that follows from the code needs no benchmark. A read into memory whose size grows with the input or the data (a whole response, a table, a user-supplied file) and has no bound is a finding; name the missing bound. A fixed small file, such as a manifest, is not.

If you cannot tell whether the trigger is reachable, report the finding as unconfirmed and name the missing evidence. Do not drop it.

A lost diagnostic, such as an error reduced to a generic code or a cause left out of logs and stored state, is a `P2` finding only when nothing kept afterwards can tell the cause. Otherwise leave it out.

## Decision questions

Some choices in a change are the author's call: a default, a limit or timeout, a permission or access scope, what happens on failure (retry, fallback, fail open or closed, what gets dropped), or a new dependency. When the diff adds or changes one and the ticket, ADR or PR description gives no reason for it, decide whether to ask. The test: would someone responsible for the outcome reasonably reconsider the choice if they understood its consequences? Ask only when the answer is yes. The code can be correct as written.

- These are questions, not findings. They get no `P` label or severity, and they do not change the Confidence Score or the impact line. If the choice makes a reachable path behave wrongly, it is a finding instead.
- Ask at most three per review, the most consequential first. Do not add weaker ones to reach three.
- The title states what the code does now, such as "Uploads over 240 KiB are rejected", not what to do, such as "Raise the upload limit".
- Under the title: the file:line that sets it, one sentence on who is affected and how, and the trade-off as a question that names both sides.
- Open questions name evidence you could not get. Decision questions ask about a choice you could see. Do not mix them.

```markdown
- **Uploads over 240 KiB are rejected.** `upload/limits.py:12` sets `MAX_UPLOAD_BYTES = 245760` and returns 413 above it. Most phone photos are larger. Should large photos be accepted and resized on the server, or is a fast rejection the behavior you want?
```

## Existing findings

A PR review adds an `Existing findings` section after the findings. It covers what was already on the PR when you reviewed it ([Existing review threads](writing.md#existing-review-threads)) and stays in the requester's report; the posted bodies do not repeat it.

- One bullet per finding an automated reviewer left: the verdict, the thread URL or plain file:line, the finding in one line, then your evidence. For example `- Partly agree, P2: <thread URL>. Says retries never stop; they stop at RETRY_LIMIT (retry.py:12), but the missing backoff it notes is real.`
  - `Agree`: the issue reaches an observable effect at the reviewed head. Give it the `P` label you would give your own finding.
  - `Partly agree`: the issue is real, but its cause, severity, scope or fix differs. Say which part, and label the part you agree with.
  - `Disagree`: cite evidence from outside the change, as for any issue you dismiss. Without it, call the finding unconfirmed and name the missing evidence instead of giving a verdict.
- Judge each finding at the reviewed head. When the review's `commit_id` is older and a later commit fixed the issue, add `fixed at <short sha>`.
- For a finding from another PR with the same head, name that PR after the URL, as in `(on <owner>/<repo>#<n>)`. For a summary written for an earlier head, add `written for <short sha>` and say which part no longer applies.
- Then one bullet per open thread from a person that you listed under `Already raised`, and one per settled thread you raised again, with what got worse.
- An existing finding you agree or partly agree with counts toward the Confidence Score and the impact line like your own findings.
- When the PR has no review threads or comments, write `Existing findings: none.`

## Impact

One line under the score: `**[High impact]**`, `**[Medium impact]**` or `**[Low impact]**`, then one sentence on what changed, who is affected and whether it can merge. The level reflects what the change touches, not how many findings it has.

| Level | The change touches |
|---|---|
| High | Authentication or authorization, data writes or schema, payments, a public API contract, deployment or permission settings |
| Medium | Cross-module behavior, an internal interface with outside consumers, asynchronous flows |
| Low | One module's internals, tests, documentation, refactoring with no behavior change |

## Confidence Score

Only for `review`. `map` and `trace` have no merge decision: mark the unverified boundaries in the diagram and the conclusion instead.

| Score | Meaning | Action |
|---|---|---|
| 5 | No confirmed finding, the main paths were traced and the merge checks passed | Can merge |
| 4 | Only `P2`, or a few consumers left unverified | Merge after small fixes |
| 3 | At least one `P1` | Address the findings first |
| 2 | Several `P1`, or a `P1` in a High impact area | Rework part of the change |
| 1 | At least one `P0` | Do not merge |

Take the lowest row that applies. Then cap the score at 4 when the evidence has a gap, and name the gap in the reason:

- `shallow` is true, so history and merge base checks are incomplete.
- A list's `total` is larger than its shown `items` and you did not expand it with `--limit` or check the rest.
- Any of `changed_skipped`, `file_budget_skips`, `omitted_hits`, `omitted_terms`, `budget_skips`, `oversize`, `binary` or `parse_errors` in `coverage`, `before_scan` or `after_scan` is non-zero for a file or area the change reaches.
- A consumer, ticket or security report you needed could not be read.
- The review ran without the binary because the PR head commit was not in the local clone and was not fetched (see the snapshot rules in [SKILL.md](../SKILL.md)). There is no JSON to check coverage against.

A 5 also needs the merge checks below to pass. They can only lower the score: a check that fails, or that you could not read, caps the score at 4, and a passed check never raises a lower score.

- **Base unchanged.** In the JSON, `old` is the merge base and `base_tip` is the commit of the base ref. When they differ, run `git diff --name-only <old> <base_tip>`. The check passes when none of those paths is a changed file of the review. A review without `--base` has no base ref, so this check does not apply.
- **CI passed.** Read the checks on the reviewed head commit, not on the PR's current head: `gh api --paginate "repos/<owner>/<repo>/commits/<head-sha>/check-runs"` and `gh api "repos/<owner>/<repo>/commits/<head-sha>/status"`. The check passes when the checks that build or test the code ran on that commit and ended `success`, no check run is pending or failed, and the combined status is `success` or has a `total_count` of 0. A run that ended `skipped` or `neutral` did not verify anything: when every build or test job was skipped, as CI often does on a draft PR, the check is not passed, even if an unrelated check such as a linked-issue or labeling check succeeded. A pending or failed check, no build or test check at all, or a call that fails counts as not passed. A review of uncommitted changes (`snapshot` is `WORKTREE` or `INDEX`) has no commit to check, so this check does not apply.
- **Governance files read.** When the change touches a [governance file](../SKILL.md#suggest-a-deeper-review), such as a CI workflow, `CODEOWNERS`, an agent rule file or a prompt, every changed line in it was read. A skipped file or a patch GitHub left out fails the check.

The reason names the main driver, for example `3/5: one P1 at the payment boundary; reports/ not traced`. When a merge check capped the score, name that check, for example `4/5: no confirmed finding; CI on the reviewed commit has not passed`.

When CI still running on the reviewed commit is the only thing between the score and 5 (no confirmed finding, none of the gaps above, every other merge check passed, and no check failed), write the score as `4/5 (5/5 once CI passes)`, so a reader of that line alone knows why it is not 5. `check-draft` accepts the suffix only on a 4/5 with no findings, and fails a review with no findings that scores below 5 without a reason on its score line. Before posting, the agent reads CI once more and, if it is still running, asks whether to wait or to post now and update the score once CI finishes ([Publish the summary and the review](writing.md#publish-the-summary-and-the-review)).

## Findings export

Write this file only when the user asks for the findings as a file, after a commit review. It is a local JSON file for a later tool. It is not part of the report and not part of the drafts.

- Create it with `mktemp /tmp/repo-context-review-findings.XXXXXX` (mode 0600), never inside the repository. It is never posted, never committed and never pasted into a draft. Tell the user the path, and that the cleanup command in [the knowledge base reference](kb.md#run-the-script) removes it.
- Fill it from the report: `schema` is `repo-context-review.findings/v1`; `head` and `old` are the full SHAs of the reviewed commit and the merge base (`old` in the review JSON); each Finding goes to `findings` as `{severity, title, anchor, citations}` with the `P0`, `P1` or `P2` label of the report; each issue you dismissed with evidence goes to `withdrawn` as `{concern, anchor, reason, citations}`; the open questions go to `open_questions`, and the gap codes of the `Knowledge base:` line (`kb_…`) go to `gaps`.
- `anchor` is `{path, rev, line}` and a code citation is `{"kind": "code", rev, path, line}`, each at `head` or `old` and at a line that exists there. An evidence citation is `{"kind": "evidence", evidence_id, locator}` and may hold an `evidence_id` and a `locator`, never an excerpt: no quoted text from the knowledge base, a ticket or the code. The format has no excerpt field and the tool refuses a key it does not know, but the text fields (`title`, `concern`, `reason`, the open questions, and also `evidence_id` and `locator`) are free text, so write them in your own words and copy the `evidence_id` and `locator` of an item exactly. Only with `--kb` does the tool check the text fields for markup that hides text and for copied knowledge base text, and each evidence citation against the items of the outputs; it catches copying, not paraphrase.
- A finding or withdrawal that relied on a knowledge base item cites it as `{"kind": "evidence", "evidence_id": ..., "locator": ...}`, copied from the saved script output; `check-findings --kb` verifies these citations. When the output it came from was not saved, leave the citation out; the warning below then applies. Drafts stay unchanged: they hold no IDs.
- Before you hand the file over, run `repo-context-review check-findings FILE` from the reviewed repository, fix every problem it prints and run it again. In a conversation that used the knowledge base, run it once with a literal `--kb` path for every saved `"enabled": true` output, as in [the knowledge base reference](kb.md#run-the-script); otherwise without. If you cannot make it pass, say so and do not hand the file over. If an output that printed `"enabled": true` was not saved or was deleted, or a locator was opened, say that the export may hold text `check-findings` could not compare against everything you read, and do not hand it on as checked. See [`check-findings`](../docs/reference/json-and-cli.md#check-findings).

```json
{"schema": "repo-context-review.findings/v1",
 "head": "<40 hex>", "old": "<40 hex>",
 "findings": [{"severity": "P1", "title": "Totals are rounded twice",
   "anchor": {"path": "billing.py", "rev": "<head>", "line": 7},
   "citations": [{"kind": "code", "rev": "<head>", "path": "checkout.py", "line": 41}]}],
 "withdrawn": [], "open_questions": [], "gaps": []}
```

## Example

A review of the [payment example](../docs/guides/review-workflow.md#the-payment-example). Paths are illustrative.

````markdown
## Confidence Score: 2/5
One P1 in a High impact area: the gateway receives units where it expects cents.

**[High impact]** `payable_cents` now returns units and checkout still sends the result as `amount_cents`, so the gateway call breaks. Do not merge until it is fixed.

### Summary
- `payable_cents()` returns `2.0` for `[125, 75]` instead of `200`.
- `checkout.py:41` imports it as `due` and passes the result to the gateway as `amount_cents`.
- Unverified: `analytics/` defines its own `payable_cents`. Text hits only, callers not traced.

### Diagram
```mermaid
sequenceDiagram
  participant API as api.py:18 POST /checkout
  participant Checkout as checkout.py:41
  participant Billing as billing.py:7 payable_cents
  participant Gateway as gateway.py:22 charge
  participant Analytics as analytics/
  API->>Checkout: place_order(items)
  Checkout->>Billing: due(items)
  Note over Billing: changed
  Billing-->>Checkout: 2.0 (was 200)
  Checkout->>Gateway: amount_cents=2.0
  Note over Gateway: P1
  Analytics-->>Billing: ? same name, callers not traced
```

### Findings
1. **P1** A permissive gateway charges 1% of the amount, a strict one rejects the call: `billing.py:7` to `checkout.py:41`.

Coverage: all changed files read; `shallow` false; `analytics/` not traced.
````

The same review as posted on the PR (see [Posted review](writing.md#posted-review)): the PR summary comment, then the code review body. The report keeps plain file:line; the bodies link each one to a pinned commit. `example-org/shop`, PR 42 and both SHAs are fictional, so the links are placeholders that do not open. The diff anchor is the SHA-256 of `billing.py`. The inline comment on `billing.py:7` is not shown. Each body ends with its hidden marker, which `check-draft` requires as the last line.

````markdown
### PR summary

Return the amount from `payable_cents()` in currency units instead of cents.

`✨ Enhancement` `🕐 <10 Minutes`

<details>
<summary>Description</summary>

- `payable_cents()` divides the sum of the order lines by 100 and rounds to two places, so `[125, 75]` returns `2.0` instead of `200`.
- The function keeps its name. Its caller in checkout is unchanged and still sends the result to the gateway as `amount_cents`.
- No tests change.

</details>

<details>
<summary>Merge Risk <code>🔴 High</code></summary>

The change is one line, but every checkout payment takes its amount from it, and a wrong amount moves money wrongly.

<details>
<summary>Blast radius <code>🟡 Medium</code> <code>💥 1 caller</code></summary>

- [`checkout.py:41`](https://github.com/example-org/shop/blob/9e8d7c6b5a4f3e2d1c0b9a8f7e6d5c4b3a2f1e0d/checkout.py#L41) imports `payable_cents` as `due` and passes the result to the gateway.
- `POST /checkout` reaches it through `place_order()`, so every order goes through the change.
- `analytics/` defines its own `payable_cents()`. Its callers were not traced.

</details>

<details>
<summary>Behavioral complexity <code>🟢 Low</code> <code>🧩 Unit change</code></summary>

- One expression changes at [`billing.py:7`](https://github.com/example-org/shop/blob/3f1c9a7e5b2d4f6081a3c5e7b9d1f3a5c7e9b1d3/billing.py#L7), with no new branch.
- The return value changes from an integer in cents to a float in units, while the name still says cents.

</details>

<details>
<summary>Potential damage <code>🔴 High</code> <code>🩹 Wrong charge</code></summary>

- [`docs/adr/004-payment.md:1`](https://github.com/example-org/shop/blob/9e8d7c6b5a4f3e2d1c0b9a8f7e6d5c4b3a2f1e0d/docs/adr/004-payment.md#L1) says gateway amounts are integer cents.
- A strict gateway could reject every checkout. A permissive one could charge 1% of the amount, and a charge already made is not undone by a revert.

</details>

<sub>Assessed commit [3f1c9a7](https://github.com/example-org/shop/commit/3f1c9a7e5b2d4f6081a3c5e7b9d1f3a5c7e9b1d3)</sub>

</details>

<details>
<summary>High-Level Assessment</summary>

Other ways to get the amount in units:

<details>
<summary><b>1. Keep payable_cents() in cents and add a units function</b></summary>

- ➕ Checkout and the gateway keep receiving integer cents, as the payment ADR requires
- ➕ Callers that want units ask for them by name
- ➖ Two functions to keep in step

</details>

<details>
<summary><b>2. Convert to units only where amounts are shown</b></summary>

- ➕ Amounts stay in cents everywhere except display
- ➖ Each place that shows an amount has to convert it

</details>

**Recommendation:** Option 1. The [payment ADR](https://github.com/example-org/shop/blob/9e8d7c6b5a4f3e2d1c0b9a8f7e6d5c4b3a2f1e0d/docs/adr/004-payment.md#L1) fixes gateway amounts as integer cents, and a separate units function leaves the checkout path as it was.

</details>

<details>
<summary>Files changed (1) <code>+1 / -1</code></summary>

<details>
<summary>✨ Enhancement (1) <code>+1 / -1</code></summary>

<details>
<summary><code>billing.py</code> Return the sum in units, rounded to two places <code>+1 / -1</code></summary>

- `payable_cents()` divides by 100 and rounds. The name still says cents.

[billing.py](https://github.com/example-org/shop/pull/42/files#diff-4275264ca642c789908523ba44afde3a218fd5e9a4a27e047095564126c3b80a)

</details>

</details>

</details>

<!-- repo-context-review summary sha=3f1c9a7e5b2d4f6081a3c5e7b9d1f3a5c7e9b1d3 -->
````

````markdown
### Code review

`🔴 High (0)` `🟡 Medium (1)` `🟢 Low (0)`

#### 🟡 Medium

<details>
<summary>1. The gateway receives units where it expects cents <code>Correctness</code></summary>

[`billing.py:7`](https://github.com/example-org/shop/blob/3f1c9a7e5b2d4f6081a3c5e7b9d1f3a5c7e9b1d3/billing.py#L7), used at [`checkout.py:41`](https://github.com/example-org/shop/blob/9e8d7c6b5a4f3e2d1c0b9a8f7e6d5c4b3a2f1e0d/checkout.py#L41)

An order of `[125, 75]` reaches the gateway as `amount_cents=2.0` instead of `200`. A strict gateway could reject the call; a permissive one could charge 1% of the amount. `payable_cents()` now divides by 100, and checkout still sends its result as `amount_cents`, which the [payment ADR](https://github.com/example-org/shop/blob/9e8d7c6b5a4f3e2d1c0b9a8f7e6d5c4b3a2f1e0d/docs/adr/004-payment.md#L1) defines as integer cents.

<details>
<summary>Fix prompt</summary>

```text
Issue
payable_cents() in billing.py now returns currency units (2.0 for [125, 75]).
checkout.py sends its result to the payment gateway as amount_cents, which must be integer cents.

Focus lines
- billing.py[7]
- checkout.py[41]

Recommended fix
Make payable_cents() return the integer sum in cents again. If a value in units is needed,
add a separate function and keep checkout on cents. Add a test at the gateway call that
amount_cents is 200 and an int for [125, 75].
```

</details>

</details>

**Confidence Score: 2/5**: one Medium finding on the payment path, where a wrong amount reaches the gateway.

**Open questions**

- `analytics/` defines its own `payable_cents()`. Should it change with this one?

<details open>
<summary>Diagram</summary>

Solid edges work as before; the dashed edge is where the amount goes wrong.

```mermaid
%%{init: {"htmlLabels": false, "flowchart": {"htmlLabels": false}}}%%
flowchart LR
  API["POST /checkout"] --> Checkout["place_order()"]
  Checkout --> Billing["payable_cents() changed"]
  Checkout -.->|"2.0, not 200"| Gateway["gateway charge()"]
```

</details>

Changed lines link to head `3f1c9a7`; files outside the diff link to base `9e8d7c6`.

<sub>Reviewed commit [3f1c9a7](https://github.com/example-org/shop/commit/3f1c9a7e5b2d4f6081a3c5e7b9d1f3a5c7e9b1d3) Return payable amounts in units · 1 file, 1 inline comment</sub>

<!-- repo-context-review review sha=3f1c9a7e5b2d4f6081a3c5e7b9d1f3a5c7e9b1d3 -->
````

A map diagram:

```mermaid
flowchart LR
  API["api/routes.py:10"] --> Orders["orders/service.py:30"]
  Orders --> DB[("orders table, orders/repo.py:55")]
  Orders -->|async| Queue["orders/events.py:12 order.created"]
  subgraph External
    PSP["Payment gateway, gateway.py:22"]
  end
  Orders --> PSP
  Queue -.->|?| Mailer["mailer/worker.py:8"]
```

# 報告格式：圖、Confidence Score 與影響分級

map、trace、review 的報告都要附一張圖。review 另外在最上方放 Confidence Score 和影響分級，每個 finding 標 `P0`、`P1` 或 `P2`。這三樣都是整理已經查到的證據，不能讓結論看起來比證據更確定。CLI 不會產生這些內容，要從已查證的 file:line 和 JSON 計數自己寫。

## 報告順序

| 模式 | 順序 |
|---|---|
| `map` | 版本、圖、入口、模組責任、外部邊界、不可破壞的行為、來源 |
| `trace` | 影響、圖、已查證的路徑、未知邊界 |
| `review` | `Confidence Score: N/5` 加一句理由、影響分級那一行、摘要（2 到 3 點）、圖、有 ticket 時的需求對照表、依嚴重度排列的 finding、PR 的[既有的 finding](#既有的-finding)、有的話再加決策提問、查核範圍，最後是 PR summary 草稿，以及 code review 草稿和底下的 comment |

空 diff 的 review 不給分數、影響分級和圖，直接說 diff 是空的。

知識庫已啟用、關閉且有 `reason`，或狀態不明時，`知識庫：` 那一行緊接在查核範圍那一行後面；map 和 trace 放在最後（見[使用知識庫證據](kb.md#報告)）。

## 圖

用 Mermaid，放在 `mermaid` 程式碼區塊。GitHub、多數 IDE 預覽和 PR comment 都能直接顯示。

| 模式 | 圖 | 內容 |
|---|---|---|
| `map` | `flowchart LR` | 入口 → 主要模組 → 資料儲存與外部服務。節點是模組或目錄，邊是已查證的呼叫或資料流，外部系統用 `subgraph` 框起來 |
| `trace` | `sequenceDiagram` | 從真正的入口一路到第一個可觀察的影響，每一步對到一個已查證的 file:line。非同步、事件、佇列另外標示 |
| `review` | 流程或商業邏輯用 `flowchart`，跨服務或 API 用 `sequenceDiagram`，schema 變更用 `erDiagram` | 變更後的流程，標出改動的節點和有 finding 的節點 |

規則：

- 每個節點都要對得到報告裡的 file:line，位置直接寫在標籤裡：`B["checkout.py:41 charge()"]`。
- 發到 PR 上的 code review 是唯一的例外。它的圖一定要有（[code review 版面](writing.md#第二份code-review)第 5 點），但標籤要短、不寫 file:line。file:line 改放在 finding 和 inline comment。那裡的 flowchart 開頭要加一行 `init`，關掉 HTML 標籤，因為標籤再短，GitHub 也可能把尾巴切掉（見[圖的規則](writing.md#第二份code-review)）。給要求審查的人的報告，圖上每個標籤還是要寫 file:line。
- 沒查證的邊畫虛線並標 `?`：flowchart 寫 `A -.->|?| B`；sequenceDiagram 用虛線箭頭，標籤以 `?` 開頭，例如 `A-->>B: ? 報表讀 total`。呼叫候選或文字命中，沒核對前不能畫成實線。
- 改動的節點和有 finding 的節點直接寫在節點文字裡，例如 `B["billing.py:7 changed"]`、`C["checkout.py:41 P1"]`，沒有顏色也看得懂。可以再用 `classDef` 加顏色。sequenceDiagram 用 `Note over X: changed` 或 `Note over X: P1`。
- flowchart 的非同步邊標 `async`；sequenceDiagram 的單向非同步訊息用 `-)`。
- 圖要小，大約 12 個節點以內。只畫報告在講的那條路徑，不畫整個系統。地圖比較大就一條流程一張圖。
- flowchart 的標籤有括號、方括號、冒號或中文時加引號。不要用 HTML 或 click 連結。
- review 只有在變更是文件、格式或單一常數，且沒有使用端可畫時才省略圖，並寫一行「變更太小，不附圖」，不能默默省略。
- 只用 `flowchart`、`sequenceDiagram` 或 `erDiagram`：`repo-context-review diagram report.md` 能把這三種圖用文字畫在終端機，其他種類會被拒絕。flowchart 超過 40 個節點、50 條邊或 12 個 subgraph，sequence diagram 超過 20 個參與者或 100 則訊息加 note，ER 圖超過 30 個實體或 60 個關係，或一份報告超過 10 張圖，也會被拒絕。照 12 個節點的規則畫，離這些上限還很遠。

## Finding 嚴重度

finding 依下表由高到低排列。只有本次引入或惡化、有證據支持的問題才標等級。待確認事項不標等級，寫出缺哪份證據。

| 標籤 | 意思 | 例子 |
|---|---|---|
| `P0` | 合併前必修 | 繞過資安控制、資料遺失或毀損、主要路徑 crash、金額算錯 |
| `P1` | 應該修 | 行為錯誤、使用端壞掉、可到達路徑上沒處理的 edge case |
| `P2` | 可以考慮 | 品質或可維護性問題，目前行為沒錯 |

資安 finding 依[資安查核表](security.md)處理：標籤是你對本次變更影響的判斷，跟引用的公告或掃描嚴重度分開寫。

標籤看影響決定。下列情況都不能降低標籤：

- **你已經講得出失效方式。** 講得出觸發條件和 file:line 的失效，就是 finding，不是決策提問，也不是無害的副作用。依影響給標籤，影響小就給 `P2`。刪掉或覆寫變更或執行之前就存在的使用者內容，算資料遺失，依遺失多少給 `P0` 或 `P1`；刪掉使用者隨手就能重建的東西，例如空資料夾，給 `P2`。
- **觸發條件是來自不受信任那一側的特殊輸入。** 輸入跨過信任邊界進來時（請求、上傳的檔案、工具讀的 fixture 或 repo 內容、模型或外部服務的回應），寫它的人可以刻意安排。它觸發的洩漏或繞過，不能因為「需要特別構造的輸入」就降級。
- **時間窗很短。** 存取控制路徑上的 race，如果可能回傳應該已經隱藏、撤銷或封鎖的資料，不管時間窗多短，標籤都不變。
- **沒有量測數據。** 從程式碼就看得出的影響，不需要 benchmark。讀進記憶體的資料量會隨輸入或資料增加（整個回應、一整張資料表、使用者提供的檔案），又沒有上限，就是 finding，寫出缺的是哪個上限。固定的小檔案，例如 manifest，不算。

判斷不了觸發條件到不到得了時，把 finding 列為待確認，寫出缺哪份證據，不要直接刪掉。

診斷資訊遺失，例如錯誤被簡化成籠統的代碼，或原因沒留在日誌和儲存的狀態裡，只有在事後留下的資訊都無法看出原因時，才列為 `P2` finding。其他情況不列。

## 決策提問

有些地方是作者自己決定的：預設值、上限或 timeout、權限或存取範圍、失敗時怎麼處理（重試、fallback、失敗時放行還是擋下、哪些資料會被丟掉），或新加的依賴。diff 新增或改了這類設定，而 ticket、ADR 或 PR 描述都沒寫原因時，判斷要不要問。標準是：要為結果負責的人如果清楚後果，會不會合理地想改？會才問。程式照寫的方式跑也可以完全正確。

- 這是提問，不是 finding。不標 `P`，不分嚴重度，也不影響 Confidence Score 和影響分級。如果這個選擇讓可到達的路徑行為錯誤，就改列為 finding。
- 每次審查最多三則，影響最大的排前面。不要為了湊滿三則硬加。
- 標題寫程式現在的行為，例如「超過 240 KiB 的上傳會被拒絕」，不要寫成要對方做什麼，例如「調高上傳上限」。
- 標題下面寫：設定的 file:line、一句話說明誰會受影響、怎麼受影響，再用一個問題講出取捨的兩邊。
- 待確認事項寫的是拿不到的證據；決策提問問的是看得到的選擇。兩者分開寫。

```markdown
- **超過 240 KiB 的上傳會被拒絕。** `upload/limits.py:12` 把 `MAX_UPLOAD_BYTES` 設成 `245760`，超過就回 413。手機拍的照片大多比這個大。大張照片要收下來在伺服器端縮圖，還是直接擋掉才是你要的行為？
```

## 既有的 finding

PR 的 review 在 finding 後面加一段 `Existing findings`，整理審查當下 PR 上已經有的內容（見[既有的 review 討論串](writing.md#既有的-review-討論串)）。這一段只放在給要求審查的人的報告裡，發到 PR 的兩份內容不重複寫。

- 自動 reviewer 留的每個 finding 一點：判斷、討論串網址或純文字 file:line、一行講它提了什麼，再接你的證據。例如 `- 部分同意，P2：<討論串網址>。它說重試不會停，實際上到 RETRY_LIMIT（retry.py:12）就停；沒有 backoff 這點是對的。`
  - 同意：問題在這次審查的 head 會造成看得到的影響。標上你自己的 finding 會標的 `P` 等級。
  - 部分同意：問題存在，但原因、嚴重度、範圍或修法不一樣。寫出哪個部分不一樣，等級依你同意的部分標。
  - 不同意：要有變更以外的證據，跟排除任何疑點一樣。沒有的話不下判斷，改寫這個 finding 待確認，並寫出缺哪份證據。
- 每個 finding 都以這次審查的 head 判斷。那則 review 的 `commit_id` 比較舊，而且問題已經被後來的 commit 修好時，加註 `fixed at <短 sha>`。
- 來自 head 相同的其他 PR 的 finding，在網址後面寫出是哪個 PR，例如 `（在 <owner>/<repo>#<n>）`。針對較早 head 寫的 summary，加註 `written for <短 sha>`，並寫出哪個部分已經不適用。
- 接著列出放在 `Already raised` 底下、人留的未解決討論串，以及重提的已處理討論串，每個一點，重提的要寫出哪裡變糟。
- 同意或部分同意的既有 finding，跟你自己的 finding 一樣計入 Confidence Score 和影響分級。
- PR 上沒有任何 review 討論串或留言時，寫 `Existing findings：無。`

## 影響分級

分數下面一行寫 `**[High impact]**`、`**[Medium impact]**` 或 `**[Low impact]**`，接一句話說明改了什麼、影響誰、能不能合。分級看的是這次變更碰到的範圍，不是 finding 數量。

| 分級 | 變更碰到 |
|---|---|
| High | 登入或授權、資料寫入或 schema、金流、公開 API 契約、部署或權限設定 |
| Medium | 跨模組的行為、有外部使用端的內部介面、非同步流程 |
| Low | 單一模組內部、測試、文件、不影響行為的重構 |

## Confidence Score

只用在 `review`。`map` 和 `trace` 沒有「能不能合」的問題，改成在圖和結論標出沒查證的邊界。

| 分數 | 意思 | 建議動作 |
|---|---|---|
| 5 | 沒有確認的 finding，主要路徑都追到了，合併前檢查也都通過 | 可以合 |
| 4 | 只有 `P2`，或有少數使用端沒查證 | 小修後合 |
| 3 | 有 `P1` | 先處理 finding |
| 2 | 有多個 `P1`，或 `P1` 落在 High impact 區域 | 重做部分實作 |
| 1 | 有 `P0` | 不要合 |

取符合條件的最低分。證據有缺口時分數最多給 4，並在理由裡寫出缺口：

- `shallow` 是 true，歷史和 merge base 查不完整。
- 某個清單的 `total` 比顯示的 `items` 多，而且沒用 `--limit` 展開或另外查過。
- 變更會碰到的檔案或區域，在 `coverage`、`before_scan` 或 `after_scan` 裡的 `changed_skipped`、`file_budget_skips`、`omitted_hits`、`omitted_terms`、`budget_skips`、`oversize`、`binary` 或 `parse_errors` 不是 0。
- 需要的使用端、ticket 或資安報告讀不到。
- PR 的 head commit 不在本機、也沒有 fetch，所以這次沒有跑 binary（見 [SKILL.md](../SKILL.md) 固定比較範圍的規則），沒有 JSON 可以核對覆蓋範圍。

要給 5，還要通過下面的合併前檢查。這些檢查只會降分：沒通過或讀不到結果，分數最多給 4；通過也不會把較低的分數拉高。

- **Base 沒改到同一批檔案。** JSON 裡的 `old` 是共同祖先，`base_tip` 是 base ref 的 commit。兩者不同時，跑 `git diff --name-only <old> <base_tip>`，這些路徑都不是這次審查的變更檔案才算通過。沒有用 `--base` 的審查沒有 base ref，不適用這項。
- **CI 通過。** 讀審查的那個 head commit 的檢查結果，不是 PR 目前的 head：`gh api --paginate "repos/<owner>/<repo>/commits/<head-sha>/check-runs"` 和 `gh api "repos/<owner>/<repo>/commits/<head-sha>/status"`。建置或測試程式碼的檢查在那個 commit 上真的跑了而且結果是 `success`、沒有還在跑或失敗的 check run，而且 combined status 是 `success` 或 `total_count` 為 0，才算通過。結果是 `skipped` 或 `neutral` 的 run 什麼都沒驗證：建置或測試的 job 全部被跳過時（draft PR 上的 CI 常這樣），就算有 linked-issue、加 label 這類無關的檢查成功，也算沒通過。還在跑、失敗、完全沒有建置或測試的檢查，或是呼叫失敗，都算沒通過。審查的是還沒 commit 的變更（`snapshot` 是 `WORKTREE` 或 `INDEX`）時，沒有 commit 可以查，不適用這項。
- **治理檔案每行都讀過。** 變更碰到[治理檔案](../SKILL.md#建議更深入的審查)，例如 CI workflow、`CODEOWNERS`、agent 規則檔或 prompt 時，裡面每一行變更都要讀過。檔案被略過，或 GitHub 沒給 patch，就算沒通過。

理由寫主要原因，例如 `3/5：金流邊界有一個 P1；reports/ 沒追`。分數是被合併前檢查壓到 4 的，要寫出是哪一項，例如 `4/5：沒有確認的 finding；審查的 commit 上 CI 還沒通過`。

只差審查的 commit 上 CI 還在跑（沒有確認的 finding、沒有上面列的缺口、其他合併前檢查都通過，也沒有檢查失敗）時，分數寫成 `4/5 (5/5 once CI passes)`，讓只看分數那一行的人也知道為什麼不是 5。`check-draft` 只接受沒有 finding 的 4/5 加這段字；沒有 finding、分數低於 5 的 review，分數那一行沒寫原因也不會通過。發出前，agent 會再讀一次 CI，還在跑就問使用者要等 CI 跑完再發，還是先發、等 CI 跑完再更新分數（見[發出 summary 和 review](writing.md#發出-summary-和-review)）。

## 匯出 findings

只有使用者要求時才寫：commit 審查之後，把 finding 存成檔案。這是給後續工具用的本機 JSON 檔，不算報告的一部分，也不是草稿的一部分。

- 用 `mktemp /tmp/repo-context-review-findings.XXXXXX` 建檔（mode 0600），不要放在 repo 裡面。這個檔案不發出、不 commit，也不貼進草稿。把路徑告訴使用者，並說明[知識庫參考](kb.md#執行腳本)裡的清理指令會一併刪掉它。
- 內容從報告來：`schema` 是 `repo-context-review.findings/v1`；`head` 和 `old` 是審查的 commit 和 merge base 的完整 SHA（review JSON 的 `old`）；每個 Finding 寫進 `findings`，格式是 `{severity, title, anchor, citations}`，`severity` 用報告裡的 `P0`、`P1` 或 `P2`；每個用證據排除的疑點寫進 `withdrawn`，格式是 `{concern, anchor, reason, citations}`；待確認事項寫進 `open_questions`，`知識庫：` 那一行的缺口代碼（`kb_…`）寫進 `gaps`。
- `anchor` 是 `{path, rev, line}`，程式碼引用是 `{"kind": "code", rev, path, line}`，`rev` 都是 `head` 或 `old`，行號要真的存在於那個版本。證據引用是 `{"kind": "evidence", evidence_id, locator}`，可以放 `evidence_id` 和 `locator`，不放摘錄：不引用知識庫、ticket 或程式碼的原文。格式沒有摘錄欄位，不認得的 key 工具會拒絕，但文字欄位（`title`、`concern`、`reason`、待確認事項，還有 `evidence_id` 和 `locator`）都是自由文字，所以要用自己的話寫，`evidence_id` 和 `locator` 則照項目原樣複製。只有加上 `--kb`，工具才會檢查文字欄位有沒有用標記藏文字、有沒有照抄知識庫的文字，並拿每個證據引用去對輸出裡的項目；它抓得到照抄，抓不到改寫。
- 用到知識庫項目才下的 finding 或撤回，要引用那個項目，寫成 `{"kind": "evidence", "evidence_id": ..., "locator": ...}`，內容從存下的腳本輸出複製；`check-findings --kb` 會驗證這些引用。那份輸出沒有存下來時，就不寫這個引用，改適用下面那條警告。草稿維持不變，裡面不放 ID。
- 交出檔案之前，在被審查的 repo 裡執行 `repo-context-review check-findings FILE`，把它印出的問題逐一修好再跑一次。修不好就說明修不好，不要把檔案交出去。這段對話用過知識庫時，每一份存下的 `"enabled": true` 輸出各加一個 `--kb`（直接寫實際路徑），一次檢查完，做法見[知識庫參考](kb.md#執行腳本)；沒用過就不加。有印出 `"enabled": true` 的輸出沒存下來或被刪掉，或打開過 locator 時，要說匯出檔可能有 `check-findings` 沒辦法和讀過的所有內容比對的文字，不要當成檢查過的檔案交出去。見 [`check-findings`](../docs/reference/json-and-cli.zh-TW.md#check-findings)。

```json
{"schema": "repo-context-review.findings/v1",
 "head": "<40 hex>", "old": "<40 hex>",
 "findings": [{"severity": "P1", "title": "總額被四捨五入兩次",
   "anchor": {"path": "billing.py", "rev": "<head>", "line": 7},
   "citations": [{"kind": "code", "rev": "<head>", "path": "checkout.py", "line": 41}]}],
 "withdrawn": [], "open_questions": [], "gaps": []}
```

## 範例

格式同上面英文段落的範例，案例是[金流案例](../docs/guides/review-workflow.zh-TW.md#實測一行改動如何影響金流)。報告內文用使用者的語言，識別字和 `P1`、`High impact` 這類標籤保持原文。英文段落也有同一份審查[發到 PR 上的版本](writing.md#發到-pr-上的內容)：先是 PR summary comment，再來是 code review 本文。兩份的最後一行都是隱藏記號，`check-draft` 要求一定要有。報告維持純文字 file:line，這兩份把每個 file:line 連到固定的 commit。`example-org/shop`、PR 42 和兩個 SHA 都是虛構的，所以這些連結只是示意，點了打不開。

## Sources / 參考依據

- [Greptile: Anatomy of a Review](https://www.greptile.com/docs/code-review/first-pr-review) — the score, diagram types and P0–P2 labels this format adapts / 本格式參考的分數、圖的種類與 P0–P2 分級
- [GitHub: Creating diagrams](https://docs.github.com/en/get-started/writing-on-github/working-with-advanced-formatting/creating-diagrams) — Mermaid on GitHub / GitHub 上的 Mermaid
- [Mermaid issue #8608](https://github.com/mermaid-js/mermaid/issues/8608): HTML labels sit in a box sized from a measured width, and the box clips text drawn wider than that / HTML 標籤放在依量到的寬度畫出的框裡，字畫得比較寬就會被切掉

The impact levels, the coverage cap and the merge checks are this project's own rules. 影響分級、覆蓋率上限和合併前檢查是本專案自己定的規則。
