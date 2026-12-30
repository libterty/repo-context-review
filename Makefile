# Entry point for local checks. CI (.github/workflows/ci.yml) runs the same checks:
# each CI job runs the commands of one make target, and `make check` runs all of them.
SHELL := bash
.SHELLFLAGS := -eu -o pipefail -c
.DEFAULT_GOAL := help

.PHONY: help check test lint deny

help:
	@echo "make check  run every check below (CI runs the same ones)"
	@echo "make test   cargo test --locked and again with --features test-kb-config"
	@echo "make lint   cargo fmt --check, clippy with warnings denied, shellcheck"
	@echo "make deny   cargo deny check (advisories, licenses, bans, sources)"

# CI job: rust-test (one run per platform; locally, your own platform)
test:
	cargo test --locked
	cargo test --locked --features test-kb-config

# CI job: rust-lint
lint:
	cargo fmt --check
	cargo clippy --all-targets --locked -- -D warnings
	cargo clippy --all-targets --locked --features test-kb-config -- -D warnings
	shellcheck scripts/repo-context-review-upgrade scripts/repo-context-review-stale-profiles scripts/repo-context-review-kb

# CI job: rust-deny (needs `cargo install --locked cargo-deny`)
deny:
	cargo deny check

# Add each new check here and as a CI job listed in ci-ok's needs.
check: test lint deny
