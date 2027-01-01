# Use an optional knowledge base

[繁體中文](knowledge-base.zh-TW.md) · [Installation and commands](../../README.md)

Since 1.9.0, a review can ask a knowledge base service for evidence about the repository: decisions, tickets, incidents and code that your team indexed. It is off until you write a config file, and turning it off again takes one `rm`. This page covers what it sends, how to set it up, what changes while it is on, and how to remove it. The agent's rules are in [references/kb.md](../../references/kb.md); the exact behaviour is in the [contract](../reference/json-and-cli.md#--kb-request).

## What it sends

The `repo-context-review` binary stays offline. Only the transport script `bin/repo-context-review-kb`, which `install user` puts beside it, connects, and only with a trusted config. Each request goes to `<endpoint>/v1/query` with your token and holds:

- the repository named in your config for this checkout's remote, the audience, the model that receives the result, and the limits;
- the revision: the merge base of the reviewed head with the default branch. A head that is already in the default branch is its own merge base, so its SHA is then the revision;
- at most 50 objects that exist at that merge base, which depend on the command:
  - `map`: each `--term` found there as a whole word, and none without `--term`;
  - `trace`: the traced name and each `--term` found there;
  - `review`: changed file paths, the declarations on their changed lines, and each `--term` found there.

It never sends the diff, the SHA of a head that is not yet in the default branch, your working tree, a name that only the head has, or files the review skips, such as `.env*` and keys.

## Requirements

- `repo-context-review install user`, version 1.9.0 or later. A project install has no script, so the knowledge base stays off there.
- macOS or Linux with `/bin/bash`, `jq` and `curl`.
- Not supported in the pilot: Windows, systems without `/bin/bash` such as NixOS, HTTP proxies and private certificate authorities (`curl` trusts only the system certificate store).
- From the service's administrator: the endpoint (the service's base URL, without `/v1`), a token, and the values for `repos`, `recipients_model` and `audiences`.

## Set it up

1. Find your home folder as the password database lists it. The script reads `~/.config/repo-context-review/kb.json` only under that folder: it ignores `HOME` and `XDG_CONFIG_HOME`, and reads no user config when that folder is missing or not yours. Usually it is the same as `$HOME`.

   ```bash
   eval "home=~$(id -un)"
   echo "$home"
   ```

   This is the lookup the script uses: `~name` reads the home from the password database, while a plain `~` would read `$HOME`. The commands below use `$home`; set it again in a new shell.

   The script accepts only user names that match `^[A-Za-z0-9_][A-Za-z0-9._-]*$`. Other names, such as `user@domain` from Active Directory or SSSD, are not supported: the script then runs with an empty home, reads no user config, and prints `"enabled": false`.

2. Create the config folder. Group and others must not be able to write it.

   ```bash
   mkdir -p "$home/.config/repo-context-review"
   chmod 700 "$home/.config/repo-context-review"
   ```

3. Save the token in a file only you can read. Paste the token, press Enter, then Ctrl-D.

   ```bash
   (umask 077; cat > "$home/.config/repo-context-review/token")
   chmod 600 "$home/.config/repo-context-review/token"
   ```

   Keep the token file and the config outside every Git work tree, ignored or not. The token file can live anywhere outside Git: if your home folder is a dotfiles repository, put it in a folder that no Git work tree contains and write that absolute path as `token_file`. `kb.json` cannot move: the script reads it only at `$home/.config/repo-context-review/kb.json`. If your home folder or `~/.config` is a Git work tree, the config is refused there, and the pilot cannot be used with this account.

4. Write `$home/.config/repo-context-review/kb.json` with every key your administrator gave you, then `chmod 600 "$home/.config/repo-context-review/kb.json"`. The keys of `repos` are remote URLs exactly as Git prints them for the remote of the repository, such as `origin` or `upstream`. Every fetch URL and every push URL of that remote must map to the same repository, so add each URL that `git remote get-url --all <remote>` and `git remote get-url --all --push <remote>` print, such as one from `pushurl` or `pushInsteadOf`, as a key with the same value. Give each mapping `paths`: the top-level folder of every checkout you trust for that remote, as `git rev-parse --show-toplevel` prints it in that checkout. A linked worktree (`git worktree add`) has its own folder and needs its own entry. Every key for the same checkout's URLs, fetch and push alike, must list it. A mapping without `paths` makes the whole file refused, and a checkout whose folder is not listed gets no request.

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

   `token_file` is an absolute path, such as `$home/.config/repo-context-review/token` written out. `audiences.outward`, `deadline_ms` (1 to 60000, default 5000) and `max_excerpt_chars` (1 to 32000) are optional. Any other key makes the whole file refused.

5. In each repository, make sure Git knows the default branch of the remote whose URL is a key in `repos`. A clone sets it for `origin`; a remote added with `git remote add` does not.

   ```bash
   git remote set-head <remote> --auto
   ```

## Check that it works

From the repository root, ask the binary for the plan, then run the script. The binary on its own reads the config under `$XDG_CONFIG_HOME` or `$HOME`, so the first command gives it the same home as the script does.

```bash
env -u XDG_CONFIG_HOME HOME="$home" ~/.claude/skills/repo-context-review/bin/repo-context-review map --kb-request
~/.claude/skills/repo-context-review/bin/repo-context-review-kb map
```

If your skill is installed under `~/.agents` instead, use `~/.agents/skills/repo-context-review/bin/` in these commands and below. The first prints `"enabled": true` and the request. The second prints `"enabled": true` and one result per request, with `status` `ok` or `partial` when the service answered. Run the script by its path, never as `bash <script>`: its first line, `#!/bin/bash -p`, keeps the caller's shell settings from reaching it.

## What changes while it is on

- The agent runs the script for every map, trace and review, and adds a `Knowledge base:` line to the report with the gaps it met. Items from the service are leads: the agent checks code items in the repository, and a finding never rests on an item alone.
- Once the script printed `"enabled": true` in a conversation, the agent posts nothing to GitHub for the rest of that conversation, even when you ask: no PR summary, no review, no inline comment and no edit of something it posted earlier. It prints both drafts and ends with `Not posted: knowledge base used in this conversation; post the drafts yourself, or review again in a new conversation with the knowledge base off.` It also writes nothing to a public profile in that conversation: no `research … expose`, and no `refresh` or `suggest-rules` of a public profile.
- The same holds when the script could not run and a config file exists, such as when the PR head is not in your clone and the agent reads the PR through `gh`: the agent cannot tell whether the knowledge base was used.
- The drafts cite only code that is public in the PR. Evidence IDs, ticket links and text from the service stay in the report. `repo-context-review check-draft --kb` refuses a draft that copies them, but not one that paraphrases them, so the agent's rules are what keep them out. Read the drafts before you post them.
- The code review has no inline comments, because you post the body yourself and `check-draft` checks only the two bodies: each finding stays in the review body with its file:line link.
- The agent saves each output of the script that prints `"enabled": true`, from any map, trace or review, in its own `mktemp` file under `/tmp`, readable only by you, and keeps it until the conversation ends: every review in that conversation checks its drafts against all of them before printing them. If one is lost, or the agent opened a locator, it says the drafts could not be checked against everything it read; do not post them as they are. The agent writes the two drafts to `/tmp/repo-context-review-kb-draft.*` files and deletes them when you are done with them. It cannot tell when a conversation ends, so the saved outputs stay until you run the cleanup command in [Turn it off and remove it](#turn-it-off-and-remove-it).

When no run in a conversation printed `"enabled": true` and none failed while a config file exists, reviews and posting work exactly as before.

## Administrators

A root-owned `/etc/repo-context-review/kb.json`, which group and others cannot write, applies to every user on the machine, and a user's file cannot override it. It switches the client off:

```json
{"disabled": true}
```

or allows only listed endpoints, compared as exact strings:

```json
{"allowed_endpoints": ["https://kb.example.com"]}
```

## Test build

A build with the cargo feature `test-kb-config` reads the user's config from the absolute path in `RCR_TEST_KB_CONFIG` (any other value leaves no user config, so a mistyped path never falls back to yours), so the knowledge-platform baseline can point `repo-context-review-kb` at a loopback stub without touching your `~/.config`. It exists for that baseline only: the feature is off by default, no release, CI publish job or `install user` enables or installs it, and the default binary and the shipped script contain no code that reads the variable (tests check both). The file and its token still pass every trust rule above, and the administrator's `/etc/repo-context-review/kb.json` can still switch it off. If you build with that feature yourself, do not install the result.

## Troubleshooting

When the client is off for a reason, the plan says `"enabled": false` with a `reason` and a `detail`:

| `reason` | Meaning |
|---|---|
| `config_rejected` | A file failed a check. `detail` says which: a symlink, the owner or mode, a place inside a Git work tree, an endpoint that is not `https` (plain `http` only for `localhost`, `127.0.0.0/8` and `::1`), the token file, or an unknown key or value. |
| `admin_disabled` | `/etc/repo-context-review/kb.json` has `{"disabled": true}`. |
| `endpoint_not_allowed` | The endpoint is not in the administrator's `allowed_endpoints`. |

When it is on but nothing came back, the output has gaps instead:

| Gap | What to do |
|---|---|
| `kb_not_synced` | No trusted default-branch commit for this revision: the revision is not on the default branch yet, the mapped remote's default-branch ref is missing, a fetch URL (`git remote get-url --all <remote>`) or a push URL (`git remote get-url --all --push <remote>`) is not mapped to the same repository, or the client refuses other remote settings (see the [contract](../reference/json-and-cli.md#--kb-request)). Fetch, run `git remote set-head <remote> --auto` for the remote in `repos`, push the commit to the default branch, or add every fetch and push URL to `repos` with the same value, then review again. |
| `kb_repo_not_mapped`, `kb_repo_ambiguous` | Compare the keys of `repos` with `git remote -v`. |
| `kb_checkout_not_trusted` | If you trust this checkout, add its top-level folder (`git rev-parse --show-toplevel`) to `paths` of the mapping for its remote. |
| `kb_token_rejected` | Check that the token file is yours, mode 600, with one token on one line. |
| `kb_endpoint_rejected` | Use an `https` endpoint. |
| `kb_unavailable` | The service did not answer in time. A proxy or a private CA is not supported yet. |
| `kb_access_denied` | Ask the administrator whether the token may read this repository. |

When the script exits non-zero, it prints why on stderr. The agent treats that run as unknown, so when a config file exists it posts nothing for the rest of that conversation:

| Message | What to do |
|---|---|
| `needs jq` | Install `jq` in `/usr/bin`, `/bin`, `/opt/homebrew/bin` or `/usr/local/bin`. The script ignores your `PATH`. |
| `no repo-context-review binary beside this script` | Run `repo-context-review install user` again, so the binary and the script share `bin/`. |
| `unexpected --kb-request output`, `kb-check failed` | The binary failed or printed something the script does not expect. Run `install user` again so both come from the same release; report it if it persists. |

## Turn it off and remove it

1. Note the `token_file` path from your config, then delete the config, under the home folder from step 1 of [Set it up](#set-it-up). The client is off from the next run. If `jq` prints an error, `token` stays empty and step 2 deletes nothing: find the token file yourself.

   ```bash
   eval "home=~$(id -un)"
   token=$(jq -er .token_file "$home/.config/repo-context-review/kb.json") || token=
   rm "$home/.config/repo-context-review/kb.json"
   ```

2. Delete the token file, and ask the administrator to revoke the token. This removes the path your config named, also when `token_file` is not the default.

   ```bash
   [ -n "$token" ] && rm "$token"
   ```

3. An administrator switches it off for every user with `{"disabled": true}` in `/etc/repo-context-review/kb.json`, or by deleting that file along with the users' files.
4. Confirm from a repository root that the script prints `"enabled": false`: `{"enabled": false}` when no config is left, or with `reason` `admin_disabled` when the administrator's file switched it off. If `/etc` is itself a Git work tree, as with etckeeper, the reason is `config_rejected` instead; the client is off either way.

   ```bash
   ~/.claude/skills/repo-context-review/bin/repo-context-review-kb map
   ```

5. The script stays in each skill's `bin/`, and `install user` and the upgrade put it back. Without a config it connects to nothing. Removing the skill folders removes it with everything else.

Nothing else is stored. The binary keeps no state, the script removes its temporary folder on exit, and the agent deletes its draft files when you are done with them. The agent keeps its saved outputs until the conversation ends, and since it cannot tell when that is, they stay behind. The findings file the agent writes when you ask for one (`/tmp/repo-context-review-findings.*`) stays too, and in a conversation that used the knowledge base it can hold evidence IDs and locators, so keep it out of repositories and never post it. Drafts stay too when a session ends before you are done with them, and an interrupted run can leave the script's folder, which can hold raw answers from the service. Remove them all with this cleanup command:

```bash
find /tmp/ -maxdepth 1 -user "$(id -un)" \( -name 'repo-context-review-kb-out.*' -o -name 'repo-context-review-kb-draft.*' -o -name 'repo-context-review-kb.*' -o -name 'repo-context-review-findings.*' \) -exec rm -rf {} +
```

Keep the slash in `/tmp/`: on macOS `/tmp` is a symlink, and `find` does not follow it without one.
