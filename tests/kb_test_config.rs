//! The test-only `test-kb-config` build: `RCR_TEST_KB_CONFIG` names the user config, but only
//! in a build with that cargo feature. The default build, and so the release artifact and the
//! installed script, must have no code that reads it. Unix only, like the config trust rules.
#![cfg(unix)]
// The tests lay out files and spawn the built binary and the script.
#![allow(clippy::disallowed_methods)]

mod common;
#[path = "common/kb.rs"]
mod kb;

use std::os::unix::fs::{PermissionsExt, symlink};
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use common::{BIN, Fixture};
use serde_json::{Value, json};

const VAR: &str = "RCR_TEST_KB_CONFIG";
const OVERRIDE_ENDPOINT: &str = "https://override.example.invalid";
const SCRIPT: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/scripts/repo-context-review-kb"
);

fn chmod(path: &Path, mode: u32) {
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(mode)).expect("chmod");
}

/// A valid config with `OVERRIDE_ENDPOINT`, in a private folder outside the repository.
fn write_override(fx: &Fixture) -> PathBuf {
    let token = kb::write_token(fx);
    let mut config = kb::valid_config(
        &token,
        "https://scm.example.invalid/example-org/repo-17",
        &fx.repo,
    );
    config["endpoint"] = json!(OVERRIDE_ENDPOINT);
    let dir = fx.root().join("override");
    std::fs::create_dir_all(&dir).expect("dir");
    chmod(&dir, 0o755);
    let path = dir.join("kb.json");
    std::fs::write(&path, config.to_string()).expect("write");
    chmod(&path, 0o600);
    path
}

fn run_with(fx: &Fixture, value: &Path) -> Output {
    let mut cmd = Command::new(BIN);
    cmd.args(["map", "--kb-request"]).current_dir(&fx.repo);
    fx.configure(&mut cmd);
    cmd.env_remove("XDG_CONFIG_HOME").env(VAR, value);
    cmd.output().expect("spawn")
}

fn has_jq() -> bool {
    Command::new("sh")
        .args(["-c", "command -v jq"])
        .output()
        .is_ok_and(|out| out.status.success())
}

/// The script as installed, beside `BIN`, with only the password-database lookup replaced by
/// the sandbox home (a test cannot choose its passwd home).
fn script_beside_binary(fx: &Fixture) -> PathBuf {
    let dir = fx.root().join("install");
    std::fs::create_dir_all(&dir).expect("dir");
    symlink(BIN, dir.join("repo-context-review")).expect("link");
    let line = "eval \"home=~$user\"";
    let text = std::fs::read_to_string(SCRIPT).expect("script");
    assert_eq!(text.matches(line).count(), 1);
    let text = text.replacen(line, &format!("home='{}'", fx.home().display()), 1);
    let script = dir.join("repo-context-review-kb");
    std::fs::write(&script, text).expect("copy");
    chmod(&script, 0o755);
    script
}

fn run_script(fx: &Fixture, value: &Path) -> Value {
    let mut cmd = Command::new(script_beside_binary(fx));
    cmd.arg("map").current_dir(&fx.repo);
    fx.configure(&mut cmd);
    cmd.env(VAR, value);
    kb::stdout_json(&cmd.output().expect("script"))
}

#[test]
fn the_shipped_script_and_the_release_workflow_never_mention_the_override() {
    for file in [
        SCRIPT.to_owned(),
        concat!(env!("CARGO_MANIFEST_DIR"), "/.github/workflows/release.yml").to_owned(),
    ] {
        let text = std::fs::read_to_string(&file).expect("read");
        assert!(!text.contains(VAR), "{file} names {VAR}");
        assert!(!text.contains("test-kb-config"), "{file} names the feature");
        assert!(
            !text.contains("--all-features"),
            "{file} enables every feature"
        );
    }
    // The feature must never become a default, or the default-build checks below stop compiling.
    let manifest = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/Cargo.toml"))
        .expect("Cargo.toml");
    let default = manifest
        .lines()
        .find(|line| line.trim_start().starts_with("default") && line.contains('='));
    assert!(
        !default.is_some_and(|line| line.contains("test-kb-config")),
        "{default:?}"
    );
}

#[cfg(not(feature = "test-kb-config"))]
mod default_build {
    use super::*;

    #[test]
    fn the_binary_has_no_code_that_reads_the_override() {
        let bytes = std::fs::read(BIN).expect("binary");
        assert!(!bytes.windows(VAR.len()).any(|w| w == VAR.as_bytes()));
    }

    #[test]
    fn the_override_has_no_effect() {
        let fx = Fixture::init("work");
        let path = write_override(&fx);
        let out = run_with(&fx, &path);
        assert_eq!(kb::stdout_json(&out), json!({"enabled": false}));
    }

    #[test]
    fn the_script_ignores_the_override_and_uses_the_home_config() {
        if !has_jq() {
            return;
        }
        let fx = Fixture::init("work");
        let path = write_override(&fx);
        assert_eq!(run_script(&fx, &path), json!({"enabled": false}));
    }
}

#[cfg(feature = "test-kb-config")]
mod test_build {
    use super::*;

    #[test]
    fn the_override_replaces_the_user_config() {
        let fx = Fixture::init("work");
        let path = write_override(&fx);
        // A home config naming another endpoint loses.
        let home_token = kb::write_token(&fx);
        let mut home = kb::valid_config(&home_token, "https://scm.example.invalid/x/y", &fx.repo);
        home["endpoint"] = json!("https://home.example.invalid");
        kb::write_config_text(&fx, &home.to_string());
        let plan = kb::stdout_json(&run_with(&fx, &path));
        assert_eq!(plan["enabled"], json!(true));
        assert_eq!(plan["endpoint"], json!(OVERRIDE_ENDPOINT));
    }

    #[test]
    fn the_script_uses_the_override() {
        if !has_jq() {
            return;
        }
        let fx = Fixture::init("work");
        let path = write_override(&fx);
        assert_eq!(run_script(&fx, &path)["enabled"], json!(true));
    }

    #[test]
    fn the_override_still_has_to_pass_the_trust_rules() {
        let fx = Fixture::init("work");
        let path = write_override(&fx);
        chmod(&path, 0o666);
        let plan = kb::stdout_json(&run_with(&fx, &path));
        assert_eq!(plan["enabled"], json!(false));
        assert_eq!(plan["reason"], json!("config_rejected"));
    }

    #[test]
    fn a_relative_override_leaves_no_user_config() {
        let fx = Fixture::init("work");
        write_override(&fx);
        // A home config that would enable the client: a mistyped override must not fall back to it.
        let home_token = kb::write_token(&fx);
        let home = kb::valid_config(
            &home_token,
            "https://scm.example.invalid/example-org/repo-17",
            &fx.repo,
        );
        kb::write_config_text(&fx, &home.to_string());
        let mut cmd = Command::new(BIN);
        cmd.args(["map", "--kb-request"]).current_dir(&fx.repo);
        fx.configure(&mut cmd);
        cmd.env_remove("XDG_CONFIG_HOME").env_remove(VAR);
        let unset = kb::stdout_json(&cmd.output().expect("spawn"));
        assert_eq!(unset["enabled"], json!(true), "{unset}");
        for value in ["override/kb.json", ""] {
            let plan = kb::stdout_json(&run_with(&fx, Path::new(value)));
            assert_eq!(plan, json!({"enabled": false}), "{value:?}");
        }
    }

    #[test]
    fn a_test_build_refuses_to_install_itself() {
        let fx = Fixture::init("work");
        let mut cmd = Command::new(BIN);
        cmd.args(["install", "user"]).current_dir(&fx.repo);
        fx.configure(&mut cmd);
        let out = cmd.output().expect("spawn");
        assert_ne!(out.status.code(), Some(0));
        assert!(
            String::from_utf8_lossy(&out.stderr).contains("test-only"),
            "{out:?}"
        );
        assert!(!fx.home().join(".claude").exists() && !fx.home().join(".agents").exists());
    }
}
