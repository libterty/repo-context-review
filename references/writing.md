# Write reports and PR comments people can act on

This guide covers the map, trace and review reports and the PR comment drafts that follow a review. The first section applies to both. The sections after it add rules for PR comments only.

The review report and the PR comment have different readers. The report goes to the person who asked for the review. It keeps the evidence, the commands that were run, the coverage gaps and anything still unverified. The PR comment goes to the author. It says what breaks, why, and what to change. A PR or branch review ends with a review summary and these drafts by default. Local reviews of staged or worktree changes get them only on request. Never post a draft unless the user says to.

## Rules for reports and comments

- Give each paragraph one point and state it in the first sentence. Later sentences add new information. Do not say the same thing again in other words.
- Shorter is not a reason to drop conditions, exceptions, defaults or file:line locations. Cut repetition instead.
- Every number, threshold and rule needs a source the reader can find: a setting, constant, file:line or document. Write `RETRY_LIMIT` (default 3), not "after 3 tries". If you cannot find the source, list the item as unconfirmed. Do not fill in a value yourself.
- Match the wording to what you checked. A consequence you inferred is not an observation: write "this should fail to deploy" or name what is unverified. Do not present an untested chain, such as "the check fails, so the task is replaced", as fact.
- Keep normative words as strong as the source wrote them. If a spec says MAY, do not report it as MUST, and do not soften MUST or MUST NOT into "should".
- Leave out promotional and guarantee language, such as "just follow these steps", "in minutes", "always works" or "of course". Leave out empty intensifiers such as "critical", "comprehensive" or "it is worth noting that". Say what happens instead.
- Describe actions with plain verbs: reload the config, build the image. Keep API names, identifiers, commands, quoted text and terms with no common equivalent in their original form.
- When you need someone to act, say who does what and by when, or what the next checkpoint is.
- Write reports in the user's language and comments in the language the team uses for reviews. Compose in that language instead of translating an English draft. When the output is Chinese, use Taiwan Traditional Chinese and Taiwan usage. Sentences that keep English word order cost the reader a second pass, and loan vocabulary from another variant of the same language reads as foreign.

## One finding, one comment

- Anchor the comment on the changed line that causes the problem, not on the line where the symptom shows up. Mention the consuming file:line in the text.
- When the cause is a removal, anchor on the deleted line in the old revision, not on whatever replaced it, and name both the deleted line and the line to change. A comment about something that was taken out reads as unrelated when it sits on a new line that does not show the removal.
- Give every comment one explicit ask. A finding with nothing to change on any line belongs in the review summary, not inline; an inline comment that only describes a risk leaves the author guessing what you want.
- Keep it short: one or two sentences on what goes wrong, one sentence on the cause, one sentence on the fix. Then add a code block if it helps. Leave analysis, alternatives you ruled out and your verification steps in the report.
- Lead with what a user or operator would observe, such as a missing log line, a wrong amount or a stuck task. Do not open with the function name.
- Mark minor items with the team's prefix, such as `NIT:`. Use a `suggestion` block when the fix fits on the commented lines.

## Make it readable without the reviewer

- Write the reproduction as a command or input block with names from the project domain, such as `/srv/app/conf` and `conf.new`. Never use placeholders like `a`, `x` or `foo`. The reader should recognize the scenario from the names alone.
- When you refer to the PR description, a spec or a doc, quote the exact wording and say where it appears. Do not paraphrase it into a term the author never wrote.
- State the result, not how you checked it. Write "writes to `conf/app.yaml` produce no event". Do not write "I verified this with a real kernel". If something is unverified, say what.
- When you cite an external document, quote the deciding sentence next to the link. Do not attach a screenshot: it cannot be searched or copied, and it stops matching the page once the docs change.

## Review summary

A posted review carries a summary body above the inline comments, laid out like a review bot's summary such as Greptile's. Write it for the author and the other reviewers. Leave out the report's coverage line, security line, `P0`/`P1`/`P2` labels and anything from a private profile.

1. A `## Review summary` heading, one paragraph on what the change does, and one sentence on whether it can merge as it is.
2. `**Confidence Score: N/5**`, then one bullet per finding.
3. `### Important files changed`: a table of each file and one sentence on what changed in it, naming the finding if it has one.
4. A Mermaid diagram of the flow or references the findings sit on, with one sentence above it that says what solid and dashed edges mean.
5. Open questions that belong to no single line, such as scope or rollout.
6. A last line in small text: `<sub>Reviewed N files, M inline comments</sub>`.

```markdown
## Review summary

This PR adds retry handling to the export job and moves its settings into `config.yaml`. It does not change the API. Two findings below should be fixed before merge.

**Confidence Score: 3/5**

- A failed upload is retried without a limit, so the job never ends.
- `EXPORT_TIMEOUT` is read before the new config is loaded.

### Important files changed

| File | Change |
|------|--------|
| `export/job.py` | Adds retries. The retry loop has no limit |
| `export/config.py` | Moves settings into `config.yaml` |

### Flow

Solid edges work as described; dashed edges are where the findings are.

(mermaid diagram)

Should the old environment variables keep working for one release?

<sub>Reviewed 4 files, 2 inline comments</sub>
```

For the diagram in a PR body:

- GitHub cuts off long node text, and line breaks inside a node do not help. Keep each label to one short line, about 25 Latin or 10 CJK characters. Keep file:line in the table and the inline comments.
- Label edges with words the author understands, such as "no evidence" or "points to a removed clause". The report's `?` label means unverified to you; the author cannot read it.
- Open the rendered page and check the diagram before you call the summary done.

Create the pending review with its body in the same request. GitHub cannot add a body later to a pending review created without one, so you would have to delete it and create it again.

## Tone

- When you suggest removing or rewriting someone's work, ask instead of ordering. Leave room for a reason you may not know about: "Would it be simpler to …? If there is another constraint, let me know."
- Treat missing tests as a request, not a bug. Name the exact case that is not covered.

## Check before showing the draft

1. Can the author tell what breaks from the first sentence?
2. Does every number, setting and name have a visible source?
3. Could someone run the reproduction as written?
4. Is anything left that only explains how the reviewer worked?
5. Would the comment still make sense if it were read alone, out of order?
6. Does each claim go only as far as what you verified?

# 寫出讓人看得懂、能直接動手的報告和 PR comment

這份指引適用於 map、trace、review 的報告，以及審查後附上的 PR comment 草稿。第一節兩者都適用，後面幾節是 PR comment 另外要守的規則。

審查報告和 PR comment 的讀者不同。報告寫給要求審查的人，保留證據、跑過的指令、沒掃到的範圍和還沒驗證的地方。PR comment 寫給 PR 作者，只講哪裡會壞、為什麼、要怎麼改。審查 PR 或分支時，報告後面預設就附上 review 總評和 comment 草稿。審查本機的暫存或工作區修改時，使用者要求才寫。使用者沒說要發，就不要發出去。

## 報告和 comment 共用的規則

- 一段只講一件事，第一句就講結論。後面的句子只補新的資訊，不要換個說法再講一次。
- 精簡不是刪掉條件、例外、預設值或 file:line 的理由。要刪就刪重複的話。
- 每個數字、門檻和規則都要讓讀者找得到出處：設定、常數、file:line 或文件。寫 `RETRY_LIMIT`（預設 3），不要只寫「重試 3 次後」。找不到出處就列為待確認，不要自己補一個值。
- 說法要跟查證的程度一致。推論出來的後果不是觀察到的結果：寫「應該會部署不上去」，或寫明哪裡沒驗證，不要把沒測過的連鎖反應（「檢查失敗，所以 task 被換掉」）寫成事實。
- 必須、不得、可（MUST、MUST NOT、MAY）這類規範用語，來源寫多強就寫多強。規格寫「可」，不要寫成「必須」；規格寫「必須」，也不要放寬成「建議」。
- 不用宣傳語和保證語，例如「照做就能」「幾分鐘內」「一定」「當然」。不用空泛的強調詞，例如「關鍵」「全面」「值得注意的是」。直接講會發生什麼事。
- 中文說得清楚的動作就寫中文，例如重載設定、建立映像檔。API、識別字、指令、引用的原文和沒有通用中文說法的術語維持原文。
- 需要對方動手時，寫清楚誰、做什麼、什麼時候前完成，或下一個檢查點是什麼。
- 報告用使用者的語言寫，comment 用團隊平常 review 的語言寫。直接用那個語言想、直接寫，不要先寫英文再翻。輸出中文時，用台灣繁體中文和台灣用語。
- 中文常見的翻譯腔：被動句（「欄位會被丟掉」）、英文關係子句直譯成一長串定語（「這份規格說不該走的 NAT 路徑」）、把 any 翻成「任何」、把 guard 翻成「守」（「有測試在守這件事」）。用詞也要是台灣的說法：限制不是約束、資料不是數據、預設不是默認、設定不是配置。
- 另一種常見的翻譯腔是把英文的 when 子句壓成「X 時沒 Y」，再用頓號串起結果，因果關係要讀的人自己補：「寫入失敗時沒更新時間，每次呼叫都會重寫一次、多印一行」。改成把連接詞講出來：「寫入失敗的時候，時間不會更新，所以每次呼叫都會再寫一次，也再印一次」。

## 一個問題一則 comment

- comment 放在造成問題的那一行，不是放在症狀出現的地方。使用端的 file:line 寫進內文。
- 問題出在被刪掉的程式碼時，comment 標在舊版的刪除那一行，不要標在取代它的新行，並在內文同時點出被刪的那行和要改的那行。把「某段被拿掉了」標在一行看不出刪除的新程式碼上，讀的人看不出關聯。
- 每則 comment 都要有一個明確的請求。某個問題在任何一行上都沒有東西要改，就寫進 review 總結，不要做成 inline comment；只描述風險、沒說要幹嘛的 inline comment，作者只能用猜的。
- 寫短：問題一到兩句、原因一句、建議一句，需要的話再接程式碼。分析過程、排除過的可能和驗證步驟留在報告裡。
- 第一句講使用者或維運會看到什麼，例如少一筆 log、金額錯、工作卡住，不要用函式名稱開頭。
- 小問題用團隊習慣的前綴，例如 `NIT：`。修法剛好落在被留言的那幾行，就用 `suggestion` 區塊。

## 不靠審查者解釋也看得懂

- 重現步驟寫成指令或輸入區塊，名稱用專案實際會出現的，例如 `/srv/app/conf`、`conf.new`。不要用 `a`、`x`、`foo` 這種代號，讀者光看名稱就要能認出是哪種情境。
- 引用 PR 描述、規格或文件時，照原文引用並說明出處，不要自己換成作者沒寫過的詞。
- 寫結果，不寫自己怎麼驗證：寫「改 `conf/app.yaml` 不會產生事件」，不要寫「我用真的 kernel 測過」。沒驗證到的部分直接說哪裡沒驗證。
- 引用外部文件時，在連結旁邊貼上關鍵的那一句原文，不要放截圖：截圖不能搜尋、不能複製，文件改版後也對不上。

## Review 總評

發出去的 review 在 inline comment 上面要有一段總評，版面照 Greptile 這類 review bot 的總結。總評寫給作者和其他 reviewer 看，不放報告裡的查核範圍、資安那一行、`P0`／`P1`／`P2` 標籤，也不放私有設定檔的內容。

1. 標題 `## Review 摘要`，一段講這個變更做了什麼，再一句講能不能直接合併。
2. `**Confidence Score：N/5**`，下面每個問題一行。
3. `### 主要變更檔案`：表格列出檔案，每個一句說明改了什麼，有問題就直接點出來。
4. 一張 Mermaid 圖，畫出問題所在的流程或引用關係，圖上方用一句話說明實線和虛線的意思。
5. 不屬於任何一行的待確認事項，例如範圍或上線安排。
6. 最後一行用小字：`<sub>看過 N 個檔案，M 則 inline comment</sub>`。

```markdown
## Review 摘要

這個 PR 幫匯出工作加上重試，並把設定搬到 `config.yaml`，API 沒有變動。下面兩個問題建議合併前修掉。

**Confidence Score：3/5**

- 上傳失敗會無限重試，工作永遠不會結束。
- `EXPORT_TIMEOUT` 在新設定載入前就讀了。

### 主要變更檔案

| 檔案 | 說明 |
|------|------|
| `export/job.py` | 加上重試，重試迴圈沒有上限 |
| `export/config.py` | 設定搬到 `config.yaml` |

### 流程

實線是照預期運作的部分，虛線是有問題的地方。

（mermaid 圖）

舊的環境變數要不要再保留一個版本？

<sub>看過 4 個檔案，2 則 inline comment</sub>
```

PR 裡的 Mermaid 圖：

- GitHub 會把太長的節點文字切掉，節點裡換行也沒用。每個標籤只寫一行短字，大約 25 個英文字元或 10 個中文字。file:line 留在表格和 inline comment。
- 連線的標籤寫作者看得懂的字，例如「缺證據」「引用已刪的條文」。報告裡的 `?` 是寫給自己的「還沒查證」，作者看不懂。
- 交差前打開 PR 頁面，確認圖有完整顯示。

建立 pending review 時就要帶總評。沒有總評的 pending review，GitHub 事後不能補，只能刪掉重建。

## 語氣

- 建議刪掉或重寫別人的實作時，用問的，不用命令句，並留空間給你可能不知道的考量：「不知道改成……會不會比較單純？如果有其他考量再跟我說一下，謝謝～」
- 缺測試是請求，不是 bug。具體寫出哪個情境沒測到。

## 給草稿前自己檢查

1. 作者看第一句就知道哪裡會壞嗎？
2. 每個數字、設定和名稱都看得到來源嗎？
3. 重現步驟照著打就能跑嗎？
4. 還有沒有只是在交代審查者怎麼做事的句子？
5. 這則 comment 單獨拿出來看、不照順序看，還讀得懂嗎？
6. 每個說法都只講到自己查證過的程度嗎？

## 範例

太長、讀者看不懂：

> 目錄移出範圍後 500ms 內，如果有別的目錄改名成同一個名字，用真的 inotify 試過，`a` 底下的異動就不會記錄了。原因是 `_drain_expired` 在處理逾時項目時會呼叫 `_end`，而 `_end` 會依路徑……（後面再接三段分析）

改寫後：

> 舊目錄先搬到監看範圍外，`MOVE_PENDING_TTL_MS`（預設 500ms）內再把新目錄改成原本的名字，之後新目錄底下的異動都不會記錄：
>
> ```bash
> mv /srv/app/conf /tmp/conf.bak
> mv /srv/app/conf.new /srv/app/conf
> echo hi > /srv/app/conf/app.yaml   # 沒有 file_changed 事件
> ```
>
> 舊 `conf` 逾時被清掉時，把新 `conf` 的 watch 也一起移除了。建議跟 `mkdir` 同名目錄一樣，先清掉舊 `conf` 的紀錄。
