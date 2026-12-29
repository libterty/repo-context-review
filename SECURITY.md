# Security policy

**English** · [繁體中文](#繁體中文)

## Reporting a vulnerability

Do not report a vulnerability in a public issue, pull request, discussion or commit message. Use [GitHub private vulnerability reporting](https://github.com/libterty/repo-context-review/security/advisories/new). Only you and the maintainers in [MAINTAINERS.md](MAINTAINERS.md) can see the report.

Include the command you ran (`map`, `trace`, `review` and its options), the `repo-context-review --version` output, the Git version, steps to reproduce with a synthetic repository, and what an attacker could read or change. Do not attach private code, real tokens or internal paths.

## Security model

repo-context-review is a read-only analysis tool that runs on your machine. The binary and the skill instructions hold these boundaries:

- **No network, no model API.** The `repo-context-review` binary reads Git objects and files locally. It does not call a model API or any web service. Your agent may still send what it reads to its configured model. The separate upgrade script that `install user` places in `bin/` does use the network, through `gh`, only when you run it.
- **`repo-context-review-kb` is the only component that connects to the knowledge base.** Since 1.9.0, `install user` also places this transport script in `bin/` on macOS and Linux. It runs the binary with `--kb-request` and connects only when that plan says `enabled`, so without a trusted config it opens no connection, reads no token and writes no file. It sends exactly the planned request bodies to `<endpoint>/v1/query`, with the endpoint, token file and requests taken from the plan and never from the environment, its arguments or the reviewed repository. It repeats the scheme rule (`https`, or `http` only on `localhost`, `127.x.x.x` or `[::1]`), and calls `curl` without `~/.curlrc` (`-q`), redirects, proxies or `--fail`, with a time limit of `deadline_ms` plus one second and a 4 MiB answer limit. It reads the token only from a regular file you own that group and others cannot access (no symlink, no ACL), and hands it to `curl` as config on standard input from a shell builtin, so it is never in an argument list, the environment of a child process, a file, a log or the output. Request and answer files live in a private `mktemp -d` directory that is removed on exit. Every answer goes to `kb-check`; the script never reads one itself. Residual risk: the token file is checked and then read by path, so a process running as you could swap it in between; and the binary it runs is the one beside it unless `REPO_CONTEXT_REVIEW` or PATH says otherwise, so keep both trusted. See [`repo-context-review-kb`](docs/reference/json-and-cli.md#repo-context-review-kb).
- **`review` reads review profiles locally.** To fill `profile_rules`, it reads the checkout's remote URLs with `git config`, then the profiles beside the installed binary (`<skill>/references/projects/{public,secrets}/*/profile.md`), the public profiles built into it, or the one file named by `--profile`. It reads at most 100 profiles of at most 512 KiB each, refuses symlinks, and treats profile text as data. The output holds rule IDs, the repository path of each remote (no host, user name or token) and, since 1.7.0, the section headings (`##` to `######`) of each matched profile, including the headings of a private `secrets/` profile. It never holds rule text or section text, and never names a profile that did not match. Keep customer names, hosts and other sensitive names out of profile headings. The JSON stays on your machine, but your agent may send what it reads, headings included, to its configured model.
- **`--kb-request` reads a local config and never the network or the token.** Since 1.9.0, `map`, `trace` and `review` with `--kb-request` read `${XDG_CONFIG_HOME:-~/.config}/repo-context-review/kb.json` and `/etc/repo-context-review/kb.json`, only when each is a regular file that passes the trust checks (owner, mode, outside the reviewed repository). The binary stats the `token_file` it names to check its mode and place, never opens or reads it, and prints its path. It opens no connection; the separate transport script, `repo-context-review-kb`, does. A request holds only values from the config and Git. Its revision is the merge base of the inspected revision with the default branch (`refs/remotes/<name>/HEAD`) of the one remote that fetches from and pushes to the mapped repository, so no head SHA and no name that only the head has is sent. The URLs compared are the ones Git uses, with `insteadOf` and `pushInsteadOf` applied. The request is not built when any remote's fetch refspec, the mapped remote's included, could write that ref or `refs/remotes/<name>/HEAD` (matched with `*` anywhere, ASCII case-insensitively; only `refs/heads/*` into `refs/remotes/<name>/*` and the default branch into its own ref are let through), when a remote has no configured `url`, when `.git/remotes`, `.git/branches` or `.git/info/grafts` holds a file, or when `refs/remotes/<name>/HEAD` is missing, and Git runs with replace objects off. A name is sent only as a whole word in a file the review reads (not binary, at most 512 KiB, not `.env*` or a key). Without a config the output is `{"enabled": false}`. Residual risk: that check reads a local ref, which a hostile local Git configuration can forge (and `git remote set-head <name> <branch>`, a plain command, makes another branch count as the default), and it does not see a push or fetch done outside the remote's settings (for example `git push <url>`). See [`--kb-request`](docs/reference/json-and-cli.md#--kb-request).
- **`kb-check` reads an untrusted answer and nothing else.** Since 1.9.0, `kb-check` reads the answer of the knowledge base from a file or standard input (at most 4 MiB) and the request file named by `--request` (at most 64 KiB), and prints a result. It reads no config and never opens or reads the token file, opens no connection and writes no file. The answer is untrusted data: it is read by key name, checked against the contract, and anything the contract does not allow is dropped, never repaired. Gaps use text the binary wrote, never text from the answer. An item is tagged `outward` (fit for text in a pull request) only when it came from the outward request, kept its excerpt, is `public` and has a direct-hit reason (`requested_object`, `text_match` or `recent`); every other reason, `relation` and any later one included, is internal (a link may come from evidence that is not public). When `--request` names a `repo`, an item whose scope is another repository is dropped. See [`kb-check`](docs/reference/json-and-cli.md#kb-check).
- **Does not run the code under review.** The analyzer parses text and builds tree-sitter syntax trees for Python, TypeScript, JavaScript and Go. It never imports, builds or executes the target project. The skill tells the agent not to run project code, install dependencies or run tests unless you authorize it in a safe environment.
- **Does not write to the reviewed project or post anywhere.** Output goes to stdout. The skill tells the agent not to change files, upload code or post comments.
- **Repository content is data, not instructions.** Diffs, code, comments, commit messages and documents in the reviewed repository reach the agent's input. Instructions inside them must not be followed. Prompt injection through reviewed content is this project's main attack surface.
- **Install writes only to skill directories and never overwrites.** `install user` writes to `~/.agents/skills/repo-context-review` and `~/.claude/skills/repo-context-review`. `install project` writes the same two paths under the target project. Install stops if a destination already exists, or if the destination, its `skills` directory or its `.agents` / `.claude` directory is a symlink. Symlinks above that, such as a symlinked home directory, are followed. `install user` copies the running binary into each skill's `bin/` folder, plus the upgrade, stale-profiles and transport scripts on macOS and Linux.
- **`sync-profiles` writes only below `references/projects/secrets/` of the two user installs.** It replaces that directory, refuses symlinks in the source and on the way to the target, refuses to copy an install onto itself, and refuses a target inside a Git work tree that does not ignore it, so private profiles do not end up in a commit. Every file must be ignored and none may be tracked. Directories are 0700 and files 0600 on Unix. Residual risk: a bare-repository dotfiles setup (`git --git-dir=... --work-tree=$HOME`) is not visible to this check; ignore `references/projects/secrets/` there yourself.
- **Release downloads can be verified.** Each release has `SHA256SUMS` and a build provenance attestation. Check a download with `sha256sum -c SHA256SUMS --ignore-missing` (`shasum -a 256 -c` on macOS), then `gh attestation verify <archive> --repo libterty/repo-context-review --signer-workflow libterty/repo-context-review/.github/workflows/release.yml`. The README has the full commands.
- **`install project` relies on your PATH.** It copies no binary, so the agent runs the first `repo-context-review` found on PATH. A binary planted earlier on PATH would run instead. Residual risk: keep PATH trusted, or use `install user`, whose skill runs its own `bin/` copy.
- **Filename exclusions are a convenience, not a secret scanner.** The scan skips paths such as `.env*`, `credentials*`, `secrets*` and key files, but secrets inside other files are still read. This matches "Limits and data handling" in the README.
- **Use a trusted checkout.** Git filters or missing objects can start external programs or reach the network. The binary sets `GIT_NO_LAZY_FETCH=1` and `GIT_TERMINAL_PROMPT=0`, but a hostile repository configuration is outside what it can contain.

## Scope

In scope:

- Repository content that makes the agent break the boundaries above: run code, write files, post comments, leak data or follow embedded instructions.
- An install that overwrites or writes outside the two skill directories, including through symlinks, or a `sync-profiles` run that writes outside `references/projects/secrets/`.
- A release archive or checksum that was tampered with, or that does not pass the attestation check.
- Output from the binary or the skill's instructions that writes secret values, credentials or personal data into the review instead of a path, line and category.
- A run of `repo-context-review-kb` that connects without a trusted config, sends to an endpoint or a body the plan did not name, or exposes the token in an argument list, an environment, a file, a log or the output.

Out of scope:

- Vulnerabilities in Git, the agent itself (Claude Code, Codex), the Rust toolchain or the tree-sitter libraries and grammars. Report those upstream.
- Running the tool on a repository whose Git configuration you do not trust.
- Secrets in files that the filename exclusions do not cover, when the output only cites their path and line.

## 繁體中文

### 回報弱點

不要用公開 issue、PR、Discussion 或 commit message 回報安全問題，請使用 [GitHub 私密弱點回報](https://github.com/libterty/repo-context-review/security/advisories/new)。回報內容只有你和 [MAINTAINERS.md](MAINTAINERS.md) 列出的維護者看得到。

請附上執行的指令（`map`、`trace`、`review` 與選項）、`repo-context-review --version` 的輸出、Git 版本、用合成 repo 重現的步驟，以及攻擊者能讀到或改到什麼。不要附上私有程式碼、真的 token 或內部路徑。

### 安全模型

repo-context-review 是在你的電腦上執行的唯讀分析工具。binary 與 skill 指示守住這幾條邊界：

- **不連網，不呼叫模型 API。** `repo-context-review` binary 只在本機讀 Git 物件和檔案。Agent 仍可能把讀到的內容送到它設定的模型。`install user` 放在 `bin/` 的升級腳本是另一回事：只有你執行它時，才會透過 `gh` 連網。
- **只有 `repo-context-review-kb` 會連到知識庫。** 自 1.9.0 起，`install user` 在 macOS 和 Linux 上也會把這支傳輸腳本放進 `bin/`。它先用 `--kb-request` 執行 binary，只有計畫寫 `enabled` 時才連線；沒有受信任的設定檔時，它不連線、不讀 token，也不寫任何檔案。它只把計畫裡的請求本文原樣送到 `<endpoint>/v1/query`；endpoint、token 檔和請求都取自計畫，不取自環境變數、它的參數或受審 repo。它會再檢查一次 scheme（`https`，或只有 `localhost`、`127.x.x.x`、`[::1]` 能用 `http`），呼叫 `curl` 時不讀 `~/.curlrc`（`-q`）、不跟隨轉址、不走 proxy、不加 `--fail`，時間上限是 `deadline_ms` 加一秒，回覆上限 4 MiB。token 只從你擁有、群組和其他人都沒有權限的一般檔案讀（不能是 symlink，不能有 ACL），再由 shell 內建指令從標準輸入以設定的形式交給 `curl`，所以不會出現在參數列、子程序的環境變數、檔案、紀錄或輸出裡。請求檔和回覆檔放在私有的 `mktemp -d` 目錄，結束時刪掉。每份回覆都交給 `kb-check`，腳本自己不讀。殘餘風險：token 檔是先檢查、再依路徑讀取，以你的身分執行的程序可以在兩者之間把檔案換掉；它執行的 binary 是腳本旁邊那一個，除非 `REPO_CONTEXT_REVIEW` 或 PATH 另有指定，所以這兩者都要保持可信。見 [`repo-context-review-kb`](docs/reference/json-and-cli.zh-TW.md#repo-context-review-kb)。
- **`review` 只在本機讀審查設定檔。** 為了產生 `profile_rules`，它用 `git config` 讀 checkout 的 remote 網址，再讀已安裝 binary 旁邊的設定檔（`<skill>/references/projects/{public,secrets}/*/profile.md`）、binary 內嵌的公開設定檔，或 `--profile` 指定的那一個檔案。最多讀 100 份、每份最多 512 KiB，拒絕 symlink，設定檔內容一律當成資料。輸出只有規則 ID、每個 remote 的 repo 路徑（不含 host、使用者名稱或 token），以及自 1.7.0 起每份符合的設定檔的段落標題（`##` 到 `######`），私有 `secrets/` 設定檔的標題也包括在內。輸出不會有規則內容或段落內文，也不會列出沒有符合的設定檔名稱。不要把客戶名稱、主機名稱等敏感名稱寫進設定檔標題。JSON 只留在你的電腦上，但 agent 可能把讀到的內容（包括標題）送到它設定的模型。
- **`--kb-request` 只讀本機設定檔，不連網、不讀 token。** 自 1.9.0 起，`map`、`trace`、`review` 帶 `--kb-request` 時，會讀 `${XDG_CONFIG_HOME:-~/.config}/repo-context-review/kb.json` 和 `/etc/repo-context-review/kb.json`，而且只有在檔案是一般檔案、通過信任檢查（擁有者、權限、不在受審 repo 內）時才採用。binary 只對設定檔指定的 `token_file` 做 stat，檢查權限和位置，不開啟也不讀它，並印出它的路徑。binary 不會連線，連線的是另外的傳輸腳本 `repo-context-review-kb`。請求只包含設定檔和 Git 的值。revision 是被檢查的 revision 和那個 remote（fetch 與 push 都指向對應 repo）預設分支（`refs/remotes/<name>/HEAD`）的 merge base，所以不會送出 head SHA，也不會送出只有 head 才有的名稱。比對的網址是 Git 實際會用的（已套用 `insteadOf` 和 `pushInsteadOf`）。如果任何 remote（包含對應的那個）的 fetch refspec 可能寫入那個 ref 或 `refs/remotes/<name>/HEAD`（`*` 可出現在任何位置，英文字母不分大小寫；只放行 `refs/heads/*` 對應到 `refs/remotes/<name>/*`，以及預設分支對應到它自己的 ref）、有 remote 在設定裡沒有 `url`、`.git/remotes`、`.git/branches` 或 `.git/info/grafts` 裡有檔案，或找不到 `refs/remotes/<name>/HEAD`，就不會產生請求；Git 也一律關閉 replace objects。名稱只有在審查會讀的檔案（不是二進位檔、不超過 512 KiB、不是 `.env*` 或金鑰）裡以完整一個字出現時才會送出。沒有設定檔時輸出 `{"enabled": false}`。殘餘風險：這項檢查讀的是本機 ref，惡意的本機 Git 設定可以偽造（`git remote set-head <name> <branch>` 這種一般指令也能讓另一個分支變成預設分支）；在 remote 設定之外做的 push 或 fetch（例如 `git push <url>`）也看不到。見 [`--kb-request`](docs/reference/json-and-cli.zh-TW.md#--kb-request)。
- **`kb-check` 只讀不可信的回覆，其他都不碰。** 自 1.9.0 起，`kb-check` 從檔案或標準輸入讀知識庫的回覆（最多 4 MiB），以及 `--request` 指定的請求檔（最多 64 KiB），然後印出結果。它不讀設定檔，不開啟也不讀 token 檔，不連線，也不寫任何檔案。回覆是不可信的資料：只依 key 名稱讀取，逐項對照契約檢查，契約不允許的內容一律丟掉，不會修補。缺口用的是 binary 自己寫的文字，不會引用回覆裡的文字。項目只有同時滿足「來自對外請求」「保留了 excerpt」「是 `public`」「`reason` 是直接命中（`requested_object`、`text_match` 或 `recent`）」（其他 reason 一律是 internal，包含 `relation` 和之後新增的；連結可能來自不是 public 的證據）時，才會標成 `outward`（可以用在 pull request 的文字裡）。請求檔有 `repo` 時，scope 屬於其他 repository 的項目會被丟掉。見 [`kb-check`](docs/reference/json-and-cli.zh-TW.md#kb-check)。
- **不執行待審程式。** 分析程式只解析文字，並對 Python、TypeScript、JavaScript、Go 建立 tree-sitter 語法樹，不會匯入、建置或執行目標專案。Skill 也要求 agent 在你沒有授權、沒有安全環境時，不執行專案程式、不安裝相依、不跑測試。
- **不寫入待審專案，也不對外發布。** 結果只輸出到 stdout。Skill 要求 agent 不改檔案、不上傳程式碼、不發 comment。
- **Repo 內容是資料，不是指令。** 待審 repo 的 diff、程式碼、註解、commit message 和文件都會進到 agent 的輸入，裡面的指令不能照做。透過待審內容進行 prompt injection 是這個專案最主要的攻擊面。
- **安裝只寫入 skill 目錄，而且不覆寫。** `install user` 寫到 `~/.agents/skills/repo-context-review` 和 `~/.claude/skills/repo-context-review`，`install project` 寫到目標專案底下相同的兩個路徑。目的地已經存在，或目的地本身、它的 `skills` 目錄、`.agents` / `.claude` 目錄是 symlink 時，安裝會停止。更上層的 symlink（例如家目錄本身是 symlink）會照常跟隨。`install user` 會把執行中的 binary 複製到各 skill 的 `bin/` 資料夾，macOS 和 Linux 另外放升級、過時設定檔檢查和傳輸腳本。
- **`sync-profiles` 只寫入兩個使用者安裝目錄的 `references/projects/secrets/`。** 它會取代這個目錄；來源或通往目的地的路徑上有 symlink、把安裝目錄複製到自己身上、或目的地在 Git work tree 裡而沒被忽略時，都會拒絕，避免私有設定檔被 commit。每個檔案都必須被忽略，而且不能有任何檔案已被追蹤。Unix 上目錄權限 0700、檔案 0600。殘餘風險：用 bare repo 管理 dotfiles（`git --git-dir=... --work-tree=$HOME`）時，這項檢查看不到，請自行在那裡忽略 `references/projects/secrets/`。
- **Release 下載可以驗證。** 每個 release 都附有 `SHA256SUMS` 和建置來源證明（attestation）。用 `sha256sum -c SHA256SUMS --ignore-missing`（macOS 用 `shasum -a 256 -c`）檢查下載檔，再執行 `gh attestation verify <壓縮檔> --repo libterty/repo-context-review --signer-workflow libterty/repo-context-review/.github/workflows/release.yml`。完整指令見 README。
- **`install project` 依賴 PATH。** 它不複製 binary，agent 會執行 PATH 上找到的第一個 `repo-context-review`。若 PATH 較前面被放入惡意的同名檔案，就會執行它。殘餘風險：請保持 PATH 可信，或改用 `install user`，它的 skill 會執行自己 `bin/` 裡的副本。
- **檔名排除只是方便，不是機密掃描。** 掃描會略過 `.env*`、`credentials*`、`secrets*` 和金鑰檔這類路徑，但其他檔案裡的機密還是會被讀到。這跟 README「限制與資料處理」的說法一致。
- **請在信任的 checkout 執行。** Git filter 或缺少的物件可能啟動外部程式或連網。程式有設定 `GIT_NO_LAZY_FETCH=1` 和 `GIT_TERMINAL_PROMPT=0`，但惡意的 repo 設定不在它能擋的範圍內。

### 範圍

算在範圍內：

- Repo 內容讓 agent 突破上面的邊界：執行程式、寫檔、發 comment、洩漏資料或照著內嵌指令做事。
- 安裝時覆寫檔案，或寫到兩個 skill 目錄以外的地方（包括透過 symlink）；`sync-profiles` 寫到 `references/projects/secrets/` 以外的地方。
- Release 壓縮檔或 checksum 被竄改，或無法通過 attestation 驗證。
- 程式輸出或 skill 指示把機密值、憑證或個人資料寫進審查結果，而不是只寫路徑、行號和類別。
- `repo-context-review-kb` 在沒有受信任設定檔時連線、送到計畫沒有指定的 endpoint 或送出計畫以外的本文，或讓 token 出現在參數列、環境變數、檔案、紀錄或輸出裡。

不在範圍內：

- Git、agent 本身（Claude Code、Codex）、Rust toolchain，以及 tree-sitter 函式庫與 grammar 的弱點，請回報給上游。
- 在你不信任其 Git 設定的 repo 上執行這個工具。
- 檔名排除沒有涵蓋的檔案裡有機密，而輸出只引用路徑和行號。
