# 參與貢獻

[English](CONTRIBUTING.md) · **繁體中文**

謝謝你幫忙改善 repo-context-review。這頁說明送出修改前需要知道的事。

## 環境需求

- Python 3.9 以上
- Git 2.30 以上
- `make`，以及 `make lint` 會用到的 [ruff](https://docs.astral.sh/ruff/)。有裝 [uv](https://docs.astral.sh/uv/) 的話，`make lint` 會透過 `uvx` 執行固定版本的 ruff。

沒有其他 Python 套件相依。

## 執行檢查

```bash
git clone https://github.com/libterty/repo-context-review.git
cd repo-context-review
make check
```

`make check` 跟 CI 跑的檢查一樣：

- `make test` 執行 `python3 -I -B tests/smoke.py`（43 項）。測試會建立暫時的 Git 專案，並使用獨立的家目錄。
- `make lint` 用 ruff 只檢查 `E9,F`（語法錯誤、未定義和沒用到的名稱）。

執行 `make help` 可以列出所有目標。

## Commit 與 PR

- Commit message 和 PR 標題用 [Conventional Commits](https://www.conventionalcommits.org/)，英文祈使句，結尾不加句號，例如 `fix(review): keep staged renames in the diff`。
- 一個 PR 只做一件事，用 squash merge 合進 `main`。
- 照 PR 範本填寫：改了什麼、怎麼驗證、勾選清單。
- 不要把私有程式碼、真的 token 或內部路徑放進 issue、PR、測試資料，或你貼上的指令輸出。

## 文件

英文是正本，繁體中文要在同一個 PR 一起改。

- `README.md`、`CONTRIBUTING.md` 和 `docs/research.md` 的翻譯是另一個檔案：`*.zh-TW.md`。
- `SKILL.md` 和 `references/*.md` 是單檔雙語，英文在前、繁體中文在後，兩半要一起改。
- 繁體中文用台灣的用語和寫法。

## 安全問題

不要用公開 issue、PR、Discussion 或 commit message 回報安全問題，請依照 [SECURITY.md](SECURITY.md) 處理。

## 行為準則

這個專案遵守[行為準則](CODE_OF_CONDUCT.md)。
