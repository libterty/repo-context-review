# Verify each edge

| Boundary | Trace | Look for counterevidence |
|---|---|---|
| FastAPI | Import aliases, dependencies, router registration and response models | Overrides, validators, serialization aliases |
| JS, TS, Go or Java | Exports, type aliases, interface implementations and bindings | Adapters, type narrowing, versions actually deployed |
| Streams or events | Producer keys, payload, subscriber group, handler, ack and retry | Schema versions, dual reads, deduplication and replay |
| SQL or ETL | Migration, queries, ORM, views and transaction boundaries | Backfills and compatibility with older application versions |
| Terraform or ECS | Module input, output, task definition, environment variable and reader | Overrides and deployment order. Avoid state files, secrets and plan execution. |
| SSE | Router, generator, proxy timeout, event format and client parser | Heartbeat, disconnect cleanup and reconnection |

For a renamed event field, confirm the producer can reach a consumer that still requires the old key. Check for transforms and dual reads. If the consumer is unavailable, note the missing version or contract. Use the Git examples below with verified values.

# 哪些線索足以支持結論

| 遇到的變更 | 先找 | 再找能推翻疑點的證據 |
|---|---|---|
| Python / FastAPI | import as、Depends、include_router、response_model、背景任務 | 依環境覆寫的 dependency、validator、序列化 alias |
| JS / TS / Go / Java | re-export、path alias、interface 的實作與實際註冊 | 型別收窄、adapter、執行時使用的建置版本 |
| Redis Streams / 事件 | producer 的 key 與 payload、consumer group、handler、ack 與重試 | schema 版本、相容讀取、去重與重播 |
| PostgreSQL / ETL | migration、SQL、ORM、view、報表與交易邊界 | 舊版服務與新 schema 能否同時運作、回填順序 |
| Terraform / ECS | module input → output → task definition → 環境變數 → 設定讀取處 | workspace、環境覆寫、資源建立條件、部署順序。不要執行 plan 或讀取 state 和 secrets |
| SSE | route、generator、proxy timeout、事件格式、前端 parser | heartbeat、斷線清理、重連與終止處理 |

## 歷史與範圍

在正確的舊版或新版執行，變數皆為已確認的資料。路徑從根目錄算起。避免在大範圍查詢輸出敏感內容。

```bash
git grep -n -F -e "$term" "$rev" -- "$area"
git grep --cached -n -F -e "$term" -- "$area"
git log -8 --format='%h %cs %s' -S "$term" "$rev" -- "$area"
git log --follow -5 --format='%h %cs %s' "$rev" -- "$path"
git blame -L "$start,$end" "$rev" -- "$path"
git show --no-ext-diff --no-textconv "$commit" -- "$path"
```

- 路由或 topic 分散在字串時，先拆成固定前綴與動態成分。反查訂閱、註冊和實際部署環境。若另一個 repo 無法讀取，列出需要哪個契約或哪個 consumer 版本才能確認。
- PR 若混有重新命名、格式化與功能變更，優先驗證功能差異。跨檔比較時記下完整 SHA。命中舊 ADR 要找 superseded 標記、替代文件和其後修正。
- 例子：事件欄位從 orderId 改為 order_id。只有當新 producer 的資料確實送到仍強制讀 orderId 的 consumer，且不存在轉換層時，才能報錯。若雙讀已部署，撤回疑點。建議測試用新版 producer 輸出餵給仍在線的舊版 consumer。
