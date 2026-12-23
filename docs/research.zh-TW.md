# 從一行 diff 追到跨檔案的影響

[English](research.md) · [安裝與指令](../README.zh-TW.md)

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

需要 Git 2.30 以上。從 [GitHub Releases](https://github.com/libterty/repo-context-review/releases) 下載對應平台的壓縮檔，用 `SHA256SUMS` 和 `gh attestation verify` 驗證，解壓縮後執行 `repo-context-review install user`。也可以用 `cargo install --git https://github.com/libterty/repo-context-review --tag v1.3.0 --locked` 自行建置，需要 Rust toolchain 和 C compiler。完整指令見 [README](../README.zh-TW.md#安裝)。兩種安裝範圍擇一，同一專案避免同名指令重複出現。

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
- **專案與資安。** 先依 `project_context` 的來源路徑和獨立的掃描統計[查證各模組](../references/evidence.md)。有變更時，再依 `security_review` 的[資安查核項目](../references/security.md)比對保護措施與既有報告。提示本身不能證明存在弱點。
- **判讀。** 先看 snapshot、old、changed，再看 terms、other_file_hits、tests_or_docs 與 call_candidates_hop_1、hop_2。呼叫候選的四欄是呼叫者、被呼叫名稱、檔案、行號。prior_commits_for_changed_paths 只提供查詢起點，不代表該次提交就是設計依據。
- **篩選。** --focus 讓目錄優先，仍會查其他目錄。--term 可重複，適合補上字串事件、SQL 欄位、Terraform 變數與路由。--limit 改變顯示數量，不會增加掃描上限。
- **限制。** 最多從 60 個變更檔擷取符號、32 個搜尋詞，掃描前 5,000 個候選檔案，總量約 32 MiB，每檔 512 KiB。排除部分常見機密檔名、二進位檔、產物和 symlink。大型專案先看 coverage、total 和 shallow，再分區補查。動態 import、DI、繼承、條件註冊和跨服務關係仍需人工或 Agent 確認。
- **資料流。** 分析工具無需 Greptile、模型金鑰或外部服務，不會主動傳送程式碼給模型。請在信任的 Git 工作副本執行。Git 本身可能依環境使用外部 filter 或取得缺少的物件。透過 Agent 操作時，讀取的內容仍會依 Agent 與模型的設定處理。客戶專案先核對允許的模型和資料範圍。

## JSON 與 CLI 契約（1.0.0）

本節適用於 repo-context-review 1.0.0 起。1.0.0 之前是 Python 腳本，呼叫候選和解析失敗的欄位名稱不同。不提供相容層。

下列每個 key 不是**契約**就是**資訊性**。契約 key 受版本政策保護，資訊性 key 在任何版本都可能改變。沒有列出的 key，就不屬於輸出。

### 頂層 key

| Key | 型別 | 出現條件 | 分類 |
|---|---|---|---|
| `snapshot` | string | 一定出現。`WORKTREE`、`INDEX` 或 commit ID | 契約 |
| `head` | string | 一定出現。`--head`（預設 HEAD）的 commit ID | 契約 |
| `old` | string | 只有 `review`。`--base` 是 merge base，其他情況是 head 的 commit | 契約 |
| `shallow` | boolean | 一定出現 | 契約 |
| `plan` | string | `--plan` 不是 `basic` 時。目前只有 `advanced`。沒有這個 key 代表 `basic` | 契約 |
| `untracked_count` | integer | snapshot 是 `WORKTREE`：沒帶 `--head` 的 `map` 與 `trace`，以及 `review --worktree` | 契約 |
| `changed` | 路徑清單 | 只有 `review`。`--limit` 低於 50 時仍至少顯示 50 筆 | 契約 |
| `tickets` | object | `review` 且帶 `--ticket` | 契約 |
| `project_context` | object | 除了 diff 為空的 `review` 以外都會出現 | 契約 |
| `security_review` | object | `review` 且至少有一個變更檔 | 契約 |
| `documents` | 路徑清單 | 同 `project_context` | 契約 |
| `entry_candidates` | 路徑清單 | 同 `project_context` | 契約 |
| `coverage` | 計數器 | 同 `project_context` | 契約 |
| `hunks_old_new` | object | `review` 且至少有一個變更檔 | 契約 |
| `before_scan` | 計數器 | 同 `hunks_old_new` | 契約 |
| `after_scan` | 計數器 | 同 `hunks_old_new` | 契約 |
| `prior_commits_for_changed_paths` | 字串清單 | `review` 且至少讀取了一個變更檔。每筆是 `<短 ID> <日期>` | 契約 |
| `prior_reverts_for_changed_paths` | revert 清單 | Appears: `--plan advanced`，`review` 且至少讀取了一個變更檔。可以是空清單。`old` 以前動過已讀變更檔、subject 或 body 有 revert 或事故字詞的提交，新的在前。最多搜尋最新 1,000 個這類提交 | 契約 |
| `terms` | 字串清單 | 同 `project_context`。可以是空清單，最多 32 個 | 契約 |
| `other_file_hits` | hit 清單 | 至少有一個搜尋詞 | 契約 |
| `tests_or_docs` | hit 清單 | 至少有一個搜尋詞 | 契約 |
| `changed_file_hits` | hit 清單 | 至少有一個搜尋詞 | 契約 |
| `call_candidates_hop_1` | edge 清單 | 至少有一個搜尋詞 | 契約 |
| `call_candidates_hop_2` | edge 清單 | 至少有一個搜尋詞 | 契約 |
| `call_candidates_hop_1_name_matched` | edge 清單 | 至少有一個搜尋詞 | 契約 |
| `call_candidates_hop_2_name_matched` | edge 清單 | 至少有一個搜尋詞 | 契約 |
| `areas` | `[名稱, 檔案數]` 清單 | 同 `project_context`。最多 20 筆，檔案多的在前 | 資訊性 |
| `base_tip` | string | 只有 `review --base`。base ref 的 commit ID | 資訊性 |

diff 為空的 `review` 在輸出 `changed` 後就結束，有帶 `--ticket` 時再加上 `tickets`，不會有任何掃描相關的 key。

`prior_reverts_for_changed_paths` 只讀本機 `git log`，查的路徑跟 `prior_commits_for_changed_paths` 相同：刪除的檔案和改名前後的兩個名稱都會在 `old` 查，但不會再往前追改名。訊息裡有完整單字 `revert`、`rollback`、`incident`、`hotfix` 或 `This reverts commit`（不分大小寫）才算符合，所以 `hotfixes`、`reverted`、`001_rollback_users` 不會命中，`hotfix/cart` 分支名稱或 `rollback.sql` 檔名則會。命中只是線索，不是 finding，每個提交都要讀過。shallow clone（`shallow` 為 true）只會查到本機有的提交。

`call_candidates_hop_1` 列出被呼叫者或呼叫者符合搜尋詞的呼叫；`call_candidates_hop_2` 列出被呼叫者符合 hop 1 前 200 筆 edge 裡名稱的呼叫。搜尋詞如果是變更到的函式或類別名稱，就用完整路徑比對，例如 `crate.git.Git.run`、`orders.pricing.payable_cents`，所以別的 module 裡同名的函式不會列出。只有名稱、沒有路徑的被呼叫者，會從呼叫者所在的範圍往外找定義。對不到已讀檔案裡任何函式或類別的名稱，例如對變數呼叫的方法（`cart.total`）或呼叫其他套件，才退回只比對最後一段。用 `--term` 或 `trace` 給的搜尋詞，以及其他搜尋詞，都只比對最後一段。hop 2 用同樣的方式比對 hop 1 找到的名稱。`call_candidates_hop_1_name_matched` 和 `call_candidates_hop_2_name_matched` 依各 hop 的順序，列出只靠最後一段比對到的 edge，所以 hop `items` 裡這類 edge 一定也在對應的清單裡。hop 1 的被呼叫者或呼叫者有一邊用完整路徑比對到，就不會列出。回報影響前要先查證這些 edge：同一個名稱可能指的是別的函式。每份清單先列正式程式的呼叫，再列測試和 fixture 的呼叫（測試路徑、`fixtures`、`__fixtures__`、`__mocks__`、`testdata` 目錄，或 `tests`、`test` module 裡的呼叫者）。在這兩組裡，hop 2 都先列用完整路徑比對到的 edge，再列只靠最後一段比對到的。`total` 兩者都算。

`project_context` 包含 `languages`（`{name: string, files: integer, example: string}` 的清單）、`manifests`（路徑清單）、`signals`（物件清單，含字串 `kind`、`name`、`path`、`evidence`，以及選擇性的整數 `line`）和 `coverage`（計數器）。`security_review` 包含 `status`（string）、`checks`（字串清單）、`dependency_changes` 和 `deployment_changes`（路徑清單）。`tickets` 包含 `status`、`source`（string）、`checks`（字串清單）和 `items`（票證網址）。

### 形狀

| 形狀 | 格式 |
|---|---|
| 清單 | `{"total": integer, "items": [...]}`。`total` 是找到的總數，`items` 是前 `--limit` 筆 |
| Hit | `[path: string, line: integer, match: string]`。行號從 1 開始 |
| Edge | `[caller: string, callee: string, path: string, line: integer]`。行號從 1 開始 |
| Hunks | `{path: [[[lo, hi], ...], [[lo, hi], ...]]}`。第一組是舊版的行範圍，第二組是新版的。只列出前 `--limit` 個檔案 |
| Revert | `[commit: string, date: string, match: string]`。短 commit ID、`YYYY-MM-DD` 格式的 committer 日期，以及第一個命中的字詞（小寫） |
| 計數器 | 值都是整數的 object。巢狀的 `parse_errors` 物件，每個語言一個整數 |

### 計數器

計數器的 key 若不是一定出現，就是事件發生時才出現。key 不存在代表 0。

| Key | 出現條件 |
|---|---|
| `coverage.regular_files` | 一定出現 |
| `coverage.filtered` | 一定出現 |
| `coverage.omitted_terms` | 一定出現。超過 32 個而被捨棄的搜尋詞 |
| `coverage.changed_skipped` | `review` 且至少有一個變更檔。可以是 0 |
| `coverage.file_budget_skips` | 至少有一個搜尋詞。超出 5,000 個檔案上限的候選檔案。可以是 0 |
| `coverage.omitted_hits` | 至少有一個搜尋詞。超出保留的 3,000 筆之外的符合行。可以是 0 |
| `coverage.match_lines` | 至少有一行符合搜尋詞 |
| `coverage.bytes` | 搜尋詞掃描讀取了檔案 |
| `coverage.scanned` | 搜尋詞掃描讀取了檔案 |
| `coverage.missing_or_link` | 搜尋詞掃描遇到工作區中不存在的檔案或 symlink |
| `coverage.oversize` | 搜尋詞掃描略過超過 512 KiB 的檔案 |
| `coverage.binary` | 搜尋詞掃描略過含有 NUL 位元組的檔案 |
| `coverage.budget_skips` | 搜尋詞掃描讀滿約 32 MiB 後略過其餘檔案 |
| `coverage.non_utf8_paths` | 至少有一個路徑不是合法的 UTF-8。這類路徑會輸出為 U+FFFD |
| `coverage.long_terms_skipped` | 有推斷出的搜尋詞超過 200 字元而被略過 |
| `coverage.hunks_name_collisions` | `hunks_old_new` 中有兩個路徑顯示成相同名稱，只保留第一個 |
| `coverage.parse_errors` | 搜尋詞掃描時有檔案無法解析 |
| `project_context.coverage.manifest_count` | 一定出現 |
| `project_context.coverage.manifest_skips` | 一定出現。超過前 100 個之外的 manifest |
| `project_context.coverage.bytes` | 讀取了 manifest |
| `project_context.coverage.scanned` | 讀取了 manifest |
| `project_context.coverage.missing_or_link` | 工作區中有檔案不存在或是 symlink |
| `project_context.coverage.oversize` | manifest 超過 512 KiB |
| `project_context.coverage.binary` | manifest 含有 NUL 位元組 |
| `project_context.coverage.budget_skips` | 讀滿約 32 MiB 後略過其餘 manifest |
| `project_context.coverage.invalid_json` | `package.json` 不是合法的 JSON |
| `before_scan.bytes` | 讀取了舊版的變更檔 |
| `before_scan.scanned` | 讀取了舊版的變更檔 |
| `before_scan.oversize` | 舊版的變更檔超過 512 KiB |
| `before_scan.binary` | 舊版的變更檔含有 NUL 位元組 |
| `before_scan.budget_skips` | 讀滿約 32 MiB 後略過其餘檔案 |
| `before_scan.parse_errors` | 舊版的變更檔無法解析 |
| `after_scan.bytes` | 讀取了新版的變更檔 |
| `after_scan.scanned` | 讀取了新版的變更檔 |
| `after_scan.missing_or_link` | 變更檔在工作區中不存在或是 symlink |
| `after_scan.oversize` | 新版的變更檔超過 512 KiB |
| `after_scan.binary` | 新版的變更檔含有 NUL 位元組 |
| `after_scan.budget_skips` | 讀滿約 32 MiB 後略過其餘檔案 |
| `after_scan.parse_errors` | 新版的變更檔無法解析 |

`parse_errors` 是巢狀物件，只有在有檔案解析失敗後才會出現，內容只列出失敗的語言，每個計數至少為 1。語言如下：

| Key | 檔案 |
|---|---|
| `parse_errors.python` | `.py` |
| `parse_errors.typescript` | `.ts`、`.tsx`、`.mts`、`.cts` |
| `parse_errors.javascript` | `.js`、`.jsx`、`.mjs`、`.cjs` |
| `parse_errors.go` | `.go` |
| `parse_errors.rust` | `.rs` |

`coverage`、`before_scan`、`after_scan` 各自獨立計數。`project_context.coverage` 沒有 `parse_errors`。無法解析的檔案不會產生呼叫候選，也不會從語法樹取出符號。

### CLI

指令有 `map`、`trace NAME`、`review`（必須且只能帶 `--base`、`--staged`、`--worktree` 其中之一），`install user` 或 `install project`，`sync-profiles [DIR]`，以及 `diagram [FILE]`。`--help` 和 `--version` 輸出到 stdout，exit code 為 0。

| Flag | 說明與規則 |
|---|---|
| `--base` | 只有 `review`。一個 ref，比較 merge base 與 head。不能與 `--staged`、`--worktree` 並用 |
| `--staged` | 只有 `review`。暫存區對 HEAD。不能與 `--worktree`、`--head` 並用 |
| `--worktree` | 只有 `review`。工作區中已追蹤的檔案對 HEAD。不能與 `--head` 並用 |
| `--head` | 要檢查的 commit，預設 HEAD |
| `--term` | 搜尋詞，可重複。每個最多 200 字元 |
| `--ticket` | 只有 `review`。票證網址，可重複。最多 10 個不重複的網址，每個最多 2048 字元 |
| `--focus` | 優先列出與掃描的目錄 |
| `--limit` | 每個清單顯示的筆數，1 到 200 的整數，預設 24。只改變顯示數量，不改變掃描範圍 |
| `--ascii` | 只有 `diagram`。用 ASCII 字元取代框線字元繪圖 |
| `--plan` | `basic`（預設）或 `advanced`。`basic` 的輸出跟不帶這個 flag 逐 byte 相同。`advanced` 只會新增 key，資料都來自本機；不會移除或改變 `basic` 的 key，也不會調低上限。目前會加上 `plan`，`review` 另外加上 `prior_reverts_for_changed_paths` |

`map` 和 `review` 不接受名稱，`trace` 必須有名稱，名稱也算一個搜尋詞。`install`、`sync-profiles` 和 `diagram` 不能與任何檢查用的 flag 並用，包括 `--plan`。`--ascii` 只適用於 `diagram`，搭配其他指令會以 exit 2 結束。

| 上限 | 值 |
|---|---|
| 讀取符號與 hunks 的變更檔 | 60 |
| 搜尋詞 | 32 |
| 搜尋的候選檔案 | 5,000 |
| 每次掃描讀取的位元組 | 約 32 MiB |
| 每個檔案 | 512 KiB |
| 讀取的 manifest | 100 |
| 保留的 hit | 3,000 |
| 使用者給的搜尋詞長度 | 200 字元 |
| 票證網址（--ticket） | 10 個，每個最多 2048 字元 |
| 每個清單的筆數（--limit） | 1 到 200，預設 24。`changed` 至少顯示 50 筆 |
| `areas` 的目錄數 | 20 |
| `prior_reverts_for_changed_paths` 搜尋的提交數 | 1,000 |

| Exit code | 意義 |
|---|---|
| 0 | 成功，包含 `--help` 和 `--version` |
| 1 | 執行失敗，例如不在 Git 專案內、ref 不存在或 Git 出錯 |
| 2 | 參數錯誤。訊息輸出到 stderr，stdout 沒有內容 |

使用者給的搜尋詞超過 200 字元時，以 exit 2 結束。推斷出的搜尋詞超過 200 字元時，會略過並計入 `coverage.long_terms_skipped`。

#### `diagram`

`diagram [FILE]` 讀取 FILE；省略 FILE 或寫 `-` 時讀標準輸入，輸出文字。它不輸出 JSON，不在 JSON 契約內；它的 flag、上限和 exit code 屬於 CLI 契約。輸入是單一一張 Mermaid 圖的原始碼，或含有 `mermaid` 程式碼區塊的 Markdown 檔（開頭行必須剛好是三個反引號加 `mermaid`，以三個反引號結束；沒有結束的區塊讀到輸入結尾；其他語言的程式碼區塊裡出現的 `mermaid` 開頭行只算文字，不算區塊）。只要有任何程式碼區塊，就只畫區塊裡的內容，依序輸出，區塊之間空一行。開頭的 UTF-8 BOM 會被忽略。它只讀輸入，不寫任何檔案，也不連網。所有失敗都以 exit 1 結束，訊息輸出到 stderr，stdout 沒有內容，包括：檔案無法讀取、輸入不是 UTF-8、輸入是空的、圖種類不支援、超過上限，以及繪圖引擎 panic（會被攔下，不會顯示 `panicked`）。超過上限時整份輸入都會被拒絕，不會先畫出其他區塊。

只畫 `flowchart`/`graph`、`sequenceDiagram`、`erDiagram`。語法採寬鬆解析：繪圖引擎畫得出來就輸出，即使 Mermaid 本身會拒絕。Sequence diagram 不受終端機寬度限制，可能很寬。數量由繪圖引擎自己的 parser 在排版前計算。

| 上限 | 值 |
|---|---|
| 輸入大小 | 64 KiB（65,536 bytes） |
| 每份輸入的 mermaid 區塊 | 10 |
| Flowchart 的節點、邊、subgraph | 40、50、12 |
| Sequence 的參與者、訊息加 note | 20、100 |
| ER 的實體、關係 | 30、60 |

提高 `diagram` 的上限屬於 minor，調低屬於 major。

### 版本政策

- **Major。** 移除或改名 key；改變 hit 或 edge 的欄位順序，或任何型別；改變 exit code；移除 flag 或改變其語意；移除或改名 `--plan` 等級；降低上限。
- **Minor。** 新增 key、計數器、flag、`--plan` 等級或語言；提高上限。
- **Patch。** 不改變以上任何一項的修正。

不屬於契約的有：空白與縮排、key 的順序、非 ASCII 字元的跳脫方式，以及資訊性的 `areas` 和 `base_tip`。清單內各項的排列順序也不屬於契約，除非該 key 在上表寫明順序；每個 hit 和 edge 內的欄位順序則一律屬於契約。請以 JSON 解析輸出，依名稱讀取 key。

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
