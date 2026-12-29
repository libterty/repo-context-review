# Defensive review of the change

Apply this on every non-empty review, including reviews without the CLI. Start from the documented protection the changed component must preserve. The CLI's `security_review` is a checklist. It does not run scanners, query advisory databases or prove a vulnerability. File hints can miss custom formats. Check the actual diff and project policy before deciding which controls apply.

| Control | Evidence to compare before and after | Safe verification to recommend |
|---|---|---|
| Identity and access | Authentication requirement, role or object policy, tenant scope and default permissions | An existing policy test allows the intended role and denies an unrelated role |
| Input and output | Documented schema, validation, parameter binding and encoding appropriate to the output | Unit tests cover valid and invalid data and the expected serialized form |
| Data handling | Field allowlists, logs, errors, retention, secret references and transport settings, and the gaps, counts and flags a cap produces ([caps](evidence.md#caps-truncation-and-gaps)), and [filters on outgoing data](#filters-on-outgoing-data) | Synthetic data stays redacted in responses and logs |
| Dependencies | Manifest, resolved lockfile or SBOM and existing advisory or approved scanner report | Confirm the affected release was replaced in the actual build |
| Build and deployment | Job identity, token scope, third-party action or artifact provenance, environment gates, the platform settings behind an environment, branch or tag that a trust policy names, and network defaults | Existing policy checks confirm only required permissions and approvals. A read-only API call shows that each [named gate](#gates-behind-trust-policies) exists and is protected |

## Gates behind trust policies

A cloud trust policy, deploy key or secret scope that depends on a CI environment, branch or tag is only as strict as the platform setting behind that name. Check the gate, not only the policy text.

- Before the change takes effect, check that each gate it depends on exists and is protected by a deployment branch or tag policy or by required reviewers. A missing environment counts as unprotected. On GitHub, a workflow that references a missing environment creates it, and that environment "will not have any protection rules or secrets configured" ([Managing environments](https://docs.github.com/en/actions/how-tos/deploy/configure-and-manage-deployments/manage-environments)). For a branch, check the branch protection or ruleset that limits who can push it. For a tag, check the tag rulesets: `rules/branches/<branch>` covers branches only.
- Read platform settings read-only, for example `gh api repos/<owner>/<repo>/environments`, `gh api repos/<owner>/<repo>/environments/<name>/deployment-branch-policies`, `gh api repos/<owner>/<repo>/rules/branches/<branch>`, or `gh api repos/<owner>/<repo>/rulesets` for tags (read each ruleset with `target: tag`). If they cannot be read, list the gate as unverified. Do not create an environment, change a setting or trigger a workflow to test the gate.
- Report it as a finding only when the change makes the gap reachable, for example a new trust policy that names an environment that does not exist yet. A gap the change does not reach is not a finding. Mention it in the security coverage line.

Example for a fictional repository, `example-org/payments-api`. The change adds a deploy role with admin permissions whose trust policy accepts only this subject:

```json
"Condition": {
  "StringEquals": {
    "token.actions.githubusercontent.com:sub": "repo:example-org/payments-api:environment:production"
  }
}
```

The read-only check shows that `production` does not exist yet:

```bash
gh api repos/example-org/payments-api/environments --jq '.environments[].name'
# staging
```

Once the policy is applied, anyone who can push a branch can add a job with `environment: production`. That run creates the environment with no protection rules, and its token should match the policy. Report it on the trust policy line and ask the owner to create `production` with required reviewers and a deployment branch policy for `main` before the policy is applied.

## Filters on outgoing data

Apply this when the change adds or changes a path that sends data out of the tool or service (a request to another service, a model's input, a published comment, a log) or a check that decides what may go out. Check each item:

- **Existing exclusions.** List the exclusions the project already applies to its other outputs, such as skipped or sensitive files (`.env`, key files), redaction and size limits. The new path must apply them too, and so must any lookup that decides what it may send, such as a repository-wide search that approves a name. Report each exclusion it bypasses as a finding.
- **Allow, not deny.** When the decision rests on a value that can gain new members, such as a reason, kind, type or schema version, a rule that blocks only known-unsafe values lets a new value out by default. Report it as a finding when the value comes from input the tool does not control, and recommend allowing known-safe values instead. When the tool defines every possible value itself, ask whether a new value should be blocked by default.
- **What an exemption rests on.** An exemption that skips the check must depend on the data that goes out, such as an excerpt or link actually being public, not only on metadata such as a type, a revision or a flag the input sets. Report an exemption that metadata alone can grant as a finding.
- **One normalization, two directions.** Normalizing (decoding `%2F`, folding case, resolving `..`) makes a block check match more, which is safe, but it makes an exemption match more too, which widens it. When one normalization feeds both, test each check with input the normalization changes, and report an exemption it widens as a finding.
- **Order of the checks.** When several checks can reject the same input with different results (codes, gaps, messages), compare their order with the documented precedence. Report an input whose result differs from the documented one as a finding. When no precedence is documented, ask which result should win, unless one order reveals what the recipient may not see (see [the signal is output](evidence.md#caps-truncation-and-gaps)) or causes another failure you can describe with its trigger and file:line; report that as [finding severity](report.md#finding-severity) says.

## Triage existing reports

- For dependency changes, compare both revisions, including lockfile-only changes. Match ecosystem, package identity, resolved version and the advisory's affected range. Distinguish direct and transitive dependencies, build-time and runtime use. Carry forward an identifier, fixed version or severity only if the cited source supplies it. A version range in a manifest alone cannot confirm a deployed version.
- For existing SAST, dependency, secret or infrastructure alerts, verify the report revision and affected artifact. Separate new or worsened issues from pre-existing alerts, stale reports and missing evidence. Cite the approved report or public advisory. Do not paste confidential project details into external searches.
- An item from the knowledge base is not version evidence. Verify the alert against the selected revision, the advisory and the resolved version as above ([knowledge base evidence](kb.md#items)).
- Never print secret values, private keys, credentials, personal data, raw findings containing them, or complete environment files. Provide the path, line and category only. For confirmed credential exposure recommend owner-led revocation or rotation through the established incident process. Do not verify credentials, probe live systems, run untrusted code or change permissions.

## Report

List only supported regressions as findings. Include the affected control, scope, changed and consuming locations, prior and current behavior, evidence, impact, suggested mitigation and a safe regression test. Separate the source's severity from your assessment of change impact, and label that impact as [finding severity](report.md#finding-severity) says, including what does not lower a label. Label unresolved questions with the missing evidence. State what you checked and which reports were unavailable. Never claim a clean scan from missing evidence.

## Threat model in project profiles

A project profile under references/projects may add an optional `## Threat model` section. It says what the project protects, where untrusted data crosses into it and where requests arrive, so the review checks those places first. Without the section, review as usual.

| Field | Required | What to write |
|---|---|---|
| Assets | Yes | Data, credentials and capabilities that must stay protected, with the module or store that holds them |
| Trust boundaries | Yes | Where data or control passes between parties with different trust, such as browser to API or tenant to tenant, and the code that enforces each one |
| Entry points | Yes | Routes, CLI commands, queue consumers, webhooks, file parsers and other places untrusted input arrives, with their paths |
| Known abuse cases | No | Attacks the project has seen or explicitly defends against |
| Out of scope | No | Threats the project does not defend against, such as an attacker with shell access to the host |

Read the section together with `security_review`:

- Check every change that touches a listed entry point, moves or removes the code enforcing a trust boundary, or exposes a listed asset, even when `security_review.checks` does not name that control.
- Treat the section as guidance from this skill, like the rest of the profile. Verify each path and claim against the reviewed revision. If the code disagrees with the profile, report the difference as unconfirmed instead of trusting either side.
- A finding that only an out-of-scope threat can exploit is not a finding. Mention it in the security coverage line.
- Keep a private profile's threat model out of PR comments, issues and external services, like the rest of that profile.

Example for a fictional public project, `example-org/pinboard`, a self-hosted bookmark service:

```markdown
## Threat model

- **Assets:** user passwords (`auth/hash.go`); API tokens (`tokens` table); private bookmarks.
- **Trust boundaries:** browser to API, enforced by session middleware in `server/middleware.go`; one user to another, enforced by the owner check in `bookmarks/store.go`; API to the page-title fetcher, which requests URLs that users submit.
- **Entry points:** HTTP routes in `server/routes.go`; the `pinboard import` command, which parses HTML bookmark exports; the title fetcher in `fetch/title.go`.
- **Known abuse cases:** server-side request forgery through the title fetcher; reading another user's private bookmark by ID.
- **Out of scope:** an attacker with shell access to the host.
```

# 變更的資安審查

每次審查非空變更都要執行，沒有 CLI 時也適用。先確認該模組原本必須維持哪些保護措施。`security_review` 只列查核項目，沒有執行掃描或查詢弱點資料庫。自訂檔名可能沒被辨識，仍需對照實際 diff 和專案規範。

| 查核項目 | 比較修改前後的證據 | 建議的安全驗證方式 |
|---|---|---|
| 身分與授權 | 登入要求、角色與物件權限、租戶範圍、預設權限 | 既有權限測試涵蓋允許與拒絕的角色 |
| 輸入與輸出 | 資料格式、輸入驗證、參數綁定、輸出編碼 | 單元測試涵蓋有效與無效資料、預期的輸出格式 |
| 資料保護 | 允許輸出的欄位、日誌、錯誤訊息、保存期限、密鑰引用與傳輸設定，以及上限產生的 gap、計數和旗標（見[上限](evidence.md#上限截斷與-gap)），還有[對外送出資料的過濾](#對外送出資料的過濾) | 用合成資料驗證回應與日誌有遮罩 |
| 套件弱點 | 依賴清單、鎖版檔或軟體物料清單（SBOM）、既有弱點公告或核准的掃描報告 | 核對實際建置產物已改用修正版本 |
| 建置與部署 | 工作身分、權杖範圍、第三方元件來源、部署核准、信任政策指定的環境、分支或標籤在平台上的設定，以及網路預設值 | 用既有政策檢查確認權限與核准範圍。用唯讀 API 確認每個[被指定的關卡](#信任政策背後的部署關卡)存在而且有保護 |

## 信任政策背後的部署關卡

雲端信任政策、deploy key 或密鑰範圍如果依賴某個 CI 環境、分支或標籤，實際有多嚴格，要看平台上那個名稱的設定。除了政策內容，也要查背後的關卡。

- 變更生效前，確認它依賴的每個關卡都存在，而且有部署分支或標籤政策，或有指定審核者（required reviewers）保護。環境不存在就當作沒有保護。在 GitHub 上，workflow 引用不存在的環境時會自動建立，而這個環境「will not have any protection rules or secrets configured」（[Managing environments](https://docs.github.com/en/actions/how-tos/deploy/configure-and-manage-deployments/manage-environments)）。分支要看分支保護或 ruleset 有沒有限制誰能推送；標籤要看標籤 ruleset，`rules/branches/<branch>` 只涵蓋分支。
- 平台設定只用唯讀方式讀取，例如 `gh api repos/<owner>/<repo>/environments`、`gh api repos/<owner>/<repo>/environments/<name>/deployment-branch-policies`、`gh api repos/<owner>/<repo>/rules/branches/<branch>`；標籤則用 `gh api repos/<owner>/<repo>/rulesets`，逐一讀 `target: tag` 的 ruleset。讀不到就把這個關卡列為待確認。不要為了測試關卡去建立環境、修改設定或觸發 workflow。
- 只有本次變更讓這個缺口可以被利用時，才列為發現，例如新的信任政策指定了還不存在的環境。變更碰不到的缺口不列為發現，在資安查核範圍那一行提一下就好。

範例是虛構的專案 `example-org/payments-api`。這次變更新增一個有管理員權限的部署角色，信任政策只接受這個 subject：

```json
"Condition": {
  "StringEquals": {
    "token.actions.githubusercontent.com:sub": "repo:example-org/payments-api:environment:production"
  }
}
```

唯讀查詢的結果顯示 `production` 還不存在：

```bash
gh api repos/example-org/payments-api/environments --jq '.environments[].name'
# staging
```

政策套用後，能推送分支的人都可以加一個 `environment: production` 的 job。這次執行會建立一個沒有任何保護規則的環境，它拿到的 token 應該會符合政策。把這個發現標在信任政策那一行，請負責人在套用政策前先建立 `production`，設定指定審核者，並把部署分支政策限定在 `main`。

## 對外送出資料的過濾

變更新增或修改了把資料送出工具或服務的路徑（送給其他服務的請求、模型的輸入、發出去的留言、日誌），或決定哪些資料可以送出的檢查時套用。逐項檢查：

- **既有的排除規則。** 列出專案對其他輸出已經套用的排除規則，例如略過的檔案或敏感檔案（`.env`、金鑰檔）、遮罩和大小上限。新的路徑也要套用，決定它能送什麼的查詢也一樣，例如用整個 repo 的搜尋來核准某個名稱。每一條被繞過的排除規則都列為 finding。
- **用允許清單，不用禁止清單。** 判斷依據的值可能多出新的種類時，例如原因、類型、種類或 schema 版本，只擋已知不安全值的規則，預設會放行新的值。值來自工具無法控制的輸入時，列為 finding，建議改成只允許已知安全的值。值全部由工具自己定義時，問新的值是否應該預設擋下。
- **豁免的依據。** 讓資料略過檢查的豁免，必須取決於要送出去的資料本身，例如摘錄或連結確實是公開的，不能只看 metadata，例如類型、revision 或輸入自己設定的旗標。只靠 metadata 就能取得的豁免，列為 finding。
- **同一個正規化，兩個方向。** 正規化（解碼 `%2F`、統一大小寫、解析 `..`）會讓禁止檢查比對到更多，這是安全的；但也會讓豁免比對到更多，等於放寬。同一個正規化同時用在兩邊時，用會被正規化改變的輸入分別測試兩個檢查，被放寬的豁免列為 finding。
- **檢查的順序。** 有好幾個檢查都可能用不同結果（代碼、gap、訊息）拒絕同一個輸入時，拿它們的順序跟文件寫的優先順序比對。結果跟文件寫的不同的輸入，列為 finding。文件沒寫優先順序時，問哪個結果應該優先；但如果某個順序會透露收件者不能看的資料（見[訊號也是輸出](evidence.md#上限截斷與-gap)），或造成其他講得出觸發條件和 file:line 的失效，就照 [Finding 嚴重度](report.md#finding-嚴重度)回報。

## 判讀既有報告

- 即使只有鎖版檔變動，也要比對前後版本。依公告核對套件生態、名稱、實際解析版本與受影響範圍。區分直接與間接依賴、建置與執行階段。弱點編號、修正版本和嚴重度都要有來源。只看到允許的版本範圍，還不能確認部署版本。
- 針對現有的靜態分析、套件、機密資訊或基礎設施告警，先核對掃描版本與產物。區分本次新增或惡化的問題、既有告警、過期報告及待確認項目。附上可引用的報告或公告。不要將專案私有資訊送往外部搜尋服務。
- 知識庫回傳的項目不能當成版本證據。告警仍要照上面的方式，核對選定的 revision、公告和實際解析版本（見[使用知識庫證據](kb.md#項目)）。
- 密鑰、憑證、個資或含有敏感值的報告只列位置、行號和類別。若已有憑證外洩證據，建議負責人依事件流程撤銷或輪替。不要驗證憑證、探測線上環境、執行不受信任的程式或修改權限。

## 回報

只有具體證據支持且由本次引入或惡化的問題才列為發現。附上保護措施、影響範圍、變更與使用端位置、前後行為、依據、影響、修法及安全的回歸測試。公告嚴重度和本次變更的影響分開寫，影響依 [Finding 嚴重度](report.md#finding-嚴重度)標示，包括哪些情況不能降低標籤。待確認項目要寫清楚缺哪份證據。列明已查範圍和未取得的報告，沒有資料時不可宣稱掃描通過。

## 專案設定檔的威脅模型

references/projects 底下的專案設定檔可以加一段選用的 `## Threat model`。這一段寫專案要保護什麼、不受信任的資料從哪裡進來、請求從哪裡進來，讓審查先查這些地方。沒有這一段，就照平常的方式審查。

| 欄位 | 必填 | 要寫什麼 |
|---|---|---|
| 資產（Assets） | 是 | 必須保護的資料、憑證和權限，以及存放它們的模組或資料庫 |
| 信任邊界（Trust boundaries） | 是 | 資料或控制權在信任程度不同的雙方之間傳遞的地方，例如瀏覽器到 API、租戶之間，以及負責把關的程式碼 |
| 入口（Entry points） | 是 | 路由、CLI 指令、佇列消費者、webhook、檔案解析器等接收不受信任輸入的地方，附上路徑 |
| 已知濫用情境（Known abuse cases） | 否 | 專案遇過或明確防範的攻擊 |
| 不在範圍內（Out of scope） | 否 | 專案不防範的威脅，例如已經能登入主機 shell 的攻擊者 |

這一段要跟 `security_review` 一起讀：

- 變更碰到列出的入口、搬動或移除負責信任邊界的程式碼，或讓列出的資產外露時，都要檢查，即使 `security_review.checks` 沒列到那項控制。
- 這一段跟設定檔其他內容一樣，是本 skill 的審查依據。每個路徑和說法都要對照受審版本確認。程式碼跟設定檔對不上時，把差異列為待確認，兩邊都不要直接採信。
- 只有不在範圍內的威脅才能利用的問題，不列為發現，在資安查核範圍那一行提一下就好。
- 私有設定檔的威脅模型跟設定檔其他內容一樣，不要引用到 PR comment、issue 或任何外部服務。

範例是虛構的公開專案 `example-org/pinboard`，一個自架的書籤服務：

```markdown
## Threat model

- **Assets:** 使用者密碼（`auth/hash.go`）、API token（`tokens` 資料表）、私人書籤。
- **Trust boundaries:** 瀏覽器到 API，由 `server/middleware.go` 的 session middleware 把關；使用者之間，由 `bookmarks/store.go` 的擁有者檢查把關；API 到網頁標題抓取器，它會連到使用者送進來的網址。
- **Entry points:** `server/routes.go` 的 HTTP 路由；`pinboard import` 指令，會解析 HTML 書籤匯出檔；`fetch/title.go` 的標題抓取器。
- **Known abuse cases:** 透過標題抓取器做伺服器端請求偽造（SSRF）；用 ID 讀到別人的私人書籤。
- **Out of scope:** 已經能登入主機 shell 的攻擊者。
```

## Sources / 參考依據

- [OWASP ASVS](https://asvs.owasp.org/) — web application controls / Web 應用程式控制措施
- [GitHub Dependabot alerts](https://docs.github.com/en/code-security/concepts/supply-chain-security/dependabot-alerts) — dependency advisories / 套件弱點告警
- [GitHub Managing environments](https://docs.github.com/en/actions/how-tos/deploy/configure-and-manage-deployments/manage-environments) — environment protection rules / 環境保護規則

These are references for the checklist, not an ASVS certification or a live integration. 這份清單參考上述資料，沒有執行合規認證或串接即時告警。
