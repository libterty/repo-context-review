# repo-context-review

[English](README.md) · **繁體中文**

從一段 diff 追到真正受影響的功能。你可以在既有 Git 專案裡用 Claude Code 或 Codex 審查變更、追呼叫鏈，並查證當初的設計決策。

例如，一行換算把 `200` 分改成 `2.0`，結帳端卻仍把結果當成 `amount_cents` 送給金流。這套 Skill 會沿著匯入別名追到結帳端，核對金流契約，再說明為什麼只測空購物車抓不到問題。[查看完整案例](docs/research.zh-TW.md#實測一行改動如何影響金流)

## 安裝

需要 Python 3.9 以上、Git 2.30 以上。無須額外安裝 Python 套件、架設索引服務或申請 Greptile 帳號。

```bash
git clone https://github.com/libterty/repo-context-review.git
cd repo-context-review
python3 -I -B scripts/repo_context.py install user
```

這會同時安裝到 `~/.agents/skills/repo-context-review` 和 `~/.claude/skills/repo-context-review`，所有專案都能用。若只想裝到特定專案，請改用以下指令，將路徑換成目標專案的位置。

```bash
S="$PWD/scripts/repo_context.py"
cd /path/to/your/project
python3 -I -B "$S" install project
```

專案安裝會在目標 Git 根目錄下建立相同的兩個相對路徑。只要其中一個目錄已存在，安裝就會停止。更新前先備份並移開這兩個目錄。要解除安裝，只需移除這兩個目錄。

## 在既有專案裡使用

**Claude Code** 用 `/repo-context-review`，**Codex** 用 `$repo-context-review`。可用繁體中文或英文提問。

```text
/repo-context-review map 從一個 API 請求開始，追到資料寫入 DB 的位置。
$repo-context-review trace order.created 找出誰發送、誰消費，以及失敗時怎麼重試。
$repo-context-review review --base origin/main 檢查這次改動會不會影響沒改到的呼叫端。
```

請將 origin/main 換成實際的合併目標。想看本機修改時，可以用 `review --staged` 或 `review --worktree`。

審查 PR 或分支（PR 連結或 `--base`）時，會先給審查報告，再把每個問題各寫成一則短 comment 草稿，並標出要留在哪個 file:line。報告保留證據和還沒驗證的地方，comment 只講哪裡會壞、為什麼、怎麼改。不會自動發出，可以自己貼上，或請 Agent 加成 pending review。審查本機修改（`--staged`、`--worktree`）時只給報告，需要草稿再另外說。寫法見 [PR comment 寫作指引](references/writing.md)。

## 對照 ticket 審查

把這次變更要符合的 ticket 一起給，例如 Jira、GitHub Issues、Linear 或內部系統的頁面。每個網址各加一次 `--ticket`。

```text
/repo-context-review review 請幫我 review PR #57 --ticket https://tracker.example.com/browse/APP-17 --ticket https://tracker.example.com/browse/APP-18
```

Agent 會用瀏覽器工具（例如 Claude in Chrome）以你已登入的 session 開啟每張 ticket，只讀不改。報告會多一張需求對照表，每條需求標成 `implemented`、`partial`、`missing`、`conflicts` 或 `unverified` 並附 file:line，再列出沒有任何 ticket 要求的變更。變更聲稱要交付卻沒做到的需求會列為 finding，comment 草稿會照原文引用 ticket。ticket 開不了時，Agent 會請你貼上內容，或標成未驗證。CLI 只驗證網址格式，不會去讀取。[Ticket 審查指引](references/tickets.md)

## 審查流程

![審查流程。從 Git diff 追查依賴關係，交叉比對專案紀錄與測試，確認行為差異並列出證據。](docs/review-flow.zh-TW.svg)

## 專案辨識與資安審查

照原本的方式執行即可，不需要另外加參數。

```text
/repo-context-review review --base origin/main 依模組確認技術和使用端，核對本次權限變動及既有弱點公告。把待確認項目分開列出。
```

- **先看哪個模組受影響。** `map`、`trace` 和非空的 `review` 會回傳 `project_context`。CLI 依副檔名統計語言，從依賴清單和部署檔名列出框架、資料儲存與基礎設施的可能選項，並附來源路徑。Agent 再查啟動程式和實際使用端。例如前端宣告 React，不能據此推定同一個 repo 的背景服務也用 React。[查證方式](references/evidence.md)
- **每次審查都要交代資安範圍。** 非空的 `review` 會回傳 `security_review`。基本項目涵蓋授權、資料保護和輸入輸出。遇到依賴清單、鎖版檔或部署設定變動，再提醒核對既有弱點公告或部署權限。Agent 會分開列出已證實的變更影響與待確認事項，敏感值不寫進回覆。[資安查核表與來源](references/security.md)
- **套用專案慣例。** 受審專案是 floci-io/floci 時，Agent 也會對照 [Floci 審查慣例](references/projects/floci.md)：整理 maintainer 和 review bot 反覆要求的事，每條規則都連到公開的 review。
- **如何判讀結果。** `review_required` 表示要查證。CLI 不會執行弱點掃描或自動查詢 CVE。若有現成報告，將可供讀取的報告位置提供給 Agent。只看到套件名稱或版本範圍，無法判定實際版本受影響。空 diff 只回傳版本與變更摘要。

辨識是依線索推測。支援常見的 Python、JavaScript、Go、Rust、JVM、.NET 等專案，無法辨識時仍可由 Agent 查證。每次另外讀取最多 100 份依賴清單，每份上限 512 KiB，總量約 32 MiB。用 `--focus` 指定優先目錄，查看 `project_context.coverage` 和 `signals.total` 確認省略範圍。

## CLI 指令與參數

在要分析的 Git 專案內執行，結果會以 JSON 顯示。以下的 `S` 指向 `install user` 安裝的腳本。若用 `install project`，請把第一行換成 `S="$(git rev-parse --show-toplevel)/.agents/skills/repo-context-review/scripts/repo_context.py"`。

```bash
S="$HOME/.agents/skills/repo-context-review/scripts/repo_context.py"
python3 -I -B "$S" review --worktree --focus src/fim --term retarget
```

這行指令會比對 HEAD 和工作區已追蹤的變更，優先檢查 `src/fim`，並在從 diff 找到的搜尋詞之外，加查 `retarget`。其他目錄的呼叫端仍可能出現在結果中。若目前沒有變更，想直接查現有程式碼，請用 `trace`。

```bash
python3 -I -B "$S" trace retarget --focus src/fim
python3 -I -B "$S" review --base origin/main --head HEAD --focus src/fim --term retarget --term retarget_id --limit 60
```

### 指令

| 指令 | 用途 |
|---|---|
| `map` | 列出主要目錄、可能的程式入口與文件。 |
| `trace NAME` | 找出符號、事件或欄位的引用位置，以及可能的 Python 呼叫端。 |
| `review` | 比對變更。必須從 `--base REF`、`--staged`、`--worktree` 三者中選一個。 |
| `install user` | 將 Skill 安裝到個人家目錄，供 Codex 和 Claude Code 在所有專案使用。 |
| `install project` | 將 Skill 安裝到目前的 Git 根目錄，供兩個工具在該專案使用。 |

### 參數

| 參數 | 適用指令 | 說明 |
|---|---|---|
| `--focus PATH` | `map`、`trace`、`review` | 優先檢查一個檔案或目錄。路徑從 Git 根目錄算起，其他路徑仍會納入搜尋。 |
| `--term TEXT` | `map`、`trace`、`review` | 加入區分大小寫的搜尋詞，按字面比對。可重複指定。只搜 `retarget` 不會命中 `retarget_id`，想查兩者就各加一次。 |
| `--limit N` | `map`、`trace`、`review` | 多數清單最多顯示 N 筆，預設 24，可填 1–200。變更檔案清單的顯示上限最低為 50 筆。調高此值不會擴大掃描範圍。 |
| `--ticket URL` | `review` | 加入這次變更要符合的 ticket。每個網址各加一次，最多 10 個。只接受不含帳密的 `http`、`https` 網址。由 Agent 用瀏覽器讀取，CLI 不會去抓。 |
| `--base REF` | `review` | 從 REF 與指定版本的共同祖先，比到指定版本，不含本機尚未提交的修改。請將 `origin/main` 換成實際的合併目標。 |
| `--head REF` | `map`、`trace`、`review --base` | 指定分支、標籤或 commit。省略時，map 和 trace 讀取工作區已追蹤檔案，分支審查則比到 HEAD。 |
| `--staged` | `review` | 從 HEAD 比到暫存區，排除尚未暫存的修改。 |
| `--worktree` | `review` | 從 HEAD 比到工作區已追蹤的檔案，包含已暫存和未暫存的修改。 |
| `-h`、`--help` | 所有指令 | 顯示用法後結束。 |

`--head` 不能和 `--staged` 或 `--worktree` 一起用。工具不分析未追蹤檔案的內容，也不會自動更新遠端分支。每個搜尋詞最長 200 個字元。合併 `trace` 名稱、手動指定的詞和從 diff 擷取的詞後，會依序取前 32 個不重複的詞。

### 其他範例

```bash
python3 -I -B "$S" map
python3 -I -B "$S" trace "order.created" --head HEAD
python3 -I -B "$S" review --staged
python3 -I -B "$S" review --worktree --focus services/orders --term order_id
```

## 限制與資料處理

Python AST 最多追兩層候選呼叫。其他語言以文字和宣告位置為主。匯入別名、動態派發、事件綁定和實際環境設定都需要再確認。下結論前先看 `coverage`、`shallow` 與各項結果的 `total`。[研究筆記與掃描上限](docs/research.zh-TW.md)

分析程式在本機執行，不呼叫模型 API。請在信任的 Git 專案執行，Git 可能因為 filter 或缺少物件而呼叫外部程式或連線。Agent 讀取的內容（包括用 `--ticket` 開啟的 ticket 頁面）仍可能送到設定的模型。不要傳 query string 帶有 token 的 ticket 網址。檔名排除規則無法保證濾掉所有機密資訊。

## 測試

在本專案根目錄執行 `python3 -I -B tests/smoke.py`。測試會建立暫時的 Git 專案，並使用獨立的家目錄。

## 參與貢獻

執行檢查和送出修改的方式見 [CONTRIBUTING.zh-TW.md](CONTRIBUTING.zh-TW.md)。回報弱點請依照 [SECURITY.md](SECURITY.md)。這個專案遵守[行為準則](CODE_OF_CONDUCT.md)，並以 [MIT 授權](LICENSE)釋出。
