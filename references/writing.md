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

- Anchor the comment on the changed line that causes the problem, not on the line where the symptom shows up. Mention the consuming file:line in the text as a [permalink](#links-to-evidence).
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

A posted review carries a summary body above the inline comments, laid out like a review bot's summary such as Greptile's. Write it for the author and the other reviewers. Leave out the report's coverage line, security line, `P0`/`P1`/`P2` labels and anything from a private profile. Also leave out lines only the requester needs: the link they pasted, local branch names and refs, local revisions, which commands were or were not run, and notes about the tooling. Keep what is still unverified, but write it as an open question that names the missing evidence (item 5), not as a note on what you did not check.

1. A `## Review summary` heading, one paragraph on what the change does, and one sentence on whether it can merge as it is. When the PR is already merged, say instead what state the merged change leaves.
2. `**Confidence Score: N/5**`, then one bullet per finding.
3. `### Important files changed`: a table of each file, linked to the line range the sentence is about, and one sentence on what changed in it, naming the finding if it has one.
4. A Mermaid diagram of the flow or references the findings sit on, with one sentence above it that says what solid and dashed edges mean. The diagram is required. Leave it out only when the report leaves its diagram out, and write the same one line instead.
5. Open questions that belong to no single line, such as scope or rollout.
6. One sentence that says which commit each kind of link points at (see [Links to evidence](#links-to-evidence)).
7. A last line in small text: `<sub>Reviewed N files, M inline comments</sub>`.

```markdown
## Review summary

This PR adds retry handling to the export job and moves its settings into `config.yaml`. It does not change the API. Two findings below should be fixed before merge.

**Confidence Score: 3/5**

- A failed upload is retried without a limit, so the job never ends.
- `EXPORT_TIMEOUT` is read before the new config is loaded.

### Important files changed

| File | Change |
|------|--------|
| [`export/job.py`](https://github.com/…/export/job.py#L20-L34) | Adds retries. The retry loop has no limit |
| [`export/config.py`](https://github.com/…/export/config.py#L8-L15) | Moves settings into `config.yaml` |

### Flow

Solid edges work as described; dashed edges are where the findings are.

(mermaid diagram)

Should the old environment variables keep working for one release?

Changed lines link to head `3f1c9a7`; other files link to base `9e8d7c6`.

<sub>Reviewed 4 files, 2 inline comments</sub>
```

For the diagram in a PR body:

- GitHub cuts off long node text, and line breaks inside a node do not help. Keep each label to one short line, about 25 Latin or 10 CJK characters, without file:line. Put file:line in the table, the bullets and the inline comments, as permalinks. This is the one exception to the report's rule that every node carries its file:line ([diagram rules](report.md#diagram)).
- Label edges with words the author understands, such as "no evidence" or "points to a removed clause". The report's `?` label means unverified to you; the author cannot read it.
- Open the rendered page and check the diagram before you call the summary done.

### Post as a pending review

When the user asks to post the drafts, post them as a pending review. Only its author sees a pending review until it is submitted.

- Create it in one request: `POST /repos/{owner}/{repo}/pulls/{number}/reviews` with `body` (the review summary), `commit_id` (the reviewed head SHA) and `comments` (the inline comments), and no `event`. Without `event` the review stays `PENDING`.
- GitHub allows one pending review per user per PR. A second create fails with 422 "User can only have one pending review per pull request". REST `POST /repos/{owner}/{repo}/pulls/{number}/comments` also fails with 422 while the pending review exists, so it cannot add a comment to it either.
- To add an inline comment to the pending review, use GraphQL `addPullRequestReviewThread` with `pullRequestReviewId`, the review's node id. To change the summary, use REST `PUT /repos/{owner}/{repo}/pulls/{number}/reviews/{review_id}` with `body`, or GraphQL `updatePullRequestReview`. Both keep the review `PENDING`.
- GitHub's web UI does not show the stored summary of a pending review. Print the summary in your reply as well, so the user can read what will be posted.
- Stop at the pending review until the user explicitly says to submit. Then call `POST /repos/{owner}/{repo}/pulls/{number}/reviews/{review_id}/events` with only `event` and no `body`. Use `COMMENT` unless the user explicitly asks to approve (`APPROVE`) or to request changes (`REQUEST_CHANGES`); a plain "submit" is not either. Read the review back and check that `state` changed and `body` is not empty.
- Do not ask the user to submit through GitHub's **Finish your review** panel. The panel does not show the stored summary, text typed there replaces it, and submitting with an empty box clears it. Inline comments survive either way.
- To discard a pending review you created, call `DELETE /repos/{owner}/{repo}/pulls/{number}/reviews/{review_id}` with the id you got when you created it. Its inline comments go with it.
- Never delete a pending review you did not create. If the user already has one on the PR, say so: it blocks a new one.

### Links to evidence

In the review summary and the inline comment drafts, write every file:line the author should open as a permalink pinned to a commit. Plain `checkout.py:41` cannot be clicked on GitHub, and a branch link moves when someone pushes.

```text
https://github.com/<owner>/<repo>/blob/<sha>/<path>#L<start>-L<end>
```

- Use `#L<n>` for a single line, and the full 40-character SHA, not a short SHA or a branch name.
- A deleted line links to the base SHA, where it still exists. This wins over the next rule, even when the file is one the PR changes.
- Other lines in files the PR changes link to the PR head SHA. Files outside the diff, such as a caller you checked, link to the base SHA, or to the commit you actually read if it differs.
- Say once in the summary (item 6) which commit each kind of link points at, up to three kinds, such as `Changed lines link to head 3f1c9a7; deleted lines and other files link to base 9e8d7c6.`
- Use the file:line as the link text, such as `[checkout.py:41](https://github.com/…/checkout.py#L41)`, so the summary reads like the report.
- Check every link before you show the drafts: the file exists at that SHA and the cited lines are the ones you mean, for example `git show <sha>:<path> | sed -n '<start>,<end>p'`. A link to the wrong line looks valid and misleads the author more than no link.
- When the evidence is a platform setting, such as a ruleset, an Actions policy or an environment, link its settings page if the reader can open it. Otherwise name the read-only API path, such as `GET /repos/<owner>/<repo>/rulesets/<id>`. Do not paste the JSON.
- Keep plain file:line in the requester's report and in its Mermaid labels. The requester has the checkout open; the link is for the author on GitHub. On another host, use its permalink to a commit.

See the [payment example](report.md#example) for a summary with links.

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
7. Does every file:line the author should open link to a pinned commit, does each link show the intended lines at that SHA, and are the requester-only lines gone?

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

- comment 放在造成問題的那一行，不是放在症狀出現的地方。使用端的 file:line 寫進內文，寫成 [permalink](#證據連結)。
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

發出去的 review 在 inline comment 上面要有一段總評，版面照 Greptile 這類 review bot 的總結。總評寫給作者和其他 reviewer 看，不放報告裡的查核範圍、資安那一行、`P0`／`P1`／`P2` 標籤，也不放私有設定檔的內容。只有要求審查的人需要的內容也不放：對方貼的連結、本機的分支名稱和 ref、本機版本、跑了或沒跑哪些指令、工具相關的說明。還沒驗證的地方要留著，但寫成待確認事項（第 5 點），講清楚缺哪份證據，不要寫成「哪些沒查」的工作紀錄。

1. 標題 `## Review 摘要`，一段講這個變更做了什麼，再一句講能不能直接合併。PR 已經合併的話，改講合併後的程式碼處在什麼狀態。
2. `**Confidence Score：N/5**`，下面每個問題一行。
3. `### 主要變更檔案`：表格列出檔案，每個檔案連到說明所講的那段行號，再用一句說明改了什麼，有問題就直接點出來。
4. 一張 Mermaid 圖，畫出問題所在的流程或引用關係，圖上方用一句話說明實線和虛線的意思。這張圖一定要有，只有報告本身省略圖的時候才能省略，並寫上同一行說明。
5. 不屬於任何一行的待確認事項，例如範圍或上線安排。
6. 一句話說明每種連結指向哪個 commit（見[證據連結](#證據連結)）。
7. 最後一行用小字：`<sub>看過 N 個檔案，M 則 inline comment</sub>`。

```markdown
## Review 摘要

這個 PR 幫匯出工作加上重試，並把設定搬到 `config.yaml`，API 沒有變動。下面兩個問題建議合併前修掉。

**Confidence Score：3/5**

- 上傳失敗會無限重試，工作永遠不會結束。
- `EXPORT_TIMEOUT` 在新設定載入前就讀了。

### 主要變更檔案

| 檔案 | 說明 |
|------|------|
| [`export/job.py`](https://github.com/…/export/job.py#L20-L34) | 加上重試，重試迴圈沒有上限 |
| [`export/config.py`](https://github.com/…/export/config.py#L8-L15) | 設定搬到 `config.yaml` |

### 流程

實線是照預期運作的部分，虛線是有問題的地方。

（mermaid 圖）

舊的環境變數要不要再保留一個版本？

改到的行連到 head `3f1c9a7`，其他檔案連到 base `9e8d7c6`。

<sub>看過 4 個檔案，2 則 inline comment</sub>
```

PR 裡的 Mermaid 圖：

- GitHub 會把太長的節點文字切掉，節點裡換行也沒用。每個標籤只寫一行短字，大約 25 個英文字元或 10 個中文字，不寫 file:line。file:line 放在表格、條列和 inline comment，寫成 permalink。報告規定每個節點都要寫 file:line（見[圖的規則](report.md#圖)），只有這裡例外。
- 連線的標籤寫作者看得懂的字，例如「缺證據」「引用已刪的條文」。報告裡的 `?` 是寫給自己的「還沒查證」，作者看不懂。
- 交差前打開 PR 頁面，確認圖有完整顯示。

### 用 pending review 發出

使用者要你發草稿時，用 pending review 發。pending review 在送出前只有建立的人看得到。

- 一次建立：`POST /repos/{owner}/{repo}/pulls/{number}/reviews`，同一個 request 帶 `body`（review 總評）、`commit_id`（審查的 head SHA）和 `comments`（inline comment），不帶 `event`。沒有 `event`，review 就會停在 `PENDING`。
- GitHub 規定同一個人在同一個 PR 只能有一個 pending review。再建立一次會回 422「User can only have one pending review per pull request」。pending review 還在的時候，REST 的 `POST /repos/{owner}/{repo}/pulls/{number}/comments` 也會回 422，所以也不能用它把 comment 加進 pending review。
- 要在 pending review 裡加 inline comment，用 GraphQL 的 `addPullRequestReviewThread`，帶上 review 的 node id 當 `pullRequestReviewId`。要改總評，用 REST 的 `PUT /repos/{owner}/{repo}/pulls/{number}/reviews/{review_id}` 帶 `body`，或用 GraphQL 的 `updatePullRequestReview`。兩種做法改完 review 都還是 `PENDING`。
- GitHub 網頁不會顯示 pending review 存好的總評。回覆裡也要印出總評，使用者才看得到會發出去的內容。
- 使用者明確說要送出之前，停在 pending review。說要送出後，呼叫 `POST /repos/{owner}/{repo}/pulls/{number}/reviews/{review_id}/events`，只帶 `event`，不帶 `body`。`event` 用 `COMMENT`，除非使用者明確說要核准（`APPROVE`）或要求修改（`REQUEST_CHANGES`）；只說「送出」不算。送出後再讀一次這個 review，確認 `state` 變了、`body` 不是空的。
- 不要請使用者從 GitHub 的 **Finish your review** 面板送出。面板不會顯示存好的總評，在面板打的字會取代總評，空著直接送出會把總評清掉。inline comment 兩種情況都會保留。
- 要捨棄自己建立的 pending review，呼叫 `DELETE /repos/{owner}/{repo}/pulls/{number}/reviews/{review_id}`，帶建立時拿到的 id。底下的 inline comment 會一起刪掉。
- 不是你建立的 pending review 不要刪。使用者在這個 PR 已經有 pending review 時要講出來，因為它會擋住新的 pending review。

### 證據連結

總評和 inline comment 草稿裡，作者需要點開看的 file:line 都寫成固定在某個 commit 的 permalink。純文字的 `checkout.py:41` 在 GitHub 上點不了，連到分支的連結也會在有人 push 之後跑掉。

```text
https://github.com/<owner>/<repo>/blob/<sha>/<path>#L<start>-L<end>
```

- 只有一行就寫 `#L<n>`。SHA 要寫完整 40 個字元，不要用短 SHA 或分支名稱。
- 被刪掉的行連到 base SHA，那一行在那裡還找得到。這條優先於下一條，就算檔案是 PR 有改到的也一樣。
- PR 有改到的檔案，其他行連到 PR head SHA。diff 以外的檔案，例如你查過的呼叫端，連到 base SHA；實際讀的是別的 commit，就連到那個 commit。
- 在總評裡（第 6 點）說一次每種連結指向哪個 commit，最多三種，例如 `改到的行連到 head 3f1c9a7，刪掉的行和其他檔案連到 base 9e8d7c6。`
- 連結文字就用 file:line，例如 `[checkout.py:41](https://github.com/…/checkout.py#L41)`，讀起來跟報告一樣。
- 給草稿前每個連結都要檢查：檔案在那個 SHA 存在，行號也是你要指的那幾行，例如 `git show <sha>:<path> | sed -n '<start>,<end>p'`。連到錯的行，連結看起來一樣正常，卻比沒有連結更會誤導作者。
- 證據是平台設定時，例如 ruleset、Actions 政策或 environment，讀者打得開設定頁就連到設定頁；打不開就寫出唯讀的 API 路徑，例如 `GET /repos/<owner>/<repo>/rulesets/<id>`。不要貼 JSON。
- 給要求審查的人的報告和報告裡的 Mermaid 標籤維持純文字 file:line。要求審查的人手上就有程式碼，連結是給在 GitHub 上看的作者用的。不是 GitHub 的平台，就用該平台固定到 commit 的連結。

有連結的總評範例見[金流案例](report.md#example)。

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
7. 作者要點開看的 file:line 都連到固定的 commit 了嗎？每個連結在那個 SHA 都指到要指的行嗎？只有要求審查的人需要的內容都拿掉了嗎？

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
