# Contributing

**English** · [繁體中文](CONTRIBUTING.zh-TW.md)

Thanks for helping improve repo-context-review. This page covers what you need to send a change.

## Requirements

- A Rust toolchain. `rust-toolchain.toml` pins the version, and rustup installs it on the first `cargo` run.
- A C compiler, because the tree-sitter grammars are C code (Xcode command line tools, `gcc` or MSVC).
- Git 2.30 or newer
- `make`, and [cargo-deny](https://github.com/EmbarkStudios/cargo-deny) for `make deny`: `cargo install --locked cargo-deny`.
- [ShellCheck](https://www.shellcheck.net/) for `make lint`, which checks `scripts/repo-context-review-upgrade`, `scripts/repo-context-review-stale-profiles` and `scripts/repo-context-review-kb` (`brew install shellcheck` or `apt-get install shellcheck`).

## Run the checks

```bash
git clone https://github.com/libterty/repo-context-review.git
cd repo-context-review
make check
```

`make check` runs the same checks as CI:

- `make test` runs `cargo test --locked`. The tests create temporary Git repositories and use an isolated home directory.
- `make lint` runs `cargo fmt --check` and clippy with warnings denied.
- `make deny` runs `cargo deny check` (advisories, licenses, bans and sources).

Run `make help` to list the targets.

CI runs the tests on Linux and Windows for every pull request. The macOS arm64 tests run separately, in the `macOS` workflow, after a change that can affect the build reaches `main`. If you work on a Mac, `make check` covers macOS locally.

## Commits and pull requests

- Commit messages and PR titles use [Conventional Commits](https://www.conventionalcommits.org/) in English, imperative mood, no trailing period: `fix(review): keep staged renames in the diff`.
- One change per PR. PRs are squash-merged into `main`.
- Fill in the PR template: what changed, how you verified it, and the checklist.
- Do not put private code, real tokens or internal paths in issues, PRs, test data or command output you paste.

### Issue labels

An issue that has no label gets one from the Conventional Commits prefix of its title: `feat`, `ci` and `build` get `enhancement`; `fix` gets `bug`; `docs` gets `documentation`, or `enhancement` when its scope is `skill`, `references`, `report` or `security`, because those change how the agent behaves; `refactor`, `chore`, `perf`, `test` and `style` get `maintenance`. An issue that already has a label is left alone, so a label you set by hand wins.

### PR automation

- **Every PR needs a linked issue.** Add `Closes #N` (or `Fixes #N`, `Resolves #N`) to the PR description, where `#N` is an issue in this repository. The required `linked-issue` check fails until the description has one; editing the description re-runs it. The PR must target `main`. Issues linked only under Development in the PR sidebar do not count, and neither does a keyword inside code or a quote. Dependabot PRs are exempt.
- **Reviewers and assignees are set for you.** The code owners are requested as reviewers, and the PR author and every commit author are assigned. Fork PRs are skipped: their token is read-only.
- **Qodo reviews after a code owner approves.** Qodo writes the PR summary when the PR opens, but its code review starts only when a code owner approves the PR.
- **A PR the code owner opened:** a code owner starts Qodo by adding the `qodo-review` label. On the PR page, click the gear next to Labels in the right sidebar and pick `qodo-review`, or run `gh pr edit <N> --add-label qodo-review`. The label is removed automatically once Qodo is asked, so add it again to ask for another review after new commits. Qodo is asked once per commit.
- **A fork PR:** neither approval nor the label starts Qodo, because the fork's token cannot comment. A code owner comments `/qodo-review` on the PR instead.

## Changing the JSON or the CLI

The keys, flags, limits and exit codes are a contract. Follow the version policy in [JSON and CLI contract](docs/reference/json-and-cli.md#version-policy). In the same PR, update the contract tables in both languages and `tests/json_contract.rs`.

## Documentation

English is the source. Update the Traditional Chinese text in the same PR.

- The root README, contributing guide, documentation index, review guide and contract each have a separate `*.zh-TW.md` translation.
- `SKILL.md` and `references/*.md` are single bilingual files, English first and Traditional Chinese after. Change both halves together.
- Traditional Chinese follows Taiwan usage.
- Each profile is a `profile.md` in a folder named after its repository: `references/projects/public/<repo>/profile.md` for a public repository, `references/projects/secrets/<repo>/profile.md` for a private one. A public profile is embedded in the binary: add it to `DOCS` in `src/install.rs`; the installer creates its folder.
- `references/projects/secrets/` is for local-only profiles of private repositories. Git ignores it, the binary never embeds it and tests skip it. Don't add it to `DOCS` in `src/install.rs`. Run `repo-context-review sync-profiles` in your checkout to copy it into both user installs; it refuses a target that a Git repository (for example a dotfiles repository holding `~/.claude`) would commit, and the upgrade script carries the profiles over.

## Security issues

Do not report a vulnerability in a public issue, pull request, discussion or commit message. Follow [SECURITY.md](SECURITY.md).

## Conduct

This project follows the [Code of Conduct](CODE_OF_CONDUCT.md).
