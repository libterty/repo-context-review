# Vendored mermaid-text 0.58.0

Source: the `mermaid-text` 0.58.0 package from crates.io (MIT), used through `[patch.crates-io]` in the root `Cargo.toml`.

Why: upstream enables chrono's `clock` feature, which pulls in `iana-time-zone` and `core-foundation-sys`. On macOS that links the CoreFoundation framework, and the release workflow cross-compiles macOS on Linux with cargo-zigbuild, where no macOS SDK exists, so linking fails. There is no feature to turn `clock` off.

Changes from the published package:

- `Cargo.toml`: chrono features `["std"]` instead of `["std", "clock"]`; the `bin`, `example` and `test` targets and the dev-dependencies are removed.
- `src/parser/gantt.rs`: a gantt task with no start date and no predecessor falls back to today's UTC date from `std::time::SystemTime` instead of `chrono::Local::now()`. `repo-context-review diagram` rejects gantt charts, so this path is not used.
- `src/bin/`, `tests/` and `examples/` are not copied. `LICENSE` is added because the package ships none.

Drop this directory and the patch once upstream lets `clock` be turned off.
