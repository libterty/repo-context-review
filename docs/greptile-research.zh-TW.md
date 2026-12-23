# Greptile 進階審查多做了什麼，這個 skill 能搬哪些

[English](greptile-research.md) · [設計筆記](research.zh-TW.md) · [安裝與指令](../README.zh-TW.md)

[#65](https://github.com/libterty/repo-context-review/issues/65) 的研究結果，2026-12-23 查證，只用公開資料：Greptile 官方文件、blog、changelog、公開演講的報導、Anthropic 客戶案例，以及公開 PR 上 `greptile-apps[bot]` 的 comment。沒有用私有 API、沒有註冊、沒有繞過登入、沒有反編譯。每項說法都標 **已證實**（有公開來源，附連結）或 **推測**（我們從來源推論，沒有證據）。輸出格式（圖、Confidence Score、P0 到 P2）屬於 [#64](https://github.com/libterty/repo-context-review/issues/64)，這裡只在能說明進階審查怎麼運作時才提到。

## 結論

1. **Greptile 沒有公開 Plus、Apex 內部跟 Base 差在哪。** 唯一的技術說法是較高 tier「more time to run subagents and tasks in parallel」。agent 數、模型、步數都沒公開，再多的說法都是推測。
2. **有三個做法不用架服務也能搬到本機唯讀的 skill：** 把審查拆成多個假設、每個假設分開查證；依變更決定要查多深；每次審查都讀這個 repo 過去的 revert 和事故。前兩項只要改 SKILL.md，第三項要在 binary 加一小段，仍然只讀本機資料。
3. **需要託管服務的部分搬不過來：** 由服務持續更新的預建 graph、從 👍/👎 學習、TREX 在 sandbox 跑 app、自動核准。這些要架服務、上傳程式碼、執行待審程式或寫入 PR，本專案不做。
4. **binary 這一側適合用 `--plan basic|advanced` 承接。** `basic` 是預設，輸出逐位元組不變；`advanced` 只加本機資料算出的 key。依[版本政策](research.zh-TW.md#版本政策)屬於 minor 變更。
5. **實驗 A（拆假設審查）沒有做。** 它要跑好幾次完整審查、每個假設各用一個 agent，超出這個 PR 的範圍。它是後續 R3 的第一步，所以這個 PR 用 `Refs #65`。

## Greptile 功能

| 功能 | 公開資料怎麼說 | 狀態 |
|---|---|---|
| Review tier | Base 1 credit「Thorough code review with full codebase context」、Plus 3 credits「A deeper review for PRs that need extra scrutiny」、Apex 10 credits「Our most intensive review for large, complex PRs」。Auto「picks a tier for each PR from its size, risk, and complexity」。可在 `.greptile/config.json` 設 `"effort"`，或依 label、target branch、路徑、變更檔數設規則（第一條符合的生效）。comment 可以把單次 review 升級，不能降級。Plus 和 Apex 會在 Confidence Score 旁顯示 tier | 已證實：[review tiers](https://www.greptile.com/docs/code-review/review-tiers)、[config reference](https://www.greptile.com/docs/code-review/greptile-config-reference) |
| 較高 tier 做了什麼 | 「each review has more time to run subagents and tasks in parallel」。每個 PR 正確的 P0/P1 數，變更檔 0–10 到 28+：Apex 0.67→2.55、Plus 0.57→1.67、Base 0.42→1.23。沒附樣本數與方法 | 已證實：[Plus and Apex](https://www.greptile.com/blog/introducing-plus-and-apex) |
| Auto tier 分流 | 2026-11-23「Smarter Auto tier routing」依「PR scope and risk」逐次選 tier | 已證實：[changelog](https://www.greptile.com/changelog)。背後的模型未公開 |
| 一個假設一個 agent | v5「spins up a swarm of agents that each explore one hypothesis for a potential bug」，任務範圍窄、平行執行。超過一百萬個 PR 的 A/B 測試：中位審查時間 5:04→2:25，作者處理的 comment 比例 52%→66% | 已證實：[Greptile v5](https://www.greptile.com/blog/greptile-v5)。假設怎麼產生、有沒有獨立的驗證步驟，文章都沒寫 |
| Agent 迴圈與工具 | v3「in a loop」使用 codebase 搜尋與已學到的規則，跨檔案追巢狀呼叫（multi-hop）。建在 Claude Agent SDK 上；有查 codebase context、「semantically similar functions」、git history 的工具；能把 commit 追回原本的 PR；memory 子 agent 讀 coding standard、`claude.md`、Cursor rules；用 hook 確保「every file in a pull request gets examined」；prompt cache 命中率約 90% | 已證實：[v3](https://www.greptile.com/blog/greptile-v3-agentic-code-review)、[Anthropic 客戶案例](https://claude.com/customers/greptile) |
| 模型分流 | 「the right-sized model, both frontier and open source, for each subtask」。用跟寫程式不同家族的模型來審（model inversion），抓到的 bug 約多 10% | 已證實：[how to build a code review agent](https://www.greptile.com/blog/how-to-build-a-code-review-agent)（改寫自 2026 年 10 月 AI Engineer 演講）、[changelog](https://www.greptile.com/changelog) |
| Codebase graph | 註冊時建立：目錄、檔案、函式、class、變數，用呼叫、import、依賴、變數使用連起來。審查時查函式的依賴、所有呼叫端、相似函式 | 已證實：[graph-based context](https://www.greptile.com/docs/how-greptile-works/graph-based-codebase-context)。更新方式和支援語言沒寫 |
| Knowledge base | 每個 repo 一份：索引（架構、詞彙表、檔案地圖）、每個模組和流程一份文件（用途、怎麼連到其他部分、風險區、關鍵檔案），以及過去的 revert、rollback、事故 PR。每次審查都會讀；團隊可以編輯；會依變更持續更新 | 已證實：[knowledge base](https://www.greptile.com/docs/how-greptile-works/knowledge-bases)、[changelog](https://www.greptile.com/changelog)（2026-08-25） |
| 從回饋學習 | 團隊 PR 討論、回覆、👍/👎（只有這兩個會訓練）、比較 PR 首尾 commit 看哪些被處理。同類 comment 被忽略 3 次以上就壓掉，但「Security issues (always flagged)」「Logic errors (never suppressed)」 | 已證實：[memory and learning](https://www.greptile.com/docs/how-greptile-works/memory-and-learning)、[reducing nitpicks](https://www.greptile.com/docs/how-greptile-works/nitpicks)、[training](https://www.greptile.com/docs/code-review/training-the-learning-system) |
| 雜訊控制 | `strictness` 1 到 3（預設 2）；`commentTypes` 可選 `logic`、`syntax`、`style`；`ignorePatterns` | 已證實：[controlling nitpickiness](https://www.greptile.com/docs/code-review/controlling-nitpickiness) |
| 自訂規則 | `rules` 有 `rule`、`id`、`scope` glob、`severity`（`low`/`medium`/`high`），依目錄繼承；另有 `rules.md`；`files.json` 列出審查時要讀的 repo 檔案 | 已證實：[config reference](https://www.greptile.com/docs/code-review/greptile-config-reference) |
| 跨 repo context | `context.repos` 或 Repo Cluster：把其他 repo 唯讀 clone 給審查用 | 已證實：[cross-repo context](https://www.greptile.com/docs/code-review/cross-repo-context) |
| Security Review | 跟一般 review 分開；「uses a threat model to understand what each repository needs to protect」；threat model「in the background」建立，每個 repo 可檢視；Intelligent Routing 可略過「unlikely to introduce a security risk」的 PR；finding 分 P0 到 P2。2026-07-28 的 Security Agent 結合靜態掃描、依賴檢查與 AI exploit 偵測 | 已證實：[overview](https://www.greptile.com/docs/security-review/overview)、[setup](https://www.greptile.com/docs/security-review/setup)、[analytics](https://www.greptile.com/docs/security-review/analytics)、[changelog](https://www.greptile.com/changelog)。threat model 內容與分流邏輯未公開 |
| TREX | 找出 PR 影響到的使用流程，在 sandbox 啟動 app，像使用者一樣操作，回貼結果與錄影。每次 3 credits | 已證實：[TREX](https://www.greptile.com/docs/trex/overview) |
| 自動核准 | 只有「clean 5/5」的審查才核准，受 risk 上限（`low` 到 `critical`）與路徑篩選限制；設定從 base branch 讀 | 已證實：[auto-approve](https://www.greptile.com/docs/code-review/auto-approve-prs)、[config reference](https://www.greptile.com/docs/code-review/greptile-config-reference) |

### 推測

- **推測**：tier 之間主要差在時間預算和平行 agent 數（credit 1:3:10），也許還有每個假設能追幾層。官方只說「more time」。
- **推測**：假設是從 diff 加 graph 查詢產生（例如「這個呼叫端還在傳舊單位」），再由各 agent 證明或推翻。v5 說 false positive 變少，但沒提驗證步驟。
- **推測**：「semantically similar functions」用 embedding。來源只寫了工具名稱，沒寫技術。
- **推測**：Auto 判斷 risk 至少用到它規則設定畫面提供的條件：target branch、路徑、變更檔數。
- **推測**：PR 層級的 `[Low/Medium/High impact]` 標的是變更碰到的範圍，跟有沒有 finding 無關（見下方抽樣）。沒有文件定義它。

### 找過但沒找到

沒有公開演講或訪談說明假設怎麼產生、怎麼查證。AI Engineer 演講（[影片](https://www.youtube.com/watch?v=4UtrRVtUN_g)、[報導](https://www.startuphub.ai/ai-news/artificial-intelligence/2026/greptile-shows-how-not-to-build-review-bots)）講的是 sandbox、持續更新的 wiki、模型分流和成本（最陽春的迴圈每個 PR $3 到 $25），沒講假設這一步。文件和 changelog 都沒有說明 threat model 內容的頁面。

## 公開審查實際長什麼樣

用 `gh api search/issues` 找 2026-12-01 到 2026-12-22 之間 `greptile-apps[bot]` 留過 comment 的公開 PR，每個 repo 取第一個有摘要 comment 的 PR，共 20 個，另加 [floci-io/floci#11924](https://github.com/floci-io/floci/pull/11924#issuecomment-7974347776)。只讀最後一則摘要 comment 和 bot 的 inline comment。

| PR | 引擎 | Tier 徽章 | 分數 | Impact | 圖 | Inline 徽章 |
|---|---|---|---|---|---|---|
| [AmaraNecib/mizan#97](https://github.com/AmaraNecib/mizan/pull/97) | v5 | plus | 5 | Medium | - | - |
| [BerriAI/litellm#60759](https://github.com/BerriAI/litellm/pull/60759) | v5 | - | 4 | Medium | - | P2 |
| [BloomBooks/BloomDesktop#9447](https://github.com/BloomBooks/BloomDesktop/pull/9447) | v5 | - | 無 | Medium | - | 2 P1、2 P2 |
| [Guck111/calm-calendar#405](https://github.com/Guck111/calm-calendar/pull/405) | v5 | - | 5 | Low | - | - |
| [Infisical/infisical#10809](https://github.com/Infisical/infisical/pull/10809) | v5 | plus | 4 | Medium | - | P2 |
| [Triad-Labs-Inc/zeke-desktop#560](https://github.com/Triad-Labs-Inc/zeke-desktop/pull/560) | v5 | - | 5 | High | - | P1（前一次審查） |
| [bitofbytes-io/bitofbytes#265](https://github.com/bitofbytes-io/bitofbytes/pull/265) | v5 | - | 5 | Low | - | - |
| [bitofbytes-io/dined#193](https://github.com/bitofbytes-io/dined/pull/193) | v5 | - | 5 | Low | - | - |
| [bruin-data/ingestr#1550](https://github.com/bruin-data/ingestr/pull/1550) | v6 | - | 5 | Medium | - | - |
| [cameri/nostream#1631](https://github.com/cameri/nostream/pull/1631) | v6 | - | 5 | Low | - | - |
| [chrisbanes/skills#517](https://github.com/chrisbanes/skills/pull/517) | v5 | - | 5 | Medium | - | - |
| [doop-design/doop#1027](https://github.com/doop-design/doop/pull/1027) | v5 | - | 4 | Medium | flowchart | 2 P2 |
| [elie222/rakazo#10338](https://github.com/elie222/rakazo/pull/10338) | v5 | - | 5 | Low | - | - |
| [jeremylongshore/intent-audit-harness#309](https://github.com/jeremylongshore/intent-audit-harness/pull/309) | v5 | - | 5 | Low | - | - |
| [jeremylongshore/j-rig-skill-binary-eval#540](https://github.com/jeremylongshore/j-rig-skill-binary-eval/pull/540) | v5 | - | 4 | Medium | flowchart | P2 |
| [karakeep-app/karakeep#3644](https://github.com/karakeep-app/karakeep/pull/3644) | v5 | - | 5 | Medium | - | - |
| [morluto/rea#23540](https://github.com/morluto/rea/pull/23540) | v5 | - | 5 | Low | - | - |
| [mulindwavictor727-star/football_glory#10](https://github.com/mulindwavictor727-star/football_glory/pull/10) | v5 | - | 4 | Medium | flowchart | P1、3 P2 |
| [omacom/omarchy#24196](https://github.com/omacom/omarchy/pull/24196) | v5 | - | 5 | Medium | - | - |
| [paperclipai/paperclip#26865](https://github.com/paperclipai/paperclip/pull/26865) | v5 | - | 5 | Low | - | 3 P2（前幾次審查） |
| [floci-io/floci#11924](https://github.com/floci-io/floci/pull/11924) | v5 | - | 5 | Medium | flowchart | P1（前一次審查） |

抽樣看到的（個別事實由上面的 comment 證實；規律是從 21 個 PR 推測）：

- **Impact 和分數是兩個獨立的軸。** zeke-desktop 是 High impact 但 5/5；多數 Medium 也是 5/5。Low 搭配的是「documentation-only」「test-only」這類變更。有未解決的 finding 時，impact 那句改寫成變更碰到什麼（「The change reaches AWS credential and region fields across several model-request routes」），不寫能不能合。
- **分數不是單純看最嚴重的 finding。** football_glory 有一個未解決的 P1，分數是 4；文件則把 P1 類的「implementation issues」對到 3。樣本裡沒有低於 4 的分數。
- **很少顯示 tier。** 21 個裡有 2 個在分數旁有 `Tier: plus` 徽章，沒有 Apex。Base 不顯示，跟文件一致。
- **圖不常見，而且都是 flowchart**（21 個裡 4 個）。樣本裡沒有 sequence、ER 或 class 圖。
- **樣本裡沒有 P0。** Inline 徽章共 5 個 P1、13 個 P2。
- **作者講明的限制不算 finding。** 4 則摘要寫到作者已記載某個限制，所以「was not reported」為缺陷。本 skill 已有同樣的規則（所屬 issue 已拍板的做法不算 finding）。
- **給機器讀的標記：** 每則摘要開頭都有 `<!-- greptile_summary -->`；20 則有 `<!-- greptile_confidence_score:N -->`（BloomDesktop 沒有分數）。footer 寫審查次數、最後審查的 commit 和引擎版本（`v5`，有 2 個是 `v6`，目前沒有公開頁面提到 v6）。

## 跟這個 repo 比較

| Greptile | 本 repo | 狀態 | 要做什麼 |
|---|---|---|---|
| Codebase graph（預建、持續更新） | 每次執行從 diff hunk 當場掃；Python、TS/JS、Go 用 tree-sitter 找呼叫候選，兩層（`call_candidates_hop_1`、`_hop_2`）；最多 5,000 個候選檔；`src/callgraph/` | 部分 | 持久索引要有磁碟快取和失效機制，不做。加語言（Rust、Java）是 `src/callgraph/` 裡每種語言一個 minor 變更 |
| 相似函式 | 用 `git grep` 找名稱；沒有形狀或語意搜尋 | 沒有 | 名稱與簽章相似度可以在 `src/callgraph/` 本機計算；embedding 需要模型。之後再做 |
| 一個假設一個 agent | 單一 Agent；SKILL.md 第 5 步「嘗試推翻每個疑點」 | 部分 | SKILL.md：先列假設，每個分開查證，host 支援時用 subagent。不改 binary |
| Tier / effort | `--limit`、`--focus`，都不影響 Agent 查多深 | 沒有 | 實驗 B：用現有 JSON 就能判斷，放進 SKILL.md。binary 側透過 `--plan` |
| Knowledge base | `map` 給線索；SKILL.md 只在使用者要求時存地圖；`prior_commits_for_changed_paths`、`git log -S` | 部分 | 在 reference 定義固定的地圖格式，存在使用者指定的位置，記下建立時的版本。revert 與事故線索從本機 `git log` 找 |
| 從回饋學習 | `references/projects/*.md`，從公開審查討論手寫（Floci profile） | 部分 | 把產出 Floci profile 的唯讀流程寫下來，方便重做。依 👍/👎 學習要有服務，不做 |
| 有範圍與嚴重度的自訂規則 | 專案 profile；受信任的專案規則（`AGENTS.md`、`CLAUDE.md`） | 部分 | profile 的規則可以標路徑範圍與嚴重度；只改文件 |
| 跨 repo context | 單一 repo | 沒有 | 唯讀讀取使用者指定的其他本機 checkout。之後再做 |
| Security Review 與 threat model | `security_review`（`status`、`checks`、`dependency_changes`、`deployment_changes`）和 `references/security.md` | 部分 | 在專案 profile 加一小段 threat model（要保護的資產、信任邊界、入口）。只改文件 |
| 資安的 Intelligent Routing | 每個非空 diff 的 `security_review.status` 都是 `review_required`（實驗 B：6 個裡 6 個，純文件也是） | 沒有 | 分流要看 `checks`，不是 `status`；先寫成文件規則 |
| TREX | 預設唯讀，不執行待審程式 | 不在範圍 | 執行變更違反唯讀預設，不做 |
| 自動核准 | 沒被要求就不發 comment | 不在範圍 | 需要 PR 寫入權限，不做 |
| Confidence Score、impact、圖、P0 到 P2 | 還沒有 | 沒有 | [#64](https://github.com/libterty/repo-context-review/issues/64) |

## 實驗

### A. 拆假設審查（沒做）

這個 PR 沒做。要做得像樣，得挑 3 個後來被 revert 的公開 PR，先用現有 skill 跑一次，再用「先列假設、每個假設一個 agent」跑一次，比較確認的問題和誤報。這要跑好幾次完整的 Agent 審查，所以列為下面 R3 的第一步，原始輸出放在那張 issue。這裡不宣稱任何結果。

### B. 只用現有 JSON 判斷 effort

做法：用這個分支 build binary，對本 repo 六個 commit 跑 `review --base C^ --head C`：`ef4564d`（文件）、`f54fecb`（release）、`eabff75`（功能）、`eb960d4`（CI）、`a78e86a`（切換到 Rust）、`b43a798`（Go 呼叫候選）。再套下面的規則，只用 1.x 契約裡已有的 key：

```text
advanced 只要符合任一條：
  changed.total >= 30
  security_review.deployment_changes.total > 0
  security_review.dependency_changes.total > 0
  有變更檔在 .github/workflows/、deploy/、infra/ 或 migrations/ 底下
所有變更檔都是文件（.md、.svg、.txt）時為 basic
其他情況為 basic
```

| Commit | 變更檔 | 程式檔 | `checks` | 規則結果 |
|---|---|---|---|---|
| `ef4564d` 文件 | 1 | 0 | 3 | basic（只有文件） |
| `f54fecb` release | 6 | 2 | 4，含 `dependency_advisories` | advanced（lockfile） |
| `eabff75` 功能 | 19 | 11 | 4，含 `deployment_permissions` | advanced（workflow） |
| `eb960d4` CI | 1 | 1 | 4，含 `deployment_permissions` | advanced（workflow） |
| `a78e86a` 切換到 Rust | 33 | 25 | 5 | advanced |
| `b43a798` Go 呼叫候選 | 5 | 5 | 3 | basic |

結果：

- 規則不需要 binary 提供新東西，Agent 依 SKILL.md 就能套用。
- 六個的 `security_review.status` 都是 `review_required`，連純文件也是，所以不能拿來分流。`checks` 可以：`dependency_advisories`、`deployment_permissions` 只在相關時出現。
- 6 個裡有 3 個 `coverage.omitted_terms` 大於 0（58 到 151 個詞），所以「覆蓋率有缺口」太常見，不適合拿來觸發深入審查，比較適合用來壓低 Confidence Score 上限（#64 的提案）。
- 1.1.0 release 只改了本 crate 自己的版本號，但 `Cargo.toml` 和 `Cargo.lock` 都列在 `dependency_changes`，所以被判成 advanced。規則要看 manifest 的 hunk，只改版本號的維持 basic。
- 本 repo 是 Rust，所以每次 `call_candidates_hop_1`、`_hop_2` 都是 0。不支援的語言沒辦法用呼叫候選數量分流。

### C. 存下來的 repo 地圖（只做了一部分）

對本 repo 跑 `map` 得到 1.4 KB 的線索：`areas`、5 個 `entry_candidates`、10 個 `documents` 和 `project_context`。它本身不是地圖；SKILL.md 第 2 步要 Agent 把它整理成地圖。用 `git log --grep` 找 revert、rollback、incident、hotfix，本 repo 的 40 個 commit 裡一個都沒有，所以 revert 區在這裡會是空的。R5 還要決定：固定格式、由使用者選存放位置（預設不放在受審 repo 裡）、記錄建立時的版本，以及審查採信前先做過期檢查（對地圖涵蓋的模組跑 `git diff --stat REV..HEAD`）。沒有用存下來的地圖重跑審查，所以沒有前後比較。

### 原始資料

沒有 commit 進 repo：抽樣存的是第三方的 comment 原文，審查 JSON 也能重現。重現方式：跑 `gh api -X GET search/issues -f q='commenter:app/greptile-apps is:pr is:public updated:2026-12-01..2026-12-22'`，再對每個 PR 跑 `gh api repos/OWNER/REPO/issues/N/comments` 和 `gh api repos/OWNER/REPO/pulls/N/comments`，只留 `greptile-apps[bot]` 的。實驗 B 用的指令寫在它的做法段落。

## 改 binary 還是改 SKILL.md

| 變更 | 位置 |
|---|---|
| effort 規則、拆假設流程、threat model 段落、地圖格式、從討論整理 profile 的流程 | SKILL.md（兩種語言）和 `references/*.md`；不動契約 |
| `--plan`、revert 與事故線索、更多語言、更多層、相似函式 | binary（`src/cli.rs`、`src/run.rs`、`src/output.rs`、`src/git.rs`、`src/callgraph/`）；兩種語言的契約表和 `tests/json_contract.rs` |
| 持久索引、embedding、依回饋學習、跨 repo 服務 | 需要服務、模型或連網；不在範圍 |

## 審查等級

[#65 的補充需求](https://github.com/libterty/repo-context-review/issues/65#issuecomment-7978744176)是加一個 `--plan` 選項：`basic` 是現在的行為也是預設，`advanced` 開啟研究確認可行的功能，之後還能再加等級。全部只用本機資料，不連網（[SECURITY.md](../SECURITY.md)）。

| 項目 | 等級 | binary 輸出是否改變 |
|---|---|---|
| 建議改用 `--plan advanced` 重跑的 effort 規則（R2） | basic | 否（只改 SKILL.md） |
| 專案 profile 的 threat model 段落（R6） | basic | 否 |
| #64 的輸出格式 | basic | 否 |
| 拆假設查證（R3） | advanced | 否；SKILL.md 告訴 Agent 在 advanced 時怎麼做 |
| 變更檔的 revert 與事故線索（R4） | advanced | 是，新增 key |
| 審查時讀存下來的 repo 地圖（R5） | advanced | 一開始否 |
| Rust（和其他語言）的呼叫候選 | 之後 | 是；加上之後也可以算 basic，因為它是語言支援 |
| 第三層、相似函式、讀其他本機 repo | 之後 | 是 |
| 持久索引、依回饋學習、TREX、自動核准 | 不做 | - |

### `--plan` 設計提案（R1）

- **Flag：** `map`、`trace`、`review` 都接受 `--plan <basic|advanced>`，預設 `basic`。其他值跟其他錯誤參數一樣 exit 2。`install`、`sync-profiles` 不接受。
- **沒指定就不變：** 不帶 flag 或帶 `--plan basic`，輸出跟 1.1.0 逐位元組相同。`tests/json_contract.rs` 加一個比對兩者的測試。
- **怎麼看出目前等級：** 只有等級不是 `basic` 時才出現頂層字串 `plan`。沒有這個 key 就是 `basic`，跟 counter「沒出現代表 0」是同一套規則。
- **advanced 加什麼：** 只加新 key，每個都寫進契約表，「出現時機」寫 `--plan advanced`。不刪除、不改變任何 basic 的 key，忽略未知 key 的使用端照常運作。
- **上限：** advanced 可以提高掃描上限（提高上限是 minor），不能降低。
- **契約影響：** 新 flag 和新 key 屬於 **minor**（1.2.0）。要更新兩種語言的契約表、README 的選項表（`tests/docs_switch.rs` 會跟 `--help` 比對）、兩種語言的 SKILL.md 和 `tests/json_contract.rs`。
- **之後的等級：** 新增一個值是 minor；移除或改名是 major。

## 建議

依效益除以成本排序，每項都可以單獨開一張 issue。都不需要連網，也不上傳程式碼；R1、R4、R7 改 binary，其他只改文件。

| # | 項目 | 成本 | 風險 | 唯讀／不連網／不上傳 |
|---|---|---|---|---|
| R1 | 照上面的設計加 `--plan basic\|advanced`，一開始只加 `plan` key | 小：`src/cli.rs`、`src/output.rs`、契約文件、測試 | 低；預設輸出逐位元組不變有測試保護 | 維持 |
| R2 | SKILL.md 加實驗 B 的 effort 規則：何時建議 `--plan advanced`，看 `checks`、workflow 與部署路徑、變更檔數；只改版本號的維持 basic | 小：SKILL.md 兩種語言，視需要改 `tests/skill_md.rs` | 低；判斷錯只是多花時間 | 維持 |
| R3 | 先對 3 個被 revert 的公開 PR 做實驗 A；有幫助的話，在 SKILL.md 加 `--plan advanced` 的拆假設流程：列出每個假設和 file:line，逐一分開查證（host 允許時一個假設一個 subagent），上限約 8 個，只留確認的 | 中：主要是實驗的 Agent 時間 | 中；每次審查用更多 token；查證不夠嚴可能增加誤報 | 維持 |
| R4 | `--plan advanced` 加 `prior_reverts_for_changed_paths`：碰過變更檔、標題或內文含 `revert`、`rollback`、`incident`、`hotfix` 或「This reverts commit」的 commit | 小到中：`src/git.rs`、`src/run.rs`、契約 | 低；只用本機 `git log`。訊息比對有雜訊，Agent 要逐一讀 commit | 維持 |
| R5 | 在 reference 定義 repo 地圖格式：取 knowledge base 的段落（總覽、詞彙表、檔案地圖、每個流程的風險區、revert），記錄建立時的版本並做過期檢查。只在使用者要求時存，位置由使用者選；使用者指定時，`--plan advanced` 審查會讀它 | 中：reference、SKILL.md | 中；過期地圖會誤導，所以要比對版本 | 維持；存檔仍須使用者同意 |
| R6 | 專案 profile 加選用的「Threat model」段落（資產、信任邊界、入口），SKILL.md 加一行要搭配 `security_review` 讀 | 小 | 低 | 維持 |
| R7 | `src/callgraph/` 支援 Rust 呼叫候選（本 repo 就是 Rust，現在完全沒有候選） | 中：新 grammar、測試、`--help` 與文件 | 低；契約 minor 變更 | 維持 |

不建議：持久 graph 或 embedding 索引、依回饋學習、TREX 式的執行、自動核准。每一項都需要服務、讓 binary 呼叫模型、執行不受信任的程式或寫入 PR。

## 研究限制

- 實驗 A 沒做；實驗 C 只做到能估出格式的程度。
- 抽樣是同一個搜尋時段的 21 個近期 PR，大多是 Base。它呈現輸出格式，不代表品質，也沒有抽到 Apex。
- Greptile 的數字（tier 圖表、v5 A/B 測試）來自 Greptile 自己，沒有公開方法。
- Greptile 更新很快（comment 裡已經出現 v6），依某個細節行動前先重查來源。
