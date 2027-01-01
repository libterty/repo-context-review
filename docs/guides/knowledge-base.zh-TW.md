# 使用選用的知識庫

[English](knowledge-base.md) · [安裝與指令](../../README.zh-TW.md)

自 1.9.0 起，審查可以向知識庫服務查詢這個 repo 的證據：團隊建好索引的決策、ticket、事故和程式碼。沒寫設定檔就不會啟用，要關掉也只要一個 `rm`。這一頁說明它會送出什麼、怎麼設定、啟用期間有什麼不同，以及怎麼移除。Agent 要遵守的規則在 [references/kb.md](../../references/kb.md)，完整行為見[契約](../reference/json-and-cli.zh-TW.md#--kb-request)。

## 會送出什麼

`repo-context-review` binary 維持離線。只有 `install user` 放在它旁邊的傳輸腳本 `bin/repo-context-review-kb` 會連線，而且要有受信任的設定檔才會。每個請求帶著你的 token 送到 `<endpoint>/v1/query`，內容只有：

- 設定檔裡對應這個 checkout remote 的 repo、受眾、接收結果的模型，以及各項上限；
- revision：審查的 head 和預設分支的 merge base。已經在預設分支上的 head，merge base 就是它自己，這時 revision 就是它的 SHA；
- 在那個 merge base 上存在的物件，最多 50 個，內容依指令而定：
  - `map`：每個 `--term`，要在那裡以完整一個字出現；沒有 `--term` 就不送物件；
  - `trace`：追的名稱和每個 `--term`，同樣要在那裡找得到；
  - `review`：變更檔案的路徑、這些檔案變更行上的宣告，以及在那裡找得到的每個 `--term`。

diff、還不在預設分支上的 head SHA、工作區內容、只有 head 才有的名稱，以及審查會略過的檔案（例如 `.env*` 和金鑰），一律不送。

## 需要什麼

- 用 `repo-context-review install user` 安裝 1.9.0 以後的版本。專案安裝沒有這支腳本，知識庫在那裡一律關閉。
- macOS 或 Linux，有 `/bin/bash`、`jq` 和 `curl`。
- 試行期間不支援：Windows、沒有 `/bin/bash` 的系統（例如 NixOS）、HTTP proxy，以及私有憑證機構（`curl` 只信任系統的憑證庫）。
- 向服務管理者拿到：endpoint（服務的基本網址，不含 `/v1`）、token，以及 `repos`、`recipients_model`、`audiences` 要填的值。

## 設定

1. 先查出密碼資料庫裡登記的家目錄。腳本只讀這個資料夾底下的 `~/.config/repo-context-review/kb.json`：它不看 `HOME` 和 `XDG_CONFIG_HOME`，這個資料夾不存在或不是你的，就不讀使用者的設定檔。通常它和 `$HOME` 一樣。

   ```bash
   eval "home=~$(id -un)"
   echo "$home"
   ```

   腳本也是這樣查的：`~使用者名稱` 會去密碼資料庫找家目錄，單獨一個 `~` 則是讀 `$HOME`。下面的指令都用 `$home`，開新的 shell 要重新設定一次。

   腳本只接受符合 `^[A-Za-z0-9_][A-Za-z0-9._-]*$` 的使用者名稱。其他名稱，例如 Active Directory 或 SSSD 給的 `user@domain`，目前不支援：腳本會把家目錄當成空的，不讀使用者的設定檔，只會印出 `"enabled": false`。

2. 建立設定資料夾，群組和其他人都不能寫入。

   ```bash
   mkdir -p "$home/.config/repo-context-review"
   chmod 700 "$home/.config/repo-context-review"
   ```

3. 把 token 存進只有自己能讀的檔案。貼上 token 後按 Enter，再按 Ctrl-D。

   ```bash
   (umask 077; cat > "$home/.config/repo-context-review/token")
   chmod 600 "$home/.config/repo-context-review/token"
   ```

   token 檔和設定檔都不能放在 Git 工作目錄裡，有沒有被 ignore 都一樣。token 檔可以放在 Git 以外的任何地方：家目錄本身是 dotfiles repo 的話，就放到不在任何 Git 工作目錄裡的資料夾，再把那個絕對路徑寫進 `token_file`。`kb.json` 不能搬，腳本只讀 `$home/.config/repo-context-review/kb.json`。家目錄或 `~/.config` 是 Git 工作目錄的話，設定檔放在那裡會被拒絕，這個帳號就沒辦法使用試行版。

4. 寫好 `$home/.config/repo-context-review/kb.json`，填入管理者給的每個值，再執行 `chmod 600 "$home/.config/repo-context-review/kb.json"`。`repos` 的 key 是 remote 網址，要和 Git 對這個 repo 的 remote（例如 `origin` 或 `upstream`）印出來的一字不差。這個 remote 的每個 fetch 網址和每個 push 網址都要對應到同一個 repo，所以 `git remote get-url --all <remote>` 和 `git remote get-url --all --push <remote>` 印出來的每個網址（例如 `pushurl` 或 `pushInsteadOf` 設的）都要各加成一個 key，值都一樣。每個對應都要寫 `paths`：列出你信任、可以用這個 remote 的每個 checkout 的最上層資料夾，也就是在那個 checkout 裡執行 `git rev-parse --show-toplevel` 印出的路徑。linked worktree（`git worktree add`）有自己的資料夾，要另外列一筆。同一個 checkout 的每個網址（fetch 和 push 都算）對應的 key，都要列出它。沒寫 `paths` 的對應會讓整個檔案被拒絕；資料夾沒列在裡面的 checkout 不會產生請求。

   ```json
   {
     "endpoint": "https://kb.example.com",
     "token_file": "/home/you/.config/repo-context-review/token",
     "repos": {
       "git@github.com:example-org/example-repo.git": {
         "org": "example-org",
         "provider_instance": "github.com",
         "repository": "example-repo",
         "paths": ["/home/you/src/example-repo"]
       }
     },
     "recipients_model": {"provider": "example-provider", "region": "example-region"},
     "audiences": {"internal": "self", "outward": "pr-readers"}
   }
   ```

   `token_file` 要寫絕對路徑，也就是把 `$home/.config/repo-context-review/token` 展開後的完整路徑。`audiences.outward`、`deadline_ms`（1 到 60000，預設 5000）和 `max_excerpt_chars`（1 到 32000）可以不寫。多了其他 key，整個檔案都會被拒絕。

5. 在每個 repo 確認 Git 知道 `repos` 裡那個 remote 的預設分支。clone 下來的 repo 已經替 `origin` 設好；用 `git remote add` 加的 remote 沒有。

   ```bash
   git remote set-head <remote> --auto
   ```

## 確認可以運作

在 repo 根目錄先請 binary 印出查詢計畫，再執行腳本。binary 自己跑的時候會從 `$XDG_CONFIG_HOME` 或 `$HOME` 找設定檔，所以第一個指令要給它和腳本一樣的家目錄。

```bash
env -u XDG_CONFIG_HOME HOME="$home" ~/.claude/skills/repo-context-review/bin/repo-context-review map --kb-request
~/.claude/skills/repo-context-review/bin/repo-context-review-kb map
```

skill 裝在 `~/.agents` 底下的話，這裡和後面的指令都改用 `~/.agents/skills/repo-context-review/bin/`。第一個指令會印出 `"enabled": true` 和請求。第二個會印出 `"enabled": true`，每個請求各有一個結果，服務有回應時 `status` 是 `ok` 或 `partial`。腳本要用路徑執行，不要用 `bash <script>`：第一行的 `#!/bin/bash -p` 讓呼叫端的 shell 設定碰不到它。

## 啟用期間有什麼不同

- 每次 map、trace、review，Agent 都會執行這支腳本，並在報告加一行 `知識庫：`，列出遇到的缺口。服務回傳的項目只是線索：程式碼項目 Agent 會回到 repo 查證，finding 也不會只靠一個項目成立。
- 一段對話裡只要腳本印出過 `"enabled": true`，Agent 在這段對話接下來都不會在 GitHub 上發任何東西，就算你要求也一樣：不發 PR summary、review、inline comment，先前發過的也不改。它會把兩份草稿印出來，最後一行寫 `未發出：這段對話用過知識庫；請自己發出草稿，或關閉知識庫後在新的對話裡重新審查。` 這段對話裡它也不會寫公開的設定檔：不執行 `research … expose`，也不對公開的設定檔做 `refresh` 或 `suggest-rules`。
- 腳本跑不了而設定檔存在時也一樣，例如 PR 的 head 不在你的 clone 裡，Agent 改用 `gh` 讀 PR：Agent 沒辦法判斷有沒有用到知識庫。
- 草稿只引用這個 PR 裡公開的程式碼。evidence ID、ticket 連結和服務回傳的文字都留在報告裡。`repo-context-review check-draft --kb` 擋得下照抄這些內容的草稿，改寫過的抓不到，所以真正把它們擋在外面的是 Agent 的規則。發出前請自己讀過草稿。
- code review 沒有 inline comment，因為本文是你自己發，而 `check-draft` 只檢查兩份本文：每個問題都留在 review 本文裡，附上 file:line 連結。
- 不論是 map、trace 還是 review，腳本印出 `"enabled": true` 的輸出，Agent 都會各自存在 `/tmp` 底下用 `mktemp` 建立、只有你能讀的檔案，留到這段對話結束：這段對話裡的每次審查，印出草稿前都要拿草稿和這些檔案逐一比對。有任何一份不見了，或 Agent 打開過 locator，它會說草稿沒辦法和讀過的所有內容比對，這時不要原封不動發出去。兩份草稿寫在 `/tmp/repo-context-review-kb-draft.*` 檔案裡，你用完後，Agent 就會刪掉。Agent 沒辦法知道對話什麼時候結束，所以存下的輸出會一直留著，直到你執行[關閉與移除](#關閉與移除)裡的清理指令。

一段對話裡沒有任何一次印出 `"enabled": true`，也沒有在設定檔存在時失敗的執行，審查和發出都和以前完全一樣。

## 管理者

`/etc/repo-context-review/kb.json` 由 root 擁有、群組和其他人不能寫入時，會套用到這台電腦的每個使用者，使用者自己的檔案無法覆蓋。它可以關掉整個功能：

```json
{"disabled": true}
```

或只允許列出的 endpoint，以完整字串比對：

```json
{"allowed_endpoints": ["https://kb.example.com"]}
```

## 測試用建置

用 cargo feature `test-kb-config` 建出的版本，會從 `RCR_TEST_KB_CONFIG` 指定的絕對路徑讀使用者設定檔（給的不是絕對路徑時就完全不讀使用者設定，打錯路徑也不會退回你的設定），讓 knowledge-platform 的 baseline 可以把 `repo-context-review-kb` 指向本機的 stub，不用動你的 `~/.config`。它只給那個 baseline 用：這個 feature 預設關閉，release、CI 發佈 job 和 `install user` 都不會啟用或安裝它；預設的 binary 和隨附的腳本裡沒有讀這個變數的程式碼（測試兩者都檢查）。這個檔案和它的 token 仍要通過上面所有信任規則，管理者的 `/etc/repo-context-review/kb.json` 也仍然可以把它關掉。如果你自己用這個 feature 建置，不要安裝結果。

## 疑難排解

因為某個原因而關閉時，查詢計畫會是 `"enabled": false`，加上 `reason` 和 `detail`：

| `reason` | 意思 |
|---|---|
| `config_rejected` | 有檔案沒通過檢查，`detail` 會寫是哪一項：symlink、擁有者或權限、位在 Git 工作目錄裡、endpoint 不是 `https`（只有 `localhost`、`127.0.0.0/8` 和 `::1` 可以用 `http`）、token 檔，或不認得的 key 或值。 |
| `admin_disabled` | `/etc/repo-context-review/kb.json` 寫了 `{"disabled": true}`。 |
| `endpoint_not_allowed` | endpoint 不在管理者的 `allowed_endpoints` 裡。 |

已經啟用、卻什麼都沒拿到時，輸出會改列缺口：

| 缺口 | 怎麼處理 |
|---|---|
| `kb_not_synced` | 這個 revision 沒有可信任的預設分支 commit：revision 還不在預設分支上、對應的 remote 沒有預設分支的 ref、有 fetch 網址（`git remote get-url --all <remote>`）或 push 網址（`git remote get-url --all --push <remote>`）沒有對應到同一個 repo，或是用戶端拒絕的其他 remote 設定（見[契約](../reference/json-and-cli.zh-TW.md#--kb-request)）。fetch、對 `repos` 裡的 remote 執行 `git remote set-head <remote> --auto`、把 commit 推到預設分支，或把每個 fetch 和 push 網址都加進 `repos`、值都一樣，再審一次。 |
| `kb_repo_not_mapped`、`kb_repo_ambiguous` | 比對 `repos` 的 key 和 `git remote -v`。 |
| `kb_checkout_not_trusted` | 如果你信任這個 checkout，把它的最上層資料夾（`git rev-parse --show-toplevel`）加進它的 remote 對應的 `paths`。 |
| `kb_token_rejected` | 確認 token 檔是你的、權限 600、只有一行 token。 |
| `kb_endpoint_rejected` | 改用 `https` 的 endpoint。 |
| `kb_unavailable` | 服務沒有及時回應。目前還不支援 proxy 和私有憑證機構。 |
| `kb_access_denied` | 問管理者這個 token 能不能讀這個 repo。 |

腳本的 exit code 不是 0 時，原因會印在 stderr。Agent 會把那次執行當成狀態不明，設定檔存在時，這段對話接下來都不會發出任何東西：

| 訊息 | 怎麼處理 |
|---|---|
| `needs jq` | 把 `jq` 裝在 `/usr/bin`、`/bin`、`/opt/homebrew/bin` 或 `/usr/local/bin`。腳本不看你的 `PATH`。 |
| `no repo-context-review binary beside this script` | 重新執行 `repo-context-review install user`，讓 binary 和腳本放在同一個 `bin/`。 |
| `unexpected --kb-request output`、`kb-check failed` | binary 失敗，或印出腳本預期之外的內容。重新執行 `install user`，讓兩者來自同一個版本；還是一樣就回報問題。 |

## 關閉與移除

1. 先記下設定檔裡 `token_file` 的路徑，再刪掉設定檔。設定檔在[設定](#設定)第 1 步查到的家目錄底下，刪掉後下一次執行就會關閉。`jq` 印出錯誤時，`token` 會是空的，第 2 步什麼都不刪，token 檔要自己找。

   ```bash
   eval "home=~$(id -un)"
   token=$(jq -er .token_file "$home/.config/repo-context-review/kb.json") || token=
   rm "$home/.config/repo-context-review/kb.json"
   ```

2. 刪掉 token 檔，並請管理者撤銷這個 token。`token_file` 不在預設位置時，這個指令刪的就是你設定的那個路徑。

   ```bash
   [ -n "$token" ] && rm "$token"
   ```

3. 管理者要替所有使用者關閉，就在 `/etc/repo-context-review/kb.json` 寫 `{"disabled": true}`，或連同使用者的檔案一起刪掉這個檔案。
4. 在 repo 根目錄確認腳本印出 `"enabled": false`：沒有設定檔時是 `{"enabled": false}`；管理者的檔案關掉了整個功能時，會多一個 `reason`，值是 `admin_disabled`。如果 `/etc` 本身就是 Git 工作目錄（例如用 etckeeper 管理），`reason` 會是 `config_rejected`；不論是哪一個，功能都是關閉的。

   ```bash
   ~/.claude/skills/repo-context-review/bin/repo-context-review-kb map
   ```

5. 腳本會留在每個 skill 的 `bin/` 裡，`install user` 和升級也會把它放回去。沒有設定檔，它什麼都不會連。移除 skill 資料夾，它就跟著其他檔案一起移除。

除此之外沒有存任何東西。binary 不留狀態，腳本結束時會刪掉自己的暫存資料夾，你用完草稿，Agent 就會刪掉草稿檔。Agent 存下的輸出要留到這段對話結束，而它沒辦法知道對話什麼時候結束，所以這些檔案會留下來。你要求匯出 findings 時 Agent 寫的檔案（`/tmp/repo-context-review-findings.*`）也會留下來，用過知識庫的對話裡，它可能有 evidence ID 和 locator，所以不要放進 repo，也不要發出去。session 結束時你還沒用完草稿，草稿檔也會留下來；執行中途被打斷，腳本的資料夾也可能留下來，裡面可能有服務回傳的原始內容。用這個清理指令全部刪掉：

```bash
find /tmp/ -maxdepth 1 -user "$(id -un)" \( -name 'repo-context-review-kb-out.*' -o -name 'repo-context-review-kb-draft.*' -o -name 'repo-context-review-kb.*' -o -name 'repo-context-review-findings.*' \) -exec rm -rf {} +
```

`/tmp/` 結尾的斜線不能省：macOS 上的 `/tmp` 是 symlink，少了斜線 `find` 不會進去找。
