//! `--kb-request` queries a mapped repository only from a checkout whose top-level folder is in
//! that mapping's `paths`, compared as canonical paths. A checkout elsewhere that carries a
//! mapped remote URL, such as one copied from an untrusted source, gets a gap and no request.
//! Unix only: the config trust rules use file owners and modes.
#![cfg(unix)]
// The tests lay out files and spawn the built binary, which the crate bans in src/.
#![allow(clippy::disallowed_methods)]

mod common;
#[path = "common/kb.rs"]
mod kb;

use std::path::Path;
use std::process::Command;

use common::Fixture;
use serde_json::Value;

const NOT_TRUSTED: &str = "kb_checkout_not_trusted";

/// A checkout `work` whose `origin`, a bare repository next to it, has its default branch, and
/// the remote URL.
fn pushed() -> (Fixture, String) {
    let fx = Fixture::init("work");
    let remote = fx.root().join("origin.git").display().to_string();
    fx.git(&["init", "-q", "--bare", &remote]);
    fx.write("service.py", "def stable(x):\n    return x\n");
    fx.commit("Add the service");
    fx.git(&["remote", "add", "origin", &remote]);
    fx.git(&["push", "-q", "origin", "main"]);
    fx.git(&["remote", "set-head", "origin", "main"]);
    (fx, remote)
}

/// Maps `remote` with `paths` as its trusted checkouts.
fn configure(fx: &Fixture, remote: &str, paths: &[&Path]) {
    let token = kb::write_token(fx);
    let mut config = kb::valid_config(&token, remote, paths[0]);
    config["repos"][remote]["paths"] = paths.iter().map(|p| p.display().to_string()).collect();
    kb::write_config_text(fx, &config.to_string());
}

/// `map --kb-request` run in `cwd`.
fn map_in(fx: &Fixture, cwd: &Path) -> Value {
    let mut cmd = Command::new(common::BIN);
    cmd.args(["map", "--kb-request"]).current_dir(cwd);
    fx.configure(&mut cmd);
    cmd.env_remove("XDG_CONFIG_HOME");
    kb::stdout_json(&cmd.output().expect("spawn"))
}

fn gap_codes(value: &Value) -> Vec<&str> {
    value["gaps"]
        .as_array()
        .expect("gaps")
        .iter()
        .map(|gap| gap["code"].as_str().expect("code"))
        .collect()
}

fn planned(value: &Value) -> bool {
    value["requests"].as_array().is_some_and(|r| !r.is_empty())
}

#[test]
fn a_trusted_checkout_plans_a_query_from_any_subfolder() {
    let (fx, remote) = pushed();
    configure(&fx, &remote, &[&fx.repo]);
    let value = map_in(&fx, &fx.repo);
    assert!(planned(&value), "{value}");
    assert!(!gap_codes(&value).contains(&NOT_TRUSTED), "{value}");
    std::fs::create_dir(fx.repo.join("sub")).expect("sub");
    assert!(planned(&map_in(&fx, &fx.repo.join("sub"))));
}

#[test]
fn a_checkout_outside_the_paths_with_the_mapped_url_plans_nothing() {
    let (fx, remote) = pushed();
    configure(&fx, &remote, &[&fx.repo]);
    // A copied checkout: its own `.git/config` names the mapped URL and its default branch.
    let forged = fx.root().join("forged");
    let forged_arg = forged.display().to_string();
    fx.git(&["clone", "-q", &remote, &forged_arg]);
    fx.git(&["-C", &forged_arg, "remote", "set-head", "origin", "main"]);
    let value = map_in(&fx, &forged);
    assert_eq!(gap_codes(&value), [NOT_TRUSTED], "{value}");
    assert!(!planned(&value), "{value}");
    // A linked worktree has its own top-level folder, so it needs its own entry.
    let linked = fx.root().join("linked");
    fx.git(&["worktree", "add", "-q", &linked.display().to_string()]);
    assert_eq!(gap_codes(&map_in(&fx, &linked)), [NOT_TRUSTED]);
    configure(&fx, &remote, &[&fx.repo, &linked]);
    assert!(planned(&map_in(&fx, &linked)));
}

#[test]
fn symlinked_paths_are_compared_after_resolving_them() {
    let (fx, remote) = pushed();
    let link = fx.root().join("link");
    std::os::unix::fs::symlink(&fx.repo, &link).expect("symlink");
    // A trusted path written through a symlink, and a checkout entered through one.
    configure(&fx, &remote, &[&link]);
    assert!(planned(&map_in(&fx, &fx.repo)));
    configure(&fx, &remote, &[&fx.repo]);
    let value = map_in(&fx, &link);
    assert!(planned(&value), "{value}");
    // A symlink to a checkout does not trust another one behind it.
    let other = fx.root().join("other");
    std::os::unix::fs::symlink(fx.root().join("missing"), &other).expect("symlink");
    configure(&fx, &remote, &[&other]);
    assert_eq!(gap_codes(&map_in(&fx, &fx.repo)), [NOT_TRUSTED]);
}

#[test]
fn every_mapping_a_remote_url_matches_must_list_the_checkout() {
    let (fx, remote) = pushed();
    let push = "https://scm.example.invalid/example-org/repo-17-push";
    fx.git(&["remote", "set-url", "--push", "origin", push]);
    let elsewhere = fx.root().join("elsewhere");
    std::fs::create_dir(&elsewhere).expect("elsewhere");
    let token = kb::write_token(&fx);
    let mut config = kb::valid_config(&token, &remote, &fx.repo);
    // The push URL maps the same repository, but its entry trusts only another folder.
    let mut push_entry = config["repos"][remote.as_str()].clone();
    push_entry["paths"] = serde_json::json!([elsewhere.display().to_string()]);
    config["repos"][push] = push_entry;
    kb::write_config_text(&fx, &config.to_string());
    let value = map_in(&fx, &fx.repo);
    assert_eq!(gap_codes(&value), [NOT_TRUSTED], "{value}");
    assert!(!planned(&value), "{value}");
    // Once that entry lists the checkout too, the query is planned.
    config["repos"][push]["paths"] = serde_json::json!([fx.repo.display().to_string()]);
    kb::write_config_text(&fx, &config.to_string());
    assert!(planned(&map_in(&fx, &fx.repo)));
}

#[test]
fn a_repository_config_or_gitfile_pointing_at_a_trusted_checkout_plans_nothing() {
    let (fx, remote) = pushed();
    configure(&fx, &remote, &[&fx.repo]);
    let trusted = fx.repo.display().to_string();
    // An untrusted checkout whose own config names the trusted folder as its work tree: its
    // top-level folder reads as the trusted one, but its repository is not that checkout's.
    let forged = fx.root().join("forged");
    let forged_arg = forged.display().to_string();
    fx.git(&["clone", "-q", &remote, &forged_arg]);
    fx.git(&["-C", &forged_arg, "remote", "set-head", "origin", "main"]);
    fx.git(&["-C", &forged_arg, "config", "core.worktree", &trusted]);
    let value = map_in(&fx, &forged);
    assert_eq!(gap_codes(&value), [NOT_TRUSTED], "{value}");
    assert!(!planned(&value), "{value}");
    // A folder whose `.git` file points at the trusted repository has its own top level.
    let shim = fx.root().join("shim");
    std::fs::create_dir(&shim).expect("shim");
    std::fs::write(shim.join(".git"), format!("gitdir: {trusted}/.git\n")).expect("gitfile");
    let value = map_in(&fx, &shim);
    assert_eq!(gap_codes(&value), [NOT_TRUSTED], "{value}");
    assert!(!planned(&value), "{value}");
}
