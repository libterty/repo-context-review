# repo-context-review

[English](README.md) · **繁體中文** · [文件索引](docs/README.zh-TW.md)

從一段 diff 追到真正受影響的功能。你可以在既有 Git 專案裡用 Claude Code 或 Codex 審查變更、追呼叫鏈，並查證當初的設計決策。

例如，一行換算把 `200` 分改成 `2.0`，結帳端卻仍把結果當成 `amount_cents` 送給金流。這套 Skill 會沿著匯入別名追到結帳端，核對金流契約，再說明為什麼只測空購物車抓不到問題。[查看完整案例](docs/guides/review-workflow.zh-TW.md#實測一行改動如何影響金流)

![GitHub 上 PR #183 的審查結果：PR summary、三個面向都是 Low 的 Merge Risk、沒有 finding 且 Confidence Score 4/5 的 code review、畫出來的 Mermaid 圖，以及通過的檢查。](docs/assets/demo-pr-review.gif)

這是本 repo [PR #183](https://github.com/libterty/repo-context-review/pull/183) 的真實審查，發出後的樣子：[PR summary](https://github.com/libterty/repo-context-review/pull/183#issuecomment-8034209016) 和 [code review](https://github.com/libterty/repo-context-review/pull/183#pullrequestreview-6496676627)。

同一次審查在終端機裡的過程，從大約 10 分鐘剪成 55 秒：輸入指令、兩份草稿跑 `check-draft`、草稿和圖，以及送出（中間遇到一次網路 timeout 後重試）。

https://github.com/user-attachments/assets/5a3167c5-ddc3-4915-a176-00a54e6f9b10

## 怎麼用

1. 安裝 release，見[安裝](#安裝)。
2. 在專案的 clone 裡，對 Claude Code 輸入 `/repo-context-review review <PR 網址>`，Codex 則用 `$repo-context-review review <PR 網址>`。
3. 看報告和兩份草稿。兩份都通過 `check-draft` 後，Agent 會在同一次執行裡發出 PR summary，並把 code review 送出成 comment，最後用一行狀態附上兩個連結。如果分數只差審查的 commit 上 CI 還在跑，它會先問你要等 CI 跑完再發，還是先發、等 CI 跑完再更新分數。要求時加上「不要發」，兩份都只留在回覆裡。見[在既有專案裡使用](#在既有專案裡使用)。

## 為什麼用這個 repo

- **在本機執行，預設唯讀。** binary 在你的電腦上執行，從不連網，也沒有上傳服務；選用的[知識庫](docs/guides/knowledge-base.zh-TW.md)要你設定之後才會啟用。Agent 只讀需要的程式碼，並只送給它設定的模型；設定好知識庫之後，腳本也會把檔案路徑、宣告名稱和查詢詞送到你的 endpoint，但不送程式碼或 diff。[限制與資料處理](#限制與資料處理)、[SKILL.md](SKILL.md)
- **追的是變更的影響，不只是 diff。** 呼叫端最多追兩層，專案規則檔從 merge base 讀、不讀 PR head 的版本，加上 `--plan advanced` 還會列出同一批路徑以前的 revert。[限制與資料處理](#限制與資料處理)、[辨識模組與資安控制措施](SKILL.md#辨識模組與資安控制措施)、[參數](#參數)
- **草稿發出前先檢查。** PR summary 或 code review 不符合發文格式時，`check-draft` 會擋下。[發出前檢查草稿](#發出前檢查草稿)
- **一次執行就發出兩份，你說不要發就都不發。** PR summary 和 code review 在同一次執行裡發到 PR 上。Agent 遇到網路錯誤會重試，同一份不會發兩次，發完會讀回來確認；有一步失敗時，會說缺的是哪一份。說「不要發」，兩份都只留在回覆裡。用過[知識庫](docs/guides/knowledge-base.zh-TW.md)的對話什麼都不發，你要求也一樣。[發出 summary 和 review](references/writing.md#發出-summary-和-review)

## 會拿到什麼

- **PR summary**，一則 PR comment：這次變更做了什麼、變更種類和審查時間、從 Blast radius、Behavioral complexity、Potential damage 三個面向評估的 Merge Risk（附證據連結），以及依種類分組的變更檔案。
- **Code review**，一份以 comment 送出的 review：各嚴重度的 finding 數量；每個 finding 附 file:line、會出什麼問題，和可以貼給自己 coding agent 的 `Fix prompt`；每個 finding 一則短 inline comment；Confidence Score 和理由；以及畫出已查證路徑的 Mermaid 圖。
- **報告**，留在回覆裡：證據、`P0`/`P1`/`P2` 標籤，以及還沒查證的地方。

PR #183 只搬移程式碼，所以它的 [code review](https://github.com/libterty/repo-context-review/pull/183#pullrequestreview-6496676627) 沒有 finding、分數 4/5，[PR summary](https://github.com/libterty/repo-context-review/pull/183#issuecomment-8034209016) 的 Merge Risk 三個面向都是 Low。各區塊的寫法見[寫作指引](references/writing.md#發到-pr-上的內容)。

## 安裝

需要 Git 2.30 以上。無須安裝 Python、架設索引服務或申請 Greptile 帳號。

**從 Release 安裝。** 從 [GitHub Releases](https://github.com/libterty/repo-context-review/releases) 下載對應平台的壓縮檔和 `SHA256SUMS`，驗證後解壓縮，再執行 `install user`。以下以 1.8.0 的 macOS arm64 為例，請換成你的檔名。Linux 請把 `shasum -a 256 -c` 換成 `sha256sum -c`。

```bash
shasum -a 256 -c SHA256SUMS --ignore-missing
gh attestation verify repo-context-review-1.8.0-aarch64-apple-darwin.tar.gz \
  --repo libterty/repo-context-review \
  --signer-workflow libterty/repo-context-review/.github/workflows/release.yml
tar -xzf repo-context-review-1.8.0-aarch64-apple-darwin.tar.gz
./repo-context-review-1.8.0-aarch64-apple-darwin/repo-context-review install user
```

`install user` 會同時安裝到 `~/.agents/skills/repo-context-review` 和 `~/.claude/skills/repo-context-review`，所有專案都能用，並把 binary 複製到各 Skill 的 `bin/` 資料夾。Agent 會使用這份副本。

**升級。** 在 macOS 和 Linux 上，`install user` 也會把 `repo-context-review-upgrade` 放進各 Skill 的 `bin/`。可以請 Agent 執行 `/repo-context-review upgrade`，也可以自己執行，需要 GitHub CLI（`gh`）。它會下載最新 release，檢查 `SHA256SUMS`、attestation 和 `--version` 後，重新安裝兩個 Skill；安裝失敗時會把舊的 Skill 資料夾放回去。要指定版本就帶 `v1.2.0` 這類 tag，要重裝同一版就加 `--force`。binary 本身從不連網，只有你執行這支腳本時才會連網。Windows 請重做上面的安裝步驟。

```bash
~/.claude/skills/repo-context-review/bin/repo-context-review-upgrade
```

**從原始碼安裝。** 需要 Rust toolchain 和 C compiler。`cargo install` 會把 binary 放在 `~/.cargo/bin`，請確認這個資料夾在 PATH 內。

```bash
cargo install --git https://github.com/libterty/repo-context-review --tag v1.8.0 --locked
repo-context-review install user
```

若只想裝到特定專案，請在目標專案內執行以下指令。

```bash
cd /path/to/your/project
repo-context-review install project
```

`install project` 只會在目標 Git 根目錄下寫入文件，不會複製 binary，所以 Agent 會執行 PATH 上的 `repo-context-review`。請保留這個 binary。

只要其中一個目的地已存在，安裝就會停止。更新前先備份並移開已安裝的目錄。要解除安裝，只需移除這些目錄。

**選用的知識庫。** 自 1.9.0 起，在 macOS 或 Linux 上用 `install user` 安裝時，審查可以向團隊的知識庫服務查詢決策、ticket 和事故。沒寫設定檔就不會啟用。一段對話裡用過知識庫，Agent 在同一段對話裡不會再在 PR 上發任何東西，會把草稿印出來讓你自己發。設定與移除方式見[使用選用的知識庫](docs/guides/knowledge-base.zh-TW.md)。

## 在既有專案裡使用

**Claude Code** 用 `/repo-context-review`，**Codex** 用 `$repo-context-review`。可用繁體中文或英文提問。

```text
/repo-context-review map 從一個 API 請求開始，追到資料寫入 DB 的位置。
$repo-context-review trace order.created 找出誰發送、誰消費，以及失敗時怎麼重試。
$repo-context-review review --base origin/main 檢查這次改動會不會影響沒改到的呼叫端。
```

請將 origin/main 換成實際的合併目標。想看本機修改時，可以用 `review --staged` 或 `review --worktree`。

審查 PR 或分支（PR 連結或 `--base`）時，會先給審查報告，再附兩份草稿，沒有問題也一樣：一則 PR summary comment，以及一份 code review，每個問題各寫成一則短 inline comment，標出要留在哪個 file:line。報告保留證據和還沒驗證的地方，comment 只講哪裡會壞、為什麼、怎麼改。審查 GitHub 上的 PR 時，Agent 預設在同一次執行裡把兩份都發出：兩份都通過 `check-draft` 後，先把 PR summary 發成 comment，再把 code review 送出成 `event` 為 `COMMENT` 的 review，不用等你說送出。`gh` 暫時失敗時會重試，審查的 commit 已經有的內容不會再發，發完兩份都會讀回來確認，最後用一行狀態附上兩個連結。不想發到 PR 上，就跟 Agent 說「不要發」，內容只會留在回覆裡。審查本機修改（`--staged`、`--worktree`）時只給報告，需要草稿再另外說。map、trace、review 的報告和 comment 草稿都依[寫作指引](references/writing.md)撰寫。

PR 的 head commit 不在你的 clone 裡時（審別人的 PR 通常是這樣），Agent 會先問你，同意才把它 fetch 到另一個 ref，再用固定的 SHA 執行 CLI。也可以先自己 fetch：

```bash
git fetch origin pull/<n>/head:refs/rcr/pr-<n>
# 審完之後
git update-ref -d refs/rcr/pr-<n>
```

不同意的話，Agent 改用 `gh` 讀 PR。這樣的審查沒有 CLI 的 JSON，查核範圍那一行會寫明，Confidence Score 最多給 4。

每份報告都附一張小的 Mermaid 圖，畫出已查證的路徑，沒查證的邊用虛線標 `?`。review 最上方是 `Confidence Score: N/5` 和 High、Medium 或 Low 的影響分級，每個 finding 標 `P0`、`P1` 或 `P2`。分數依 finding 嚴重度往下扣，查核範圍有缺口時最多給 4。見[報告格式](references/report.md)。

之後還會審查同一個 repo 時，可以請 Agent 把 `map` 的結果存起來。地圖只會寫到你指定的路徑，預設不放在受審的 repo 裡。之後跑 `review --plan advanced` 時告訴 Agent 地圖在哪，它會先檢查地圖建立後哪些涵蓋路徑有變動、重查那些部分，每項判斷仍引用受審版本的程式碼。見[地圖指引](references/map.md)。

## 對照 ticket 審查

把這次變更要符合的 ticket 一起給，例如 Jira、GitHub Issues、Linear 或內部系統的頁面。每個網址各加一次 `--ticket`。

```text
/repo-context-review review 請幫我 review PR #57 --ticket https://tracker.example.com/browse/APP-17 --ticket https://tracker.example.com/browse/APP-18
```

Agent 會用瀏覽器工具（例如 Claude in Chrome）以你已登入的 session 開啟每張 ticket，只讀不改。報告會多一張需求對照表，每條需求標成 `implemented`、`partial`、`missing`、`conflicts` 或 `unverified` 並附 file:line，再列出沒有任何 ticket 要求的變更。變更聲稱要交付卻沒做到的需求會列為 finding，comment 草稿會照原文引用 ticket。ticket 開不了時，Agent 會請你貼上內容，或標成未驗證。CLI 只驗證網址格式，不會去讀取。

PR 會關閉的 GitHub issue（用任何關閉關鍵字，例如 `Closes #N` 或 `Fixed: #N`，或 Development 底下的連結）不用加 `--ticket` 也會照同樣方式比對：Agent 用唯讀的 `gh issue view` 讀取。PR 列出的待補項目或已知限制，跟它會關閉的 issue 的需求或專案規則矛盾時，也會列為 finding。[Ticket 審查指引](references/tickets.md)

## 審查流程

![兩階段審查流程。分析：從固定 SHA 的 Git diff 追查依賴關係、查證專案背景，確認行為差異並試著推翻每個問題。交付：附證據列出問題，檢查草稿和圖，接著在同一次執行裡發出 PR summary、送出 code review；你說不要發就不發。](docs/assets/review-flow.zh-TW.svg)

## 專案辨識與資安審查

照原本的方式執行即可，不需要另外加參數。

```text
/repo-context-review review --base origin/main 依模組確認技術和使用端，核對本次權限變動及既有弱點公告。把待確認項目分開列出。
```

- **先看哪個模組受影響。** `map`、`trace` 和非空的 `review` 會回傳 `project_context`。CLI 依副檔名統計語言，從依賴清單和部署檔名列出框架、資料儲存與基礎設施的可能選項，並附來源路徑。Agent 再查啟動程式和實際使用端。例如前端宣告 React，不能據此推定同一個 repo 的背景服務也用 React。[查證方式](references/evidence.md)
- **每次審查都要交代資安範圍。** 非空的 `review` 會回傳 `security_review`。基本項目涵蓋授權、資料保護和輸入輸出。遇到依賴清單、鎖版檔或部署設定變動，再提醒核對既有弱點公告或部署權限。Agent 會分開列出已證實的變更影響與待確認事項，敏感值不寫進回覆。[資安查核表與來源](references/security.md)
- **套用專案慣例。** 受審專案是 floci-io/floci 時，Agent 也會對照 [Floci 審查慣例](references/projects/public/floci/profile.md)：整理 maintainer 和 review bot 反覆要求的事，每條規則都連到公開的 review。設定檔也可以加一段選用的威脅模型（資產、信任邊界、入口），Agent 會跟 `security_review` 一起讀。[威脅模型格式](references/security.md#專案設定檔的威脅模型)
- **如何判讀結果。** `review_required` 表示要查證。CLI 不會執行弱點掃描或自動查詢 CVE。若有現成報告，將可供讀取的報告位置提供給 Agent。只看到套件名稱或版本範圍，無法判定實際版本受影響。空 diff 只回傳版本與變更摘要。

辨識是依線索推測。支援常見的 Python、JavaScript、Go、Rust、JVM、.NET 等專案，無法辨識時仍可由 Agent 查證。每次另外讀取最多 100 份依賴清單，每份上限 512 KiB，總量約 32 MiB。用 `--focus` 指定優先目錄，查看 `project_context.coverage` 和 `signals.total` 確認省略範圍。

## CLI 指令與參數

在要分析的 Git 專案內執行，結果會以 JSON 顯示。以下範例假設 `repo-context-review` 在 PATH 內。否則請改用 Skill `bin/` 資料夾裡那份的完整路徑，例如 `~/.agents/skills/repo-context-review/bin/repo-context-review`。

```bash
repo-context-review review --worktree --focus src/fim --term retarget
```

這行指令會比對 HEAD 和工作區已追蹤的變更，優先檢查 `src/fim`，並在從 diff 找到的搜尋詞之外，加查 `retarget`。其他目錄的呼叫端仍可能出現在結果中。若目前沒有變更，想直接查現有程式碼，請用 `trace`。

```bash
repo-context-review trace retarget --focus src/fim
repo-context-review review --base origin/main --head HEAD --focus src/fim --term retarget --term retarget_id --limit 60
```

### 指令

| 指令 | 用途 |
|---|---|
| `map` | 列出主要目錄、可能的程式入口與文件。 |
| `trace NAME` | 找出符號、事件或欄位的引用位置，以及 Python、TypeScript、JavaScript、Go、Rust 可能的呼叫端。 |
| `review` | 比對變更。必須從 `--base REF`、`--staged`、`--worktree` 三者中選一個。 |
| `install user` | 將 Skill 安裝到個人家目錄，供 Codex 和 Claude Code 在所有專案使用。 |
| `install project` | 將 Skill 安裝到目前的 Git 根目錄，供兩個工具在該專案使用。 |
| `diagram [FILE]` | 把報告裡的 Mermaid 圖用文字畫在終端機。見[畫出圖表](#畫出圖表)。 |
| `check-draft [FILE]` | 發出前檢查 PR summary 或 code review 草稿是否符合發文格式。見[發出前檢查草稿](#發出前檢查草稿)。 |
| `kb-check [FILE]` | 檢查選用知識庫服務的回覆（讀 FILE 或標準輸入），印出 Agent 可以用的部分；每種失敗都變成一個缺口。完全離線，不讀設定檔也不讀 token。見 [CLI 契約](docs/reference/json-and-cli.zh-TW.md#kb-check)。 |
| `list-profiles [DIR]` | 用 JSON 印出每份設定檔和它的 `repository:`、`researched:` 值，不連網。讀的位置跟 `review` 一樣，或讀 `DIR/references/projects`。見 [CLI 契約](docs/reference/json-and-cli.zh-TW.md#list-profiles)。 |
| `sync-profiles [DIR]` | 把 repo-context-review checkout（預設為目前的 Git 根目錄）的 `references/projects/secrets/` 私有設定檔複製到兩個使用者安裝目錄。見[貢獻指南](CONTRIBUTING.zh-TW.md#文件)。 |

### Agent 指令

這些指令是請 Agent 執行的，例如 `/repo-context-review research https://github.com/owner/repo`，不是 binary 的子指令。只有這些請求會改動檔案。binary 本身不連網；會連網的只有 `upgrade`，以及 `suggest-rules`、`research`、`refresh` 用唯讀 `gh` 讀資料的部分；另外，設定好知識庫之後，`bin/repo-context-review-kb` 每次 map、trace、review 都會查詢知識庫。

| 指令 | 用途 |
|---|---|
| `upgrade [TAG] [--force]` | 安裝最新 release，或指定 tag 的版本。見[安裝](#安裝)裡的**升級**。 |
| `sync-profiles [DIR]` | 執行上表的 `sync-profiles` 子指令。 |
| `suggest-rules <repo-url> [count]` | 讀最近開的、已 merge 的 150 個 PR（或 `count` 個）上的 review 意見，把至少在兩個 PR 被採納、但還沒有規則涵蓋的要求寫成 `pending` 規則草稿。只加到既有的設定檔，而且只寫入你接受的規則。 |
| `research <repo-url> [expose]` | 根據 repo 的規則檔、暫存 clone 的程式碼地圖和 review 紀錄，建立新的設定檔。預設是私有的（`references/projects/secrets/`）；加上 `expose` 才寫成公開的，而且 repo 必須是公開的。只寫入你同意的內容，不覆寫既有的設定檔。設定檔標頭會用 `researched:` 標籤記下研究時的 commit 和日期。 |
| `refresh <repo-url>` 或 `refresh --all` | 讓一份或全部設定檔跟上它的 repo：拿 `researched:` 的 commit 跟預設分支比對，沒落後就略過；落後的設定檔重新研究成草稿，只整理之後 merge 的 PR，重新檢查每個連結，每份設定檔給一份 diff。只寫入你同意的變更，再更新 `researched:`。想定期檢查，就在自己的電腦上用 `launchd` 或 `cron` 每週執行 `bin/repo-context-review-stale-profiles`，不要排成雲端服務，見[定期檢查](references/profiles.md#定期檢查)。 |

Agent 的執行步驟見[維護專案設定檔](references/profiles.md#維護專案設定檔)。

### 參數

| 參數 | 適用指令 | 說明 |
|---|---|---|
| `--focus PATH` | `map`、`trace`、`review` | 優先檢查一個檔案或目錄。路徑從 Git 根目錄算起，其他路徑仍會納入搜尋。 |
| `--term TEXT` | `map`、`trace`、`review` | 加入區分大小寫的搜尋詞，按字面比對。可重複指定。只搜 `retarget` 不會命中 `retarget_id`，想查兩者就各加一次。 |
| `--limit N` | `map`、`trace`、`review` | 多數清單最多顯示 N 筆，預設 24，可填 1–200。變更檔案清單的顯示上限最低為 50 筆。調高此值不會擴大掃描範圍。 |
| `--plan LEVEL` | `map`、`trace`、`review` | `basic`（預設）或 `advanced`。`basic` 的輸出跟不帶這個 flag 時完全相同。`advanced` 會在 JSON 加上 `"plan": "advanced"`，`review` 另外加上從本機 `git log` 找出的 `prior_reverts_for_changed_paths`；之後的版本會再加入只用本機資料的檢查。 |
| `--ticket URL` | `review` | 加入這次變更要符合的 ticket。每個網址各加一次，最多 10 個。只接受不含帳密的 `http`、`https` 網址。由 Agent 用瀏覽器讀取，CLI 不會去抓。 |
| `--profile PATH` | `review` | 只讀這一份設定檔，列出其中涵蓋這次變更的規則；不再依 Git remote 比對設定檔的 `repository:` 行。路徑從目前目錄算起。 |
| `--kb-request` | `map`、`trace`、`review` | 印出給選用知識庫服務的請求，取代報告。沒有受信任的設定檔時印出 `{"enabled": false}`。binary 不會連線，也不會讀 token 檔。見 [`--kb-request`](docs/reference/json-and-cli.zh-TW.md#--kb-request)。 |
| `--status N` | `kb-check` | 回覆的 HTTP 狀態碼。 |
| `--transport-error CODE` | `kb-check` | 傳輸層沒拿到回覆時的結束碼（1 到 255）。有這個旗標就不讀回覆內容。 |
| `--request FILE` | `kb-check` | 這份回覆對應的請求本文。回覆要跟它的 `revision`、`repo`、`as_of`、`max_excerpt_chars` 相符：屬於其他 repository 的項目會被丟掉（`repo` 有寫但欄位不全會以 2 結束）；有 `as_of` 時，項目在該時間點必須已記錄且有效（`recorded_at`、`valid_from` 不晚於它，有 `valid_to` 的話要晚於它）；`valid_to` 早於 `valid_from` 的項目一律丟掉。這個和 `--revision` 要給一個。 |
| `--revision SHA` | `kb-check` | 沒有 `--request` 時，直接給請求用的 revision 完整 SHA。 |
| `--use AUDIENCE` | `kb-check` | `internal`（預設）或 `outward`：這份回覆是哪一個請求的。 |
| `--base REF` | `review`、`check-draft` | 從 REF 與指定版本的共同祖先，比到指定版本，不含本機尚未提交的修改。請將 `origin/main` 換成實際的合併目標。`check-draft` 要帶共同祖先的完整 SHA，名稱也會到那裡找。 |
| `--head REF` | `map`、`trace`、`review --base`、`check-draft` | 指定分支、標籤或 commit。省略時，map 和 trace 讀取工作區已追蹤檔案，分支審查則比到 HEAD。`check-draft` 一定要帶審查的 commit 的完整 SHA。 |
| `--staged` | `review` | 從 HEAD 比到暫存區，排除尚未暫存的修改。 |
| `--worktree` | `review` | 從 HEAD 比到工作區已追蹤的檔案，包含已暫存和未暫存的修改。 |
| `--ascii` | `diagram` | 只用 ASCII 字元繪圖，不用框線字元。 |
| `--kind KIND` | `check-draft` | 一定要帶。`summary` 或 `review`，指檔案是哪一份本文。見[發出前檢查草稿](#發出前檢查草稿)。 |
| `--kb FILE` | `check-draft` | `repo-context-review-kb` 輸出存成的檔案。草稿重複或連到知識庫傳回的項目時不會通過。要放在草稿檔前面，草稿檔維持最後一個。 |
| `-h`、`--help` | 所有指令 | 顯示用法後結束。 |
| `-V`、`--version` | 所有指令 | 顯示版本後結束。 |

`--head` 不能和 `--staged` 或 `--worktree` 一起用。工具不分析未追蹤檔案的內容，也不會自動更新遠端分支。每個搜尋詞最長 200 個字元。合併 `trace` 名稱、手動指定的詞和從 diff 擷取的詞後，會依序取前 32 個不重複的詞。

### 畫出圖表

`diagram` 把報告裡的 Mermaid 圖用文字畫出來，不需要 Markdown 預覽器就能在終端機看。它讀 FILE；省略 FILE 或寫 `-` 時讀標準輸入。輸入可以是單一一張圖的原始碼，也可以是含有 `mermaid` 程式碼區塊的 Markdown 檔，所有區塊會依序畫出。它只讀輸入、只輸出，不寫檔，不需要網路或 Git 專案。

```bash
repo-context-review diagram report.md
printf 'graph LR\n  A[Start] --> B[End]\n' | repo-context-review diagram --ascii
```

只畫 `flowchart`/`graph`、`sequenceDiagram`、`erDiagram`，其他種類以 exit 1 結束。圖一大，繪圖引擎會明顯變慢，所以 CLI 會先計數，超過下列上限就在 stderr 印出訊息並以 exit 1 結束：flowchart 超過 40 個節點、50 條邊或 12 個 subgraph；sequence diagram 超過 20 個參與者，或訊息加 note 超過 100 則；ER 圖超過 30 個實體或 60 個關係；輸入超過 64 KiB；`mermaid` 區塊超過 10 個。語法採寬鬆解析：只要繪圖引擎畫得出來就輸出，即使 Mermaid 本身會拒絕。Sequence diagram 不受終端機寬度限制，可能很寬，窄的終端機會折行。

### 發出前檢查草稿

`check-draft` 在 Agent 發出之前，檢查 PR summary 或 code review 本文是不是符合[寫作指引](references/writing.md#發到-pr-上的內容)的格式。通過時不輸出任何內容，以 exit 0 結束；沒通過時每個問題印一行，以 exit 1 結束。`--head` 是審查的 commit 的完整 SHA，Assessed commit 和 Reviewed commit 的連結都必須指到它。每份本文的最後一行必須是對應種類和這個 SHA 的隱藏標記，`<!-- repo-context-review summary sha=<SHA> -->` 或 `<!-- repo-context-review review sha=<SHA> -->`，沒有的話就不會通過。審查 PR 時也要帶 `--base`，值是 merge base 的完整 SHA（review JSON 的 `old`），變更刪掉的名稱也會到那裡找。它只檢查格式，不檢查內容對不對。另外，Fix prompt 以外用 backtick 包起來的名稱或路徑，如果在你執行它的 repository 裡審查的 commit 找不到，它會印出 warning，但不會因此不通過。帶 `--kb FILE`（`repo-context-review-kb` 輸出存成的檔案）時，草稿只要寫出知識庫的 evidence ID 或 gap 代碼、連到或提到知識庫的項目，或照抄項目內容（連續 8 個英文字或 12 個中文字，或像金鑰的值），就不會通過，只有 `--head` 或 `--base` 裡一模一樣的文字例外。這時草稿也只能是純 Markdown：隱藏標記和不帶屬性的排版標籤以外的 HTML、大部分字元參照、空連結、看不見的字元和雙向控制字元、拉丁字母混用其他文字的字，以及連到非 ASCII host 的連結，都會被擋。它抓得到照抄，抓不到改寫。見 [`check-draft`](docs/reference/json-and-cli.zh-TW.md#check-draft)。

```bash
repo-context-review check-draft --kind summary --head 3f1c9a7e5b2d4f6081a3c5e7b9d1f3a5c7e9b1d3 --base 9c2e4a6b8d0f1e3a5c7b9d2f4a6c8e0b1d3f5a7c summary.md
repo-context-review check-draft --kind review --head 3f1c9a7e5b2d4f6081a3c5e7b9d1f3a5c7e9b1d3 --base 9c2e4a6b8d0f1e3a5c7b9d2f4a6c8e0b1d3f5a7c review.md
```

Skill 規定 Agent 只能發通過檢查的本文，而且檢查和發出要寫在同一個指令。想讓 Claude Code 在你的電腦上強制做到，可以另外裝下面這個 `PreToolUse` hook（可選）。它看 `gh` 指令送出的本文開頭來決定，不管是哪個指令送的（`gh pr comment`、`gh issue comment`、`gh pr review`，或帶 `-F body=@FILE`、`--input FILE`、GraphQL `body:` 的 `gh api`）。本文第一個非空白行以 `### PR summary` 或 `### Code review` 開頭時，除非同一串 `&&` 指令裡，前面的步驟已經對同一個檔案跑過 `repo-context-review check-draft`，否則會被擋下。`&&` 後面換行，或行尾用反斜線接到下一行，都還算同一串；`summary.md` 和 `./summary.md` 算同一個檔案。hook 只讀 `gh` 指令本身的參數，同一個 pipeline 裡的 `grep -F`、`awk -F` 不算；`gh` 不是第一個字時，例如 `id=$(gh api …)`、`timeout 60 gh …` 或 `if gh …; then`，會讀整個指令。只出現在引號裡的 `gh`，例如 commit message 或 `grep` 的搜尋字串，算一般文字，不會讀；但在 `$( )`、反引號裡，或 `bash -c`、`eval` 要執行的字串裡，還是會讀。`repo-context-review check-draft` 要單獨作為 `&&` 前面的那一步才算檢查過；如果後面接了 pipe，檢查失敗也擋不住發出。接在 `;`、`||`、`&` 或換行後面的發出，不算前面檢查過；但發出後面接的備援指令沒關係，例如 `check-draft … FILE && gh … FILE || echo failed`。用 `"$(cat FILE)"`、`"$(cat < FILE)"` 或 `"$(< FILE)"` 讀進來的本文，算是從 FILE 送出。相對路徑會從開頭的 `cd DIR &&` 切換後的目錄讀。hook 讀不到的本文檔案，例如放在變數裡的路徑、同一個指令才寫出來的檔案，或 hook 追不到的 `cd` 之後的相對路徑，除非同一串指令檢查過，否則也會被擋下；請在 repo 根目錄執行 `gh`，並用 hook 讀得到的路徑。這種本文如果直接寫在指令裡（`--body`、`-b`、`-f body=…` 或 heredoc），或放在 JSON `--input` 檔案的 `body` 裡，會被擋下並提示改用 Markdown 檔案、以 `-F body=@FILE` 送出，因為 `check-draft` 只讀 Markdown。要帶 inline comment 的 review，提示會說明怎麼用 `-f 'comments[][path]=…'` 欄位送出，或用 `jq --rawfile` 從檢查過的檔案組出 JSON。其他欄位（例如 GraphQL 的 `query`）不算本文。沒有 heredoc、從 stdin 傳給 `--body-file -` 的本文（例如 `printf … | gh pr comment 1 --body-file -`）hook 讀不到，會直接放行。其他本文都會放行：回覆、issue comment、inline review comment，以及只帶 `event` 的送出。需要 bash 和 `jq`；沒有 `jq` 時一律放行。存成 `~/.claude/hooks/rcr-check-draft.sh` 並加上執行權限：

```bash
#!/usr/bin/env bash
# Claude Code PreToolUse hook (matcher: Bash). A gh command whose body starts with
# `### PR summary` or `### Code review` must send it from a Markdown file that the same command
# checks first: `repo-context-review check-draft ... FILE && gh ... FILE`. A body file the hook
# cannot read is blocked unless the same command checks it. Other bodies go through.
set -euo pipefail
command -v jq >/dev/null || exit 0
input=$(cat)
cmd=$(jq -r '.tool_input.command // ""' <<<"$input")
dir=$(jq -r '.cwd // ""' <<<"$input")
gh_re='(^|[^[:alnum:]_.-])gh[[:space:]]'
[[ $cmd =~ $gh_re ]] || exit 0
nl=$'\n'
# Where relative paths start, or `?N` after a cd the hook cannot follow.
base=$PWD
if [[ -n $dir ]]; then
  if cd "$dir" 2>/dev/null; then base=$PWD; else base='?0'; fi
fi
lost=0
# A backslash before a new line joins the two lines.
cmd=${cmd//"\\$nl"/ }
cd_re="(^|[;|&({$nl])[[:space:]]*(cd|pushd|popd)([[:space:]]|\$)"

# Splits $1 into $pieces at each | ; & and new line outside quotes; $seps[i] is the character
# between $pieces[i] and $pieces[i+1]. The & of a redirection such as 2>&1 or &> does not split.
# An unclosed quote counts as a plain character.
split() {
  local t=$1 tok cur=
  local re="^([^\"'\\\\<>|;&$nl]+|\\\\.|'[^']*'|\"([^\"\\\\]|\\\\.)*\"|[<>]&|&>)"
  pieces=()
  seps=()
  while [[ -n $t ]]; do
    if [[ $t =~ $re ]]; then
      tok=${BASH_REMATCH[0]}
    else
      tok=${t:0:1}
      if [[ "|;&$nl" == *"$tok"* ]]; then
        pieces+=("$cur")
        seps+=("$tok")
        cur=
        t=${t:1}
        continue
      fi
    fi
    cur+=$tok
    t=${t:${#tok}}
  done
  pieces+=("$cur")
}

# Whether the simple command $1 runs gh; its arguments go into $args.
gh_args() {
  local t=$1
  while :; do
    t=${t#"${t%%[![:space:]\(\{\!]*}"}
    read_word "$t"
    case $word in
      [[:alpha:]_]*=* | command | env | exec | time) t=$after ;;
      gh | */gh)
        args=$after
        return 0
        ;;
      *) return 1 ;;
    esac
  done
}

# Whether $pieces[$1] starts a new command whose run does not depend on what came before it in
# the step: it follows ; & || or a new line, not a pipe.
starts_anew() {
  local i=$1
  ((i > 0)) || return 1
  [[ ${seps[i - 1]} != '|' || -z ${pieces[i - 1]//[[:space:]]/} ]]
}

# Counts FILE as checked when $1 is `repo-context-review check-draft ... FILE` itself, so that
# its exit status decides whether the chain goes on.
credit() {
  read_word "${1#"${1%%[![:space:]]*}"}"
  [[ $word == repo-context-review || $word == */repo-context-review ]] || return 0
  read_word "${after#"${after%%[![:space:]]*}"}"
  [[ $word == check-draft ]] || return 0
  last_word "$after"
  [[ -z $last ]] || checked+=$(norm "$last")$nl
}

heading() { [[ $1 == '### PR summary'* || $1 == '### Code review'* ]]; }

# $cmd with each heredoc's text left out, so quotes and separators in it are not read as shell.
# Only a first line that starts with a heading stays, for the inline check. A << inside quotes
# is text, except inside "$( )". A heredoc whose closing line never comes hides nothing.
code_of() {
  local t=$cmd tok d p
  local re="^([^\"'\\\\<)$nl]+|\\\\.|'[^']*'|\"([^\"\\\\]|\\\\.)*\"|<<-?[[:blank:]]*('[^']*'|\"[^\"]*\"|[^[:space:];&|<>()\"'])*)"
  local -a delims=()
  code=$cmd
  [[ $cmd == *'<<'* ]] || return 0
  code=
  while [[ -n $t ]]; do
    case $t in
      \"\$\(* | \)\"*) tok=${t:0:2} ;;
      *) if [[ $t =~ $re ]]; then tok=${BASH_REMATCH[0]}; else tok=${t:0:1}; fi ;;
    esac
    t=${t:${#tok}}
    code+=$tok
    if [[ $tok == '<<'* ]]; then
      # <<-WORD is kept as -WORD; quotes in WORD only stop expansion and may hold spaces.
      d=${tok#<<}
      d=${d//[\"\'\\]/}
      p=
      if [[ $d == -* ]]; then p=- d=${d#-}; fi
      d=$p${d#"${d%%[![:blank:]]*}"}
      [[ -z ${d#-} ]] || delims+=("$d")
    elif [[ $tok == "$nl" ]]; then
      if ((${#delims[@]})); then
        for d in "${delims[@]}"; do skip_heredoc "$d" || break; done
        delims=()
      fi
      if [[ $t != *'<<'* ]]; then
        code+=$t
        return 0
      fi
    fi
  done
}

# $1 with quoted text left out as _, so a gh in a message or a grep pattern is not read as a
# command. A string that can run, one with $( ) or ` or one after -c or eval, stays. Sets $bare.
unquoted() {
  local t=$1 tok prev=
  local re="^([^\"'\\\\[:space:]]+|[[:space:]]+|\\\\.|'[^']*'|\"([^\"\\\\]|\\\\.)*\")"
  bare=
  while [[ -n $t ]]; do
    if [[ $t =~ $re ]]; then tok=${BASH_REMATCH[0]}; else tok=${t:0:1}; fi
    t=${t:${#tok}}
    case $tok in
      [[:space:]]*) ;;
      \'?* | \"?*)
        [[ $prev == -*c || $prev == eval || $tok == \"*\$\(* || $tok == \"*\`* ]] || tok=_
        prev=$tok
        ;;
      *) prev=$tok ;;
    esac
    bare+=$tok
  done
}

# Moves $t past the heredoc text that closes with the line $1 (-WORD: tab-indented WORD),
# keeping in $code only a heading on its first non-blank line and the closing line.
skip_heredoc() {
  local d=${1#-} n=0 first=true line pad
  while IFS= read -r line; do
    n=$((n + ${#line} + 1))
    [[ $1 != -* ]] || line=${line#"${line%%[!$'\t']*}"}
    if [[ $line == "$d" ]]; then
      code+=$d$nl
      t=${t:n}
      return 0
    fi
    pad=${line%%[![:space:]]*}
    if $first && ((${#pad} < ${#line})); then
      first=false
      line=${line:${#pad}}
      if heading "$line"; then code+=${line%%[\"\'\\]*}$nl; fi
    fi
  done <<<"$t"
  return 1
}

# Drops what comes before inline body text: quotes, $(, blank lines and a `cat <<EOF` line.
lead() {
  local t=$1
  while [[ -n $t ]]; do
    case $t in
      '\n'*) t=${t:2} ;;
      [[:space:]\\\"\'\$\(]*) t=${t:1} ;;
      cat*) [[ ${t%%"$nl"*} == *'<<'* && $t == *"$nl"* ]] || break; t=${t#*"$nl"} ;;
      *) break ;;
    esac
  done
  printf '%s' "$t"
}

# Reads the shell word at the start of $1 into $word, quotes removed and nothing evaluated,
# and what follows it into $after. An unquoted ) or backtick that closes the $( ) or backticks
# the word is in ends the word and stays in $after; an odd $ticks means the word is inside
# backticks. A $( or backtick that opens a substitution stays in the word, which then has $ or `
# in it and cannot be read as a file.
read_word() {
  local t=$1 part
  word=
  while [[ -n $t ]]; do
    case $t in
      [[:space:]]*) break ;;
      [\"\']*)
        part=${t:0:1}
        t=${t:1}
        word+=${t%%"$part"*}
        if [[ $t == *"$part"* ]]; then t=${t#*"$part"}; else t=; fi
        ;;
      \`*)
        ((ticks % 2 == 0)) || break
        word+=\`
        t=${t:1}
        ;;
      *)
        part=${t%%[[:space:]\"\'\)\`]*}
        word+=$part
        t=${t:${#part}}
        [[ $t != \)* ]] || break
        ;;
    esac
  done
  after=$t
}

# Sets $ticks to the number of backticks in $1 that open or close a substitution: not escaped
# and not inside single quotes.
count_ticks() {
  local t=$1 tok dq=false
  local re="^([^\"'\\\\\`]+|\\\\.)" sq="^'[^']*'"
  ticks=0
  while [[ -n $t ]]; do
    if [[ $t =~ $re ]] || { ! $dq && [[ $t =~ $sq ]]; }; then
      tok=${BASH_REMATCH[0]}
    else
      tok=${t:0:1}
    fi
    case $tok in
      \") if $dq; then dq=false; else dq=true; fi ;;
      \`) ticks=$((ticks + 1)) ;;
    esac
    t=${t:${#tok}}
  done
}

# The last word of $1, quotes removed.
last_word() {
  local t=$1
  last=
  while :; do
    t=${t#"${t%%[![:space:]\)\`]*}"}
    [[ -n $t ]] || return 0
    read_word "$t"
    last=$word
    t=$after
  done
}

# The path $1 names, made absolute from $base with . and .. removed. Nothing is evaluated.
norm() {
  local p=$1 part r=
  local -a parts
  case $p in
    \~) p=${HOME:-} ;;
    \~/*) p=${HOME:-}/${p#\~/} ;;
    /*) ;;
    *) p=$base/$p ;;
  esac
  IFS=/ read -r -a parts <<<"$p"
  for part in "${parts[@]}"; do
    case $part in
      '' | .) ;;
      ..) r=${r%/*} ;;
      *) r+=/$part ;;
    esac
  done
  printf '%s' "${r:-/}"
}

# Follows a `cd DIR` that starts the segment. After any other cd, such as one with an option,
# relative paths cannot be read.
follow_cd() {
  local s=$1
  if [[ $s == cd[[:space:]]* ]]; then
    s=${s#cd}
    read_word "${s#"${s%%[![:space:]]*}"}"
    if [[ -n $word && $word != -* && $word != *[\$\`*?]* && ! $after =~ $cd_re ]]; then
      base=$(norm "$word")
      return
    fi
  fi
  if [[ $1 =~ $cd_re ]]; then
    lost=$((lost + 1))
    base="?$lost"
  fi
}

# Reads the FILE of an inline body `"$(cat FILE)"`, `"$(cat -- FILE )"`, `"$(cat < FILE)"` or
# `"$(< FILE)"` into $word.
subst_file() {
  local t=${1#\"} c=false
  case $t in
    \$\(cat[[:space:]]*) t=${t#\$\(cat} c=true ;;
    \$\(\<*) t=${t#\$\(\<} ;;
    *) return 1 ;;
  esac
  t=${t#"${t%%[![:space:]]*}"}
  if $c && [[ $t == '<'[!\<]* ]]; then
    t=${t#\<}
    t=${t#"${t%%[![:space:]]*}"}
  fi
  [[ $t != '<'* ]] || return 1
  read_word "$t"
  if $c && [[ $word == -- ]]; then read_word "${after#"${after%%[![:space:]]*}"}"; fi
  t=${after#"${after%%[![:space:]]*}"}
  [[ -n $word && $t == ')'* ]]
}

# The first character that is not blank in the file.
first_char() {
  local line
  while IFS= read -r line || [[ -n $line ]]; do
    line=${line#"${line%%[![:space:]]*}"}
    if [[ -n $line ]]; then
      printf '%s' "${line:0:1}"
      return
    fi
  done <"$1"
}

# Whether the first non-blank line of the file starts with one of the headings.
file_heading() {
  local line
  while IFS= read -r line || [[ -n $line ]]; do
    line=${line%$'\r'}
    [[ $line =~ ^[[:space:]]*$ ]] && continue
    heading "$line"
    return
  done <"$1"
  return 1
}

# Looks at every body the arguments $1 of one gh command send. $2 is true for `gh pr` and
# `gh issue`, where a bare `-F FILE` is the body file; for gh api, -F always has name=value.
scan() {
  local s=$1 flag file value path b byfile ticks
  local re='(^|[[:space:]{,(])((--body-file|--input|--body|-b|-F|-f|--field|--raw-field)([[:space:]]*=|[[:space:]]+|$)|body:)'
  while [[ $s =~ $re ]]; do
    flag=${BASH_REMATCH[3]:-body:}
    s=${s#*"${BASH_REMATCH[0]}"}
    count_ticks "${1:0:${#1}-${#s}}"
    read_word "$s"
    file=
    byfile=true
    value=$s
    case $flag in
      --body-file | --input) file=$word ;;
      --body | -b | body:) byfile=false ;;
      *)
        if [[ $word != *=* ]]; then
          [[ $flag == -F && $2 == true ]] || continue
          file=$word
        elif [[ ${word%%=*} != body ]]; then
          continue
        elif [[ ${word#*=} == @* && ($flag == -F || $flag == --field) ]]; then
          file=${word#*=@}
        else
          byfile=false
          value=${s#*=}
        fi
        ;;
    esac
    if ! $byfile; then
      if subst_file "$value"; then
        file=$word
      else
        if heading "$(lead "$value")"; then inline=true; fi
        continue
      fi
    fi
    if [[ -z $file ]]; then
      # No file name in the command, as with xargs.
      unreadable+=("the file after $flag")
      continue
    fi
    if [[ $file == - ]]; then
      # The body comes from stdin: only a heredoc in the command can be read.
      if [[ $cmd == *'<<'*"$nl"* ]]; then
        value=${cmd#*<<}
        if heading "$(lead "${value#*"$nl"}")"; then inline=true; fi
      fi
      continue
    fi
    path=$(norm "$file")
    if [[ $path == '/?'* || ! -r $path ]]; then
      # A variable, a cd the hook cannot follow, or a file the command writes first.
      [[ $checked == *"$nl$path$nl"* ]] || unreadable+=("$file")
      continue
    fi
    if [[ $flag == --input && $(first_char "$path") == '{' ]]; then
      b=$(jq -r '.body // empty' "$path" 2>/dev/null || true)
      if heading "${b#"${b%%[![:space:]]*}"}"; then json=true; fi
      continue
    fi
    file_heading "$path" || continue
    [[ $checked == *"$nl$path$nl"* ]] || unchecked+=("$file")
  done
}

ticks=0
inline=false
json=false
unchecked=()
unreadable=()
checked=$nl
code_of
rest=$code
while :; do
  seg=${rest%%&&*}
  # A new line right after && still belongs to the chain.
  seg=${seg#"${seg%%[![:space:]]*}"}
  follow_cd "$seg"
  split "$seg"
  n=${#pieces[@]}
  for ((i = 0; i < n; i++)); do
    # After ; & || or a new line outside quotes, a post no longer depends on an earlier check.
    if starts_anew "$i"; then checked=$nl; fi
    el=${pieces[i]}
    # Only gh's own words are read, not those of a grep or awk in the same pipeline. A part
    # with gh further in, as in $(gh ...), timeout 60 gh or if gh, is read whole, unless that
    # gh is only text inside quotes.
    if gh_args "$el"; then
      issue=false
      if [[ $args =~ ^[[:space:]]*(pr|issue)[[:space:]] ]]; then issue=true; fi
      scan "$args" "$issue"
    elif [[ $el =~ $gh_re ]] && unquoted "$el" && [[ $bare =~ $gh_re ]]; then
      issue=false
      if [[ $bare =~ ${gh_re}[[:space:]]*(pr|issue)[[:space:]] ]]; then issue=true; fi
      scan "$el" "$issue"
    fi
  done
  # The check counts only as the whole command right before &&, not after a pipe or ||.
  if ((n == 1)) || [[ ${seps[n - 2]} != '|' ]]; then credit "${pieces[n - 1]}"; fi
  [[ $rest == *'&&'* ]] || break
  rest=${rest#*&&}
done

fix="repo-context-review check-draft --kind summary|review --head <SHA> --base <SHA> FILE && gh ... FILE"
if $inline; then
  echo "A PR summary or code review sent inline cannot be checked. Save it to a file and send it with:" >&2
  echo "$fix" >&2
  exit 2
fi
if $json; then
  echo "A PR summary or code review inside a JSON request cannot be checked. Send the body from the checked Markdown file and inline comments as fields:" >&2
  echo "repo-context-review check-draft --kind review --head <SHA> --base <SHA> review.md && gh api repos/OWNER/REPO/pulls/N/reviews -F body=@review.md -f event=COMMENT -f 'comments[][path]=PATH' -F 'comments[][line]=LINE' -f 'comments[][body]=TEXT'" >&2
  echo 'or build the JSON from the checked file:' >&2
  echo "repo-context-review check-draft --kind review --head <SHA> --base <SHA> review.md && jq -n --rawfile body review.md '{body: \$body, event: \"COMMENT\", comments: [...]}' | gh api repos/OWNER/REPO/pulls/N/reviews --input -" >&2
  exit 2
fi
if ((${#unchecked[@]})); then
  echo "${unchecked[0]} is a PR summary or code review. Check it first, then && send it:" >&2
  echo "$fix" >&2
  exit 2
fi
if ((${#unreadable[@]})); then
  echo "Cannot read ${unreadable[0]}, so the hook cannot tell whether it is a PR summary or code review. Run gh from the repository root with a path the hook can read, or check the file first:" >&2
  echo "$fix" >&2
  exit 2
fi
```

再註冊到 `~/.claude/settings.json`：

```json
{
  "hooks": {
    "PreToolUse": [
      { "matcher": "Bash",
        "hooks": [{ "type": "command", "command": "~/.claude/hooks/rcr-check-draft.sh" }] }
    ]
  }
}
```

這個 hook 只是單台電腦上的防護，不是資安控制。它把指令當文字比對，本文檔案也只看第一行，能擋下「沒檢查就發」這種常見錯誤，但無法證明發出去的內容就是檢查過的檔案。每個安裝都會有的是 `check-draft` 和 skill 的規則。

### 其他範例

```bash
repo-context-review map
repo-context-review trace "order.created" --head HEAD
repo-context-review review --staged
repo-context-review review --worktree --focus services/orders --term order_id
```

## 限制與資料處理

Python、TypeScript、JavaScript、Go、Rust 用 tree-sitter 找呼叫候選，最多追兩層（`call_candidates_hop_1`、`call_candidates_hop_2`）。其他語言以文字和宣告位置為主。Rust 會解析 `use` 別名和 `crate::`、`self::`、`super::`、`Self::` 路徑；巨集裡的呼叫（`println!`、`assert_eq!`）和透過泛型或 `dyn` 的 trait 派發不會追。無法解析的檔案會計入 `parse_errors`。匯入別名、動態派發、事件綁定和實際環境設定都需要再確認。下結論前先看 `coverage`、`shallow` 與各項結果的 `total`。[研究筆記與掃描上限](docs/guides/review-workflow.zh-TW.md)。JSON 欄位和參數遵守有版本政策的[契約](docs/reference/json-and-cli.zh-TW.md)。

分析程式在本機執行，不呼叫模型 API。請在信任的 Git 專案執行，Git 可能因為 filter 或缺少物件而呼叫外部程式或連線。Agent 讀取的內容（包括用 `--ticket` 開啟的 ticket 頁面）仍可能送到設定的模型。不要傳 query string 帶有 token 的 ticket 網址。檔名排除規則無法保證濾掉所有機密資訊。

## 測試

在本專案根目錄執行 `make check`，會跑 `cargo test --locked`、`cargo fmt --check`、clippy 和 `cargo deny check`。測試會建立暫時的 Git 專案，並使用獨立的家目錄。

## 參與貢獻

執行檢查和送出修改的方式見 [CONTRIBUTING.zh-TW.md](CONTRIBUTING.zh-TW.md)。回報弱點請依照 [SECURITY.md](SECURITY.md)。這個專案遵守[行為準則](CODE_OF_CONDUCT.md)，並以 [MIT 授權](LICENSE)釋出。
