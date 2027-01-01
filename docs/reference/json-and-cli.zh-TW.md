# JSON 與 CLI 契約（1.0.0）

[English](json-and-cli.md)

本文件適用於 repo-context-review 1.0.0 起。1.0.0 之前是 Python 腳本，呼叫候選和解析失敗的欄位名稱不同。不提供相容層。

下列每個 key 不是**契約**就是**資訊性**。契約 key 受版本政策保護，資訊性 key 在任何版本都可能改變。沒有列出的 key，就不屬於輸出。

## 頂層 key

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
| `profile_rules` | object | `review` 且至少有一個變更檔。1.4.0 起。涵蓋這次變更的設定檔規則，見下方說明 | 契約 |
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

### 設定檔規則

`profile_rules` 針對每份適用於受審 repo 的專案設定檔，列出涵蓋這次變更的規則 ID，規則格式見[設定檔規則](../../references/evidence.md#設定檔規則)。`map` 和 `trace` 沒有這個 key，因為規則是套用在變更上的。

| 欄位 | 型別 | 意思 |
|---|---|---|
| source | string | 設定檔從哪裡來。`installed`：binary 所在的 skill 資料夾（`<skill>/bin/repo-context-review` 讀 `<skill>/references/projects/public/*/profile.md` 和 `<skill>/references/projects/secrets/*/profile.md`）。`embedded`：binary 不是從安裝目錄執行時（例如 `cargo run`），改用建置時內嵌的公開設定檔。`given`：`--profile` 指定的檔案 |
| repositories | 字串清單 | checkout 的 remote（`git config` 裡的 `remote.*.url` 和 `remote.*.pushurl`），照下面的規則正規化、排序、去除重複 |
| profiles | object 清單 | `repository:` 行列出其中一個 remote 的設定檔（以標準網址比對，見下方），依路徑排序；符合幾份就列幾份，沒有符合的就是空清單。帶 `--profile` 時只會有那一份，不論是否符合 |
| unread | integer | 略過的設定檔數：symlink、超過 512 KiB、不是 UTF-8、讀不到，或依路徑排在前 100 份之後。不會印出它們的路徑 |

`profiles` 的每一項：

| 欄位 | 型別 | 意思 |
|---|---|---|
| profile | string | 相對於 skill 資料夾的路徑，例如 `references/projects/public/floci/profile.md`，或 `--profile` 給的路徑 |
| repository | string 或 null | 跟 remote 相符的那個宣告 repo，寫成小寫的標準網址，例如 `https://github.com/floci-io/floci`。只有帶 `--profile` 且沒有 remote 相符時才是 null |
| rules | integer | 設定檔裡不重複的規則 ID 數 |
| applicable | 字串清單 | 至少涵蓋一個變更路徑的 `active` 規則 ID，依設定檔順序。沒有合法 `paths` 的規則涵蓋每次變更。改名的檔案，舊路徑和新路徑都算。`applicable_by_path` 和 `applicable_by_default` 合起來就是這份清單 |
| applicable_by_path | 字串清單 | 自 1.7.0 起。`applicable` 裡合法 `paths` 對到變更路徑的規則，依設定檔順序 |
| applicable_by_default | 字串清單 | 自 1.7.0 起。`applicable` 裡沒有合法 `paths`、只是預設涵蓋這次變更的規則，依設定檔順序 |
| not_active | `{id, status}` 清單 | 因為狀態而不套用的規則：`pending`、`retired`，或 `status` 寫錯、重複時的 `invalid` |
| invalid_fields | `{id, key, reason}` 清單 | 被忽略的標籤。`id` 是規則 ID；標頭的 `repository:` 標籤值不是標準網址時，`id` 是空字串，`key` 是 `repository`，`reason` 是 `invalid_value`；1.7.0 起，標頭的 `researched:` 標籤值不是完整 SHA 加日期時也一樣，`key` 是 `researched`。`key` 是欄位名稱；key 不認得或標籤不是 `key: value` 時是 null。`reason` 是 `invalid_value`、`repeated`、`unknown_key` 或 `malformed` |
| sections | `{heading, mentions_changed}` 清單 | 自 1.7.0 起。設定檔的說明段落，依檔案順序列出，讓 agent 知道該讀哪幾段。段落是 fenced code block 以外、第 2 到第 6 層的 ATX 標題（`##` 到 `######`），依 CommonMark 的定義：開頭最多三個空白，接著一串 `#`，再接空白、tab 或行尾；範圍到下一個任何層級的標題（包括 `#`）或檔案結尾。帶 `repository:` 標籤的 `# 標題` 那行不算段落。規則主題也是 `##` 標題，所以也會列出；雙語設定檔後半的標題也會列出。`heading` 是去掉開頭 `#`，以及結尾前面接空白或 tab、可有可無的一串 `#` 之後的標題文字。段落裡（含標題）有任何一行出現變更的路徑、變更檔案的檔名或 `--term` 的值時，`mentions_changed` 是 true；比對分大小寫，字詞邊界和詞彙搜尋相同（`mod.rs` 不會比對到 `my_mod.rs`；非 UTF-8 的路徑不比對）。只比對前 32 個不重複的 `--term` 值，以及這次審查會讀的變更檔案的 UTF-8 路徑及其檔名：和 `hunks_old_new` 一樣，是沒被略過的前 60 個變更檔案，`--focus` 底下的排在前面。被略過的變更檔案（lockfile、`.env`、secrets 等）不佔這 60 個名額，但仍會比對路徑和檔名，依路徑順序最多再 60 個；不會讀它們的內容。超過這些數量的路徑或詞彙，即使段落有提到也不會讓它變成 true。設定檔沒有這種標題時是空清單 |

輸出只有規則 ID、段落標題、欄位名稱和原因代碼，不會有規則內容、段落內文或設定檔裡的值，所以私有設定檔除了標題以外的內容不會出現在輸出裡。沒有符合的設定檔不會列出名稱。只讀 `remote.<name>.url` 和 `remote.<name>.pushurl` 這兩種 key。remote 網址先去掉 query、fragment、使用者名稱、密碼和 port，再去掉結尾的 `/` 和 `.git`。剩下的路徑若還有 `?`、`#`、`@` 或 `:`，就不列入。剩下的部分轉成兩種形式，都是小寫。`repositories` 列的是 repo 路徑：`https://github.com/Owner/Repo.git`、`ssh://git@github.com/owner/repo` 和 `git@github.com:owner/repo.git` 都變成 `owner/repo`；Azure DevOps 的 remote 變成 `org/project/repo`，`git@ssh.dev.azure.com:v3/org/project/repo` 去掉 `v3` 這一層，`https://org@dev.azure.com/org/project/_git/repo` 去掉 `_git` 這一層。比對用的是標準 HTTPS 網址：上面的 GitHub 形式都是 `https://github.com/owner/repo`，Azure DevOps 形式都是 `https://dev.azure.com/org/project/_git/repo`，其他 host 是 `https://<host>/<path>`。只有這兩個 host 才認得 `v3` 和 `_git` 這兩層，其他 host 會當成路徑的一部分，所以 `https://git.example/org/_git/repo` 是 `org/_git/repo` 和 `https://git.example/org/_git/repo`。設定檔的某個 `repository:` 值等於其中一個網址（不分大小寫）就算符合；host 和路徑都要相同，所以兩個 host 上路徑相同不算符合。`ssh.github.com`（GitHub 走 443 port 的 SSH）當成 `github.com`，`.git` 結尾不分大小寫都會去掉。其他 host（包括 `git@github-work:owner/repo` 這種 SSH config alias）照原樣比對：只有在 `repository:` 值宣告了 `https://github-work/owner/repo` 的設定檔才會比對到。`repository:` 值本身必須是標準 HTTPS 網址，寫法見[設定檔規則](../../references/evidence.md#設定檔規則)；其他寫法（例如只寫路徑 `owner/repo`）不會比對到，設定檔有列出時會出現在 `invalid_fields`。沒帶 `--profile` 時，因為沒比對到而略過、又帶著這種值的設定檔，會在 stderr 印一行計數：`repo-context-review: N profiles skipped: repository header is not a canonical HTTPS URL; see references/evidence.md#profile-rules`（一份時是 `1 profile`）。只印份數，不印路徑或值；執行結果仍是 exit 0，JSON 不變。本機路徑和 `file://` remote 不列入。同一份設定檔裡出現兩次的規則 ID（例如雙語設定檔）只算一次，欄位以第一次出現的為準。fenced code block 裡的行不讀。

## 形狀

| 形狀 | 格式 |
|---|---|
| 清單 | `{"total": integer, "items": [...]}`。`total` 是找到的總數，`items` 是前 `--limit` 筆 |
| Hit | `[path: string, line: integer, match: string]`。行號從 1 開始 |
| Edge | `[caller: string, callee: string, path: string, line: integer]`。行號從 1 開始 |
| Hunks | `{path: [[[lo, hi], ...], [[lo, hi], ...]]}`。第一組是舊版的行範圍，第二組是新版的。只列出前 `--limit` 個檔案 |
| Revert | `[commit: string, date: string, match: string]`。短 commit ID、`YYYY-MM-DD` 格式的 committer 日期，以及第一個命中的字詞（小寫） |
| 計數器 | 值都是整數的 object。巢狀的 `parse_errors` 物件，每個語言一個整數 |

## 計數器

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

## CLI

指令有 `map`、`trace NAME`、`review`（必須且只能帶 `--base`、`--staged`、`--worktree` 其中之一），`install user` 或 `install project`，`sync-profiles [DIR]`、`list-profiles [DIR]`、`diagram [FILE]`，`check-draft [FILE]`、`check-findings FILE`，以及 `kb-check [FILE]`。`--help` 和 `--version` 輸出到 stdout，exit code 為 0。

| Flag | 說明與規則 |
|---|---|
| `--base` | `review` 和 `check-draft`。`review` 帶一個 ref，比較 merge base 與 head，不能與 `--staged`、`--worktree` 並用。`check-draft` 1.7.0 起可以帶，值是另一個也要找名稱的 commit 的完整 SHA |
| `--staged` | 只有 `review`。暫存區對 HEAD。不能與 `--worktree`、`--head` 並用 |
| `--worktree` | 只有 `review`。工作區中已追蹤的檔案對 HEAD。不能與 `--head` 並用 |
| `--head` | 要檢查的 commit，預設 HEAD。`check-draft` 一定要帶，值是審查的 commit 的完整 SHA |
| `--term` | 搜尋詞，可重複。每個最多 200 字元 |
| `--ticket` | 只有 `review`。票證網址，可重複。最多 10 個不重複的網址，每個最多 2048 字元 |
| `--focus` | 優先列出與掃描的目錄 |
| `--limit` | 每個清單顯示的筆數，1 到 200 的整數，預設 24。只改變顯示數量，不改變掃描範圍 |
| `--ascii` | 只有 `diagram`。用 ASCII 字元取代框線字元繪圖 |
| `--kind` | 只有 `check-draft`，而且一定要帶。1.6.0 起。`summary` 或 `review`，指 FILE 是哪一份本文 |
| `--kb` | 只有 `check-draft` 和 `check-findings`。自 1.9.0 起。一個檔案：[`repo-context-review-kb`](#repo-context-review-kb) 標準輸出存成的檔案。草稿重複或指向知識庫傳回的項目時不會通過，見 [`check-draft`](#check-draft)。搭配 `check-findings` 時，每份存下的輸出各帶一個 `--kb`；自由文字欄位藏起或重複其中的文字就不會通過，證據引用也必須指向其中的項目，見 [`check-findings`](#check-findings)。`check-draft` 只收一個。寫 `-` 時從標準輸入讀，只限 `check-draft`，而且草稿要是檔案；`check-findings --kb -` 以 exit 2 結束。搭配其他指令會以 exit 2 結束 |
| `--profile` | 只有 `review`。1.4.0 起。一個設定檔路徑，從目前目錄算起。`profile_rules` 只讀這個檔案，不再依 remote 找設定檔。必須是一般檔案（不能是 symlink）、最多 512 KiB、UTF-8，否則以 exit 1 結束。只有在 review 有變更檔時才會讀 |
| `--kb-request` | 只有 `map`、`trace`、`review`。自 1.9.0 起。印出知識庫請求，取代報告，見 [`--kb-request`](#--kb-request)。搭配其他指令會以 exit 2 結束 |
| `--status` | 只有 `kb-check`。自 1.9.0 起。100 到 599 的整數：回覆的 HTTP 狀態碼。這個和 `--transport-error` 要給一個 |
| `--transport-error` | 只有 `kb-check`。自 1.9.0 起。1 到 255 的整數：傳輸層沒拿到回覆時的結束碼。這時不會讀回覆內容 |
| `--request` | 只有 `kb-check`。自 1.9.0 起。回覆對應的請求本文檔（最多 64 KiB）。這個和 `--revision` 要給一個，不能兩個都給 |
| `--revision` | 只有 `kb-check`。自 1.9.0 起。請求用的 revision，小寫的完整 SHA |
| `--use` | 只有 `kb-check`。自 1.9.0 起。`internal`（預設）或 `outward`：這份回覆屬於哪一個請求 |
| `--plan` | `basic`（預設）或 `advanced`。`basic` 的輸出跟不帶這個 flag 逐 byte 相同。`advanced` 只會新增 key，資料都來自本機；不會移除或改變 `basic` 的 key，也不會調低上限。目前會加上 `plan`，`review` 另外加上 `prior_reverts_for_changed_paths` |

`map` 和 `review` 不接受名稱，`trace` 必須有名稱，名稱也算一個搜尋詞。`install`、`sync-profiles`、`list-profiles` 和 `diagram` 不能與任何檢查用的 flag 並用，包括 `--plan`。`--ascii` 只適用於 `diagram`，搭配其他指令會以 exit 2 結束。`--kb-request` 也算檢查用的 flag，只適用於 `map`、`trace` 和 `review`。`--profile` 只適用於 `review`，搭配 `map` 或 `trace` 會以 exit 2 結束。`check-draft` 只接受 `--kind`、`--head`、`--base`、`--kb` 和一個檔案，帶其他 flag 會以 exit 2 結束；`--kind` 搭配其他指令會以 exit 2 結束，`--kb` 搭配 `check-draft` 和 `check-findings` 以外的指令也一樣。`kb-check` 只接受 `--status`、`--transport-error`、`--request`、`--revision`、`--use` 和一個檔案；這五個 flag 搭配其他指令會以 exit 2 結束。`check-findings` 只接受 `--kb` 和一個檔案，而且檔案一定要給（不會讀標準輸入）；帶其他 flag 會以 exit 2 結束。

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
| `profile_rules` 讀取的設定檔 | 100 份，每份最多 512 KiB |
| `sections[].mentions_changed` 比對的變更路徑 | 會讀的 60 個加上被略過的 60 個（含檔名），再加上 32 個搜尋詞 |

| Exit code | 意義 |
|---|---|
| 0 | 成功，包含 `--help` 和 `--version` |
| 1 | 執行失敗，例如不在 Git 專案內、ref 不存在或 Git 出錯 |
| 2 | 參數錯誤。訊息輸出到 stderr，stdout 沒有內容 |

使用者給的搜尋詞超過 200 字元時，以 exit 2 結束。推斷出的搜尋詞超過 200 字元時，會略過並計入 `coverage.long_terms_skipped`。

### `--kb-request`

自 1.9.0 起。`map`、`trace`、`review` 可以帶 `--kb-request`。它不印報告，改印一份 JSON：傳輸腳本要送給知識庫服務的請求。binary 只讀本機的設定檔和 Git，不會連線，也不會讀 token 檔；連線的程式碼在腳本（[`repo-context-review-kb`](#repo-context-review-kb)）裡，不在 binary 裡。沒有設定檔時印出 `{"enabled": false}`；不帶這個 flag 的每個指令，輸出跟以前完全一樣。

**設定檔。** 位置固定，只有兩個：使用者的 `${XDG_CONFIG_HOME:-~/.config}/repo-context-review/kb.json`（`XDG_CONFIG_HOME` 是相對路徑或空字串時忽略），以及管理者的 `/etc/repo-context-review/kb.json`。只有 `HOME` 是指向既有資料夾的絕對路徑時，才會找使用者的檔案；`HOME` 沒設、是空的或是相對路徑時，就沒有使用者設定檔（不會去查密碼資料庫），用戶端維持關閉：管理者的檔案只能關閉用戶端或限制 endpoint，不能開啟用戶端。除了 root，受信任的使用者是那個資料夾的擁有者：binary 無法拿它跟目前的使用者 ID 比對，所以透過腳本執行時，`HOME` 一定是目前使用者擁有的資料夾，或是空的。直接執行 binary 時會依 `XDG_CONFIG_HOME` 和 `HOME` 找；透過 [`repo-context-review-kb`](#repo-context-review-kb) 執行時，使用者的檔案一律是密碼資料庫裡家目錄下的 `~/.config/repo-context-review/kb.json`，不理會 `XDG_CONFIG_HOME`。endpoint 和憑證不會從環境變數取得，也不會從受審 repo 的任何檔案取得。遇到下列任一情況，設定檔會被拒絕，用戶端維持關閉，`reason` 為 `config_rejected`：

- 是 symlink，或不是一般檔案；
- 擁有者不是 root 也不是家目錄的擁有者，或群組、其他人可以寫入它或它所在的目錄；
- 解析後的路徑在受審 repo 內、在 skill 的專案安裝目錄內（`.claude/skills/repo-context-review`、`.agents/skills/repo-context-review`），或在任何 Git work tree 內（環境變數可能指向另一個 checkout；環境裡的 `GIT_CEILING_DIRECTORIES` 也藏不住它）；
- endpoint 不是 `https`（`localhost`、`127.0.0.0/8`、`::1` 可以用純 `http`），或帶有帳號密碼、query、fragment；
- `token_file` 不是只有擁有者能存取的一般檔案的絕對路徑，或位在任何 Git repo 內；
- 有不認得的 key，或值超出範圍。

管理者的檔案可以寫 `{"disabled": true}` 關閉用戶端（`reason` 為 `admin_disabled`），也可以寫 `{"allowed_endpoints": [...]}`，列出允許的 endpoint 字串（完全相符），不在清單內就維持關閉（`reason` 為 `endpoint_not_allowed`）。使用者的檔案蓋不過這兩項。管理者的檔案若沒通過同樣的信任檢查，用戶端也會關閉。不支援 Windows：那裡的設定檔一律被拒絕。

**關閉方式。** 刪掉使用者的 `${XDG_CONFIG_HOME:-~/.config}/repo-context-review/kb.json`，用戶端就回到關閉，輸出 `{"enabled": false}`。管理者要替所有人關閉，在 `/etc/repo-context-review/kb.json` 寫 `{"disabled": true}`，或連同使用者的檔案一起刪掉。binary 不留任何狀態；token 檔要自己刪。

使用者的檔案只有這些 key：

- `endpoint`：服務的基底網址，不含 `/v1` 這類路徑：傳輸腳本會拿掉結尾的一個 `/`，再接上 `/v1/query`
- `token_file`：存放 token 的檔案的絕對路徑。只檢查它的權限和位置
- `repos`：物件，鍵是 remote 網址，以 Git 套用 `insteadOf` 改寫後的結果為準（`git remote get-url` 的輸出），值是 `{org, provider_instance, repository, paths}`。`paths` 必填：不能是空的絕對路徑清單，列出你信任、可以用這個對應的每個 checkout 的最上層資料夾。少了它，整個檔案都會被拒絕
- `recipients_model`：收到結果的模型 `{provider, region}`，也是唯一送出的收件者
- `audiences`：`{internal, outward}`。`internal` 是 Agent 自己查詢時的對象，通常是 `self`；選填的 `outward` 是為了寫進 PR 的文字而查詢時的對象
- `deadline_ms`：選填，1 到 60000，預設 5000
- `max_excerpt_chars`：選填，1 到 32000。不填就用服務的預設值

**用戶端開啟時的輸出。** `enabled`（true）、`endpoint`、`token_file`（路徑）、`deadline_ms`、`requests` 和 `gaps`。`requests` 的每一項是 `{use, body}`：`use` 是 `internal`，`review` 在設定檔有 outward 時另有 `outward`；`body` 是 `query-request/v1` 文件。用戶端關閉時輸出 `{"enabled": false}`；設定檔存在但沒有採用時，另外加上 `reason` 和 `detail`。

**請求裡有什麼。** 全部來自設定檔和 Git，不來自 Agent 寫的字：repo（這份 checkout 的 remote 在 `repos` 對應的項目）、revision、對象、收件者和上限。`objects` 是變更檔的路徑，以及在那個 revision 上確實存在的名稱，最多 50 個。名稱只有在審查會讀的檔案（不是 `.env*` 或金鑰，不是二進位檔，也不超過 512 KiB）在那個 revision 上有它、而且是完整的一個字時才會送出：`charge` 不會在 `discharge_ledger` 裡找到。不會送出：還不在預設分支上的 head SHA、只有 head 才有的名稱，以及審查會略過的路徑。`map`、`trace`、`review --staged` 和 `review --worktree` 的 head 已經在預設分支上時，merge base 就是它自己，所以它的 SHA 會當成下面說的 revision 送出。`review --base` 送出的則是它從 base 和 head 算出的 merge base：`review --base <sha>~1 --head <sha>` 送出的是 `<sha>~1`，即使 `<sha>` 已經在預設分支上。

- `map`：`objects`：每個 `--term`，只有審查不會略過的檔案在該 revision 上有它才送，type 為 `symbol`；沒有 `--term` 就沒有。請求帶一段固定的文字，問模組與負責人
- `trace`：`objects`：名稱和每個 `--term`，只有 `git grep` 在該 revision 上、審查會讀的檔案裡找到完整一個字的才送，type 為 `symbol`
- `review --base`：`objects`：在 merge base 上存在的變更檔（`file`）；變更行在 merge base 上所屬的宣告，以及在那裡找得到的 `--term`（`symbol`）
- `review --staged`、`--worktree`：`objects`：同上，比對對象是該 revision

**revision。** `map`、`trace`、`review --staged` 和 `review --worktree` 都一樣：被檢查的 revision（head，即 `--head`，否則 `HEAD`）和對應 remote 預設分支的 merge base。預設分支是 `refs/remotes/<name>/<default>` 在上次 fetch 或 push 時的 commit，`<default>` 是符號 ref `refs/remotes/<name>/HEAD` 指向的分支。head 本來就在該分支裡時，它自己就是 merge base，送出的 revision 就是它的 SHA。其他一律不送，連別的 remote-tracking 分支已經有的 head 也不送：本機 ref 證明不了伺服器有什麼，所以只認預設分支。`review --base` 用它本來就會算的 merge base，而且這個 commit 必須在預設分支裡。找不到 `refs/remotes/<name>/HEAD` 時，執行 `git remote set-head <name> --auto`（clone 會設好，`git remote add` 不會）。這段流程的 Git 一律關閉 replace objects，也不繼承呼叫端的 Git 環境變數（`GIT_DIR`、`GIT_CONFIG_COUNT` 搭配 `GIT_CONFIG_KEY_<n>`、`GIT_CONFIG_PARAMETERS` 等所有 `GIT_*` 都會拿掉，那裡的 `insteadOf` 無法讓這個 checkout 看起來像另一個 repo），所以 `refs/replace/` 改不了歷史；`.git/info/grafts` 可以偽造祖先關係，所以只要這個檔案存在，就視為未同步。

**受信任的 checkout。** 已對應的 remote 只有在 checkout 的最上層資料夾（`git rev-parse --show-toplevel` 印出的，所以在 checkout 裡面的資料夾執行，等同在最上層資料夾執行）列在 `repos` 裡每一筆對應的 `paths` 裡時，才會選定它的 repo；這裡的每一筆，是指任何 remote 的 fetch 或 push 網址對應到的每一筆。兩邊都先解析 symlink 再比對；不存在的路徑不信任任何 checkout。linked worktree（`git worktree add`）有自己的最上層資料夾，要另外列進去。從目前資料夾找到的 Git 目錄，也必須是最上層資料夾讀的那一個（在最上層資料夾跑 `git rev-parse --absolute-git-dir`，解析後比對）：`core.worktree` 指到受信任資料夾的 repo 會被拒絕；`.git` 檔案指進受信任 repo 的資料夾，最上層資料夾還是它自己，不在 `paths` 裡。最上層資料夾和 Git 目錄只從目前資料夾找一次，用同一個 `git rev-parse --show-toplevel --absolute-git-dir`，之後每個 Git 指令都在解析後的最上層資料夾執行。在其他地方不會產生請求，gap 是 `kb_checkout_not_trusted`：光靠 remote 網址選不到 repo，因為從不可信來源複製來的 checkout，可以在自己的 `.git/config` 裡把網址設成任何值。

只有對應的那個 remote 算：它的 fetch 網址在 `repos` 裡，而且它的每個 push 網址都是同一個 repo。只有 `pushurl` 在 `repos` 的 remote 不算已對應。比對的網址是 Git 實際會用的那個（`git remote get-url`），已套用 `insteadOf` 和 `pushInsteadOf`。出現下列任一情況，就視為未同步：

- 任何 remote（包含對應的那個）的 fetch refspec，其目的地可能寫入預設分支的 ref，或 `refs/remotes/<name>/HEAD`（寫入這個符號 ref 會連動改掉預設分支）：每個目的地都拿來和這兩個 ref 比對，`*` 代表任意文字，英文字母不分大小寫（在不分大小寫的檔案系統上，`Origin` 和 `origin` 是同一個 ref），讀不懂的目的地一律當成會寫入。對應的 remote 只有兩種 refspec 放行：`refs/heads/*` 對應到 `refs/remotes/<name>/*`，以及 `refs/heads/<default>` 對應到 `refs/remotes/<name>/<default>`；
- `.git/info/grafts` 存在；
- `git remote` 列出的某個 remote，在 Git 設定裡沒有 `remote.<name>.url`（例如只有 `fetch` 或 `pushurl`），或 `.git/remotes`、`.git/branches` 裡有任何檔案；這兩種舊式定義可以從任何地方 fetch，而 `git remote` 不會列出它們；
- 沒有 `refs/remotes/<name>/HEAD`，或它指向的 ref 不存在。

預設分支的 ref 仍可能過期，也可能被惡意的本機設定強制改寫，或被 `git remote set-head <name> <branch>`（一般的指令）改成指向另一個分支，讓那個分支變成預設分支；Git 在這些設定之外做的 push 或 fetch（例如 `git push <url>`）也看不到；binary 無法向服務確認。含控制字元（換行、tab、NUL）的 `--term` 會被略過。否則 `requests` 是空的，`gaps` 說明原因。每個 gap 是 `{code, message}`：

- `kb_not_synced`：這個 revision 沒有可信的預設分支 ref 可比對，或不在其中。先 fetch、執行 `git remote set-head <name> --auto`，或 push 到預設分支，再問一次
- `kb_repo_not_mapped`：checkout 的 remote 沒有一個在 `repos` 裡
- `kb_repo_ambiguous`：設定檔列出的 remote 指向不同的 repo
- `kb_checkout_not_trusted`：checkout 的最上層資料夾不在它的 remote 對應的 `paths` 裡
- `kb_nothing_to_query`：那個 revision 上沒有任何檔案或名稱可查
- `kb_objects_truncated`：超過 50 個 object，或變更檔超過 50 個；請求只帶前 50 個，檔案排在前面，所以排在後面的宣告和名稱會被省略；給了超過 51 個不重複的 `--term` 時也會出現，因為只搜尋前 51 個

### `kb-check`

自 1.9.0 起。`kb-check (--status N | --transport-error CODE) (--request FILE | --revision SHA) [--use internal|outward] [FILE]` 從 FILE 讀知識庫的回覆；省略 FILE 或寫 `-` 時讀標準輸入。它印出一份 JSON：Agent 可以用的內容，以及每一項不能用的東西各有一個缺口。傳輸腳本用 `--status` 帶 HTTP 狀態碼；呼叫沒有拿到回覆時，改用 `--transport-error` 帶 `curl` 的結束碼（1 到 255，這時不會讀回覆內容）。它只讀回覆和請求檔，不讀設定檔、不讀 token、不連網，也不寫任何檔案，所以跑完不會留下讓下一次執行採信的東西。

不管回覆壞成什麼樣，它都以 exit 0 結束，Agent 一定能拿本機報告繼續做，結果會說明發生什麼事。只有參數錯誤才會 exit 2：`--status` 和 `--transport-error` 都沒給或兩個都給；`--request` 和 `--revision` 都沒給或兩個都給；`--revision` 不是小寫的完整 SHA；`--request` 的檔案讀不到、超過 64 KiB、不是 JSON 物件，或沒有 `revision`（完整 SHA）；`as_of` 不是真實存在的時間，或格式不是 `YYYY-MM-DDTHH:MM:SSZ`；`max_excerpt_chars` 不是正整數。它不接受其他 flag。

**請求。** `--request FILE` 是 `--kb-request` 印出的請求本文（`requests` 某一項的 `body`）。回覆要跟它的 `revision`、`repo`、`as_of`、`max_excerpt_chars` 相符（最多 32000，這是服務的上限；請求沒有寫、或沒有請求檔時，用服務的預設值 4000）。請求有 `repo`（`org`、`provider_instance`、`repository`，與 `--kb-request` 印出的相同）時，`evidence.scope` 指向其他 org、provider instance 或 repository 的項目會被丟掉，作為回覆混入其他 repo 資料時的第二道防線；`repo` 有寫但欄位不全會以 2 結束，請求檔沒有 `repo` 則略過這項檢查。`--revision SHA` 代表只有 revision 的請求，沒有 repo 可比對，所以不會因此丟掉任何項目。`--use` 指出這份回覆屬於哪一個請求。

**輸出。** 一份文件，有這些 key：

- `status`：`ok`（可用，沒有缺口）、`partial`（可用，但至少有一個缺口）或 `failed`（回覆裡沒有任何東西可用）
- `gaps`：`{code, message}` 的清單。message 是這個工具自己寫的；回覆裡的文字不會出現在缺口裡，缺口也沒有數量
- `items`：通過檢查的項目，順序跟回覆相同；`status` 是 `failed` 時為空
- `revision`：回覆的 revision，只有回覆有帶、而且跟要求的 revision 相同時才有
- `snapshot`：回覆的 `{generation}`，只有回覆指名了 snapshot 時才有

每個項目有 `use`、`evidence_id`、`object`（`type`、`native_id`、`revision`，有的話還有 `fragment`）、`locator`、`sensitivity`、`recorded_at`、`reason`，有的話還有 `excerpt` 和 `excerpt_withheld`。證據的其他欄位一律不留：沒有 scope、tenant、binding、ACL 資料。只有帶了 `--use outward`、該項目有 excerpt、`sensitivity` 是 `public`、而且 `reason` 是直接命中（`requested_object`、`text_match` 或 `recent`）時，`use` 才是 `outward`；只有這樣的項目可以引用在要放進 pull request 的文字裡，因為每位讀者都看得到。其他項目都是 `internal`，`confidential` 和 `internal` 的也一樣。`reason` 是其他值的項目一律是 `internal`：`relation` 是連結指向的那筆證據，而連結本身可能來自不是 public 的證據；之後服務版本新增的 reason 和 `other` 也一樣。`sensitivity` 是 `public`、`internal`、`confidential` 或 `restricted`；其他值一律當成 `restricted`，`restricted` 的項目保留 locator、去掉 excerpt。`reason` 和 `excerpt_withheld` 是小寫的名稱（`text_match`、`relation`、`recipient`），其他文字都變成 `other`。`excerpt` 是不透明的字串：不會被當成指令，也不會被改動，唯一的例外是超過額度時整段丟掉。額度是 `max_excerpt_chars`（最多 32000；請求沒有寫時是 4000）個字元，所有 excerpt 合計，依項目順序計算；第一個放不下的 excerpt 和它後面的全部整段丟掉，不會截斷。

**什麼會失敗，缺口是什麼。** 下面每一種失敗都剛好一個缺口、沒有項目、exit 0。

- `kb_unavailable`：傳輸錯誤（連線被拒、逾時或其他），或 HTTP 408、500、502、503、504，或回覆是 200 但缺口含 `deadline_exceeded`（服務超過時限；同一份回覆的其他內容都不採用）
- `kb_access_denied`：HTTP 401、403、404，或 `error/v1` 內容的 `code` 是 `unsupported_audience`。repository 不存在和被拒絕在設計上看起來一樣，不能從中推論是哪一種
- `kb_version_mismatch`：HTTP 400 且內容是 `error/v1`（有 `schema`，以及帶 `code` 和 `message` 的 `error`）、`code` 是 `unsupported_schema_version`，或 200 的 `schema` 不是 `query-response/v1`
- `kb_quota_exhausted`：HTTP 429。工具不重試，同一次執行裡 Agent 也不該重試
- `kb_bad_response`：其他狀態碼、HTTP 400 但內容不是上述 `error/v1`，或回覆讀不了、超過 4 MiB、不是 JSON 物件、沒有 `schema`、缺少或寫錯 `snapshot`、`complete`、`gaps`、`items`，或 `revision` 不是完整 SHA
- `kb_revision_mismatch`：回覆是另一個 revision 的，不是要求的那個

**200 裡什麼會被丟掉。** 回覆的缺口 `policy_changed`、`snapshot_unavailable`、`snapshot_fenced` 表示回覆不可信，不論排在清單的哪個位置：它們會變成 `kb_policy_changed`、`kb_snapshot_unavailable`、`kb_snapshot_fenced`，`status` 為 `failed`，所有項目都丟掉。除此之外，每個項目單獨檢查，符合下列任一項就整個丟掉：

- 不是物件，或沒有 evidence；
- 它的 object 是 commit、file 或 symbol，但 revision 不是要求的那個；
- evidence 的 `schema` 不是 `evidence/v1`，或缺少、寫錯 `evidence/v1` 規定要有的來源、權限、保存欄位（`scope`、`binding`、`source`、`content_digest`、`retrieved_at`、`valid_from`、`acl_version`、`acl_checked_at`、`policy_epoch`、`retention`，以及非程式碼物件必備的 `event_time`）；這些欄位只檢查、不保留；
- 請求有 `as_of` 時，`recorded_at` 或 `valid_from` 晚於它，或 `valid_to` 等於或早於它（有效區間是左閉右開，`valid_to` 當下就已失效）；
- `valid_to` 早於 `valid_from`（有沒有 `as_of` 都一樣）；
- `evidence_id`、時間戳記（要是真實存在的 UTC 時間：月 1 到 12、該年該月有的日、時 0 到 23、分和秒 0 到 59）、locator（`http` 或 `https` 網址，最多 2048 字元，有主機名稱，沒有帳密，沒有空白或控制字元）、object 的 type、native ID（最多 1024 字元）、revision 或 sensitivity 缺少、是空的、不是契約允許的格式，或含有控制字元；
- `excerpt` 不是字串。

只讀前 200 個項目。只要有東西被丟掉，結果就有一個 `kb_items_dropped` 缺口，不附數量也不附原因，因為兩者都可能透露比項目本身更多的資訊；有 excerpt 因額度被丟掉時，另有 `kb_excerpt_over_limit`。回覆自己的缺口，工具認得的會加上 `kb_` 前綴帶出來（`kb_partial_history`、`kb_excerpt_withheld`、`kb_relations_unavailable`、`kb_relations_truncated`、`kb_item_unavailable`、`kb_permission_unverified`）。後兩個不會丟掉項目：服務只會回傳通過第二次權限檢查的項目，所以 `kb_permission_unverified` 是指儲存庫裡其他資料無法驗證、已被服務略過，`kb_item_unavailable` 是指服務略過了一個讀不到的項目。其他缺口名稱（之後的服務版本可能新增）合併成一個 `kb_gap_unrecognized`，內容不會重複出來；`complete: false` 卻沒有任何缺口時，是 `kb_incomplete`。`status` 為 `partial` 時，項目仍然可以用，缺口就寫在旁邊。

不認得的欄位、帶有 `generation` 以外內容的 `snapshot`，以及 `relation` 這類 reason，都會接受並忽略。

| 上限 | 值 |
|---|---|
| 讀取的回覆大小 | 4 MiB，超過算 `kb_bad_response` |
| 請求檔 | 64 KiB |
| 讀取的項目 | 200 |
| 保留的缺口名稱 | 64（每個名稱都會檢查是不是那三個會丟掉所有項目的缺口） |
| excerpt 字元數 | 請求的 `max_excerpt_chars`，最多 32,000，所有項目合計；請求沒有寫時是 4,000 |

### `repo-context-review-kb`

自 1.9.0 起。`repo-context-review-kb` 是傳輸腳本，`install user` 在 macOS 和 Linux 上會把它放進各 skill 的 `bin/`（不支援 Windows，也不支援沒有 `/bin/bash` 的系統，例如 NixOS）。只有它會連線到知識庫，binary 本身維持離線。參數跟你給 `repo-context-review` 的 `map`、`trace NAME` 或 `review` 一樣：

```bash
repo-context-review-kb review --base main
```

請用路徑直接執行，不要寫成 `bash repo-context-review-kb`：腳本第一行是 `#!/bin/bash -p`，bash 會以 privileged mode 啟動，呼叫端匯出的函式（`BASH_FUNC_curl%%` 可以蓋掉 `curl`，拿到 token）、`BASH_ENV`、`ENV` 和 `SHELLOPTS`（`xtrace` 會把 token 印出來）都不會生效。`bash <腳本>` 會跳過第一行，這層保護也跟著不見，除非寫成 `bash -p <腳本>`。

它在目前目錄執行 `repo-context-review <相同參數> --kb-request`。binary 只用腳本旁邊的 `repo-context-review`（腳本是 symlink 時，先追到它指向的檔案）；找不到就以 1 結束。endpoint、token 檔和請求只取自這份輸出。跟另外兩支腳本不同，它不理會 `REPO_CONTEXT_REVIEW`，也不理會 PATH：受審 repo 能影響 agent 的環境（例如 `.envrc` 或 agent 設定），換掉的 binary 可以印出指向別的 endpoint 的計畫，繞過管理者的 `allowed_endpoints`；換掉的 `curl` 則會拿到 token。所以腳本在執行任何指令之前，先把 `PATH` 設成 `/usr/bin:/bin:/usr/sbin:/sbin:/opt/homebrew/bin:/usr/local/bin`，清掉 `CURL_HOME`、`BASH_ENV`、`ENV`、`CDPATH`、`GLOBIGNORE`、`EXECIGNORE`、`BASH_COMPAT`，並關掉追蹤輸出。執行 binary 時（`--kb-request` 和每一次 `kb-check`），`HOME` 設成密碼資料庫裡這個使用者的家目錄（用 `~名稱` 查，不看 `$HOME`；查不到可用的家目錄時，例如使用者名稱含 `@`、密碼資料庫沒有這個使用者、資料夾不存在或不屬於使用者，`HOME` 會是空的，找不到使用者的設定檔，用戶端維持關閉，因為管理者的檔案不能開啟用戶端），並拿掉 `XDG_CONFIG_HOME`，呼叫端就無法讓 binary 去讀別的設定檔。執行 binary 前也會清掉所有 `GIT_*` 變數：一般的 checkout 用不到，留著反而可能讓它看起來像另一個 repo。binary 其他的環境變數保留。暫存檔一律放在 `/tmp`，不用呼叫端的 `TMPDIR`，回覆不會落到受審 repo 裡。`jq` 以 `HOME=/nonexistent` 執行，`~/.jq` 無法改寫它的內建函式；`curl` 執行時除了這個 `PATH` 之外沒有任何環境變數，`SSL_CERT_FILE`、`CURL_CA_BUNDLE`、`SSLKEYLOGFILE`、`HOSTALIASES`、`LOCALDOMAIN`、`RES_OPTIONS` 和 proxy 變數都傳不進去。因此 `curl` 只信任系統的憑證庫，目前還不支援私有 CA。環境變數、參數或受審 repo 裡的檔案都不能指定網址或 token。`--kb-request` 由腳本自己加，使用者再給一次算用法錯誤。

**關閉時。** 計畫寫 `"enabled": false` 時，腳本原樣印出 binary 的輸出，以 0 結束。不會啟動 `curl`、不讀 token，也不建立暫存檔。計畫裡沒有請求（只有 `gaps`，例如 `kb_not_synced`）時，照下面的格式印出缺口，`results` 是空的，什麼都不送。

**開啟時。** 依序對 `requests` 的每一項送一次 `POST <endpoint>/v1/query`（endpoint 結尾的一個 `/` 會拿掉），本文是 `body`，格式 `application/json`，帶 `Authorization: Bearer <token>`。接著執行 `repo-context-review kb-check --status <狀態碼> --request <請求檔> --use <use> <回覆檔>`；沒拿到回覆時改用 `--transport-error <curl 結束碼>`。回覆只由 `kb-check` 讀，腳本不看內容。傳輸結束卻沒有可用的狀態碼時，當成 `--transport-error 1`。`curl` 的參數：

- 第一個是 `-q`，不讀 `~/.curlrc`；再用 `--config -`，header 由 shell 內建的 `printf` 從標準輸入送進去
- `--proto =https`；只有 `http://` 開頭且主機是 `localhost`、`127.x.x.x` 或 `[::1]` 時才用 `--proto =http`。其他 endpoint 一律拒絕，記一個缺口，什麼都不送
- `--max-redirs 0`，也不加 `--location`：轉址本身就是回覆，`kb-check` 會回報 `kb_bad_response`
- `--noproxy '*'`：不經過任何 proxy，環境變數設定的也一樣
- `--max-time` 是 `deadline_ms` 再加一秒
- `--max-filesize 4194304`：超過 4 MiB 的回覆不採用；有狀態碼時是 `kb_bad_response`，沒有時是 `kb_unavailable`
- 不加 `--fail`，因為 `kb-check` 需要每個回覆的狀態碼和本文；另外加上 `--globoff` 和 `--tlsv1.2`

**Token。** `token_file` 必須是絕對路徑，指向你擁有的一般檔案（不能是 symlink），群組和其他人沒有任何權限，也沒有 ACL；內容是一個 token：1 到 512 個可列印的 ASCII 字元，不含空白、`"` 或 `\`，結尾最多一個換行。不符合就什麼都不送，輸出會有 `kb_token_rejected` 缺口。token 不會出現在參數列、子程序的環境變數、檔案、紀錄或輸出裡。每次執行都用自己的 `mktemp -d` 目錄（umask 077）放請求檔和回覆檔，結束、失敗或被中斷時都會刪掉。

**輸出。** 一個 JSON 物件：

- `enabled`：`true`
- `gaps`：計畫的 `gaps`；腳本拒絕送出時再加上 `kb_endpoint_rejected` 或 `kb_token_rejected`。每一項是 `{code, message}`
- `results`：每個送出的請求一項 `{use, result}`，順序跟計畫相同。`use` 是請求的 `internal` 或 `outward`，`result` 是 `kb-check` 對那份回覆的輸出，原封不動

**結束碼。** 知識庫的任何結果都以 0 結束，包括沒有回覆、endpoint 或 token 被拒絕，以及找不到 `curl`（這時每個請求都用 `kb-check --transport-error 127`，也就是 `kb_unavailable`）：Agent 一定會交出本機報告。用法錯誤以 2 結束：沒有指令、指令不是 `map`、`trace` 或 `review`、參數裡有 `--kb-request`，或 binary 自己的用法錯誤（保留它的結束碼）。找不到 `jq`、腳本旁邊沒有 binary、binary 執行失敗，或它的輸出不是計畫時，以 1 結束。腳本需要 bash 和 `jq`，要送出請求還需要 `curl`。

### `diagram`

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

### `check-draft`

1.6.0 起。`check-draft --kind summary|review --head SHA [--base SHA] [--kb FILE] [FILE]` 讀取 FILE；省略 FILE 或寫 `-` 時讀標準輸入，檢查它是不是符合[寫作指引](../../references/writing.md#發到-pr-上的內容)格式的 PR summary 或 code review 本文。它不輸出 JSON，不在 JSON 契約內；它的 flag、上限和 exit code 屬於 CLI 契約。它讀輸入，1.7.0 起也讀目前目錄所在 repository 裡 `--head` 和 `--base` 那兩個 commit；不寫任何檔案，自己也不發網路請求（partial clone 的情況見下方）。它只檢查格式，不檢查內容對不對。

- 兩種都檢查：`<details>` 和 `</details>` 成對，每個程式碼區塊都有結束（縮排四個空白以上的是縮排程式碼，不算區塊開頭）；每個 `</summary>` 後面、每個 `</details>` 前面都有空行；除了 code review 的 `Diagram`，區塊都要收合；程式碼以外只用 `details`、`summary`、`code`、`b`、`sub`、`br`、`pre`、`a`、`dl`、`dd` 這些標籤；每個 `github.com/…/blob/` 連結都固定在完整 SHA；內文和 Mermaid 裡沒有 em dash；內文（不含行內程式碼和連結網址）沒有只給審查要求者看的內容（`P0`、`P1`、`P2`、`Coverage:` 開頭的行、以完整單字出現的 `call_candidates_hop_1` 這類報告 key）；最後一個非空白行在程式碼區塊外，而且剛好是對應種類和 `--head` 的記號：`<!-- repo-context-review summary sha=<--head> -->` 或 `<!-- repo-context-review review sha=<--head> -->`。少了記號、SHA 是舊的或種類不對，都會輸出一行問題，寫出要加的記號。
- `summary`：以 `### PR summary` 開頭，接著一行說明 PR 目的；第一個區塊之前有一到三個變更類型標籤和一個 review 時間標籤；最上層區塊依序是 `Description`（至少一個項目）、`Merge Risk`、可省略的 `High-Level Assessment`、`Files changed (N) <code>+A / -D</code>`（不能是空的）；`Merge Risk` 有整體等級，底下依序有 `Blast radius`、`Behavioral complexity`、`Potential damage`，各有等級、`💥`、`🧩` 或 `🩹` 標籤和證據項目，最後一行是連到 `https://github.com/<owner>/<repo>/commit/<--head>` 的 `Assessed commit`。
- `review`：以 `### Code review` 開頭，接著三個嚴重度徽章；每個數字等於該嚴重度標題底下有編號的 finding 數，沒有 finding 的標題不出現；每個 finding 都有類別，以及 `Fix prompt` 區塊，裡面的 `text` 區塊有 `Issue`、`Focus lines`、`Recommended fix` 三行，每行後面都有內容（`Focus lines` 至少一個 `- ` 項目）；只有一行 `**Confidence Score: N/5**`。1.8.0 起，粗體裡的 `N/5` 後面只有三個數字都是 0 的 4/5 才能接 `(5/5 once CI passes)`，三個數字都是 0、分數又低於 5 的 review，結尾的 `**` 後面要有文字寫出是什麼壓低了分數；有 `<details open>` 的 `Diagram` 區塊和 `mermaid` 程式碼區塊，或一行 `No diagram:`；記號前的最後一行在程式碼區塊外，是連到 `https://github.com/<owner>/<repo>/commit/<--head>` 的 `Reviewed commit`。

通過時不輸出任何內容，以 exit 0 結束。本文有問題時，每個問題一行輸出到 stderr，stdout 沒有內容，以 exit 1 結束；檔案無法讀取、輸入不是 UTF-8、輸入是空的也是 exit 1。一定要帶 `--kind`，`--head` 必須是完整的 commit SHA（40 或 64 個十六進位字元）；1.7.0 起可以加 `--base`，同樣必須是完整的 commit SHA；不符合就以 exit 2 結束。`--head` 或 `--base` 的值是空的（例如 shell 變數沒有設定）也不是完整 SHA，同樣以 exit 2 結束，不會當成沒帶這個 flag。

1.7.0 起，上面的檢查做完後，它會到目前目錄所在 repository 的 `--head` commit 裡找本文中用 backtick 包起來的名稱。名稱是行內程式碼的內容，去掉結尾的 `()`、`:行號`、`:行號-行號` 或 `#Lx-Ly`；只能有 ASCII 英文字母、數字和 `_ . / : @ $ -`，要含 `/`、`.`、`_`、`::`，或是 camelCase；URL、`--head` 這類 flag、數字或版本號、commit SHA 都不算。程式碼區塊和 `Fix prompt` 區塊裡的內容不找，因為修正建議常會提到還不存在的程式碼。那個 commit 有檔案路徑包含這個名稱，或 `git grep -F` 在某個檔案裡找到它（`a::b` 只找最後一段 `b`），就算找到。每個哪裡都找不到的名稱，會在 stderr 印一行 `` Warning: not found at <short SHA>: `名稱` ``，排在所有問題之後。Warning 不影響 exit code。有帶 `--base` 時，`--head` 找不到的名稱會用同樣方式到 `--base` 那個 commit 再找一次，兩邊都找不到才警告，這時 warning 寫成 `` Warning: not found at <head 短 SHA> or <base 短 SHA>: `名稱` ``。`--base` 請帶審查時舊內容連結用的 commit，也就是 merge base（`review` JSON 的 `old`），這樣變更刪掉、審查從 base 引用的名稱就不會被警告。沒帶 `--base` 時只找 `--head`。不在 Git repository 裡，或 `--head` 不是那裡的 commit 時，不找也不警告；`--base` 不是那裡的 commit 時略過 base，warning 只寫 `--head`。搜尋失敗當作找到。1.9.0 起，它讀 repo 的方式和 `check-draft --kb` 檢查照抄文字時相同：不帶呼叫端的 Git 環境變數，關閉 replace 物件和 commit graph，所以繼承來的 `GIT_DIR`、`GIT_OBJECT_DIRECTORY`、`GIT_REPLACE_REF_BASE` 或 `git replace` 都不能決定哪些名稱算找到。它執行 Git 時帶 `GIT_NO_LAZY_FETCH=1`，所以認得它的 Git（2.45.0 以上，以及維護版 2.39.4、2.40.2、2.41.1、2.42.2、2.43.4 和 2.44.1）只讀 repository 裡已有的物件，即使是 partial clone 也不會下載。更舊的 Git 不認得這個變數；1.9.0 以前，在 partial clone 裡 `git grep` 可能會從 promisor remote 下載缺少的 blob。1.9.0 起這個查找也禁止所有 Git 傳輸協定（`GIT_ALLOW_PROTOCOL` 設成空字串），所以更舊的 Git 也不會下載：需要缺少的 blob 的搜尋會失敗，當作找到。

自 1.9.0 起，`--kb FILE` 會另外拿知識庫傳回的內容來檢查。FILE 是同一次檢查的 [`repo-context-review-kb`](#repo-context-review-kb) 標準輸出存成的檔案，最多 4 MiB；寫 `-` 時從標準輸入讀，但只限草稿是檔案的時候。草稿檔要放在最後，也就是 `--kb FILE` 後面：README 裡選用的 hook 會把 `check-draft` 那一步的最後一個字當成檢查過的檔案。內容是 `{"enabled": false}`（不論有沒有 `reason` 和 `detail`）時，不再多檢查什麼。內容是 `{"enabled": true, "gaps": [...], "results": [{"use", "result": {"items": [...]}}]}` 時，會讀每個 result 的每個項目。其他內容一律以 exit 1 結束，只印一行 `The --kb file is not the output of repo-context-review-kb: <原因>.`，其餘都不檢查：檔案不存在、讀不到、超過 4 MiB 或不是 JSON，`enabled` 不是 true 或 false，`gaps` 或 `results` 不是陣列，result 的 `use` 不是 `internal` 或 `outward`、或沒有 `items` 陣列，項目沒有 `evidence_id` 或 `locator`，項目的 `object` 缺少非空白文字的 `type`、`native_id` 或 `revision`，或 `excerpt` 不是文字。這個檔案會比草稿先讀。

帶 `--kb` 時，草稿只能是純 Markdown 文字，裡面不能有讓讀者看到一樣、實際上是另一樣的東西。下面每一種都會印一行問題：

- 內文裡（行內程式碼以外）的 HTML，草稿結尾的隱藏標記那一行（`<!-- repo-context-review summary sha=<--head> -->` 或 `review`）和不帶屬性的排版標籤 `<details>`、`<details open>`、`<summary>`、`<code>`、`<b>`、`<sub>`、`<br>`、`<pre>`、`<dl>`、`<dd>` 除外。其他標籤或註解（不論單行或跨行）和任何屬性都不行；`<https://…>` 這種 autolink 算連結，不算 HTML：`line N: has HTML other than the hidden marker or a bare <details>, <summary>, <code>, <b>, <sub>, <br>, <pre>, <dl> or <dd> tag; with --kb, write plain Markdown.`
- 內文裡（行內程式碼以外）的字元參照，`&amp;`、`&lt;`、`&gt;`、`&quot;` 和 `&#39;` 除外；沒有 `;` 的數字參照，以及瀏覽器不寫 `;` 也認得的名稱（例如 `&copy`）也算。`R&D`、`AT&T` 是一般文字：`line N: has an HTML character reference other than &amp;, &lt;, &gt;, &quot; or &#39;; with --kb, write the character itself.`
- 文字或網址什麼都看不到的連結或圖片：空的，或只有空白、看不見的字元、排版標籤、點字空白 U+2800 或諺文填充字元（U+3164、U+115F、U+1160、U+FFA0），例如 `[](…)`、`![](…)`、`[x]()`、`[x](<>)`、`[x]( "title")`、`[<b></b>](…)`；文字或標籤是這樣的參照式或簡寫連結，例如 `[][r]`、`[ ][r]`、`[<b></b>]`；以及定義 `[r]: <>`。行內程式碼裡的方括號算程式碼，單獨的 `[ ]` 或 `[x]` 是待辦方框：`line N: has a link or image with empty or invisible text or target; with --kb, every link shows its text.`
- 行內連結網址裡（行內程式碼以外的任何 `](` 後面，不論連結文字寫了什麼；標題不算），或參照定義的標籤或網址裡（縮排、或在多層引言和清單項目裡也算）有反斜線。註腳定義 `[^1]: …` 不是連結，從程式碼片段裡開始的網址算程式碼。正確的連結用不到反斜線，而跳脫字元可能改變 GitHub 實際開的網址：`line N: has a backslash in a link destination or reference; with --kb, write the link without escapes.`
- 任何地方（包括程式碼）的雙向控制字元（U+202A–202E、U+2066–2069、U+200E、U+200F、U+061C）：`line N: has a bidirectional control character; remove it.`
- 任何地方（包括程式碼）的其他看不見的字元（Unicode `Cf`、其他預設可忽略的字元、變體選擇符、標籤字元），只有需要它的序列例外：兩個 emoji 之間的零寬連接符；emoji 後面或 `0`–`9`、`#`、`*` 後面（keycap）的 VS15、VS16；`U+1F3F4` … `U+E007F` 旗幟裡的標籤字元；同一種阿拉伯、敘利亞或印度系文字兩個字母之間的 ZWNJ、ZWJ；漢字後面的表意文字變體選擇符：`line N: has an invisible character outside an emoji, keycap, flag or joining sequence; remove it.`
- 任何地方兩個字母之間的一串空白，只要裡面有一般空白和 U+00A0 以外的空白字元（例如 U+2006、U+2008、U+2009、U+200A、U+202F、U+205F）或點字空白；這串空白裡也可以夾著一般空白、組合符號和看不見的字元，判斷時看整串前後的字元是不是都是字母。任何地方（包括程式碼）的行分隔符號、段落分隔符號（U+2028、U+2029）或沒有接換行的歸位字元也算。窄空白接在數字或符號旁邊沒問題，例如 `10 000`、`5 %`；除了一般空白以外只有全形空白（U+3000）的一串也沒問題，因為全形空白看起來就是一個明顯的寬空白，例如 `請見　說明`、`使用　Rust　實作`、`AWS　Lambda`：`line N: has a narrow space between letters or a line or paragraph separator; use a normal space or line break.`
- 內文和程式碼裡，一個字（連續的字母）同時有拉丁字母和其他文字的字母：西里爾、希臘、亞美尼亞、切羅基和其他所有文字，以及只是長得像拉丁字母的字母（`ᴀ` 這類小型大寫、IPA 字母、無點的 `ı`、全形和數學字母）。整個字用同一種文字，或漢字、假名、諺文緊接著拉丁字母，都沒問題。`º`、`ª` 算拉丁字母。單位符號（U+00B5 的 `µ` 或 `μ`、U+03A9 或 U+2126 的 `Ω`、U+212B 的 `Å`）只有當成單位時才不算混用，前面有沒有數字都可以：前面最多一個 ASCII 字首字母，後面最多一個 ASCII 字母，例如 `µs`、`9µs`、`10kΩ`；`µsers`、`2μsers`、`1Ωrders` 會被擋，整個字都是希臘文（例如 `5μέρες`）則沒有拉丁字母，不會被擋。有無點 `ı` 的土耳其文字會被擋：`line N: mixes Latin with letters of another script in one word; with --kb, write each word in one script.`
- 連結的 host 有非 ASCII 字母或 `xn--` 開頭的標籤（host 先做百分比解碼，`。`、`．`、`｡` 當成 `.`）。沒有 IDNA 就沒辦法比對這種 host，所以直接擋下，不拿來比：`line N: links a host with non-ASCII letters or an xn-- label; with --kb, link only to plain ASCII host names.`

拿來跟項目比對時，文字還會照讀者看到的樣子處理：內文的字元參照解碼，允許的排版標籤拿掉（`<b>`、`<code>`、`<sub>` 不留空白，其他留一個空白），轉成相容形式（先 NFKD 再 NFC），拿掉組合符號和看不見的字元，各種破折號都當成 `-`，長得像拉丁字母的西里爾和希臘字母（固定的一張表）換成拉丁字母。知識庫的文字也經過同樣的處理。下面這些問題排在格式問題之後、名稱 warning 之前，每行都寫出草稿的行號，但絕不重複項目的內容：

- 任何項目的 evidence ID，或它開頭七個以上的十六進位字元，出現在草稿任何地方，包括程式碼區塊和 HTML 註解：`line N: names knowledge base evidence ev-1a2b3c4…; evidence IDs stay in the report.`
- 草稿任何地方連到受限項目的 `locator`：直接寫出的網址（瀏覽器當成 `https://host` 的 `https:/host`、`https:\\host` 也算）、autolink、`href` 的值、`www.` 開頭的名稱、`//host/…` 這種沒寫協定的連結和 Markdown 連結網址，右括號後面緊接著文字也算；沒寫協定、直接寫出 locator 的 `host/path` 也算。Markdown 連結網址和參照定義裡用反斜線跳脫的標點會先還原（`secret\.plan` 開的是 `secret.plan`）；還原後剩下的反斜線，以及直接寫出的網址裡的反斜線，都跟瀏覽器一樣當成 `/`。直接寫出的網址也會還原跳脫字元後再比一次，因為它可能是引言、清單項目或標籤下一行裡的參照定義網址。比對看的是連到哪裡：`http` 當成 `https`；不看使用者資訊、port、query、fragment 和 host 結尾的點；百分比編碼會先解碼；空的、`.` 和 `..` 路徑段會先處理掉；路徑不分大小寫：`line N: links an internal knowledge base item; cite code public in this PR or leave it out.`
- 不是程式碼的受限項目（例如 ticket 編號、討論串 ID），它的 `object.native_id` 以完整單字出現在草稿任何地方，包括程式碼區塊，不分大小寫（用 Unicode 大小寫轉換；單字邊界只看 ASCII 字母、數字和 `_`）。少於 3 個字元或全是數字的 ID 不找，因為會跟一般數字撞在一起。
- `kb-check`、`--kb-request` 或傳輸腳本的 gap 代碼（例如 `kb_not_synced`）出現在內文裡，行內程式碼和連結網址不算：`line N: kb_not_synced is a report detail, not for the author.`
- 從受限項目的 `excerpt` 照抄的文字：`line N: repeats text of an internal knowledge base item (ev-1a2b3c4…); restate it with code public in this PR or leave it out.` 兩邊都切成 token 來比：`µ` 和 `μ` 當成 `u`；大小寫、空白和換行、標點、引號，以及 `*`、`_`、`~` 這些強調符號都不算；一個英文字是一個 token，不用空白分詞的文字（漢字、假名、諺文、彝文、泰文、寮文、高棉文、緬甸文）每個字也各是一個 token。連續相同的 8 個英文字或 12 個這類字元就不會通過（混合時依比例計算）。摘錄短到湊不出這樣一段時，草稿重複整段摘錄、而且正規化後至少 20 個字元（英文字之間算一個空白，其他字元之間不算），也不會通過。
- 摘錄裡像金鑰的值：16 個以上由 `A`–`Z`、`a`–`z`、`0`–`9`、`+`、`/`、`=`、`_`、`.`、`-` 組成、同時有字母和數字的一串（例如 access key），以及它被這些分隔符號切開後、本身就有 16 個字元以上的每一段（例如 JWT 的其中一段）。比對前先拿掉內文的排版標籤，再讓值和整份草稿都只留字母和數字、不分大小寫，所以 `AKIAIOSFODNN 7EXAMPLE`、`AKIAIOSFODNN-7EXAMPLE` 或拆成兩行，在內文或程式碼裡都一樣不會通過。只剩不到 12 個字母和數字的值不比對：`line N: repeats a key-like value of an internal knowledge base item (ev-1a2b3c4…); leave it out.`

只有 `--head` 或 `--base` 的程式碼算公開，也只有這樣重複或連結才會放行。照抄的段落要在這兩個 commit 的某個檔案裡找到一模一樣的文字才放行：整段落在同一個片段裡（一段內文、一個行內程式碼，或程式碼區塊的一行），而且 `git grep -F` 找得到這段文字；或整段涵蓋同一個程式碼區塊裡的幾個完整行，而且有一個檔案依序有這幾行（去掉前後空白）。拆在好幾個行內程式碼裡，或分在檔案裡不相連的幾行，都不會通過。像金鑰的值，只有 `git grep -F` 找得到跟摘錄一字不差的寫法才放行。每次 `git grep` 都算一次，`--head` 和 `--base` 一樣算：超過 50 次、搜尋失敗或不在 repository 裡時，都當作找不到。locator 只有在項目是 `--head` 或 `--base` 的 `commit`、`file` 或 `symbol`，而且 locator 照原樣（還沒解碼）的路徑裡有那個完整 SHA 當作一段（permalink 就是這樣）時才放行，`foo%2F<sha>` 不算。沒帶 `--base` 時，base 的程式碼不算公開。只看物件類型和 revision 不會放行任何東西，evidence ID 也一律不會通過。`kb-check` 標成 `outward`、而且是 outward 請求傳回的項目，目前也算受限，草稿不重複知識庫傳回的任何內容；之後的 minor 版本可能會放行 outward 的文字。不帶 `--kb` 時，`check-draft` 檢查和輸出的內容都跟以前一樣。用法錯誤以 exit 2 結束：`--kb` 搭配其他指令、`--kb` 的值是空的，以及草稿也從標準輸入讀時寫 `--kb -`。

它抓得到照抄，抓不到改寫。少於 16 個字元的金鑰，只有在照抄的段落或整段短摘錄裡才會被擋。有非 ASCII 字母的 host 會直接擋下，不拿來比對。混用文字的字會被擋，但整個字都是其他文字時，只靠那張長相對照表比對，表格以外長得像的字母不會轉換。沒寫協定也沒寫 `www.` 的 locator，只會用它的 `host/path` 去找。

| 上限 | 值 |
|---|---|
| 本文長度 | 65,536 字元，GitHub 對 comment 和 review 本文的上限 |
| 查找的名稱數 | 50 個，取本文中最先出現的不重複名稱；1.7.0 起 |
| `--kb` 檔案 | 4 MiB；1.9.0 起 |
| 確認公開文字時執行 `git grep` 的次數 | 50 次，`--head` 和 `--base` 合計；1.9.0 起 |
| 多行引用比對的檔案數 | 每次搜尋 10 個，每個最多 1 MiB；1.9.0 起 |

### `check-findings`

自 1.9.0 起。`check-findings [--kb KBFILE]... FILE` 檢查 Agent 在 commit 審查後寫出的 findings 匯出檔，只有使用者要求時才會有這個檔案（見[匯出 findings](../../references/report.md#匯出-findings)）。它讀 FILE（和每個 KBFILE），以及目前目錄所在 repo 的物件，不印任何 JSON，也不寫任何檔案：FILE 合格時 exit 0 且沒有任何輸出；不合格時 exit 1，stderr 每行一個問題（檔案不存在、超過大小上限、不是 JSON、`--kb` 檔案不是 `repo-context-review-kb` 的輸出，或檔案在 Git work tree 裡，都只輸出一行）；參數錯誤 exit 2。一定要給 FILE，不會讀標準輸入，`--kb` 也一樣（`--kb -` 以 exit 2 結束）。`--kb` 每份存下的輸出各帶一個，意思和 `check-draft` 一樣：檔案裡是 `"enabled": false` 就略過；沒有任何啟用的檔案時，不檢查自由文字欄位。證據引用一定要有啟用的輸出：匯出檔只要有 `kind: "evidence"` 的引用（不論在 `findings` 或 `withdrawn`），卻沒給任何啟用的 `--kb`，就只輸出一行 `evidence citations need --kb with an enabled saved knowledge base output.`，所以輸出缺少、是空的或被停用，都不會默默通過。只引用程式碼的匯出檔不需要輸出。

每個問題都只占一行：匯出檔文字裡的控制字元、行分隔和段落分隔字元、雙向控制字元會印成 `\u{..}`，`path` 有控制字元本身就是問題。它讀 repo 時不帶呼叫端的 Git 環境變數，關閉 replace 物件，也關閉 commit graph（每個隔離的 Git 指令都帶 `core.commitGraph=false`，`--kb-request` 的 merge base 也一樣），所以偽造的 `.git/objects/info/commit-graph` 騙不了 parent 或祖先關係。`GIT_OBJECT_DIRECTORY`、`GIT_ALTERNATE_OBJECT_DIRECTORIES`、`GIT_REPLACE_REF_BASE` 和 `git replace` 都不會讓別的 repo 的物件或歷史頂替這個 repo 的。`check-draft --kb` 檢查照抄文字時也是這樣讀 repo。repo 裡有兩個檔案，上面的做法關不掉。`.git/info/grafts` 可以偽造祖先關係，所以有這個檔案時，`check-findings` 只輸出一行問題，不檢查 `old` 是不是 `head` 的祖先。`.git/objects/info/alternates` 不是空檔案時，別的 repo 的 commit 和檔案可以頂替這個 repo 的，所以有這個檔案時，同樣只輸出一行問題，也完全不拿 repo 來比對（commit、祖先關係、路徑與行號、照抄文字都不查）。環境裡有 `GIT_DIR` 或 `GIT_WORK_TREE` 時會直接拒絕，只輸出一行，請你先 unset 再執行：這兩個變數都可能定義出一個 work tree（例如用 bare repo 管 dotfiles，work tree 設成家目錄），「檔案是否在 work tree 裡」的檢查找不到它。只用命令列選項或其他工具的設定指定的 work tree 偵測不到，所以檔案要放在 `/tmp` 底下用 `mktemp` 建的路徑，skill 就是這樣做的。

格式的 schema 是 `repo-context-review.findings/v1`。欄位名稱沿用知識平台 baseline 的 review output。轉接程式依意思對應缺口代碼，並拒絕不符合 baseline 路徑格式的路徑（見下方）。每個物件都不接受沒列在這裡的 key，所以格式沒有摘錄（excerpt）欄位。文字只有加 `--kb` 才會檢查，見下方。

- `schema`：`repo-context-review.findings/v1`
- `head`、`old`：審查的 commit 和 merge base，寫成小寫完整 SHA（40 位十六進位），而且是目前的 repo 裡有的 commit；`old` 是 `head` 的祖先，而且不能是同一個 commit
- `findings`：一串 `{severity, title, anchor, citations}`；`severity` 是 `P0`、`P1` 或 `P2`，`title` 是文字
- `withdrawn`：一串 `{concern, anchor, reason, citations}`：用證據排除的疑點，和排除的原因
- `open_questions`：一串文字
- `gaps`：一串 `repo-context-review` 和 `repo-context-review-kb` 實際會印的缺口代碼（`kb_partial_history`、`kb_unavailable`、`kb_access_denied`，以及 [`kb-check`](#kb-check) 的其他代碼）；其他字串都不通過，`kb__` 也一樣

`anchor` 是 `{path, rev, line}`。citation 是 `{"kind": "code", rev, path, line}` 或 `{"kind": "evidence", evidence_id, locator}`：`kind` 是 `code` 或 `evidence`，`locator` 可省略。文字欄位（`title`、`concern`、`reason`、`evidence_id`、`locator` 和待確認事項）不能是空的：只有空白、零寬空格這類看不見的字元、點字空白（Braille blank）或韓文填充字元，也算空的。每個 `rev` 都是 `head` 或 `old`。每個 `path` 是相對路徑，不能有控制字元，也不能有空的、`.`、`..` 或 `.git` 段，而且在它的 `rev` 上是一般檔案；每個 `line` 是整數，從 1 到該檔案的行數。算行數時整個檔案會讀進記憶體，所以超過 16 MiB 的檔案查不了，引用它的位置一律不通過。`findings`、`withdrawn`、`open_questions`、`gaps` 和 `citations` 每串最多 200 項，檔案最多 1 MiB。檔案只要在任何 Git work tree 裡就會被拒絕，因為裡面可能有 evidence ID，不能讓它進到 repo。

至少有一個啟用的 `--kb` 時，會對每一份給定的輸出檢查：

- 自由文字欄位（`title`、`concern`、`reason` 和每一則待確認事項）要通過 `check-draft` 的標記、字元和連結檢查，所以 HTML、註解、看不見的字元或沒有關閉的 code block 藏不住文字。欄位如果重複某個項目的摘錄或像金鑰的值就不會通過，偵測方式和 `check-draft --kb` 相同；同樣的文字在 `head` 或 `old` 的 repo 裡找得到就算公開，會通過。問題訊息會指出是哪個欄位。所有欄位和輸出在同一輪檢查，共用 `check-draft --kb` 的 50 次 repo 搜尋，所以兩個欄位的文字接起來才構成的照抄片段也會被報出來。
- 每個證據引用的 `evidence_id` 必須是其中某份輸出裡的項目 ID，`locator` 如果有，必須和那個項目的 locator 一樣。否則這兩個欄位都是自由文字，摘錄放得進去。程式碼引用不受影響。

沒有啟用的 `--kb` 時，不檢查自由文字：`excerpt` 和其他不認得的 key 會失敗，但自由文字欄位仍然放得進照抄的知識庫文字。文字檢查抓得到照抄，抓不到改寫。

baseline 的 review output 比匯出檔窄，所以轉接程式要做兩件事。第一，拒絕不符合 `^[A-Za-z0-9._-]+(/[A-Za-z0-9._-]+)*$` 的 `path`（`check-findings` 接受其他字元，例如空白，因為真實的 repo 有這種路徑）。第二，依意思對應每個缺口代碼：

| 匯出檔的缺口 | baseline 的缺口 |
|---|---|
| kb_partial_history | partial_history |
| kb_excerpt_withheld | excerpt_withheld |
| kb_permission_unverified | permission_unverified |
| kb_not_synced | not_synced |
| 其他所有代碼（`kb_unavailable`、`kb_access_denied`、`kb_quota_exhausted`、`kb_repo_not_mapped` 等） | `source_unavailable` |

被拒絕存取和不存在的 repo 在 baseline 裡仍然看不出差別，跟知識庫的回答一樣。

baseline 有四項確定性檢查，`cargo test` 用內附的合成案例執行其中三項（`tests/kb_baseline_gates.rs`，資料在 `tests/data/kb-baseline/`）。讀者不該看到的紀錄不會出現在 `kb-check` 的輸出，也不能被引用。截止時間之後才記錄的證據會被 `kb-check` 的 `as_of` 過濾掉，也不能被引用；這是多一道防線，因為實際審查會固定 revision。同一個測試檔也檢查拒絕存取（`403`）和查無資料（`404`）經過 `kb-check` 後輸出完全相同，而且錯誤訊息不會被原樣帶出。commit 的截止則是另一項檢查：`check-findings` 會拒絕不是 `head` 或 `old` 的 `head`、`old` 或 anchor `rev`（`src/findings.rs`、`tests/check_findings.rs`）。凍結設定（三種做法用同一組設定）這項屬於 baseline 的 runner，這個 repo 只提供 `head` 和 `old`。

### `list-profiles`

1.7.0 起。`list-profiles [DIR]` 用 JSON 印出每份專案設定檔，以及它標頭 `repository:` 和 `researched:` 標籤的值（見[設定檔規則](../../references/evidence.md#設定檔規則)），過期檢查就不用去讀標頭的文字。不帶 DIR 時，讀的位置跟 `review` 一樣：binary 所在的安裝目錄；不是從安裝目錄執行時，讀包在 binary 裡的公開設定檔。帶 DIR（repo-context-review 的 checkout 或 skill 資料夾）時，讀 `DIR/references/projects/public/*/profile.md` 和 `DIR/references/projects/secrets/*/profile.md`，上限跟 `profile_rules` 相同（100 個檔案，每個最多 512 KiB，不跟隨 symlink）。它只讀：不寫任何檔案、不連網，也不需要在 Git repo 裡執行。帶任何檢查用的 flag（包括 `--plan`）都會以 exit 2 結束。DIR 底下沒有真正的 `references/projects` 資料夾時，以 exit 1 結束，訊息輸出到 stderr，stdout 沒有內容。

名稱跟 `sync-profiles`、`check-draft` 一樣是動詞加受詞。沒有 `--json` flag：它跟 `map`、`trace`、`review` 一樣永遠輸出 JSON。輸出是獨立的文件，不是報告；它的 key 一樣照下面的版本政策。

| 欄位 | 型別 | 意思 |
|---|---|---|
| source | string | `installed`、`embedded` 或 `given`（DIR），意思同 `profile_rules` |
| profiles | object 清單 | 讀到的每份設定檔，依路徑排序 |
| unread | integer | 被略過的設定檔，意思同 `profile_rules`。不會印出路徑 |

`profiles` 的每一項：

| 欄位 | 型別 | 意思 |
|---|---|---|
| profile | string | 相對於 skill 資料夾或 DIR 的路徑，例如 `references/projects/secrets/shop/profile.md` |
| repositories | string 清單 | 合法的 `repository:` 值，轉成小寫的標準網址，照順序、不重複。沒有就是空清單 |
| researched | object 或 null | 第一個合法的 `researched:` 值，寫成 `{commit, date}`：小寫的完整 commit SHA 和 `yyyy-mm-dd` 格式的日期。沒有就是 null |
| invalid_fields | `{id, key, reason}` 清單 | 值不合法的標頭標籤：`id` 是空字串，`key` 是 `repository` 或 `researched`，`reason` 是 `invalid_value`。規則欄位不列 |

`profile_rules` 不會列出沒比對到的設定檔；這個指令則會列出找到的每份設定檔的路徑和標頭值，包括私有的，因為使用者要的就是這份清單。它不會印出規則內容。輸出請留在這台電腦上。

## 版本政策

- **Major。** 移除或改名 key；改變 hit 或 edge 的欄位順序，或任何型別；改變 exit code；移除 flag 或改變其語意；移除或改名 `--plan` 等級；降低上限。
- **Minor。** 新增 key、計數器、flag、`--plan` 等級或語言；提高上限。
- **Patch。** 不改變以上任何一項的修正。

不屬於契約的有：空白與縮排、key 的順序、非 ASCII 字元的跳脫方式，以及資訊性的 `areas` 和 `base_tip`。`check-draft` 檢查的本文格式規則也不屬於契約：它們跟著[寫作指引](../../references/writing.md)走，minor 版本可能變得更嚴格。它的 exit code 意義不變：0 是通過，1 是有問題，2 是用法錯誤。清單內各項的排列順序也不屬於契約，除非該 key 在上表寫明順序；每個 hit 和 edge 內的欄位順序則一律屬於契約。請以 JSON 解析輸出，依名稱讀取 key。
