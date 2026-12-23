# 從一行 diff 追到跨檔案的影響

[English](review-workflow.md) · [安裝與指令](../../README.zh-TW.md)

2026-12-21　｜　Greptile 公開設計與本機實作筆記

**先找誰依賴舊行為，再判斷這次改動會不會讓它出錯。** 既有專案可以先用 Git、語法分析和現有文件找證據，無須先建向量資料庫。這份實作會按需找出與問題相關的程式片段，沒有常駐索引或自動學習機制。

## Greptile 公開了哪些做法

| 公開機制 | 解決的問題 | 本機怎麼做 |
|---|---|---|
| [程式關係圖](https://www.greptile.com/docs/how-greptile-works/graph-based-codebase-context) | 哪些函式、型別、變數或模組依賴這段程式？ | 以 diff 的新舊行號找變更符號。Python、TypeScript/JavaScript、Go、Rust 用 tree-sitter 找呼叫候選，其他語言搭配搜尋、型別與專案既有的語言服務查證。 |
| [專案知識庫](https://www.greptile.com/docs/how-greptile-works/knowledge-bases) | 模組負責什麼？過去哪次 rollback 或事故跟這段流程有關？ | 找 README、ADR、規格、runbook 和測試。以對應版本的程式驗證文件，從相關提交往回查。 |
| [團隊回饋](https://www.greptile.com/docs/how-greptile-works/memory-and-learning) | 團隊哪些 Review 意見曾經採納、反駁或修正？ | 只依明文規則或可讀取的討論判斷。沒有可靠紀錄就留白，不把單次留言當成永久規範。 |
| [Agent 查證](https://www.greptile.com/blog/how-to-build-a-code-review-agent) | 最初看到的可疑邏輯，是否真的會執行？ | 主動找會推翻疑點的條件，例如轉換層、fallback、feature flag。預設只讀原始碼，另外授權才執行測試。 |

[greptileai/skills](https://github.com/greptileai/skills) 的公開流程會呼叫 CLI 或處理 PR 討論。從這些檔案無法確認私有索引的資料結構、檢索排名或使用的 parser。本機實作用 tree-sitter 找呼叫候選，不代表 Greptile 也採用相同實作。

## 安裝到現成專案

需要 Git 2.30 以上。從 [GitHub Releases](https://github.com/libterty/repo-context-review/releases) 下載對應平台的壓縮檔，用 `SHA256SUMS` 和 `gh attestation verify` 驗證，解壓縮後執行 `repo-context-review install user`。也可以用 `cargo install --git https://github.com/libterty/repo-context-review --tag v1.3.0 --locked` 自行建置，需要 Rust toolchain 和 C compiler。完整指令見 [README](../../README.zh-TW.md#安裝)。兩種安裝範圍擇一，同一專案避免同名指令重複出現。

```bash
# 個人使用，所有專案共用。可在任意目錄執行。
repo-context-review install user

# 或在目標 Git 專案裡執行，只裝到該專案。
repo-context-review install project
```

安裝會在指定範圍的 [.agents/skills](https://developers.openai.com/codex/skills) 和 [.claude/skills](https://code.claude.com/docs/en/skills) 各建立 repo-context-review 資料夾，內含 SKILL.md 和參考文件。`install user` 還會把 binary 複製到各資料夾的 `bin/`；`install project` 只寫文件，Agent 會用 PATH 上的 `repo-context-review`。遇到已存在的同名目錄會停止。專案模式會在專案內新增檔案，不會自動提交。移除時只移除自己安裝的兩個 repo-context-review 目錄。若要更新，先備份並移開舊目錄。

### 在對話中使用

以下是 Codex 寫法，Claude Code 改用 /repo-context-review。把範例的 origin/main 換成真正要合併的分支。

```text
$repo-context-review map 先從 API 入口追一條寫入 DB 的流程，列出模組、資料單位和證據。不要寫檔。

$repo-context-review trace order.created 找出 producer、consumer、schema 和重試機制。指出哪些關係尚未證實。

$repo-context-review review --base origin/main 比對本分支。優先檢查改到的 API、資料庫欄位和事件是否有未同步修改的使用端。

$repo-context-review review --staged 只審暫存區，幫我找最能重現問題的輸入。

$repo-context-review review --worktree 檢查已追蹤的本機變更。另列未追蹤檔的數量。
```

### 只用終端機收集線索

不安裝 Skill 也能執行 binary。請先進入要分析的專案。輸出的 JSON 為線索，判讀行為仍需自己或 Agent 讀原始碼。

```bash
repo-context-review map
repo-context-review trace "order.created" --head HEAD
repo-context-review review --base origin/main --head HEAD
repo-context-review review --staged
repo-context-review review --worktree --focus services/orders --term order_id --limit 60
```

- **範圍。** 分支模式從共同祖先比到指定 head。暫存模式從 HEAD 比到 index。工作區模式包含已追蹤的暫存和未暫存修改。map 與 trace 預設看本機已追蹤檔，可用 --head 固定版本。未追蹤檔不納入分析。工具不會替你更新遠端分支。
- **專案與資安。** 先依 `project_context` 的來源路徑和獨立的掃描統計[查證各模組](../../references/evidence.md)。有變更時，再依 `security_review` 的[資安查核項目](../../references/security.md)比對保護措施與既有報告。提示本身不能證明存在弱點。
- **判讀。** 先看 snapshot、old、changed，再看 terms、other_file_hits、tests_or_docs 與 call_candidates_hop_1、hop_2。呼叫候選的四欄是呼叫者、被呼叫名稱、檔案、行號。prior_commits_for_changed_paths 只提供查詢起點，不代表該次提交就是設計依據。
- **篩選。** --focus 讓目錄優先，仍會查其他目錄。--term 可重複，適合補上字串事件、SQL 欄位、Terraform 變數與路由。--limit 改變顯示數量，不會增加掃描上限。
- **限制。** 最多從 60 個變更檔擷取符號、32 個搜尋詞，掃描前 5,000 個候選檔案，總量約 32 MiB，每檔 512 KiB。排除部分常見機密檔名、二進位檔、產物和 symlink。大型專案先看 coverage、total 和 shallow，再分區補查。動態 import、DI、繼承、條件註冊和跨服務關係仍需人工或 Agent 確認。
- **資料流。** 分析工具無需 Greptile、模型金鑰或外部服務，不會主動傳送程式碼給模型。請在信任的 Git 工作副本執行。Git 本身可能依環境使用外部 filter 或取得缺少的物件。透過 Agent 操作時，讀取的內容仍會依 Agent 與模型的設定處理。客戶專案先核對允許的模型和資料範圍。

## 實測一行改動如何影響金流

下列為合成的 Git 測試專案。刻意放入同名函式、別名匯入、未提交的 API 修改，以及無關的暫存檔，檢查 Agent 能否排除干擾。

```diff
 def payable_cents(items):
-    return sum(items)
+    return round(sum(items) / 100, 2)
```

1. **先看資料定義。** docs/adr/004-payment.md 第 1 行記載，輸入與金流都用整數分。
2. **確認路徑。** orders/api.py 第 4 行把明細交給 checkout。orders/checkout.py 第 1 行把 payable_cents 匯入為 due，第 4–5 行直接把結果當成 amount_cents 送到金流。analytics/report.py 的同名函式是另一個定義，應排除。
3. **用輸入證明差異。** [125, 75] 原本傳入整數 200，現在傳入浮點數 2.0。若金流只接受整數，可能拒收。若直接當分計價，金額只剩原本的 1%。沒有金流執行紀錄就不能斷言已少收款。
4. **找測試盲點。** 原本只測空清單，Python 的 0.0 == 0 仍成立。建議在 checkout 邊界用假的 gateway 驗證 amount_cents 的值為 200，且型別是 int。

這次以唯讀方式查證，沒有執行金流程式。另以自動化測試驗證範圍隔離、兩層呼叫、刪除與改名、跨語言事件搜尋、異常處理、安裝行為、多技術專案辨識和資安審查提示。這些檢查不等同真實專案的缺陷召回率。

## 真實設定範例如何避免過度推論

[akupara 的 .env.example](https://github.com/greptileai/akupara/blob/main/deploy/docker-compose/.env.example) 包含 HEADLESS_REVIEW_ENABLED。[Compose](https://github.com/greptileai/akupara/blob/main/deploy/docker-compose/docker-compose.yaml) 顯示 greptile-api 載入 .env。[官方 CLI 文件](https://www.greptile.com/docs/self-hosting/cli-reviews) 也要求在 API 服務啟用此設定。三者可以支持「CLI Review 與 API 的設定有關」。只修改範例檔，無法證明現有主機的 .env 或執行中的容器已改變。完整查證還需要部署版本與實際生效的設定，不需要印出整份 .env。
