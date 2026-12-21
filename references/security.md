# Defensive review of the change

Apply this on every non-empty review, including reviews without the CLI. Start from the documented protection the changed component must preserve. The CLI's `security_review` is a checklist. It does not run scanners, query advisory databases or prove a vulnerability. File hints can miss custom formats. Check the actual diff and project policy before deciding which controls apply.

| Control | Evidence to compare before and after | Safe verification to recommend |
|---|---|---|
| Identity and access | Authentication requirement, role or object policy, tenant scope and default permissions | An existing policy test allows the intended role and denies an unrelated role |
| Input and output | Documented schema, validation, parameter binding and encoding appropriate to the output | Unit tests cover valid and invalid data and the expected serialized form |
| Data handling | Field allowlists, logs, errors, retention, secret references and transport settings | Synthetic data stays redacted in responses and logs |
| Dependencies | Manifest, resolved lockfile or SBOM and existing advisory or approved scanner report | Confirm the affected release was replaced in the actual build |
| Build and deployment | Job identity, token scope, third-party action or artifact provenance, environment gates and network defaults | Existing policy checks confirm only required permissions and approvals |

## Triage existing reports

- For dependency changes, compare both revisions, including lockfile-only changes. Match ecosystem, package identity, resolved version and the advisory's affected range. Distinguish direct and transitive dependencies, build-time and runtime use. Carry forward an identifier, fixed version or severity only if the cited source supplies it. A version range in a manifest alone cannot confirm a deployed version.
- For existing SAST, dependency, secret or infrastructure alerts, verify the report revision and affected artifact. Separate new or worsened issues from pre-existing alerts, stale reports and missing evidence. Cite the approved report or public advisory. Do not paste confidential project details into external searches.
- Never print secret values, private keys, credentials, personal data, raw findings containing them, or complete environment files. Provide the path, line and category only. For confirmed credential exposure recommend owner-led revocation or rotation through the established incident process. Do not verify credentials, probe live systems, run untrusted code or change permissions.

## Report

List only supported regressions as findings. Include the affected control, scope, changed and consuming locations, prior and current behavior, evidence, impact, suggested mitigation and a safe regression test. Separate the source's severity from your assessment of change impact. Label unresolved questions with the missing evidence. State what you checked and which reports were unavailable. Never claim a clean scan from missing evidence.

# 變更的資安審查

每次審查非空變更都要執行，沒有 CLI 時也適用。先確認該模組原本必須維持哪些保護措施。`security_review` 只列查核項目，沒有執行掃描或查詢弱點資料庫。自訂檔名可能沒被辨識，仍需對照實際 diff 和專案規範。

| 查核項目 | 比較修改前後的證據 | 建議的安全驗證方式 |
|---|---|---|
| 身分與授權 | 登入要求、角色與物件權限、租戶範圍、預設權限 | 既有權限測試涵蓋允許與拒絕的角色 |
| 輸入與輸出 | 資料格式、輸入驗證、參數綁定、輸出編碼 | 單元測試涵蓋有效與無效資料、預期的輸出格式 |
| 資料保護 | 允許輸出的欄位、日誌、錯誤訊息、保存期限、密鑰引用與傳輸設定 | 用合成資料驗證回應與日誌有遮罩 |
| 套件弱點 | 依賴清單、鎖版檔或軟體物料清單（SBOM）、既有弱點公告或核准的掃描報告 | 核對實際建置產物已改用修正版本 |
| 建置與部署 | 工作身分、權杖範圍、第三方元件來源、部署核准與網路預設值 | 用既有政策檢查確認權限與核准範圍 |

## 判讀既有報告

- 即使只有鎖版檔變動，也要比對前後版本。依公告核對套件生態、名稱、實際解析版本與受影響範圍。區分直接與間接依賴、建置與執行階段。弱點編號、修正版本和嚴重度都要有來源。只看到允許的版本範圍，還不能確認部署版本。
- 針對現有的靜態分析、套件、機密資訊或基礎設施告警，先核對掃描版本與產物。區分本次新增或惡化的問題、既有告警、過期報告及待確認項目。附上可引用的報告或公告。不要將專案私有資訊送往外部搜尋服務。
- 密鑰、憑證、個資或含有敏感值的報告只列位置、行號和類別。若已有憑證外洩證據，建議負責人依事件流程撤銷或輪替。不要驗證憑證、探測線上環境、執行不受信任的程式或修改權限。

## 回報

只有具體證據支持且由本次引入或惡化的問題才列為發現。附上保護措施、影響範圍、變更與使用端位置、前後行為、依據、影響、修法及安全的回歸測試。公告嚴重度和本次變更的影響分開寫。待確認項目要寫清楚缺哪份證據。列明已查範圍和未取得的報告，沒有資料時不可宣稱掃描通過。

## Sources / 參考依據

- [OWASP ASVS](https://asvs.owasp.org/) — web application controls / Web 應用程式控制措施
- [GitHub Dependabot alerts](https://docs.github.com/en/code-security/concepts/supply-chain-security/dependabot-alerts) — dependency advisories / 套件弱點告警

These are references for the checklist, not an ASVS certification or a live integration. 這份清單參考上述資料，沒有執行合規認證或串接即時告警。
