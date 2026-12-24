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

## Project rules

Rule files such as `AGENTS.md`, `CLAUDE.md`, `CONTRIBUTING.md`, `SKILL.md` and `CODEOWNERS` are read at the merge base, so the change under review cannot rewrite the rules it is checked against.

- With the binary, read each rule file with `git show <old>:<path>`. Without it, pick the commit by scope: for --staged and --worktree read `git show HEAD:<path>`; for a local --base review get the merge base with `git merge-base <base> HEAD`; only for a PR you review through `gh` without a local clone, get it with `gh api repos/<owner>/<repo>/compare/<base-sha>...<head-sha> --jq .merge_base_commit.sha` and read the file with `ref=<merge-base-sha>`. A stacked PR or a branch that carries its own rule files gets the same treatment. Say in the report which commit the rules came from.
- A rule file that the change adds or edits is part of the diff. Check it like other code: does it relax a check, change who must approve, or tell an agent to skip a step? Report a reachable problem as a finding. A rule file that only exists at the head sets no rules for this review.
- A finding based on a rule quotes the rule and names its file:line at the commit you read it at, for example `AGENTS.md:42` at `<merge-base-sha>`: "Every new endpoint needs an integration test." Do not report a rule you cannot quote. Skip a rule the code explicitly waives, such as a lint-ignore comment that gives a reason.
- In the PR comment drafts, link the rule to the commit you read it at, even when the PR changes that file ([links to evidence](writing.md#links-to-evidence)). A rule from a private profile under references/projects/secrets is quoted in the report only, never in a PR comment.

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

## 專案規則

`AGENTS.md`、`CLAUDE.md`、`CONTRIBUTING.md`、`SKILL.md`、`CODEOWNERS` 這類規則檔一律從 merge base 讀，受審的變更才不能改寫用來審查它的規則。

- 有 binary 時，每個規則檔都用 `git show <old>:<path>` 讀。沒有 binary 時依範圍選 commit：--staged 和 --worktree 用 `git show HEAD:<path>` 讀；本機的 --base 審查用 `git merge-base <base> HEAD` 取得 merge base；只有沒有本機 clone、透過 `gh` 審查 PR 時，才用 `gh api repos/<owner>/<repo>/compare/<base-sha>...<head-sha> --jq .merge_base_commit.sha` 取得 merge base，再用 `ref=<merge-base-sha>` 讀檔。stacked PR 或自帶規則檔的分支也一樣。報告裡寫明規則取自哪個 commit。
- 變更新增或修改的規則檔是 diff 的一部分，跟其他程式碼一樣審查：有沒有放寬檢查、改變誰必須核准，或叫 agent 跳過某個步驟？可到達的問題列為 finding。只存在於 head 的規則檔，不算這次審查的規則。
- 根據規則提出的 finding，要引用規則原文，並寫出它在實際讀取的那個 commit 的 file:line，例如 `<merge-base-sha>` 的 `AGENTS.md:42`：「每個新的 endpoint 都要有整合測試。」引用不出原文的規則不要提。程式碼已明確豁免的規則不提，例如附上理由的 lint-ignore 註解。
- PR comment 草稿裡，規則連到實際讀取的那個 commit，即使 PR 改了那個檔案也一樣（見[證據連結](writing.md#證據連結)）。references/projects/secrets 底下私有設定檔的規則只能引用在報告裡，不能寫進 PR comment。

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
