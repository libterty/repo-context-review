# 參與貢獻

[English](CONTRIBUTING.md) · **繁體中文**

謝謝你幫忙改善 repo-context-review。這頁說明送出修改前需要知道的事。

## 環境需求

- Rust toolchain。版本固定在 `rust-toolchain.toml`，第一次執行 `cargo` 時 rustup 會自動安裝。
- C compiler，因為 tree-sitter 的 grammar 是 C 程式碼（Xcode command line tools、`gcc` 或 MSVC）。
- Git 2.30 以上
- `make`，以及 `make deny` 會用到的 [cargo-deny](https://github.com/EmbarkStudios/cargo-deny)：`cargo install --locked cargo-deny`。
- `make lint` 會用 [ShellCheck](https://www.shellcheck.net/) 檢查 `scripts/repo-context-review-upgrade`（`brew install shellcheck` 或 `apt-get install shellcheck`）。

## 執行檢查

```bash
git clone https://github.com/libterty/repo-context-review.git
cd repo-context-review
make check
```

`make check` 跟 CI 跑的檢查一樣：

- `make test` 執行 `cargo test --locked`。測試會建立暫時的 Git 專案，並使用獨立的家目錄。
- `make lint` 執行 `cargo fmt --check`，以及把警告當錯誤的 clippy。
- `make deny` 執行 `cargo deny check`（弱點公告、授權、禁用的 crate 和來源）。

執行 `make help` 可以列出所有目標。

每個 pull request 的 CI 會在 Linux 和 Windows 上跑測試。macOS arm64 的測試另外放在 `macOS` workflow，等可能影響建置的變更進了 `main` 才跑。在 Mac 上開發的話，本機的 `make check` 就會涵蓋 macOS。

## Commit 與 PR

- Commit message 和 PR 標題用 [Conventional Commits](https://www.conventionalcommits.org/)，英文祈使句，結尾不加句號，例如 `fix(review): keep staged renames in the diff`。
- 一個 PR 只做一件事，用 squash merge 合進 `main`。
- 照 PR 範本填寫：改了什麼、怎麼驗證、勾選清單。
- 不要把私有程式碼、真的 token 或內部路徑放進 issue、PR、測試資料，或你貼上的指令輸出。

## 修改 JSON 或 CLI

欄位、參數、上限和 exit code 都是契約。修改時遵守 [docs/research.zh-TW.md](docs/research.zh-TW.md#json-與-cli-契約100) 的版本政策，並在同一個 PR 更新中英文的契約表和 `tests/json_contract.rs`。

## 文件

英文是正本，繁體中文要在同一個 PR 一起改。

- `README.md`、`CONTRIBUTING.md` 和 `docs/research.md` 的翻譯是另一個檔案：`*.zh-TW.md`。
- `SKILL.md` 和 `references/*.md` 是單檔雙語，英文在前、繁體中文在後，兩半要一起改。
- 繁體中文用台灣的用語和寫法。
- `references/projects/secrets/` 放私有 repo 的本機專用設定檔。git 會忽略它，binary 不會打包它，測試也會跳過它。不要把它加進 `src/install.rs` 的 `DOCS`。在 checkout 裡執行 `repo-context-review sync-profiles` 可以把它複製到兩個使用者安裝目錄；如果目的地在某個 Git repo 裡（例如放 `~/.claude` 的 dotfiles repo）而且會被 commit，它會拒絕。升級腳本會把設定檔搬到新安裝。

## 安全問題

不要用公開 issue、PR、Discussion 或 commit message 回報安全問題，請依照 [SECURITY.md](SECURITY.md) 處理。

## 行為準則

這個專案遵守[行為準則](CODE_OF_CONDUCT.md)。
