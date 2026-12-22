# Entry point for local checks. CI (.github/workflows/ci.yml) runs the same targets:
# each CI job runs one make target, and `make check` runs all of them.
SHELL := bash
.SHELLFLAGS := -eu -o pipefail -c
.DEFAULT_GOAL := help

PYTHON ?= python3
# Keep in sync with RUFF_VERSION in .github/workflows/ci.yml.
RUFF_VERSION := 0.17.8
# Use the pinned version through uvx when uv is installed; otherwise use ruff from PATH.
RUFF ?= $(if $(shell command -v uvx 2>/dev/null),uvx ruff@$(RUFF_VERSION),ruff)

.PHONY: help check test lint rust-test rust-lint rust-deny

help:
	@echo "make check   run every check below (CI runs the same ones)"
	@echo "make test    run the smoke tests: $(PYTHON) -I -B tests/smoke.py"
	@echo "make lint    ruff with E9,F only (syntax errors, undefined and unused names)"
	@echo "make rust-test  cargo test --locked"
	@echo "make rust-lint  cargo fmt --check and clippy with warnings denied"
	@echo "make rust-deny  cargo deny check (advisories, licenses, bans, sources)"

# CI job: test (Python 3.9, 3.13, 3.14)
test:
	$(PYTHON) -I -B tests/smoke.py

# CI job: lint
lint:
	$(RUFF) check --select E9,F .

# CI job: rust-test (one run per platform; locally, your own platform)
rust-test:
	cargo test --locked

# CI job: rust-lint
rust-lint:
	cargo fmt --check
	cargo clippy --all-targets --locked -- -D warnings

# CI job: rust-deny (needs `cargo install --locked cargo-deny`)
rust-deny:
	cargo deny check

# Add each new check here and as a CI job listed in ci-ok's needs.
check: test lint rust-test rust-lint rust-deny
