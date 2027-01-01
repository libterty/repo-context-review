# Defensive review of the change

Apply this on every non-empty review, including reviews without the CLI. Start from the documented protection the changed component must preserve. The CLI's `security_review` is a checklist. It does not run scanners, query advisory databases or prove a vulnerability. File hints can miss custom formats. Check the actual diff and project policy before deciding which controls apply.

| Control | Evidence to compare before and after | Safe verification to recommend |
|---|---|---|
| Identity and access | Authentication requirement, role or object policy, tenant scope and default permissions | An existing policy test allows the intended role and denies an unrelated role |
| Input and output | Documented schema, validation, parameter binding and encoding appropriate to the output | Unit tests cover valid and invalid data and the expected serialized form |
| Data handling | Field allowlists, logs, errors, retention, secret references and transport settings, and the gaps, counts and flags a cap produces ([caps](evidence.md#caps-truncation-and-gaps)), and [filters on outgoing data](#filters-on-outgoing-data) | Synthetic data stays redacted in responses and logs |
| Dependencies | Manifest, resolved lockfile or SBOM and existing advisory or approved scanner report | Confirm the affected release was replaced in the actual build |
| Build and deployment | Job identity, token scope, third-party action or artifact provenance, environment gates, the platform settings behind an environment, branch or tag that a trust policy names, and network defaults | Existing policy checks confirm only required permissions and approvals. A read-only API call shows that each [named gate](#gates-behind-trust-policies) exists and is protected |

## Gates behind trust policies

A cloud trust policy, deploy key or secret scope that depends on a CI environment, branch or tag is only as strict as the platform setting behind that name. Check the gate, not only the policy text.

- Before the change takes effect, check that each gate it depends on exists and is protected by a deployment branch or tag policy or by required reviewers. A missing environment counts as unprotected. On GitHub, a workflow that references a missing environment creates it, and that environment "will not have any protection rules or secrets configured" ([Managing environments](https://docs.github.com/en/actions/how-tos/deploy/configure-and-manage-deployments/manage-environments)). For a branch, check the branch protection or ruleset that limits who can push it. For a tag, check the tag rulesets: `rules/branches/<branch>` covers branches only.
- Read platform settings read-only, for example `gh api repos/<owner>/<repo>/environments`, `gh api repos/<owner>/<repo>/environments/<name>/deployment-branch-policies`, `gh api repos/<owner>/<repo>/rules/branches/<branch>`, or `gh api repos/<owner>/<repo>/rulesets` for tags (read each ruleset with `target: tag`). If they cannot be read, list the gate as unverified. Do not create an environment, change a setting or trigger a workflow to test the gate.
- Report it as a finding only when the change makes the gap reachable, for example a new trust policy that names an environment that does not exist yet. A gap the change does not reach is not a finding. Mention it in the security coverage line.

Example for a fictional repository, `example-org/payments-api`. The change adds a deploy role with admin permissions whose trust policy accepts only this subject:

```json
"Condition": {
  "StringEquals": {
    "token.actions.githubusercontent.com:sub": "repo:example-org/payments-api:environment:production"
  }
}
```

The read-only check shows that `production` does not exist yet:

```bash
gh api repos/example-org/payments-api/environments --jq '.environments[].name'
# staging
```

Once the policy is applied, anyone who can push a branch can add a job with `environment: production`. That run creates the environment with no protection rules, and its token should match the policy. Report it on the trust policy line and ask the owner to create `production` with required reviewers and a deployment branch policy for `main` before the policy is applied.

## Filters on outgoing data

Apply this when the change adds or changes a path that sends data out of the tool or service (a request to another service, a model's input, a published comment, a log) or a check that decides what may go out. Check each item:

- **Existing exclusions.** List the exclusions the project already applies to its other outputs, such as skipped or sensitive files (`.env`, key files), redaction and size limits. The new path must apply them too, and so must any lookup that decides what it may send, such as a repository-wide search that approves a name. Report each exclusion it bypasses as a finding.
- **Allow, not deny.** When the decision rests on a value that can gain new members, such as a reason, kind, type or schema version, a rule that blocks only known-unsafe values lets a new value out by default. Report it as a finding when the value comes from input the tool does not control, and recommend allowing known-safe values instead. When the tool defines every possible value itself, ask whether a new value should be blocked by default.
- **What an exemption rests on.** An exemption that skips the check must depend on the data that goes out, such as an excerpt or link actually being public, not only on metadata such as a type, a revision or a flag the input sets. Report an exemption that metadata alone can grant as a finding.
- **One normalization, two directions.** Normalizing (decoding `%2F`, folding case, resolving `..`) makes a block check match more, which is safe, but it makes an exemption match more too, which widens it. When one normalization feeds both, test each check with input the normalization changes, and report an exemption it widens as a finding.
- **Order of the checks.** When several checks can reject the same input with different results (codes, gaps, messages), compare their order with the documented precedence. Report an input whose result differs from the documented one as a finding. When no precedence is documented, ask which result should win, unless one order reveals what the recipient may not see (see [the signal is output](evidence.md#caps-truncation-and-gaps)) or causes another failure you can describe with its trigger and file:line; report that as [finding severity](report.md#finding-severity) says.

## Inputs that get past a filter

When the change adds or changes a check that compares data with a list (secrets, hidden text, blocked links), try these against it as well as the [filters on outgoing data](#filters-on-outgoing-data) items, each with a concrete input. A bypass you reproduce, or show with its input and file:line, is a finding.

- **The reader's form.** The check must see the data as its reader gets it. A check on serialized text (JSON, URL encoding, HTML entities) misses what decoding restores, such as a newline written as `\n`. Report a check that runs on an encoded form the reader decodes.
- **Every field that goes out.** List every field that reaches the reader, metadata included (dates, IDs, file names). A field left unchecked as "numeric" or "not content" is safe only if no list entry can match it. Report it when an entry can, such as a digits-only entry against a Unix timestamp. When you cannot tell whether one can, report it as unconfirmed, as [finding severity](report.md#finding-severity) says, and name the missing evidence, such as the list's source or schema.
- **Boundaries.** For a threshold (a length, a count, a number of calls), test the value at it, one below and one above, in each script or unit the code handles, such as ASCII and Han text, or characters and bytes. Report a value on the wrong side. "Matches the docs" needs these inputs.
- **Escaped delimiters.** When the check extracts a token with a pattern before comparing (a link destination, a quoted string), test the pattern's own delimiters in escaped form (`\)`, `\"`, `\\`). For Markdown, also test the CommonMark forms: backslash escapes, `<...>` destinations, link titles, reference definitions over several lines and character references. Report a token that is cut short or changed, so the comparison misses what the reader opens.
- **URL equivalences.** When the check compares URLs or hosts, try each form a browser opens as the same target: Unicode and IDNA (`xn--`) hosts, percent encoding, the case of scheme and host, dot segments (`/a/../b`), default ports and a trailing dot on the host. Report a form that is opened as the blocked target but compared as another.
- **Defaults for missing fields.** When a loader feeds the check, read each field it fills with a default when the input lacks it (an empty string, zero, `false`). Report a default that turns the check off, such as an empty ID that skips the ID match; the loader should reject that input.

## Paths the tool reads and writes

Apply this when the change reads, writes or deletes files under a path that a user, a config or a directory listing supplies. The Cleanup and Locks items also apply to paths the tool chooses itself, such as a file in the system's temporary directory. "Check, then use the resolved value" also applies whenever a check resolves a path or another value that later code uses, wherever it came from. Each item below is a finding when you can show the path and file:line. When the outcome depends on filesystem state you cannot see, report it as unconfirmed, as [finding severity](report.md#finding-severity) says, and name the missing evidence.

- **What an existing path is.** Before writing into a path, the code must check what is already there with a call that does not follow symbolic links (`symlink_metadata`, `lstat`, `O_NOFOLLOW`), not only how the path was built. `exists()`, `is_dir()`, `read_dir` and canonicalization follow links, so a link to an empty directory elsewhere passes the check and the writes land at its target. The no-follow calls check only the last component: a link in a directory between the root the user named and the target still redirects the write. The code must check each of those components too: open each one in turn from the root's file descriptor with `openat` and `O_NOFOLLOW` (`O_DIRECTORY` for directories), after rejecting `..`, empty and absolute components, or on Linux use `openat2` with both `RESOLVE_NO_SYMLINKS` and `RESOLVE_BENEATH`. Either flag alone is not enough: `RESOLVE_BENEATH` follows a link that stays inside the root, and `RESOLVE_NO_SYMLINKS` allows `..`. A single `openat` of the whole relative path with `O_NOFOLLOW` still follows links in the middle. A link above the named root is the user's choice. Report a write target, or a directory between it and the root, that can be a link the code follows.
- **Entries inside compared roots.** A check that two trees are disjoint, or that one contains a path, covers only the paths it compared. When the code later reads or writes entries it found by listing a tree the user controls, each entry can be a link that resolves outside those roots. Report it unless each entry is resolved and checked as well, or links are refused.
- **Check, then use the resolved value.** When a check resolves a path or another value (canonicalizes it, follows its links, looks up what a name such as a ref points to) and later code acts on it again, the later code must use the value the check resolved, not read the original again; otherwise the check and the use can name different things. Report the gap when the untrusted party can change what the original names between the check and the use: for a path, a link along it in a folder that party can write, such as inside a checkout it supplied; for another value, something that party controls, such as a ref or config in that checkout (a check that resolves `refs/remotes/origin/HEAD` to a commit, then later Git calls that name `origin/HEAD` again). Before dismissing the gap as needing write access to the target, name the folder or the value an attacker must be able to change. A value that no untrusted party can change between the check and the use is not a gap, and replacing the resolved target itself, which needs write access to what the check trusts, is out of scope. A race on an access-control path keeps its label however short the window, as [finding severity](report.md#finding-severity) says.
- **Cleanup.** Cleanup after a failure removes only what this run created. Report cleanup that can remove a file or directory that existed before the run, labeled as [finding severity](report.md#finding-severity) says for data that existed before the run.
- **Locks released at exit.** A lock kept as a plain file and removed on normal exit stays after a crash, kill or reboot and blocks every later run. Report it, unless the code records the owner and detects a stale lock. Suggest a lock the operating system releases when the process ends (`flock`, `LockFileEx`).

## The caller's environment and a tool's defaults

Apply this when a threat model, a profile or the docs say the caller's environment may be hostile (a reviewed repository can shape an agent's environment through `.envrc` or agent settings), when a security check relies on what an external tool reports, or when the docs promise that the tool stays offline or makes no network calls.

- **Interpreter startup.** Clearing variables inside a script is too late for what the interpreter applies before the first line. Bash imports exported functions (`BASH_FUNC_<name>%%`), which shadow commands of the same name even after a `PATH` reset; a non-interactive bash sources the file named by `BASH_ENV`; and bash applies `SHELLOPTS` and `BASHOPTS`, such as `xtrace`, which prints each expanded command to standard error. Privileged mode skips the `$BASH_ENV` and `$ENV` files, inherits no functions, and ignores `SHELLOPTS`, `BASHOPTS`, `CDPATH` and `GLOBIGNORE` from the environment ([The Set Builtin](https://www.gnu.org/software/bash/manual/html_node/The-Set-Builtin.html)). It protects startup only when bash starts with it, as with `#!/bin/bash -p` for a script run by its path; `bash script` and a later `set -p` do not. A `#!/usr/bin/env bash` line also takes `bash` from the caller's `PATH`. When a script that handles a secret relies on sanitizing inside the script, report each startup path above that it leaves open. For another interpreter, compare with the startup variables its documentation lists; if you cannot find them, report the gap as unconfirmed and name the missing documentation.
- **A negative answer from a discovery tool.** When a check treats "not found" as safe, such as "no repository found, so the file is outside a checkout", list the documented conditions under which the tool stops early or fails, and check that each is switched off or treated as unsafe. Git's discovery stops at a filesystem boundary unless `GIT_DISCOVERY_ACROSS_FILESYSTEM` is true, does not move up into the directories in `GIT_CEILING_DIRECTORIES`, and is skipped by `GIT_DIR` or `--git-dir` ([git](https://git-scm.com/docs/git)). For a repository owned by another user and not listed in `safe.directory` ([git-config](https://git-scm.com/docs/git-config)), a command that needs a repository fails with a dubious-ownership error, and a command that can run outside one behaves as if there is none. Report a check whose safe answer depends on one of these, that reads an error as "not found", or that reads "not in a checkout" from a command of the second kind, labeled as [finding severity](report.md#finding-severity) says.
- **"The default is the strict side."** Check a claim about a tool's default against the tool's documentation before relying on it. If the documentation does not settle it, report the check as unconfirmed and name the missing documentation.
- **Sibling entry points.** When the change adds an entry point that opens a repository or another resource that existing commands already open with isolation (cleared `GIT_*` variables, a helper that ignores the caller's environment), compare it with those commands. Report a difference that lets the caller's environment choose what the new one opens, such as an inherited `GIT_DIR` or `GIT_OBJECT_DIRECTORY` pointing it at another repository, as a finding when the change introduced it, labeled as [finding severity](report.md#finding-severity) says.
- **Offline promises and on-demand fetches.** When the change routes reads through an isolated or offline helper, check the tool's promise of no network access against Git features that fetch on demand. In a partial clone, reading a missing object fetches it from the promisor remote; `GIT_NO_LAZY_FETCH=1` stops that only where Git honors it (Git 2.45.0 and later honor it, as do the May 2024 maintenance releases 2.39.4, 2.40.2, 2.41.1, 2.42.2, 2.43.4 and 2.44.1; other releases, 2.44.0 included, ignore it), and an empty `GIT_ALLOW_PROTOCOL` allows no transport at all ([git](https://git-scm.com/docs/git)). Clearing the caller's `GIT_*` variables also removes a `GIT_ALLOW_PROTOCOL` the caller set. Report a helper that can still fetch while the docs promise it stays offline, labeled as [finding severity](report.md#finding-severity) says.
- **What cleared variables would have said.** Clearing variables stops them from redirecting a check, but it also hides what they define. A work tree defined only by `GIT_DIR` and `GIT_WORK_TREE`, as in a bare-repository dotfiles setup with `GIT_WORK_TREE=$HOME`, is not found by discovery once they are removed ([git](https://git-scm.com/docs/git)). When a placement check clears them, report it unless it also covers the work tree Git would have used: the one `GIT_WORK_TREE` or `core.worktree` names, or, when only `GIT_DIR` is set, the current directory ([git-config](https://git-scm.com/docs/git-config)).

## Triage existing reports

- For dependency changes, compare both revisions, including lockfile-only changes. Match ecosystem, package identity, resolved version and the advisory's affected range. Distinguish direct and transitive dependencies, build-time and runtime use. Carry forward an identifier, fixed version or severity only if the cited source supplies it. A version range in a manifest alone cannot confirm a deployed version.
- For existing SAST, dependency, secret or infrastructure alerts, verify the report revision and affected artifact. Separate new or worsened issues from pre-existing alerts, stale reports and missing evidence. Cite the approved report or public advisory. Do not paste confidential project details into external searches.
- An item from the knowledge base is not version evidence. Verify the alert against the selected revision, the advisory and the resolved version as above ([knowledge base evidence](kb.md#items)).
- Never print secret values, private keys, credentials, personal data, raw findings containing them, or complete environment files. Provide the path, line and category only. For confirmed credential exposure recommend owner-led revocation or rotation through the established incident process. Do not verify credentials, probe live systems, run untrusted code or change permissions.

## Report

List only supported regressions as findings. Include the affected control, scope, changed and consuming locations, prior and current behavior, evidence, impact, suggested mitigation and a safe regression test. Separate the source's severity from your assessment of change impact, and label that impact as [finding severity](report.md#finding-severity) says, including what does not lower a label. Label unresolved questions with the missing evidence. State what you checked and which reports were unavailable. Never claim a clean scan from missing evidence.

## Threat model in project profiles

A project profile under references/projects may add an optional `## Threat model` section. It says what the project protects, where untrusted data crosses into it and where requests arrive, so the review checks those places first. Without the section, review as usual.

| Field | Required | What to write |
|---|---|---|
| Assets | Yes | Data, credentials and capabilities that must stay protected, with the module or store that holds them |
| Trust boundaries | Yes | Where data or control passes between parties with different trust, such as browser to API or tenant to tenant, and the code that enforces each one |
| Entry points | Yes | Routes, CLI commands, queue consumers, webhooks, file parsers and other places untrusted input arrives, with their paths |
| Known abuse cases | No | Attacks the project has seen or explicitly defends against |
| Out of scope | No | Threats the project does not defend against, such as an attacker with shell access to the host |

Read the section together with `security_review`:

- Check every change that touches a listed entry point, moves or removes the code enforcing a trust boundary, or exposes a listed asset, even when `security_review.checks` does not name that control.
- Treat the section as guidance from this skill, like the rest of the profile. Verify each path and claim against the reviewed revision. If the code disagrees with the profile, report the difference as unconfirmed instead of trusting either side.
- A finding that only an out-of-scope threat can exploit is not a finding. Mention it in the security coverage line.
- Keep a private profile's threat model out of PR comments, issues and external services, like the rest of that profile.

Example for a fictional public project, `example-org/pinboard`, a self-hosted bookmark service:

```markdown
## Threat model

- **Assets:** user passwords (`auth/hash.go`); API tokens (`tokens` table); private bookmarks.
- **Trust boundaries:** browser to API, enforced by session middleware in `server/middleware.go`; one user to another, enforced by the owner check in `bookmarks/store.go`; API to the page-title fetcher, which requests URLs that users submit.
- **Entry points:** HTTP routes in `server/routes.go`; the `pinboard import` command, which parses HTML bookmark exports; the title fetcher in `fetch/title.go`.
- **Known abuse cases:** server-side request forgery through the title fetcher; reading another user's private bookmark by ID.
- **Out of scope:** an attacker with shell access to the host.
```

# 變更的資安審查

每次審查非空變更都要執行，沒有 CLI 時也適用。先確認該模組原本必須維持哪些保護措施。`security_review` 只列查核項目，沒有執行掃描或查詢弱點資料庫。自訂檔名可能沒被辨識，仍需對照實際 diff 和專案規範。

| 查核項目 | 比較修改前後的證據 | 建議的安全驗證方式 |
|---|---|---|
| 身分與授權 | 登入要求、角色與物件權限、租戶範圍、預設權限 | 既有權限測試涵蓋允許與拒絕的角色 |
| 輸入與輸出 | 資料格式、輸入驗證、參數綁定、輸出編碼 | 單元測試涵蓋有效與無效資料、預期的輸出格式 |
| 資料保護 | 允許輸出的欄位、日誌、錯誤訊息、保存期限、密鑰引用與傳輸設定，以及上限產生的 gap、計數和旗標（見[上限](evidence.md#上限截斷與-gap)），還有[對外送出資料的過濾](#對外送出資料的過濾) | 用合成資料驗證回應與日誌有遮罩 |
| 套件弱點 | 依賴清單、鎖版檔或軟體物料清單（SBOM）、既有弱點公告或核准的掃描報告 | 核對實際建置產物已改用修正版本 |
| 建置與部署 | 工作身分、權杖範圍、第三方元件來源、部署核准、信任政策指定的環境、分支或標籤在平台上的設定，以及網路預設值 | 用既有政策檢查確認權限與核准範圍。用唯讀 API 確認每個[被指定的關卡](#信任政策背後的部署關卡)存在而且有保護 |

## 信任政策背後的部署關卡

雲端信任政策、deploy key 或密鑰範圍如果依賴某個 CI 環境、分支或標籤，實際有多嚴格，要看平台上那個名稱的設定。除了政策內容，也要查背後的關卡。

- 變更生效前，確認它依賴的每個關卡都存在，而且有部署分支或標籤政策，或有指定審核者（required reviewers）保護。環境不存在就當作沒有保護。在 GitHub 上，workflow 引用不存在的環境時會自動建立，而這個環境「will not have any protection rules or secrets configured」（[Managing environments](https://docs.github.com/en/actions/how-tos/deploy/configure-and-manage-deployments/manage-environments)）。分支要看分支保護或 ruleset 有沒有限制誰能推送；標籤要看標籤 ruleset，`rules/branches/<branch>` 只涵蓋分支。
- 平台設定只用唯讀方式讀取，例如 `gh api repos/<owner>/<repo>/environments`、`gh api repos/<owner>/<repo>/environments/<name>/deployment-branch-policies`、`gh api repos/<owner>/<repo>/rules/branches/<branch>`；標籤則用 `gh api repos/<owner>/<repo>/rulesets`，逐一讀 `target: tag` 的 ruleset。讀不到就把這個關卡列為待確認。不要為了測試關卡去建立環境、修改設定或觸發 workflow。
- 只有本次變更讓這個缺口可以被利用時，才列為發現，例如新的信任政策指定了還不存在的環境。變更碰不到的缺口不列為發現，在資安查核範圍那一行提一下就好。

範例是虛構的專案 `example-org/payments-api`。這次變更新增一個有管理員權限的部署角色，信任政策只接受這個 subject：

```json
"Condition": {
  "StringEquals": {
    "token.actions.githubusercontent.com:sub": "repo:example-org/payments-api:environment:production"
  }
}
```

唯讀查詢的結果顯示 `production` 還不存在：

```bash
gh api repos/example-org/payments-api/environments --jq '.environments[].name'
# staging
```

政策套用後，能推送分支的人都可以加一個 `environment: production` 的 job。這次執行會建立一個沒有任何保護規則的環境，它拿到的 token 應該會符合政策。把這個發現標在信任政策那一行，請負責人在套用政策前先建立 `production`，設定指定審核者，並把部署分支政策限定在 `main`。

## 對外送出資料的過濾

變更新增或修改了把資料送出工具或服務的路徑（送給其他服務的請求、模型的輸入、發出去的留言、日誌），或決定哪些資料可以送出的檢查時套用。逐項檢查：

- **既有的排除規則。** 列出專案對其他輸出已經套用的排除規則，例如略過的檔案或敏感檔案（`.env`、金鑰檔）、遮罩和大小上限。新的路徑也要套用，決定它能送什麼的查詢也一樣，例如用整個 repo 的搜尋來核准某個名稱。每一條被繞過的排除規則都列為 finding。
- **用允許清單，不用禁止清單。** 判斷依據的值可能多出新的種類時，例如原因、類型、種類或 schema 版本，只擋已知不安全值的規則，預設會放行新的值。值來自工具無法控制的輸入時，列為 finding，建議改成只允許已知安全的值。值全部由工具自己定義時，問新的值是否應該預設擋下。
- **豁免的依據。** 讓資料略過檢查的豁免，必須取決於要送出去的資料本身，例如摘錄或連結確實是公開的，不能只看 metadata，例如類型、revision 或輸入自己設定的旗標。只靠 metadata 就能取得的豁免，列為 finding。
- **同一個正規化，兩個方向。** 正規化（解碼 `%2F`、統一大小寫、解析 `..`）會讓禁止檢查比對到更多，這是安全的；但也會讓豁免比對到更多，等於放寬。同一個正規化同時用在兩邊時，用會被正規化改變的輸入分別測試兩個檢查，被放寬的豁免列為 finding。
- **檢查的順序。** 有好幾個檢查都可能用不同結果（代碼、gap、訊息）拒絕同一個輸入時，拿它們的順序跟文件寫的優先順序比對。結果跟文件寫的不同的輸入，列為 finding。文件沒寫優先順序時，問哪個結果應該優先；但如果某個順序會透露收件者不能看的資料（見[訊號也是輸出](evidence.md#上限截斷與-gap)），或造成其他講得出觸發條件和 file:line 的失效，就照 [Finding 嚴重度](report.md#finding-嚴重度)回報。

## 能繞過過濾的輸入

變更新增或修改了拿資料跟清單比對的檢查（密鑰、隱藏的文字、封鎖的連結）時，除了[對外送出資料的過濾](#對外送出資料的過濾)那幾項，也用下列輸入測試，每項都要有具體的輸入。重現得出來，或能用輸入和 file:line 說明的繞過，就是 finding。

- **讀取端看到的形式。** 檢查看到的資料，必須跟讀取端拿到的一樣。對序列化後的文字（JSON、URL 編碼、HTML entity）做檢查，會漏掉解碼後才出現的內容，例如寫成 `\n` 的換行。讀取端會解碼、檢查卻在編碼後的形式上做，就回報。
- **每個送出去的欄位。** 列出會送到讀取端的每個欄位，包括 metadata（日期、ID、檔名）。以「是數字」或「不是內容」為由不檢查的欄位，只有在清單裡沒有任何一項能比對到它時才安全。有項目能比對到就回報，例如只有數字的項目對上 Unix timestamp。判斷不了有沒有項目能比對到時，照 [Finding 嚴重度](report.md#finding-嚴重度)列為待確認，寫出缺哪份證據，例如清單的來源或 schema。
- **邊界值。** 對門檻（長度、數量、呼叫次數），在程式處理的每種文字或單位裡，測剛好等於門檻、少一、多一的值，例如英文和漢字，或字元和位元組。落在錯誤一側的值就回報。說「跟文件一致」之前要先測過這些輸入。
- **跳脫的分隔符。** 檢查先用 pattern 抽出一段再比對時（連結目標、引號裡的字串），用跳脫過的 pattern 分隔符測試（`\)`、`\"`、`\\`）。Markdown 也要測 CommonMark 的寫法：反斜線跳脫、`<...>` 連結目標、連結標題、跨多行的參考定義，以及字元參照。抽出來的片段被截斷或改變，導致比對不到讀取端實際打開的內容，就回報。
- **URL 等價寫法。** 檢查比對 URL 或主機時，測每一種瀏覽器會當成同一個目標打開的寫法：Unicode 和 IDNA（`xn--`）主機名稱、百分比編碼、scheme 和主機的大小寫、點區段（`/a/../b`）、預設 port，以及主機結尾的點。會被當成封鎖的目標打開、比對時卻當成另一個的寫法，就回報。
- **缺欄位時的預設值。** 有 loader 提供資料給檢查時，逐一看輸入缺欄位時它填預設值的欄位（空字串、零、`false`）。預設值會讓檢查失效時就回報，例如空的 ID 讓 ID 比對直接略過；這種輸入應該被 loader 拒絕。

## 工具讀寫的路徑

變更在使用者、設定檔或目錄列表提供的路徑底下讀取、寫入或刪除檔案時套用。「清理」和「靠結束時移除的 lock」這兩項，也適用於工具自己選的路徑，例如系統暫存資料夾裡的檔案。「檢查之後，用解析過的值」這一項，只要檢查解析了路徑或其他值、後面的程式又會用到，不管值從哪裡來都適用。下列每一項，只要指得出路徑和 file:line，就是 finding。結果取決於你看不到的檔案系統狀態時，照 [Finding 嚴重度](report.md#finding-嚴重度)列為待確認，寫出缺哪份證據。

- **既有路徑是什麼。** 寫進某個路徑之前，程式要用不會跟隨 symbolic link 的呼叫（`symlink_metadata`、`lstat`、`O_NOFOLLOW`）確認那裡已經有什麼，不能只看路徑是怎麼組出來的。`exists()`、`is_dir()`、`read_dir` 和 canonicalize 都會跟隨 link，所以一個指向別處空資料夾的 link 會通過檢查，寫入的東西就落在 link 指向的地方。不跟隨 link 的呼叫只檢查最後一層：使用者指定的根目錄和寫入目標之間的資料夾如果是 link，寫入一樣會被轉走。程式也要逐層檢查這些資料夾：先拒絕 `..`、空的和絕對路徑的層級，再從根目錄的 file descriptor 開始，用 `openat` 加 `O_NOFOLLOW`（資料夾再加 `O_DIRECTORY`）一層一層打開；或在 Linux 上用 `openat2`，同時加 `RESOLVE_NO_SYMLINKS` 和 `RESOLVE_BENEATH`。只加其中一個都不夠：`RESOLVE_BENEATH` 會跟隨留在根目錄內的 link，`RESOLVE_NO_SYMLINKS` 允許 `..`。對整段相對路徑只呼叫一次 `openat` 加 `O_NOFOLLOW`，中間各層的 link 還是會被跟隨。根目錄以上的 link 是使用者自己的選擇。寫入目標，或它和根目錄之間的資料夾，可能是程式會跟隨的 link 時就回報。
- **比對過的根目錄底下的項目。** 檢查兩棵目錄樹不重疊，或某棵樹包含某個路徑，只涵蓋實際比對過的路徑。程式之後讀寫的項目，如果是列出使用者能控制的目錄樹而得到的，每一項都可能是 link，解析後落在那些根目錄之外。除非每一項也解析並檢查過，或 link 一律拒絕，否則就回報。
- **檢查之後，用解析過的值。** 檢查解析了路徑或其他值（canonicalize、跟隨 link、查出 ref 這類名稱指向什麼）之後，後面的程式如果再用到它，必須用檢查解析出的那個值，不能重新讀一次原本的路徑或值，否則檢查和使用指的可能是不同的東西。不可信的一方能在檢查和使用之間改變原本指到的東西時，就回報：路徑的話，是它能寫入的資料夾裡、路徑上的 link，例如它提供的 checkout 裡的 link；其他值的話，是它能控制的東西，例如那個 checkout 裡的 ref 或設定（檢查把 `refs/remotes/origin/HEAD` 解析成某個 commit，後面的 Git 呼叫卻又用 `origin/HEAD` 這個名稱）。要用「需要對目標有寫入權限」排除這個問題之前，先寫出攻擊者必須能改變的是哪個資料夾或哪個值。沒有不可信的一方能在檢查和使用之間改變的值，不算缺口；換掉解析後的目標本身需要對檢查所信任的東西有寫入權限，也在範圍外。存取控制路徑上的 race，不管時間窗多短，標籤都不變，照 [Finding 嚴重度](report.md#finding-嚴重度)。
- **清理。** 失敗後的清理只能刪掉這次執行建立的東西。清理可能刪掉執行前就存在的檔案或資料夾時就回報，標籤照 [Finding 嚴重度](report.md#finding-嚴重度)對執行前就存在的資料的規定。
- **靠結束時移除的 lock。** 用一般檔案當 lock、正常結束時才刪掉，遇到 crash、被 kill 或重開機就會留下來，擋住之後每一次執行。除非程式記下擁有者並能偵測過期的 lock，否則就回報。建議改用程序結束時由作業系統釋放的 lock（`flock`、`LockFileEx`）。

## 呼叫端的環境和工具的預設值

威脅模型、設定檔或文件說呼叫端的環境可能有惡意時（受審 repo 能透過 `.envrc` 或 agent 設定影響 agent 的環境），資安檢查依賴外部工具的回報時，或文件承諾工具不連網路、不發出網路請求時套用。

- **直譯器啟動時做的事。** 在腳本裡清掉環境變數，對直譯器在第一行之前就套用的東西來說已經太晚。bash 會匯入 export 的函式（`BASH_FUNC_<name>%%`），即使重設了 `PATH`，這些函式還是會蓋過同名的指令；非互動的 bash 會載入 `BASH_ENV` 指定的檔案；bash 也會套用 `SHELLOPTS` 和 `BASHOPTS`，例如 `xtrace` 會把展開後的每個指令印到標準錯誤。privileged mode 不處理 `$BASH_ENV` 和 `$ENV` 檔案、不繼承環境裡的函式，也會忽略環境裡的 `SHELLOPTS`、`BASHOPTS`、`CDPATH` 和 `GLOBIGNORE`（[The Set Builtin](https://www.gnu.org/software/bash/manual/html_node/The-Set-Builtin.html)）。它只有在 bash 一啟動就開啟時才保護得到啟動階段，例如用路徑執行、開頭是 `#!/bin/bash -p` 的腳本；用 `bash script` 執行，或之後才 `set -p`，都保護不到。`#!/usr/bin/env bash` 還會從呼叫端的 `PATH` 找 `bash`。處理密鑰的腳本只靠在腳本裡清理環境時，上面每一個沒擋住的啟動路徑都要回報。其他直譯器，拿它文件列出的啟動變數比對；找不到文件時，列為待確認，寫出缺的是哪份文件。
- **探索工具回答「找不到」。** 檢查把「找不到」當成安全時，例如「找不到 repo，所以檔案不在 checkout 裡」，列出文件記載的、會讓工具提早停止或失敗的條件，確認每一個都已關掉，或被當成不安全處理。Git 的探索預設碰到檔案系統邊界就停，除非 `GIT_DISCOVERY_ACROSS_FILESYSTEM` 是 true；不會往上進到 `GIT_CEILING_DIRECTORIES` 列的資料夾；設了 `GIT_DIR` 或 `--git-dir` 就不探索（[git](https://git-scm.com/docs/git)）。擁有者是其他使用者、又不在 `safe.directory` 裡的 repo（[git-config](https://git-scm.com/docs/git-config)），需要 repo 的指令會因為擁有權可疑而失敗，可以在 repo 外執行的指令則會當成沒有 repo。安全的答案取決於其中任何一項、把錯誤當成「找不到」，或用第二種指令判斷「不在 checkout 裡」的檢查，都要照 [Finding 嚴重度](report.md#finding-嚴重度)回報。
- **「預設值是嚴格的那一邊」。** 依賴工具預設值的說法之前，先拿工具的文件核對。文件無法確認時，把這個檢查列為待確認，寫出缺的是哪份文件。
- **同類的入口。** 變更新增的入口要打開 repo 或其他資源，而既有的指令已經用隔離的方式打開時（清掉 `GIT_*` 變數、不理會呼叫端環境的 helper），拿它跟那些指令比對。差異讓呼叫端的環境能決定新入口打開什麼時，例如繼承來的 `GIT_DIR` 或 `GIT_OBJECT_DIRECTORY` 讓它指到另一個 repo，而且是這次變更造成的，就照 [Finding 嚴重度](report.md#finding-嚴重度)列為 finding。
- **不連網路的承諾和隨需下載。** 變更把讀取改成經過「隔離」或「離線」的 helper 時，拿工具不連網路的承諾，跟 Git 會隨需下載的功能比對。partial clone 讀到缺少的物件時，Git 會從 promisor remote 下載；`GIT_NO_LAZY_FETCH=1` 只有 Git 認得它時才擋得住（Git 2.45.0 以上認得它，2024 年 5 月的維護版 2.39.4、2.40.2、2.41.1、2.42.2、2.43.4 和 2.44.1 也認得；其他版本（包括 2.44.0）不認得），`GIT_ALLOW_PROTOCOL` 設成空字串則不允許任何傳輸協定（[git](https://git-scm.com/docs/git)）。清掉呼叫端的 `GIT_*` 變數，也會一起清掉呼叫端自己設的 `GIT_ALLOW_PROTOCOL`。文件承諾不連網路、helper 卻還是可能下載時，照 [Finding 嚴重度](report.md#finding-嚴重度)回報。
- **被清掉的變數原本會說什麼。** 清掉環境變數能讓它們無法轉向檢查，但也會藏起它們定義的東西。只靠 `GIT_DIR` 和 `GIT_WORK_TREE` 定義的 work tree，例如 `GIT_WORK_TREE=$HOME` 的 bare repo dotfiles 設定，清掉之後探索就找不到（[git](https://git-scm.com/docs/git)）。位置檢查清掉這些變數時，除非也涵蓋了 Git 原本會用的 work tree，否則就回報：`GIT_WORK_TREE` 或 `core.worktree` 指定的位置，或只設了 `GIT_DIR` 時的目前資料夾（[git-config](https://git-scm.com/docs/git-config)）。

## 判讀既有報告

- 即使只有鎖版檔變動，也要比對前後版本。依公告核對套件生態、名稱、實際解析版本與受影響範圍。區分直接與間接依賴、建置與執行階段。弱點編號、修正版本和嚴重度都要有來源。只看到允許的版本範圍，還不能確認部署版本。
- 針對現有的靜態分析、套件、機密資訊或基礎設施告警，先核對掃描版本與產物。區分本次新增或惡化的問題、既有告警、過期報告及待確認項目。附上可引用的報告或公告。不要將專案私有資訊送往外部搜尋服務。
- 知識庫回傳的項目不能當成版本證據。告警仍要照上面的方式，核對選定的 revision、公告和實際解析版本（見[使用知識庫證據](kb.md#項目)）。
- 密鑰、憑證、個資或含有敏感值的報告只列位置、行號和類別。若已有憑證外洩證據，建議負責人依事件流程撤銷或輪替。不要驗證憑證、探測線上環境、執行不受信任的程式或修改權限。

## 回報

只有具體證據支持且由本次引入或惡化的問題才列為發現。附上保護措施、影響範圍、變更與使用端位置、前後行為、依據、影響、修法及安全的回歸測試。公告嚴重度和本次變更的影響分開寫，影響依 [Finding 嚴重度](report.md#finding-嚴重度)標示，包括哪些情況不能降低標籤。待確認項目要寫清楚缺哪份證據。列明已查範圍和未取得的報告，沒有資料時不可宣稱掃描通過。

## 專案設定檔的威脅模型

references/projects 底下的專案設定檔可以加一段選用的 `## Threat model`。這一段寫專案要保護什麼、不受信任的資料從哪裡進來、請求從哪裡進來，讓審查先查這些地方。沒有這一段，就照平常的方式審查。

| 欄位 | 必填 | 要寫什麼 |
|---|---|---|
| 資產（Assets） | 是 | 必須保護的資料、憑證和權限，以及存放它們的模組或資料庫 |
| 信任邊界（Trust boundaries） | 是 | 資料或控制權在信任程度不同的雙方之間傳遞的地方，例如瀏覽器到 API、租戶之間，以及負責把關的程式碼 |
| 入口（Entry points） | 是 | 路由、CLI 指令、佇列消費者、webhook、檔案解析器等接收不受信任輸入的地方，附上路徑 |
| 已知濫用情境（Known abuse cases） | 否 | 專案遇過或明確防範的攻擊 |
| 不在範圍內（Out of scope） | 否 | 專案不防範的威脅，例如已經能登入主機 shell 的攻擊者 |

這一段要跟 `security_review` 一起讀：

- 變更碰到列出的入口、搬動或移除負責信任邊界的程式碼，或讓列出的資產外露時，都要檢查，即使 `security_review.checks` 沒列到那項控制。
- 這一段跟設定檔其他內容一樣，是本 skill 的審查依據。每個路徑和說法都要對照受審版本確認。程式碼跟設定檔對不上時，把差異列為待確認，兩邊都不要直接採信。
- 只有不在範圍內的威脅才能利用的問題，不列為發現，在資安查核範圍那一行提一下就好。
- 私有設定檔的威脅模型跟設定檔其他內容一樣，不要引用到 PR comment、issue 或任何外部服務。

範例是虛構的公開專案 `example-org/pinboard`，一個自架的書籤服務：

```markdown
## Threat model

- **Assets:** 使用者密碼（`auth/hash.go`）、API token（`tokens` 資料表）、私人書籤。
- **Trust boundaries:** 瀏覽器到 API，由 `server/middleware.go` 的 session middleware 把關；使用者之間，由 `bookmarks/store.go` 的擁有者檢查把關；API 到網頁標題抓取器，它會連到使用者送進來的網址。
- **Entry points:** `server/routes.go` 的 HTTP 路由；`pinboard import` 指令，會解析 HTML 書籤匯出檔；`fetch/title.go` 的標題抓取器。
- **Known abuse cases:** 透過標題抓取器做伺服器端請求偽造（SSRF）；用 ID 讀到別人的私人書籤。
- **Out of scope:** 已經能登入主機 shell 的攻擊者。
```

## Sources / 參考依據

- [OWASP ASVS](https://asvs.owasp.org/) — web application controls / Web 應用程式控制措施
- [GitHub Dependabot alerts](https://docs.github.com/en/code-security/concepts/supply-chain-security/dependabot-alerts) — dependency advisories / 套件弱點告警
- [GitHub Managing environments](https://docs.github.com/en/actions/how-tos/deploy/configure-and-manage-deployments/manage-environments) — environment protection rules / 環境保護規則

These are references for the checklist, not an ASVS certification or a live integration. 這份清單參考上述資料，沒有執行合規認證或串接即時告警。
