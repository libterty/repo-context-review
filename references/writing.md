# Write PR comments people can act on

The review report and the PR comment have different readers. The report goes to the person who asked for the review. It keeps the evidence, the commands that were run, the coverage gaps and anything still unverified. The PR comment goes to the author. It says what breaks, why, and what to change. A PR or branch review ends with these drafts by default. Local reviews of staged or worktree changes get them only on request. Never post a draft unless the user says to.

## One finding, one comment

- Anchor the comment on the changed line that causes the problem, not on the line where the symptom shows up. Mention the consuming file:line in the text.
- Keep it short: one or two sentences on what goes wrong, one sentence on the cause, one sentence on the fix. Then add a code block if it helps. Leave analysis, alternatives you ruled out and your verification steps in the report.
- Lead with what a user or operator would observe, such as a missing log line, a wrong amount or a stuck task. Do not open with the function name.
- Mark minor items with the team's prefix, such as `NIT:`. Use a `suggestion` block when the fix fits on the commented lines.

## Make it readable without the reviewer

- Name the source of every number: `RETRY_LIMIT` (default 3), not "after 3 tries". Name the setting, constant or document the number comes from.
- Write the reproduction as a command or input block with names from the project domain, such as `/srv/app/conf` and `conf.new`. Never use placeholders like `a`, `x` or `foo`. The reader should recognize the scenario from the names alone.
- When you refer to the PR description, a spec or a doc, quote the exact wording and say where it appears. Do not paraphrase it into a term the author never wrote.
- State the result, not how you checked it. Write "writes to `conf/app.yaml` produce no event". Do not write "I verified this with a real kernel". If something is unverified, say what.

## Tone

- When you suggest removing or rewriting someone's work, ask instead of ordering. Leave room for a reason you may not know about: "Would it be simpler to …? If there is another constraint, let me know."
- Treat missing tests as a request, not a bug. Name the exact case that is not covered.
- Write in the language the team uses for reviews. Keep identifiers, commands and quoted text in their original form.

## Check before showing the draft

1. Can the author tell what breaks from the first sentence?
2. Does every number, setting and name have a visible source?
3. Could someone run the reproduction as written?
4. Is anything left that only explains how the reviewer worked?
5. Would the comment still make sense if it were read alone, out of order?

# 寫出讓人看得懂、能直接動手改的 PR comment

審查報告和 PR comment 的讀者不同。報告寫給要求審查的人，保留證據、跑過的指令、沒掃到的範圍和還沒驗證的地方。PR comment 寫給 PR 作者，只講哪裡會壞、為什麼、要怎麼改。審查 PR 或分支時，報告後面預設就附上 comment 草稿。審查本機的暫存或工作區修改時，使用者要求才寫。使用者沒說要發，就不要發出去。

## 一個問題一則 comment

- comment 放在造成問題的那一行，不是放在症狀出現的地方。使用端的 file:line 寫進內文。
- 寫短：問題一到兩句、原因一句、建議一句，需要的話再接程式碼。分析過程、排除過的可能和驗證步驟留在報告裡。
- 第一句講使用者或維運會看到什麼，例如少一筆 log、金額錯、工作卡住，不要用函式名稱開頭。
- 小問題用團隊習慣的前綴，例如 `NIT：`。修法剛好落在被留言的那幾行，就用 `suggestion` 區塊。

## 不靠審查者解釋也看得懂

- 數字要交代來源：寫 `RETRY_LIMIT`（預設 3），不要只寫「重試 3 次後」。說清楚數字來自哪個設定、常數或文件。
- 重現步驟寫成指令或輸入區塊，名稱用專案實際會出現的，例如 `/srv/app/conf`、`conf.new`。不要用 `a`、`x`、`foo` 這種代號，讀者光看名稱就要能認出是哪種情境。
- 引用 PR 描述、規格或文件時，照原文引用並說明出處，不要自己換成作者沒寫過的詞。
- 寫結果，不寫自己怎麼驗證：寫「改 `conf/app.yaml` 不會產生事件」，不要寫「我用真的 kernel 測過」。沒驗證到的部分直接說哪裡沒驗證。

## 語氣

- 建議刪掉或重寫別人的實作時，用問的，不用命令句，並留空間給你可能不知道的考量：「不知道改成……會不會比較單純？如果有其他考量再跟我說一下，謝謝～」
- 缺測試是請求，不是 bug。具體寫出哪個情境沒測到。
- 用團隊平常 review 的語言。識別字、指令和引用的原文維持原樣。

## 給草稿前自己檢查

1. 作者看第一句就知道哪裡會壞嗎？
2. 每個數字、設定和名稱都看得到來源嗎？
3. 重現步驟照著打就能跑嗎？
4. 還有沒有只是在交代審查者怎麼做事的句子？
5. 這則 comment 單獨拿出來看、不照順序看，還讀得懂嗎？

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
