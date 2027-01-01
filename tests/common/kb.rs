// Helpers for the knowledge base request tests. Included with #[path] by the test files that
// need it, so the shared `common` module stays as it is.
#![allow(clippy::disallowed_methods)]
#![allow(dead_code)]

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use serde_json::{Value, json};

use super::common::{BIN, Fixture};

/// Runs the binary the way the transport script will. `XDG_CONFIG_HOME` is unset unless given,
/// so the user's config is looked up under the fixture's home directory.
pub fn run_kb(fx: &Fixture, args: &[&str], xdg: Option<&Path>) -> Output {
    let mut cmd = Command::new(BIN);
    cmd.args(args).current_dir(&fx.repo);
    fx.configure(&mut cmd);
    cmd.env_remove("XDG_CONFIG_HOME");
    if let Some(xdg) = xdg {
        cmd.env("XDG_CONFIG_HOME", xdg);
    }
    cmd.output().expect("spawn binary")
}

pub fn stdout_json(out: &Output) -> Value {
    assert_eq!(
        out.status.code(),
        Some(0),
        "stderr: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    let text = String::from_utf8(out.stdout.clone()).expect("utf8");
    assert!(text.is_ascii(), "stdout must be ASCII: {text}");
    serde_json::from_str(&text).expect("stdout is JSON")
}

pub fn config_dir(fx: &Fixture) -> PathBuf {
    fx.home().join(".config").join("repo-context-review")
}

/// Writes `text` to the user config path below the fixture's home with mode 0600.
#[cfg(unix)]
pub fn write_config_text(fx: &Fixture, text: &str) -> PathBuf {
    use std::os::unix::fs::PermissionsExt;
    let dir = config_dir(fx);
    std::fs::create_dir_all(&dir).expect("config dir");
    let path = dir.join("kb.json");
    std::fs::write(&path, text).expect("write config");
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600)).expect("chmod");
    path
}

/// A private token file outside the repository. Its content is a marker the output must never
/// hold.
#[cfg(unix)]
pub fn write_token(fx: &Fixture) -> PathBuf {
    use std::os::unix::fs::PermissionsExt;
    let dir = fx.root().join("secrets");
    std::fs::create_dir_all(&dir).expect("secrets dir");
    let path = dir.join("token");
    std::fs::write(&path, TOKEN_MARKER).expect("write token");
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600)).expect("chmod");
    path
}

pub const TOKEN_MARKER: &str = "SYNTHETIC-TOKEN-MARKER-0123";

/// A complete config that maps the remote URL `remote` to a synthetic repository, trusted for
/// the checkout at `checkout`.
pub fn valid_config(token: &Path, remote: &str, checkout: &Path) -> Value {
    json!({
        "endpoint": "https://kb.example.invalid",
        "token_file": token,
        "repos": {
            remote: {
                "org": "example-org",
                "provider_instance": "scm.example.invalid",
                "repository": "repo-17",
                "paths": [checkout]
            }
        },
        "recipients_model": {"provider": "example-model", "region": "example-region"},
        "audiences": {"internal": "self", "outward": "example-readers"},
        "deadline_ms": 650,
        "max_excerpt_chars": 800
    })
}

/// Lists every path below `root`, for before-and-after comparisons.
pub fn tree(root: &Path) -> Vec<PathBuf> {
    let mut found = Vec::new();
    let mut stack = vec![root.to_path_buf()];
    while let Some(dir) = stack.pop() {
        for entry in std::fs::read_dir(&dir).expect("read_dir").flatten() {
            let path = entry.path();
            if path.is_dir() {
                stack.push(path.clone());
            }
            found.push(path);
        }
    }
    found.sort();
    found
}
