# Contributing

**English** · [繁體中文](CONTRIBUTING.zh-TW.md)

Thanks for helping improve repo-context-review. This page covers what you need to send a change.

## Requirements

- Python 3.9 or newer
- Git 2.30 or newer
- `make`, and [ruff](https://docs.astral.sh/ruff/) for `make lint`. If [uv](https://docs.astral.sh/uv/) is installed, `make lint` runs the pinned ruff version through `uvx`.

There are no Python package dependencies.

## Run the checks

```bash
git clone https://github.com/libterty/repo-context-review.git
cd repo-context-review
make check
```

`make check` runs the same checks as CI:

- `make test` runs `python3 -I -B tests/smoke.py` (43 checks). The tests create temporary Git repositories and use an isolated home directory.
- `make lint` runs ruff with only `E9,F` (syntax errors, undefined and unused names).

Run `make help` to list the targets.

## Commits and pull requests

- Commit messages and PR titles use [Conventional Commits](https://www.conventionalcommits.org/) in English, imperative mood, no trailing period: `fix(review): keep staged renames in the diff`.
- One change per PR. PRs are squash-merged into `main`.
- Fill in the PR template: what changed, how you verified it, and the checklist.
- Do not put private code, real tokens or internal paths in issues, PRs, test data or command output you paste.

## Documentation

English is the source. Update the Traditional Chinese text in the same PR.

- `README.md`, `CONTRIBUTING.md` and `docs/research.md` have separate translations: `*.zh-TW.md`.
- `SKILL.md` and `references/*.md` are single bilingual files, English first and Traditional Chinese after. Change both halves together.
- Traditional Chinese follows Taiwan usage.

## Security issues

Do not report a vulnerability in a public issue, pull request, discussion or commit message. Follow [SECURITY.md](SECURITY.md).

## Conduct

This project follows the [Code of Conduct](CODE_OF_CONDUCT.md).
