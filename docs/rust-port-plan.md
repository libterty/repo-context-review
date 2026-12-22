# Rust 移植計畫

> 維護者用的開發計畫，不是使用者文件。這份計畫把 `scripts/repo_context.py` 移植成 Rust 單一 binary，並用 tree-sitter 建立 Python、TypeScript/JavaScript、Go 的 call graph。
>
> 這份計畫依據 main `ab48f0b` 的程式碼逐行查證，加上維護者拍板的 D0–D12。標「推估」或「需驗證」的地方，代表沒有在本機實測，也沒有外部文件佐證。

## 0. 範圍與做法

**要做**
- 完整移植 CLI：`map`、`trace`、`review`（含 `--ticket`）、`install user|project`，以及所有參數、掃描上限、路徑規則、`project_context`、`security_review`，還有 git 的安全呼叫設定。
- 用 tree-sitter 建 call graph，涵蓋 Python（對齊現有行為）、TS/JS、Go，處理 import 別名，最多追兩層。
- 發布：
  - GitHub Releases 提供 macOS arm64、Linux x86_64 與 arm64（musl）、Windows x86_64 的預編譯檔，附 checksum 和 build provenance attestation。
  - `cargo install --git --tag --locked`。
- 直接切換到 Rust 版，不跟 Python 版並存。第一個版本是 1.0.0，CLI 和 JSON 從這版起視為穩定契約。

**不做**：Java/Kotlin 等其他語言的 call graph、macOS x86_64、效能最佳化（只要不比 Python 版慢就好）。

**做法**
- Cargo package 放在 repo 根目錄，只有一個 crate，分 10 個 PR（Phase 0–9）。
- Phase 0 先確認 4 個平台都能編譯 tree-sitter 的 C 程式碼。
- Phase 1–6 逐段移植，用 cargo 整合測試逐項接手 smoke.py 的契約。
- Phase 7 建 release 管線，Phase 8 凍結契約，Phase 9 切換並發布 v1.0.0。
- Phase 0–8 都不碰 `scripts/`、`tests/smoke.py` 和 Python 的 CI job，main 上的 Python 版會一直可用。

## 1. 查證時發現的落差

| # | 落差 | 位置 | 處理 |
|---|---|---|---|
| G1 | CONTRIBUTING 中英版都寫「43 checks」，smoke.py 實際上多很多 | `CONTRIBUTING*.md:25` | Phase 9 修正 |
| G2 | 推斷出來的搜尋詞超過 200 字元時，整個 review 以 exit 2 中止 | `repo_context.py` 的 terms 長度檢查 | 照 D4a 修正（Phase 3） |
| G3 | `--ticket` 遇到括號不成對的 IPv6 會 crash，`[::1]x` 會被默默接受 | `ticket_problem` | **已在 #40 用 Python 修正**。Rust 版採用相同行為，保留 negative test（Phase 1） |
| G4 | install 時如果 `.agents` 是一般檔案，或第二個目標建立失敗，會出現 traceback 或只裝好一半 | `install()` | Rust 版修正（Phase 5） |
| G5 | `splitlines()` 會在 `\f`、`\x1c-\x1e`、`\x85`、` /9`、單獨的 `\r` 斷行，回報的行號會跟 git 對不上 | 讀 blob 的各處 | 照 D4b，只認 `\n` |
| G6 | decorator、預設參數、class base 裡的呼叫，會算在被裝飾函式的 scope 底下 | `Calls.nested` | Rust 版刻意複製這個行為（Phase 4） |
| G7 | seeds 用 `ast.walk`，順序是 BFS，會影響 terms 的排序和前 32 個詞的截斷 | `seeds()` | 維持相同順序（Phase 4） |
| G8 | 「下載單檔安裝」這節只有 `docs/research.zh-TW.md` 有 | `docs/research.zh-TW.md` | Phase 9 中英兩版一起改寫 |
| G9 | Windows 上 Python 的 `subprocess.run(['git',...])` 會先在 cwd 找 `git.exe` | `git()` | Rust 版用 negative test 鎖住（Phase 1） |
| G10 | Windows runner 預設 `core.autocrlf=true`，嵌入 binary 的 SKILL.md 會變成 CRLF | — | Phase 0 加 `.gitattributes` |
| G11 | `TEST` regex 會把 `latest.py` 當成測試檔 | `TEST` | 維持原行為，只記錄 |
| G12 | Issue template 要求填 Python 版本，dependabot 和 ci.yml 的註解也還是舊的 | `.github/` | Phase 9 修正 |

## 2. 已拍板的決策

| # | 決定 | 實作在哪個 Phase |
|---|---|---|
| D0 | Cargo package 放 repo 根目錄，只有一個 package | 0 |
| D1 | `install user` 把 binary 複製到 `<skill>/bin/`，`install project` 只寫文件。SKILL.md 寫明：旁邊有 `bin/repo-context-review`（Windows 是 `.exe`）就用它的絕對路徑，沒有才用 PATH 上的 | 5、9 |
| D2 | 欄位改名為 `call_candidates_hop_1/2`；`parse_errors` 改成巢狀物件 `{python, typescript, javascript, go}`。不加相容層 | 1、4、6、8、9 |
| D3 | 非 UTF-8 檔名輸出成 U+FFFD，並加 `coverage.non_utf8_paths` 計數。內部一律用原始 bytes | 2 |
| D4a | 只有使用者給的詞超過 200 字元才 exit 2；推斷出來的詞超過就略過，計入 `long_terms_skipped` | 1、3 |
| D4b | 切行只認 `\n` | 2、3 |
| D5 | tree-sitter `has_error()` 時計為 parse error，該檔不抽 edge，也不抽 AST seed | 4、6 |
| D6 | TS/JS/Go 跟 Python 一樣，用 AST 函式範圍加上 DEF regex 產生 seeds | 6 |
| D7 | JS 只支援 ESM 的具名、預設、namespace import。不支援 `require`，不追 re-export | 6 |
| D8 | 只支援 `cargo install --git --tag --locked`，設 `publish = false` | 0、7、9 |
| D9 | Rust 的 CI 全部用 GitHub-hosted runner。改成 public 前，`lint` 與 `ci-ok` 也移回 GitHub-hosted，`CI_SELF_HOSTED` 切換與 `runner-selftest.yml` 一併移除 | 0 |
| D10 | Linux arm64 用原生的 `ubuntu-24.04-arm` runner | 0、7 |
| D11 | release 需要 tag ruleset，加上 `release` environment 的核准 | 7 |
| D12 | 套件名稱 `repo-context-review`。開發期間版本是 0.0.0，第一個正式版是 1.0.0。Phase 8 凍結契約 | 0、8、9 |

## 3. 技術查證

### 3.1 Python `re` 和 Rust `regex` 的差異

整份程式只有兩處用到 lookaround：

- **搜尋詞**：Python 版在詞的頭尾是 `isalnum()` 時，才加上 `(?<!\w)`/`(?!\w)`。Rust 版改用 `aho-corasick` 找出所有重疊的候選，再手動檢查邊界：取起點最前面的，同一個起點取最長、而且通過邊界檢查的那個。這樣可以完整重現「lookaround 失敗後，退回去比對較短的詞」的語意，掃描時間維持線性，也不用新增 crate。
- **`PACKAGE_TOKEN`**：只在「前一個字元不是 ASCII 的 `[A-Za-z0-9_./@-]`」的位置，依長度由長到短逐一嘗試 key（ASCII 不分大小寫的前綴比對），再檢查後面接的字元。

不採用的做法：
- `fancy-regex`：遇到 lookaround 時會走 backtracking，掃 32 MiB 時可能明顯變慢。
- 用 `\b` 近似：語意錯誤。例如詞 `_id`：Python 版不加邊界，會比中 `user_id`；`\b_id` 卻比不中。

其他要注意的細節：
- 單詞字元定義為 `c.is_alphanumeric() || c == '_'`，不用 Rust 的 `\w`，因為 Rust 的 `\w` 多包含 Mark 和 Pc 類字元。
- 長度一律用 `chars().count()` 計算。
- 行內截斷用 `char_indices().nth(n)` 找出 byte 位置。直接用 byte 切片遇到多位元組字元會 panic。

### 3.2 Python `ast` 和 tree-sitter-python 的差異

| 項目 | 等價規則 |
|---|---|
| decorator 起始行 | 定義的 parent 是 `decorated_definition` 時，起始行取 parent 的起點 |
| `end_lineno` | 取最後一個非 comment 子節點的結束行。`end_position` 的 column 是 0 時，減 1 行 |
| async 函式 | 跟一般函式視為同一種 |
| 走訪順序 | seeds 用 queue 做 BFS（G7），calls 用前序走訪 |
| Call 的歸屬 | 進入 `decorated_definition` 時，就先 push 被裝飾定義的名稱（G6） |
| Call 的 dest | 呼叫對象的基底不是 identifier 時（例如 `a().b()`、`x[0].m()`），不產生 edge，但仍會走訪子節點 |
| alias 表 | 整個檔案共用一張，依文件順序累積 |
| 語法錯誤 | 照 D5 處理 |
| 深層巢狀 | 一律迭代走訪，不用遞迴。深度超過 512 時計為 parse error，放棄這個檔案 |

### 3.3 JSON 格式

- **縮排**：一律 1 個空白。Python 版在空 diff 時用 2，看起來是無意的不一致。
- **編碼**：維持 ensure_ascii，非 ASCII 字元一律輸出 `\uXXXX`。
- **tuple 的形狀**：hit 是 `[path, line, match]`，edge 是 `[caller, callee, path, line]`。這兩個形狀屬於契約。
- **key 順序**：不屬於契約。
- **計數器的出現規則**：
  - 舊的計數器維持 Python 版的規則：發生過才出現。原本程式就一定會賦值的 key 則一定出現。
  - 新增的 `non_utf8_paths`、`long_terms_skipped`，只在大於 0 時出現。
- **`parse_errors`**：外層 key 只在至少一個語言出錯時出現，內層只列實際出錯的語言。`coverage`、`before_scan`、`after_scan` 三處各自計數，規則相同。
- **副檔名對應的語言**：`.py` 是 python；`.ts`、`.tsx`、`.mts`、`.cts` 是 typescript；`.js`、`.jsx`、`.mjs`、`.cjs` 是 javascript；`.go` 是 go。

### 3.4 install（D1）

| 項目 | `install user` | `install project` |
|---|---|---|
| base | `home_dir()` | `git rev-parse --show-toplevel` |
| 文件 | 6 份，在編譯時嵌入 binary：SKILL.md、references/{evidence,security,writing,tickets}.md、references/projects/floci.md | 同左 |
| binary | 把 `current_exe()` 的內容寫到 `bin/repo-context-review{EXE_SUFFIX}`，Unix 上權限設成 0755 | 不放 binary |
| 事前檢查 | 兩個目標都先檢查完才開始寫。任何一層是 symlink，或目標已經存在，就失敗，而且什麼都不寫 | 同左 |
| 寫入方式 | 所有要寫的 bytes 先讀進記憶體。目錄用 `create_dir`，檔案用 `create_new(true)`。不用 `fs::copy`，因為它會覆寫已存在的檔案 | 同左 |

GUIDE 和單檔 fallback 都刪掉，因為文件已經嵌入 binary，不再需要。

已知的殘餘風險：
- 專案安裝會用 PATH 上的 binary，PATH 有被改寫的風險。Phase 9 寫進 SECURITY.md。
- 檢查和建立之間有 TOCTOU 空窗。這跟 Python 版相同，記錄為已接受的風險。

### 3.5 tree-sitter 的 C 編譯

4 個平台都用原生 runner 編譯和測試，不做交叉編譯：

| Target | Runner | C 工具鏈 |
|---|---|---|
| `aarch64-apple-darwin` | `macos-latest` | Xcode clang |
| `x86_64-unknown-linux-musl` | `ubuntu-latest` | `musl-tools`，設 `CC_x86_64_unknown_linux_musl=musl-gcc` |
| `aarch64-unknown-linux-musl` | `ubuntu-24.04-arm` | `musl-tools`，設 `CC_aarch64_unknown_linux_musl=musl-gcc` |
| `x86_64-pc-windows-msvc` | `windows-latest` | MSVC，在 `.cargo/config.toml` 設 `+crt-static` |

### 3.6 CI 整合

- `ci-ok` 是唯一的 required check。新的 job 都加進它的 `needs`，並照抄草稿 PR 的防護條件。
- `ci-ok` 的名稱和 `runs-on` 都不改。
- Rust 的 job 一律用 GitHub-hosted runner。action 一律 pin 到完整 SHA，設 `persist-credentials: false`，權限只給 `contents: read`。

## 4. Crate 和檔案

### 4.1 Crate

| Crate | 用途 |
|---|---|
| `clap`（derive） | CLI 解析，用 `ArgGroup` 對應 argparse 的互斥群組 |
| `serde`、`serde_json`（`preserve_order`） | JSON 輸出，以及解析 package.json |
| `indexmap` | Counter 和有序 map（`preserve_order` 本來就會引入） |
| `regex` | 路徑規則和 hunk header |
| `aho-corasick` | 搜尋詞（`regex` 本來就依賴它） |
| `tree-sitter`，加上 `-python`/`-javascript`/`-typescript`/`-go` 的 grammar | 解析程式碼 |
| `unicode-ident` | 對應 Python 的 `str.isidentifier()` |
| dev：`tempfile` | 測試用的暫存目錄 |

刻意不加的 crate：`anyhow`、`thiserror`、`once_cell`、`assert_cmd`、`url`、`dirs`、`home`。其中 `url` 走 WHATWG 規則，會接受 `https:///17`，跟現有的拒絕行為不符。

### 4.2 模組

| 路徑 | 用途 |
|---|---|
| `src/main.rs` | `#![forbid(unsafe_code)]`。參數錯誤 exit 2，執行錯誤 exit 1 |
| `src/cli.rs` | clap 定義和交叉驗證。使用者給的詞超過 200 字元時在這裡就 exit 2。不支援參數縮寫 |
| `src/tickets.rs` | ticket URL 驗證，行為跟 #40 之後的 Python 版一致 |
| `src/git.rs` | 唯一允許產生 subprocess 的模組 |
| `src/blobs.rs` | 讀 blob：`cat-file --batch`，以及工作區的安全讀檔、大小上限和計數 |
| `src/paths.rs` | `RepoPath`（原始 bytes 加上顯示用字串）、逐段 lstat、Windows 保留裝置名稱 |
| `src/rules.rs` | 各項路徑規則的 regex、`LANGUAGES`、`platform_hint` |
| `src/context.rs` | `project_context`、manifest 解析 |
| `src/security.rs` | `security_review` |
| `src/terms.rs` | 搜尋詞比對、DEF seeds、從檔名推斷詞 |
| `src/callgraph/{mod,python,js,go}.rs` | call graph、各種上限、`catch_unwind`、hop 擴展 |
| `src/run.rs` | 編排 map、trace、review 的流程 |
| `src/output.rs` | 輸出用的 struct、`Counter`、`ScanStats`、ASCII escape |
| `src/install.rs` | 唯一允許寫檔的模組 |

`clippy.toml` 用 `disallowed-methods` 把邊界寫成可以自動檢查的規則：`Command::new` 只能出現在 `git.rs`，寫檔只能出現在 `install.rs`，`std::net` 一律禁止。cargo-deny 另外禁止 `reqwest`、`hyper`、`ureq`、`openssl`、`native-tls`、`curl` 這類網路相關的 crate。

## 5. 資料流

```
argv
 └─ cli 驗證（含使用者給的詞長度）
     └─ tickets 驗證（在任何 git 呼叫之前執行；錯誤訊息只寫第幾個，不寫 URL）
         ├─ install user    → 讀入文件和 current_exe() → 檢查 → 寫入文件和 bin/
         ├─ install project → 找到 git toplevel → 檢查 → 只寫入文件
         └─ git root → 選擇 scope → Snapshot{Worktree|Index|Commit}
             ├─ review：base_tip、merge-base、changed（沒有變更就直接輸出並結束）
             ├─ inventory → project_context → security_review → areas、entry、documents
             ├─ review：hunks → seeds（AST + DEF）→ stems → git log
             ├─ terms：推斷出的詞超過 200 字元就略過 → 去重 → 取前 32 個
             └─ 主掃描（最多 5000 個檔案）→ hits（最多 3000 筆）、edges、parse_errors
                 → call_candidates_hop_1/2
 └─ JSON 輸出（ASCII、縮排 1）
```

## 6. 分 Phase 計畫

每個 Phase 都要通過的標準驗收：

```bash
cargo fmt --check
cargo clippy --all-targets --locked -- -D warnings
cargo test --locked
cargo deny check
make check   # Phase 0–8：Python smoke 測試全過，ruff 通過
```

### smoke 契約的接手對照

smoke.py 的每項檢查都要在 cargo 整合測試中重現。下表列出哪個 Phase 讓哪些檢查轉綠：

| Phase | 接手的 smoke 檢查 |
|---|---|
| 1 | git scope（branch、index、worktree）、missing ref、incompatible scopes、所有 ticket 檢查（#40 之後是 9 個拒絕 case，含 IPv6 和不回顯帳密）、狀態不變、untracked count、empty diff |
| 2 | entry、languages、signals、不輸出原始值、dev dependency、行號證據、focus/limit、map 不做審查宣稱、各 snapshot 互不干擾、security_review 的各項檢查、invalid json、刪除的 manifest、unknown stack、symlink manifest、manifest 上限 |
| 3 | history and ADR、trace revision、rename and delete、TypeScript 宣告、跨語言事件（`other_file_hits.items == [["consumer.py",2,"order.created"]]`，要完全相等） |
| 4 | import alias（`call_candidates_hop_1` 包含 `["orders.checkout.checkout","orders.pricing.payable_cents","orders/checkout.py",4]`）、two hops、parser fallback（`coverage.parse_errors.python == 1`） |
| 5 | install 的 4 個目標、no overwrite、local adapter、single-file install（改寫成：binary 單獨複製到其他地方，仍能安裝完整 bundle）、雙語、審查指引 |

### Phase 0：骨架與 CI 去風險
`ci: add rust crate skeleton and cross-platform build checks`

- **檔案**：`Cargo.toml`（`version = "0.0.0"`、`publish = false`、clippy 的 deny lints、`panic = "unwind"`）、`Cargo.lock`、`rust-toolchain.toml`、`clippy.toml`、`deny.toml`、`.cargo/config.toml`、`.gitattributes`、`.gitignore`、`src/main.rs`（只做 `--version`、`--help`，其他指令一律 exit 2）、`src/callgraph/mod.rs`（只有 `language_for`）、`tests/grammar_load.rs`、`tests/version.rs`、`ci.yml`（新增 `rust-test` 4 平台 matrix、`rust-lint`、`rust-deny`，並加進 `ci-ok.needs`）、`dependabot.yml`（新增 cargo）、`Makefile`。
- **TDD**：
  1. 5 種 grammar（Python、JS、TS、TSX、Go）的 `set_language` 都要成功，最小的合法程式碼解析後沒有錯誤。`language_for("rb")` 回傳 `None`。
  2. `--version` 輸出 `repo-context-review 0.0.0`；`map` exit 2。
  3. 用 `include_bytes!("../SKILL.md")` 讀進來的內容以 `---\nname: repo-context-review\n` 開頭。這個測試在 Windows 上也要通過，用來防 G10。
- **規則**：新 action 的 SHA 要用 `gh api` 查出來，不能憑記憶填。license 的 allow list 依實際結果收斂，不能用萬用字元。
- **不做**：任何 CLI 功能、release，也不改使用者文件。

### Phase 1：CLI、tickets、git、scope
`feat(rust): port argument validation, tickets and git scopes`

- **參數驗證表**：install 混用其他參數、trace 沒有名稱、mutable scope 加 `--head`、沒給 scope 或給了兩個 scope、`--limit` 是 0、201 或 `x`、`map --ticket`、參數縮寫、詞長 201 字元，這些都要 exit 2。詞長剛好 200 字元或 200 個中文字，不能因為長度失敗。
- **tickets**：去重並保留 fragment；`HTTPS://`、空 port、port 0 都接受；`+1`、`١`、65536 拒絕為 invalid port；括號不成對和 `[::1]x` 拒絕為 invalid host（跟 #40 一致）；host 缺少、含空白或控制字元、長度剛好 2048 和 2049、帶帳密且不回顯。
- **git**：固定前綴是 `--no-pager --no-optional-locks -c core.fsmonitor=false -c core.untrackedCache=false -c diff.renames=false -c log.showSignature=false`。env 帶 `GIT_NO_LAZY_FETCH=1`、`GIT_TERMINAL_PROMPT=0`、`GIT_PAGER=cat`。REF 一律放在 `--end-of-options` 之後，pathspec 用 `:(literal)`，參數用 `OsString`，完全不經過 shell。
- **scope 表**：map、map --head、review --base、--base 加 --head、--staged、--worktree、空 diff、criss-cross（兩個 merge base 時 exit 2）、unmerged index（exit 1）。每個指令跑完後，`git status` 和 `.git/index` 的 bytes 都不變。
- **negative test**：`--base '--output=pwned'` 這類參數不能產生檔案；不在 git repo 裡要 exit 1；Windows 上 repo 裡放一個假的 `git.exe` 時不能被執行（G9）。
- **JSON formatter**：`\uXXXX`、surrogate pair、縮排 1、`None` 的 key 不輸出。
- **`tests/parity.rs`**（`#[ignore]`，只在 ubuntu 上跑）：跟 Python 版比對輸出。比對前先做名稱映射，剝掉新增的計數器和還沒實作的 key，並避開 D4b、D6 刻意改變的行為。

### Phase 2：Blob、規則、project_context、security_review
`feat(rust): port blob scanning, project context and security prompts`

- 每條路徑規則都寫正例和反例（含 G11）。POSIX 路徑的語意要鎖住：`suffix('.py') == ''`、`parents('a/b') == ['a','.']`。
- `PACKAGE_TOKEN` 測試表：`psycopg[binary]`、`spring-boot-starter-web`、`mysqlclient-foo`、`xpg`、`a.pg`、`@pg`、大小寫、`#` 之後的註解、以 `-r` 或 `--` 開頭的行。
- package.json：只讀四個 dependency 區段；壞掉的 JSON、10,000 層巢狀、`NaN` 都計為 `invalid_json`。
- BlobReader：剛好 512 KiB 和多 1 byte 的邊界、讀到 oversize 之後 stream 仍要正確、含 NUL 判為 binary、32 MiB 總預算、object 不存在時 exit 1。worktree 模式下的 symlink（最後一段或中間目錄）、已刪除的檔案、目錄，都計為 `missing_or_link`。
- D3：用 `update-index --cacheinfo` 造一個 `\xff.py`。輸出要有 U+FFFD，`non_utf8_paths == 1`，而且內容確實有被掃描。
- 惡意檔名：含換行、以 `-` 開頭、`:(glob)*`、引號、中文；Windows 保留名稱 `aux.c`、`con.md`。

### Phase 3：hunks、terms、hits
`feat(rust): port hunks, term inference and text search`

- hunk 解析：只有一行的 hunk、新增檔、刪除段、數字溢位不能 panic、每邊最多 10 個。
- DEF seeds：往前最多找 100 行，以字元截斷，行號超出範圍時 clamp。
- 搜尋詞測試表：`retarget` 和 `retarget_id`、`_id` 和 `user_id`、長詞優先、`ab`/`abc` 回退到較短的詞、`é` 和 `café`、`omitted_terms`。推斷出來的 201 字元詞要 exit 0，計入 `long_terms_skipped`，而且不佔 32 個詞的名額。
- D4b：檔案含 `\f`、` `、單獨的 `\r` 時，行號要跟 `git grep -n` 一致。
- hits：最多 3000 筆、每行只取第一個 match、掃描順序、`file_budget_skips`。

### Phase 4：Python call graph、hop
`feat(rust): port python call candidates with tree-sitter`

- **相對 import 解析表**：`.pricing as due`、`__init__.py` 裡的 `from . import x`、`from ..m import c as d`、層數超出時的處理、根目錄的 `__init__.py`、`import a.b as c`、`import *`、在 import 之前就呼叫。
- **scope 和 dest 表**：模組層、函式、method 的 `self.g`、async、decorator（G6）、預設參數、lambda、巢狀函式、`a().b()`、`x[0].m()`、f-string、跨多行的呼叫。
- **AST seeds**：decorator 那一行有改到時要 seed，尾端註解有改到時不 seed，順序用 BFS，`has_error` 時只保留 DEF。
- **parse_errors**：`coverage` 和 `after_scan` 都是 1，`before_scan` 不出現這個 key，正常檔案也不出現。
- **hop 擴展表**：hop 1 比對 target 或 caller；hop 2 只比對 target；下一層的 active 集合；去重；前 200 筆；模組層的 caller；非識別字的名稱不加入 active。
- **negative test**：10,000 層括號、2,000 層 `if`、512 KiB 的 `(`、隨機 bytes，都要 exit 0，而且計入 parse_errors。每個檔案最多 2 秒，並用 `catch_unwind` 包住。
- **效能**：用 `hyperfine` 在 5,000 個檔案的 repo 上比較 Python 版和 Rust 版。Rust 版比較慢就不合併。

### Phase 5：install
`feat(rust): port install with embedded docs and user binary copy`

- `install user`：兩個目錄各有 6 份文件，每份都逐 byte 相等；`bin/` 裡的 binary 跟原本的逐 byte 相等，而且可以執行。
- `install project`：在 toplevel 安裝，沒有 `bin/`。不在 git repo 裡要 exit 1。
- 安裝後的 binary 能跑 `trace order.created`，`total == 2`。
- 把 binary 單獨複製到 tempdir 再 install，仍然完整。
- 失敗情境：目標已存在、各層 symlink、dangling symlink、`.agents` 是一般檔案（G4）、重複安裝。這些情況都不能寫入任何東西，原本的內容也不能變。
- 嵌入清單要涵蓋 `references/**/*.md`，SKILL.md 的 front matter 不能是 CRLF。

### Phase 6：TS/JS、Go
`feat(rust): add typescript, javascript and go call candidates`

- 模組 id 的算法：去掉副檔名，把 `/` 換成 `.`，再去掉結尾的 `.index`。
- TS/JS 測試表：具名 import 加別名、namespace import、default import（`web.lib.default`）、套件 import、`require` 不解析、re-export 不追、超出 repo 根目錄的相對路徑、decorator、`new Foo()`、`a?.b()`、匿名的 default function、TSX、seeds。**必要驗收**：hop 2 包含 `web.api.submit`。
- Go 測試表：import 別名、receiver method（**必要驗收**：hop 2 包含 `orders.api.Handler.Submit`）、`yaml.v3` 這種版本後綴、`_` 和 `.` import、同 package 內的呼叫、`s.repo.Save()`、泛型和匿名函式不產生 edge、`go` 和 `defer`、seeds。
- negative test：100,000 層巢狀的 JS、深層巢狀的 Go func literal、512 KiB 單行的 JS。

### Phase 7：Release
`ci: add release workflow with checksums and provenance`

- **觸發**：`v*` tag。也可以用 `workflow_dispatch` 加 `dry_run`（預設 true），手動觸發一定不會建立 Release。
- **權限**：頂層 `{}`。build 只給 `contents: read`；attest 給 `id-token: write` 和 `attestations: write`；publish 掛在 `environment: release`，只給 `contents: write`。
- **build**：在 4 個原生 runner 上執行，不使用任何 cache，跑 `cargo test --release` 和 `cargo build --release`。tag 觸發時檢查 tag 版本等於 Cargo.toml 的版本。
- **attest**：產生 `SHA256SUMS`，用 `actions/attest-build-provenance` 簽證。**publish**：`gh release create --verify-tag`。
- **workflow 內的自我驗證**：跑 `--version`、`sha256sum -c`、`gh attestation verify --signer-workflow`。
- **驗收**：合併後在 main 上跑一次 dry run，必須全綠；手動驗證 `cargo install --git --rev`。
- **維護者要在 GitHub UI 設定**：`v*` 的 tag ruleset，以及 `release` environment 的審核人。

### Phase 8：凍結 JSON 和 CLI 契約
`docs: freeze the 1.0.0 JSON and CLI contract`

- 在 `docs/research.md` 和 `docs/research.zh-TW.md` 都新增「JSON 與 CLI 契約（1.0.0）」一段，內容包括：
  - top-level key 表（名稱、型別、出現條件、屬於契約還是資訊性）
  - 清單、hit、edge、hunks 的形狀
  - 計數器的出現規則
  - CLI 的子指令、flag、上限、exit code
  - 版本政策
- **版本政策**：
  - **major**：移除或改名 key、改變 tuple 的順序或型別、改變 exit code、移除 flag 或改變語意、降低上限。
  - **minor**：新增 key、計數器、flag、語言，或提高上限。
  - **patch**：不改變上述形狀的修正。
- `tests/json_contract.rs`：
  - 每個契約 key 在符合條件時都要出現，型別也要正確；實際輸出的 top-level key 都必須在清單裡。
  - 中英兩份文件列出的 key 集合，都要等於測試裡凍結的清單。
- 這個 PR 合併後到 Phase 9 之間，main 上的 Python 版欄位名稱還是舊的。建議兩個 PR 接連合併。

### Phase 9：切換並發布 v1.0.0
`feat!: switch the skill to the rust binary`

- 把 `Cargo.toml` 的版本升到 1.0.0。
- 更新以下文件，中英一起改：
  - SKILL.md：binary 的找法（先找 `bin/`，再找 PATH）、tree-sitter 支援的語言、新的欄位名稱。
  - README：從 release 下載、`sha256sum -c`、`gh attestation verify`、`install user`，或改用 `cargo install --git --tag v1.0.0 --locked`。
  - docs/research：同 G8。
  - CONTRIBUTING：同 G1，並補上版本政策。
  - SECURITY.md：release 完整性、PATH 的殘餘風險。
  - Issue template（G12）。
- CI：移除 Python 的 `test` 和 `lint`，`ci-ok.needs` 改成 `[rust-lint, rust-test, rust-deny]`。Makefile 全部改成呼叫 cargo。
- 刪除 `scripts/repo_context.py`、`tests/smoke.py`、`tests/parity.rs`。
- **TDD**：
  - 所有文件都不再出現 `repo_context.py`、`python3 -I -B`、`python_candidates`、`python_parse_errors`。
  - README 表格列出的每個 flag，都要出現在 `--help` 裡。
  - SKILL.md 中英兩段都有 PATH fallback 的說明。
- **合併後**：維護者打 `v1.0.0` tag，核准 `release` environment，然後實際跑一次 attestation verify 和 `cargo install --tag`。

## 7. Trust boundary

| 輸入 | 信任程度 | 控制措施 |
|---|---|---|
| argv（REF、NAME、terms、focus、tickets） | 不可信，agent 可能受到 prompt injection 影響 | clap 驗證；REF 放在 `--end-of-options` 之後；詞長上限；ticket 只驗證不連線，錯誤訊息不含 URL |
| 檔名 | 不可信 | 原始 bytes、`:(literal)`、不經 shell、lossy 輸出加計數、Windows 保留名稱 |
| blob 內容、manifest | 不可信 | 大小和總量上限、偵測 binary、lossy 解碼、在字元邊界切片、行號 clamp、遞迴上限 |
| AST | 不可信 | 深度和時間上限、迭代走訪、`catch_unwind`、parse_errors |
| 工作區檔案系統 | 不可信 | 逐段 lstat，只開一般檔案 |
| git config 和 attributes | 不在防護範圍（SECURITY.md 已寫明） | 用 `-c` 強化設定，加上 `--no-ext-diff --no-textconv` |
| git 執行檔的路徑解析 | cwd 不可信 | Windows negative test |
| HOME、PATH | 可信 | install 時檢查三層 symlink；PATH 的殘餘風險寫進文件 |
| CI 和 release | — | 最小權限、pin SHA、release 不用 cache、ruleset 加 environment 核准、checksum 加 attestation |
| 依賴 | 半可信 | `--locked`、cargo-deny、禁止網路類 crate、`publish = false` |

## 8. 風險

- **tree-sitter API 變動**：Phase 0 固定版本，Phase 4 把 API 包在一層封裝裡。
- **grammar 的 C 程式碼 segfault**：`catch_unwind` 攔不到。靠固定版本、hostile 測試語料和檔案大小上限來緩解。
- **Windows 的 symlink 和 junction 測試**：git 層的 symlink 用 `update-index --cacheinfo 120000` 造；檔案系統層的測試標 `cfg(unix)`。junction 是否會被 `is_symlink` 判定為 symlink，需要驗證。
- **CI 時間變長**：推估每次 5–10 分鐘。main 存 cache，PR 只讀 cache。
- **1.0.0 之後的契約**：任何形狀上的改動都要依版本政策升版號。主要防線是契約測試和中英文件同步測試。

## 9. 工作量（推估，單人天）

| Phase | 內容 | 推估 |
|---|---|---|
| 0 | 骨架、CI 去風險 | 1 |
| 1 | CLI、tickets、git、scope | 2 |
| 2 | blobs、規則、project_context | 2–2.5 |
| 3 | hunks、terms、hits | 2 |
| 4 | Python call graph、hop、效能量測 | 2.5–3 |
| 5 | install | 1–1.5 |
| 6 | TS/JS、Go | 3.5–4.5 |
| 7 | release、dry run | 1.5–2 |
| 8 | 契約凍結 | 1 |
| 9 | 切換、v1.0.0 | 1.5–2 |
| **合計** | | **約 18–21.5** |

這些數字是依程式碼量和測試數量推估的，沒有歷史資料佐證。最可能超時的是 Phase 4 和 Phase 6。
