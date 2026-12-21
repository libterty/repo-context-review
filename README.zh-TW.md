# repo-context-review

[English](README.md) · **繁體中文**

從一段 diff 追到真正受影響的功能。你可以在既有 Git 專案裡用 Claude Code 或 Codex 審查變更、追呼叫鏈，並查證當初的設計決策。

例如，一行換算把 `200` 分改成 `2.0`，結帳端卻仍把結果當成 `amount_cents` 送給金流。這套 Skill 會沿著匯入別名追到結帳端，核對金流契約，再說明為什麼只測空購物車抓不到問題。[查看完整案例](docs/research.zh-TW.md#實測一行改動如何影響金流)

## 安裝

需要 Python 3.9 以上、Git 2.30 以上。無須額外安裝 Python 套件、架設索引服務或申請 Greptile 帳號。

```bash
git clone https://github.com/libterty/repo-context-review.git
cd repo-context-review
python3 -I -B scripts/repo_context.py install user
```

這會同時安裝到 `~/.agents/skills/repo-context-review` 和 `~/.claude/skills/repo-context-review`，所有專案都能用。若只想裝到特定專案，請改用以下指令，將路徑換成目標專案的位置。

```bash
S="$PWD/scripts/repo_context.py"
cd /path/to/your/project
python3 -I -B "$S" install project
```

專案安裝會在目標 Git 根目錄下建立相同的兩個相對路徑。只要其中一個目錄已存在，安裝就會停止。更新前先備份並移開這兩個目錄。要解除安裝，只需移除這兩個目錄。

## 在既有專案裡使用

**Claude Code** 用 `/repo-context-review`，**Codex** 用 `$repo-context-review`。可用繁體中文或英文提問。

```text
/repo-context-review map 從一個 API 請求開始，追到資料寫入 DB 的位置。
$repo-context-review trace order.created 找出誰發送、誰消費，以及失敗時怎麼重試。
$repo-context-review review --base origin/main 檢查這次改動會不會影響沒改到的呼叫端。
```

請將 origin/main 換成實際的合併目標。想看本機修改時，可以用 `review --staged` 或 `review --worktree`。

## 審查流程

```mermaid
flowchart TD
    A["Git diff"] --> B["辨識變更的函式與資料契約"]
    B --> C["追查依賴關係"]
    C --> D["上游呼叫端"]
    C --> E["下游依賴"]
    C --> F["跨服務資料流"]
    D --> G["核對受影響的路徑"]
    E --> G
    F --> G
    H["Git 歷史與 ADR"] --> I["查證專案背景"]
    J["測試與架構文件"] --> I
    K["AGENTS.md 與 CLAUDE.md"] --> I
    G --> L["比較修改前後的行為"]
    I --> L
    L --> M["檢查防護條件與反例"]
    M --> N["列出問題與證據"]
```

## 從終端機查資料

在目標專案內執行。CLI 會輸出 JSON，供你或 Agent 進一步查證。

```bash
S="$HOME/.agents/skills/repo-context-review/scripts/repo_context.py"
python3 -I -B "$S" map
python3 -I -B "$S" trace "order.created" --head HEAD
python3 -I -B "$S" review --base origin/main --head HEAD
python3 -I -B "$S" review --staged
python3 -I -B "$S" review --worktree --focus services/orders --term order_id
```

| 模式 | 分析範圍 |
|---|---|
| `map` | 主要目錄、可能的程式入口與文件 |
| `trace NAME` | 符號或事件的引用位置，以及 Python 呼叫線索 |
| `review --base REF` | 從與 REF 的共同祖先比到指定 head，不含本機修改 |
| `review --staged` | 從 HEAD 比到暫存區 |
| `review --worktree` | 從 HEAD 比到工作區已追蹤的檔案，含暫存修改 |

map 和 trace 預設讀取工作區已追蹤的檔案，可用 `--head REF` 指定版本。工具不分析未追蹤檔案的內容，也不會自動更新遠端分支。

## 限制與資料處理

Python AST 最多追兩層候選呼叫。其他語言以文字和宣告位置為主。匯入別名、動態派發、事件綁定和實際環境設定都需要再確認。下結論前先看 `coverage`、`shallow` 與各項結果的 `total`。[研究筆記與掃描上限](docs/research.zh-TW.md)

分析程式在本機執行，不呼叫模型 API。請在信任的 Git 專案執行，Git 可能因為 filter 或缺少物件而呼叫外部程式或連線。Agent 讀取的內容仍可能送到設定的模型。檔名排除規則無法保證濾掉所有機密資訊。

## 測試

在本專案根目錄執行 `python3 -I -B tests/smoke.py`。測試會建立暫時的 Git 專案，並使用獨立的家目錄。
