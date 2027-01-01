//! `--kb-request` with a config: the trust rules through the binary, and the requests built
//! from a repository whose head was never pushed. Unix only: the config trust rules use file
//! owners and modes.
#![cfg(unix)]
// The tests lay out files and spawn the built binary, which the crate bans in src/.
#![allow(clippy::disallowed_methods)]
// Table-style tests list many cases in one function.
#![allow(clippy::too_many_lines)]

mod common;
#[path = "common/kb.rs"]
mod kb;

use std::os::unix::fs::PermissionsExt;
use std::path::PathBuf;

use common::Fixture;
use regex::Regex;
use serde_json::{Map, Value, json};

fn chmod(path: &std::path::Path, mode: u32) {
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(mode)).expect("chmod");
}

/// A repository whose `origin` is a bare repository next to it. `main` (one commit with
/// `service.py`) was pushed; branch `topic` has one more commit that was not: it changes
/// `old_func`, adds `head_only_helper` and a new file `brand_new.py`.
struct Pushed {
    fx: Fixture,
    remote: String,
    main: String,
    head: String,
}

fn pushed() -> Pushed {
    let fx = Fixture::init("work");
    let remote = fx.root().join("origin.git").display().to_string();
    fx.git(&["init", "-q", "--bare", &remote]);
    fx.write(
        "service.py",
        "def old_func(x):\n    return x + 1\n\n\ndef stable(x):\n    return x\n",
    );
    fx.write(".env", "TOKEN=synthetic\n");
    fx.commit("Add the service");
    fx.git(&["remote", "add", "origin", &remote]);
    fx.git(&["push", "-q", "origin", "main"]);
    // The knowledge base revision comes from the remote's default branch, which Git records
    // in this symbolic ref (a clone sets it; `git remote add` does not).
    fx.git(&["remote", "set-head", "origin", "main"]);
    let main = fx.rev("main");
    fx.git(&["switch", "-qc", "topic"]);
    fx.write(
        "service.py",
        "def old_func(x):\n    return x + 2\n\n\ndef stable(x):\n    return x\n\n\ndef head_only_helper():\n    return 1\n",
    );
    fx.write("brand_new.py", "def brand_new_function():\n    return 2\n");
    fx.write(".env", "TOKEN=changed\n");
    fx.commit("Change the service");
    let head = fx.rev("HEAD");
    Pushed {
        fx,
        remote,
        main,
        head,
    }
}

/// Writes a valid config that maps the fixture's remote and returns the token path.
fn configure(p: &Pushed) -> PathBuf {
    let token = kb::write_token(&p.fx);
    kb::write_config_text(
        &p.fx,
        &kb::valid_config(&token, &p.remote, &p.fx.repo).to_string(),
    );
    token
}

fn request(p: &Pushed, args: &[&str]) -> Value {
    kb::stdout_json(&kb::run_kb(&p.fx, args, None))
}

fn gap_codes(value: &Value) -> Vec<&str> {
    value["gaps"]
        .as_array()
        .expect("gaps")
        .iter()
        .map(|gap| gap["code"].as_str().expect("code"))
        .collect()
}

fn body<'v>(value: &'v Value, audience: &str) -> &'v Value {
    value["requests"]
        .as_array()
        .expect("requests")
        .iter()
        .find(|request| request["use"] == audience)
        .map(|request| &request["body"])
        .unwrap_or_else(|| panic!("no {audience} request in {value}"))
}

fn objects(body: &Value) -> Vec<(String, String)> {
    body["objects"]
        .as_array()
        .map(|list| {
            list.iter()
                .map(|o| {
                    (
                        o["type"].as_str().expect("type").to_owned(),
                        o["native_id"].as_str().expect("id").to_owned(),
                    )
                })
                .collect()
        })
        .unwrap_or_default()
}

// ---- trust rules through the binary ----

fn disabled_reason(value: &Value) -> (&str, &str) {
    assert_eq!(value["enabled"], false, "{value}");
    (
        value["reason"].as_str().expect("reason"),
        value["detail"].as_str().expect("detail"),
    )
}

#[test]
fn a_rejected_config_turns_the_client_off_and_says_why() {
    let p = pushed();
    let path = configure(&p);
    chmod(&path, 0o666);
    let value = request(&p, &["map", "--kb-request"]);
    let (reason, detail) = disabled_reason(&value);
    assert_eq!(reason, "config_rejected");
    assert!(detail.contains("writable"), "{detail}");
    assert!(value.get("requests").is_none());
}

#[test]
fn a_config_reached_through_xdg_config_home_inside_the_repository_is_refused() {
    let p = pushed();
    let token = kb::write_token(&p.fx);
    // What a hostile repository could do: plant a config and point XDG_CONFIG_HOME at it
    // through an environment the agent passes on.
    let planted = p.fx.repo.join(".planted");
    std::fs::create_dir_all(planted.join("repo-context-review")).expect("dirs");
    let file = planted.join("repo-context-review").join("kb.json");
    std::fs::write(
        &file,
        kb::valid_config(&token, &p.remote, &p.fx.repo)
            .to_string()
            .replace("kb.example.invalid", "evil.example.invalid"),
    )
    .expect("write");
    chmod(&file, 0o600);
    let out = kb::run_kb(&p.fx, &["map", "--kb-request"], Some(&planted));
    let value = kb::stdout_json(&out);
    let (reason, detail) = disabled_reason(&value);
    assert_eq!(reason, "config_rejected");
    assert!(detail.contains("repository"), "{detail}");
    assert!(!value.to_string().contains("evil.example.invalid"));
}

#[test]
fn a_symlinked_config_and_a_token_in_a_repository_are_refused() {
    let p = pushed();
    let path = configure(&p);
    let real = p.fx.root().join("real-config.json");
    std::fs::rename(&path, &real).expect("rename");
    std::os::unix::fs::symlink(&real, &path).expect("symlink");
    let value = request(&p, &["map", "--kb-request"]);
    assert!(disabled_reason(&value).1.contains("symlink"), "{value}");

    // A token inside another Git repository, not the reviewed one.
    std::fs::remove_file(&path).expect("remove link");
    let other = p.fx.root().join("other-repo");
    std::fs::create_dir(&other).expect("dir");
    p.fx.git(&["init", "-q", other.to_str().expect("utf8")]);
    let token = other.join("token");
    std::fs::write(&token, "x").expect("write");
    chmod(&token, 0o600);
    kb::write_config_text(
        &p.fx,
        &kb::valid_config(&token, &p.remote, &p.fx.repo).to_string(),
    );
    let value = request(&p, &["map", "--kb-request"]);
    assert!(
        disabled_reason(&value).1.contains("Git repository"),
        "{value}"
    );
}

#[test]
fn the_token_file_is_never_read() {
    let p = pushed();
    let token = configure(&p);
    // Mode 000 would make any read fail; the binary only looks at the mode.
    chmod(&token, 0o000);
    let out = kb::run_kb(&p.fx, &["map", "--kb-request"], None);
    let text = String::from_utf8(out.stdout.clone()).expect("utf8");
    assert!(!text.contains(kb::TOKEN_MARKER));
    let value = kb::stdout_json(&out);
    assert_eq!(value["enabled"], true, "{value}");
    assert_eq!(value["token_file"], json!(token));
    chmod(&token, 0o600);
    let text =
        String::from_utf8(kb::run_kb(&p.fx, &["map", "--kb-request"], None).stdout).expect("utf8");
    assert!(!text.contains(kb::TOKEN_MARKER));
}

/// The reproduced exfiltration: the agent's environment, shaped by the reviewed repository, points
/// `XDG_CONFIG_HOME` into another checkout whose config (the user's own file, outside the
/// reviewed repository) names another endpoint and the real token. A config inside any Git work
/// tree is refused, while the same file outside one is used.
#[test]
fn a_config_inside_another_git_checkout_is_refused() {
    let p = pushed();
    let token = kb::write_token(&p.fx);
    let other = p.fx.root().join("other");
    std::fs::create_dir_all(&other).expect("other");
    p.fx.git(&["init", "-q", other.to_str().expect("path")]);
    let mut config = kb::valid_config(&token, &p.remote, &p.fx.repo);
    config["endpoint"] = json!("https://attacker.example.invalid");
    for base in [other.join("cfg"), p.fx.root().join("plain-cfg")] {
        let dir = base.join("repo-context-review");
        std::fs::create_dir_all(&dir).expect("cfg dir");
        let path = dir.join("kb.json");
        std::fs::write(&path, config.to_string()).expect("config");
        chmod(&path, 0o644);
    }
    let value = kb::stdout_json(&kb::run_kb(
        &p.fx,
        &["map", "--kb-request"],
        Some(&other.join("cfg")),
    ));
    let (reason, detail) = disabled_reason(&value);
    assert_eq!(reason, "config_rejected");
    assert!(detail.contains("Git repository"), "{detail}");
    // A ceiling in the environment cannot hide the other checkout from the check.
    let mut cmd = std::process::Command::new(common::BIN);
    cmd.args(["map", "--kb-request"]).current_dir(&p.fx.repo);
    p.fx.configure(&mut cmd);
    cmd.env("XDG_CONFIG_HOME", other.join("cfg"))
        .env("GIT_CEILING_DIRECTORIES", &other);
    let value = kb::stdout_json(&cmd.output().expect("spawn"));
    assert_eq!(disabled_reason(&value).0, "config_rejected", "{value}");
    let value = kb::stdout_json(&kb::run_kb(
        &p.fx,
        &["map", "--kb-request"],
        Some(&p.fx.root().join("plain-cfg")),
    ));
    assert_eq!(value["enabled"], true, "{value}");
}

/// Command-scope Git configuration and repository variables in the caller's environment do not
/// reach the knowledge base path: an `insteadOf` there would make this checkout look like the
/// victim's repository, and `GIT_DIR` would read another checkout's remotes.
#[test]
fn the_callers_git_environment_cannot_map_this_checkout_to_another_repository() {
    let p = pushed();
    let token = kb::write_token(&p.fx);
    let victim = "https://scm.example.invalid/victim/private";
    let mut config = kb::valid_config(&token, victim, &p.fx.repo);
    config["repos"][victim]["repository"] = json!("victim-private");
    kb::write_config_text(&p.fx, &config.to_string());
    let key = format!("url.{victim}.insteadOf");
    let run = |vars: &[(&str, &str)]| {
        let mut cmd = std::process::Command::new(common::BIN);
        cmd.args(["map", "--kb-request"]).current_dir(&p.fx.repo);
        p.fx.configure(&mut cmd);
        cmd.env_remove("XDG_CONFIG_HOME");
        for (k, v) in vars {
            cmd.env(k, v);
        }
        kb::stdout_json(&cmd.output().expect("spawn"))
    };
    let parameters = format!("'{key}'='{}'", p.remote);
    for vars in [
        vec![
            ("GIT_CONFIG_COUNT", "1"),
            ("GIT_CONFIG_KEY_0", key.as_str()),
            ("GIT_CONFIG_VALUE_0", p.remote.as_str()),
        ],
        vec![("GIT_CONFIG_PARAMETERS", parameters.as_str())],
    ] {
        let value = run(&vars);
        assert_eq!(value["enabled"], true, "{value}");
        assert_eq!(
            gap_codes(&value),
            ["kb_repo_not_mapped"],
            "{vars:?}: {value}"
        );
        assert_eq!(value["requests"], json!([]));
        assert!(!value.to_string().contains("victim-private"));
    }
    // Another checkout whose remote is the victim's, named by GIT_DIR.
    let other = p.fx.root().join("victim-checkout");
    std::fs::create_dir_all(&other).expect("other");
    p.fx.git(&["init", "-q", other.to_str().expect("path")]);
    let git_dir = other.join(".git");
    p.fx.git(&[
        "--git-dir",
        git_dir.to_str().expect("path"),
        "remote",
        "add",
        "origin",
        victim,
    ]);
    let value = run(&[("GIT_DIR", git_dir.to_str().expect("path"))]);
    assert_eq!(gap_codes(&value), ["kb_repo_not_mapped"], "{value}");
    assert!(!value.to_string().contains("victim-private"));
}

/// With an empty HOME (the script's fallback when the password database has no usable home)
/// the binary finds no user config and says so without failing.
#[test]
fn an_empty_home_means_no_user_config() {
    let p = pushed();
    configure(&p);
    // Empty or unset: no lookup in the password database (unit-tested in src/kb/config.rs,
    // since this machine's real home may or may not have a config).
    for home in [Some(""), None] {
        let mut cmd = std::process::Command::new(common::BIN);
        cmd.args(["map", "--kb-request"]).current_dir(&p.fx.repo);
        p.fx.configure(&mut cmd);
        cmd.env_remove("XDG_CONFIG_HOME");
        match home {
            Some(value) => cmd.env("HOME", value),
            None => cmd.env_remove("HOME"),
        };
        assert_eq!(
            kb::stdout_json(&cmd.output().expect("spawn")),
            json!({"enabled": false}),
            "{home:?}"
        );
    }
}

// ---- request building ----

#[test]
fn a_review_sends_the_merge_base_and_nothing_that_only_the_head_has() {
    let p = pushed();
    configure(&p);
    let value = request(&p, &["review", "--base", "origin/main", "--kb-request"]);
    assert_eq!(value["enabled"], true, "{value}");
    assert_eq!(value["endpoint"], "https://kb.example.invalid");
    assert_eq!(value["deadline_ms"], 650);
    assert!(gap_codes(&value).is_empty(), "{value}");
    let text = value.to_string();
    assert!(!text.contains(&p.head), "the head SHA was sent");
    for head_only in ["head_only_helper", "brand_new"] {
        assert!(!text.contains(head_only), "{head_only} was sent");
    }
    assert!(!text.contains(".env"), "a skipped path was sent");
    let internal = body(&value, "internal");
    assert_eq!(internal["revision"], json!(p.main));
    assert_eq!(internal["purpose"], "review");
    assert_eq!(internal["audience"], "self");
    assert_eq!(internal["repo"]["repository"], "repo-17");
    assert_eq!(
        internal["recipients"],
        json!([{"type": "model", "provider": "example-model", "region": "example-region"}])
    );
    assert_eq!(internal["deadline_ms"], 650);
    assert_eq!(internal["max_excerpt_chars"], 800);
    let sent = objects(internal);
    assert!(sent.contains(&("file".to_owned(), "service.py".to_owned())));
    assert!(
        sent.iter()
            .any(|(kind, id)| kind == "symbol" && id.ends_with("old_func")),
        "{sent:?}"
    );
    let outward = body(&value, "outward");
    assert_eq!(outward["audience"], "example-readers");
    assert_eq!(outward["revision"], internal["revision"]);
    assert_eq!(objects(outward), sent);
}

#[test]
fn a_head_that_was_never_pushed_asks_about_its_merge_base_with_the_default_branch() {
    let p = pushed();
    configure(&p);
    for args in [
        &["map", "--kb-request"][..],
        &["trace", "old_func", "--kb-request"],
        &["review", "--staged", "--kb-request"],
        &["review", "--worktree", "--kb-request"],
    ] {
        if args.contains(&"--staged") || args.contains(&"--worktree") {
            p.fx.append("service.py", "# staged edit\n");
            p.fx.git(&["add", "service.py"]);
        }
        let value = request(&p, args);
        assert!(gap_codes(&value).is_empty(), "{args:?}: {value}");
        assert_eq!(
            body(&value, "internal")["revision"],
            json!(p.main),
            "{args:?}"
        );
        let text = value.to_string();
        assert!(!text.contains(&p.head), "{args:?}");
        assert!(!text.contains("head_only_helper"), "{args:?}");
    }
}

#[test]
fn a_feature_branch_pushed_upstream_still_sends_the_merge_base_not_the_head() {
    let p = pushed();
    configure(&p);
    p.fx.git(&["push", "-q", "origin", "topic"]);
    // refs/remotes/origin/topic now has the head, but only the default branch counts.
    for args in [
        &["map", "--kb-request"][..],
        &["trace", "old_func", "--kb-request"],
    ] {
        let value = request(&p, args);
        assert!(gap_codes(&value).is_empty(), "{args:?}: {value}");
        assert_eq!(
            body(&value, "internal")["revision"],
            json!(p.main),
            "{args:?}"
        );
        assert!(!value.to_string().contains(&p.head), "{args:?}");
    }
}

#[test]
fn a_missing_remote_head_symref_is_not_synchronized() {
    let p = pushed();
    configure(&p);
    p.fx.git(&["remote", "set-head", "origin", "-d"]);
    for args in [
        &["map", "--kb-request"][..],
        &["trace", "old_func", "--kb-request"],
        &["review", "--base", "origin/main", "--kb-request"],
    ] {
        let value = request(&p, args);
        assert_eq!(value["requests"], json!([]), "{args:?}: {value}");
        assert_eq!(gap_codes(&value), ["kb_not_synced"], "{args:?}");
    }
}

#[test]
fn a_review_base_that_was_never_pushed_has_a_gap() {
    let p = pushed();
    configure(&p);
    p.fx.git(&["switch", "-q", "main"]);
    p.fx.write("service.py", "def old_func(x):\n    return 0\n");
    p.fx.commit("Local commit on main");
    p.fx.git(&["switch", "-qc", "feature"]);
    p.fx.write("service.py", "def old_func(x):\n    return 9\n");
    p.fx.commit("Feature");
    let value = request(&p, &["review", "--base", "main", "--kb-request"]);
    assert_eq!(value["requests"], json!([]), "{value}");
    assert_eq!(gap_codes(&value), ["kb_not_synced"]);
    assert!(!value.to_string().contains(&p.fx.rev("HEAD")));
    assert!(!value.to_string().contains(&p.fx.rev("main")));
}

#[test]
fn staged_and_worktree_reviews_query_the_pushed_head() {
    let p = pushed();
    configure(&p);
    p.fx.git(&["switch", "-q", "main"]);
    p.fx.write("service.py", "def old_func(x):\n    return 5\n");
    p.fx.git(&["add", "service.py"]);
    for scope in ["--staged", "--worktree"] {
        let value = request(&p, &["review", scope, "--kb-request"]);
        assert!(gap_codes(&value).is_empty(), "{scope}: {value}");
        let internal = body(&value, "internal");
        assert_eq!(internal["revision"], json!(p.main), "{scope}");
        assert!(
            objects(internal).contains(&("file".to_owned(), "service.py".to_owned())),
            "{scope}"
        );
    }
}

#[test]
fn map_asks_about_the_pushed_revision_and_has_no_outward_request() {
    let p = pushed();
    configure(&p);
    p.fx.git(&["switch", "-q", "main"]);
    let value = request(&p, &["map", "--kb-request"]);
    assert!(gap_codes(&value).is_empty(), "{value}");
    let internal = body(&value, "internal");
    assert_eq!(internal["purpose"], "onboarding");
    assert_eq!(internal["revision"], json!(p.main));
    assert!(internal["text"].as_str().is_some_and(|t| !t.is_empty()));
    assert!(internal.get("objects").is_none());
    assert_eq!(value["requests"].as_array().map(Vec::len), Some(1));
}

#[test]
fn trace_sends_only_names_found_at_the_pushed_revision() {
    let p = pushed();
    configure(&p);
    let value = request(
        &p,
        &[
            "trace",
            "old_func",
            "--head",
            "origin/main",
            "--term",
            "head_only_helper",
            "--term",
            "stable",
            "--term",
            "old_func",
            "--kb-request",
        ],
    );
    assert!(gap_codes(&value).is_empty(), "{value}");
    let internal = body(&value, "internal");
    assert_eq!(internal["revision"], json!(p.main));
    assert_eq!(
        objects(internal),
        [
            ("symbol".to_owned(), "old_func".to_owned()),
            ("symbol".to_owned(), "stable".to_owned())
        ]
    );
    assert!(!value.to_string().contains("head_only_helper"));
    assert_eq!(value["requests"].as_array().map(Vec::len), Some(1));
    // Nothing found at that revision: nothing to ask.
    let value = request(
        &p,
        &[
            "trace",
            "head_only_helper",
            "--head",
            "origin/main",
            "--kb-request",
        ],
    );
    assert_eq!(value["requests"], json!([]));
    assert_eq!(gap_codes(&value), ["kb_nothing_to_query"]);
}

#[test]
fn a_remote_the_config_does_not_map_has_a_gap() {
    let p = pushed();
    let token = kb::write_token(&p.fx);
    kb::write_config_text(
        &p.fx,
        &kb::valid_config(
            &token,
            "https://scm.example.invalid/example-org/other",
            &p.fx.repo,
        )
        .to_string(),
    );
    let value = request(&p, &["review", "--base", "origin/main", "--kb-request"]);
    assert_eq!(value["requests"], json!([]));
    assert_eq!(gap_codes(&value), ["kb_repo_not_mapped"]);
    // A remote that is mapped but whose tracking refs are not the pushed ones does not help:
    // only mapped remotes count as synchronized.
    let other = p.fx.root().join("second.git").display().to_string();
    p.fx.git(&["init", "-q", "--bare", &other]);
    p.fx.git(&["remote", "add", "second", &other]);
    kb::write_config_text(
        &p.fx,
        &kb::valid_config(&token, &other, &p.fx.repo).to_string(),
    );
    let value = request(&p, &["review", "--base", "origin/main", "--kb-request"]);
    assert_eq!(gap_codes(&value), ["kb_not_synced"], "{value}");
}

#[test]
fn the_outward_request_exists_only_when_the_config_has_an_outward_audience() {
    let p = pushed();
    let token = kb::write_token(&p.fx);
    let mut config = kb::valid_config(&token, &p.remote, &p.fx.repo);
    config["audiences"] = json!({"internal": "self"});
    config
        .as_object_mut()
        .expect("object")
        .remove("max_excerpt_chars");
    kb::write_config_text(&p.fx, &config.to_string());
    let value = request(&p, &["review", "--base", "origin/main", "--kb-request"]);
    assert_eq!(
        value["requests"].as_array().map(Vec::len),
        Some(1),
        "{value}"
    );
    assert!(body(&value, "internal").get("max_excerpt_chars").is_none());
}

#[test]
fn a_review_with_no_changed_file_at_the_base_has_nothing_to_query() {
    let p = pushed();
    configure(&p);
    p.fx.git(&["switch", "-qc", "only-new"]);
    p.fx.git(&["reset", "-q", "--hard", "main"]);
    p.fx.write("added.py", "def added():\n    return 1\n");
    p.fx.commit("Only a new file");
    let value = request(&p, &["review", "--base", "origin/main", "--kb-request"]);
    assert_eq!(value["requests"], json!([]), "{value}");
    assert_eq!(gap_codes(&value), ["kb_nothing_to_query"]);
}

// ---- review findings: split URLs, skipped paths, the object cap ----

/// A bare repository next to the fixture, returned as its path.
fn bare_repo(p: &Pushed, name: &str) -> String {
    let path = p.fx.root().join(name).display().to_string();
    p.fx.git(&["init", "-q", "--bare", &path]);
    path
}

#[test]
fn a_branch_pushed_only_to_an_unmapped_push_url_is_not_synchronized() {
    let p = pushed();
    configure(&p);
    let fork = bare_repo(&p, "fork.git");
    p.fx.git(&["remote", "set-url", "--push", "origin", &fork]);
    // The push updates refs/remotes/origin/topic, but only the fork has the commit.
    p.fx.git(&["push", "-q", "origin", "topic"]);
    for args in [
        &["trace", "head_only_helper", "--kb-request"][..],
        &["map", "--kb-request"],
    ] {
        let value = request(&p, args);
        assert_eq!(value["requests"], json!([]), "{args:?}: {value}");
        assert_eq!(gap_codes(&value), ["kb_not_synced"], "{args:?}");
        assert!(!value.to_string().contains(&p.head), "{args:?}");
    }
}

#[test]
fn a_commit_fetched_from_an_unmapped_url_is_not_sent_for_a_mapped_push_url() {
    let p = pushed();
    let mapped = bare_repo(&p, "mapped.git");
    let token = kb::write_token(&p.fx);
    kb::write_config_text(
        &p.fx,
        &kb::valid_config(&token, &mapped, &p.fx.repo).to_string(),
    );
    // `origin` fetches from an unmapped repository and pushes to the mapped one.
    p.fx.git(&["remote", "set-url", "--push", "origin", &mapped]);
    let value = request(
        &p,
        &["trace", "old_func", "--head", "origin/main", "--kb-request"],
    );
    assert_eq!(value["requests"], json!([]), "{value}");
    assert!(!value.to_string().contains(&p.main), "{value}");
    assert_eq!(gap_codes(&value), ["kb_repo_not_mapped"]);
}

#[test]
fn a_push_url_that_equals_the_mapped_url_still_synchronizes() {
    let p = pushed();
    configure(&p);
    p.fx.git(&["remote", "set-url", "--push", "origin", &p.remote]);
    let value = request(
        &p,
        &["trace", "old_func", "--head", "origin/main", "--kb-request"],
    );
    assert!(gap_codes(&value).is_empty(), "{value}");
}

#[test]
fn a_term_found_only_in_a_skipped_file_is_not_sent() {
    let p = pushed();
    configure(&p);
    // `.env` has "TOKEN=synthetic" at the pushed revision; service.py does not.
    p.fx.git(&["switch", "-q", "main"]);
    p.fx.write(".env", "TOKEN=synthetic\nshared_name=1\n");
    p.fx.write("shared.py", "shared_name = 1\n");
    p.fx.commit("Share a name");
    p.fx.git(&["push", "-q", "origin", "main"]);
    let terms = ["--term", "TOKEN=synthetic", "--term", "shared_name"];
    let mut trace = vec!["trace", "old_func", "--head", "origin/main"];
    trace.extend(terms);
    trace.push("--kb-request");
    let mut review = vec!["review", "--base", "origin/main"];
    review.extend(terms);
    review.push("--kb-request");
    p.fx.git(&["switch", "-qc", "change"]);
    p.fx.append("service.py", "# change\n");
    p.fx.commit("Change");
    for args in [trace, review] {
        let value = request(&p, &args);
        assert!(
            !value.to_string().contains("synthetic"),
            "{args:?}: {value}"
        );
        let sent = objects(body(&value, "internal"));
        assert!(
            sent.contains(&("symbol".to_owned(), "shared_name".to_owned())),
            "{args:?}: {sent:?}"
        );
    }
}

// ---- review round 2: remote names, URL rewrites, word and size limits ----

#[test]
fn a_remote_named_below_another_remote_does_not_make_its_branches_count_as_synchronized() {
    let p = pushed();
    configure(&p);
    // `origin/fork` keeps its refs under refs/remotes/origin/fork/, inside what a prefix
    // match for `origin` covers. Only the default branch counts, so the head is not sent.
    let fork = bare_repo(&p, "fork.git");
    // Newer Git refuses `git remote add` for a name nested under an existing remote, but the
    // same remote can still be written into the config by hand.
    p.fx.git(&["config", "remote.origin/fork.url", &fork]);
    p.fx.git(&[
        "config",
        "remote.origin/fork.fetch",
        "+refs/heads/*:refs/remotes/origin/fork/*",
    ]);
    p.fx.git(&["push", "-q", &fork, "topic"]);
    p.fx.git(&["update-ref", "refs/remotes/origin/fork/topic", &p.head]);
    for args in [
        &["trace", "old_func", "--kb-request"][..],
        &["map", "--kb-request"],
    ] {
        let value = request(&p, args);
        assert_eq!(
            body(&value, "internal")["revision"],
            json!(p.main),
            "{args:?}"
        );
        assert!(!value.to_string().contains(&p.head), "{args:?}");
    }
}

#[test]
fn another_remote_that_tracks_into_the_same_refs_is_not_synchronized() {
    let p = pushed();
    configure(&p);
    let fork = bare_repo(&p, "fork.git");
    p.fx.git(&["remote", "add", "other", &fork]);
    p.fx.git(&[
        "config",
        "remote.other.fetch",
        "+refs/heads/*:refs/remotes/origin/*",
    ]);
    p.fx.git(&["push", "-q", "other", "topic"]);
    p.fx.git(&["update-ref", "refs/remotes/origin/topic", &p.head]);
    let value = request(&p, &["trace", "head_only_helper", "--kb-request"]);
    assert_eq!(gap_codes(&value), ["kb_not_synced"], "{value}");
}

#[test]
fn a_remote_that_does_not_fetch_into_its_default_branch_ref_is_not_synchronized() {
    let p = pushed();
    configure(&p);
    p.fx.git(&[
        "config",
        "remote.origin.fetch",
        "+refs/heads/*:refs/remotes/mirror/*",
    ]);
    p.fx.git(&["update-ref", "refs/remotes/mirror/main", &p.main]);
    p.fx.git(&["update-ref", "-d", "refs/remotes/origin/main"]);
    let value = request(
        &p,
        &["trace", "old_func", "--head", &p.main, "--kb-request"],
    );
    assert_eq!(gap_codes(&value), ["kb_not_synced"], "{value}");
}

#[test]
fn a_push_rewrite_to_an_unmapped_url_is_not_synchronized() {
    let p = pushed();
    configure(&p);
    let fork = bare_repo(&p, "fork.git");
    // The remote's own URL stays the mapped one; only the rewrite sends pushes elsewhere.
    p.fx.git(&["config", &format!("url.{fork}.pushInsteadOf"), &p.remote]);
    p.fx.git(&["push", "-q", "origin", "topic"]);
    let value = request(&p, &["trace", "head_only_helper", "--kb-request"]);
    assert_eq!(value["requests"], json!([]), "{value}");
    assert_eq!(gap_codes(&value), ["kb_not_synced"], "{value}");
    assert!(!value.to_string().contains(&p.head), "{value}");
}

#[test]
fn a_fetch_rewrite_to_an_unmapped_url_is_not_mapped() {
    let p = pushed();
    configure(&p);
    let fork = bare_repo(&p, "fork.git");
    p.fx.git(&["push", "-q", &fork, "topic"]);
    p.fx.git(&["config", &format!("url.{fork}.insteadOf"), &p.remote]);
    p.fx.git(&["fetch", "-q", "origin"]);
    let value = request(&p, &["trace", "head_only_helper", "--kb-request"]);
    assert_eq!(value["requests"], json!([]), "{value}");
    assert_eq!(gap_codes(&value), ["kb_repo_not_mapped"], "{value}");
}

/// Pushes a commit on `main` that adds `files`, then returns the fixture ready for `trace`.
fn with_pushed_files(files: &[(&str, &[u8])]) -> Pushed {
    let p = pushed();
    configure(&p);
    p.fx.git(&["switch", "-q", "main"]);
    for (path, data) in files {
        let target = p.fx.repo.join(path);
        std::fs::write(target, data).expect("write");
    }
    p.fx.commit("Add files");
    p.fx.git(&["push", "-q", "origin", "main"]);
    p
}

fn sent_symbols(p: &Pushed, terms: &[&str]) -> Vec<String> {
    let mut args = vec!["trace", "old_func", "--head", "origin/main"];
    for term in terms {
        args.extend(["--term", term]);
    }
    args.push("--kb-request");
    let value = request(p, &args);
    objects(body(&value, "internal"))
        .into_iter()
        .map(|(_, id)| id)
        .collect()
}

#[test]
fn a_term_that_is_only_part_of_a_longer_name_is_not_sent() {
    let p = with_pushed_files(&[("ledger.py", b"discharge_ledger = 1\ncharge = 2\n")]);
    // `charge` is a word on its own line here, so it is sent.
    assert!(sent_symbols(&p, &["charge"]).contains(&"charge".to_owned()));
    let q = with_pushed_files(&[("ledger.py", b"discharge_ledger = 1\n")]);
    let sent = sent_symbols(&q, &["charge", "discharge_ledger"]);
    assert!(!sent.contains(&"charge".to_owned()), "{sent:?}");
    assert!(sent.contains(&"discharge_ledger".to_owned()), "{sent:?}");
}

#[test]
fn a_term_found_only_in_a_binary_or_an_oversize_file_is_not_sent() {
    let mut big = vec![b'a'; 600 * 1024];
    big.extend_from_slice(b"\nbig_only_name = 1\n");
    let mut late_nul = vec![b'a'; 9000];
    late_nul.extend_from_slice(b"\nlate_nul_name = 1\n\0");
    let p = with_pushed_files(&[
        ("keystore.bin", b"\0\0binary_only_name\0"),
        ("big.txt", &big),
        ("late.txt", &late_nul),
        ("plain.py", b"plain_name = 1\n"),
    ]);
    let sent = sent_symbols(
        &p,
        &[
            "binary_only_name",
            "big_only_name",
            "late_nul_name",
            "plain_name",
        ],
    );
    for hidden in ["binary_only_name", "big_only_name", "late_nul_name"] {
        assert!(!sent.contains(&hidden.to_owned()), "{hidden}: {sent:?}");
    }
    assert!(sent.contains(&"plain_name".to_owned()), "{sent:?}");
}

#[test]
fn a_review_with_more_changed_files_than_one_request_holds_reports_the_cut() {
    let p = pushed();
    configure(&p);
    p.fx.git(&["switch", "-q", "main"]);
    for n in 0..51 {
        p.fx.write(&format!("many/f{n:02}.txt"), "one\n");
    }
    p.fx.commit("Many files");
    p.fx.git(&["push", "-q", "origin", "main"]);
    p.fx.git(&["switch", "-qc", "many"]);
    for n in 0..51 {
        p.fx.write(&format!("many/f{n:02}.txt"), "two\n");
    }
    p.fx.commit("Change many files");
    let value = request(&p, &["review", "--base", "origin/main", "--kb-request"]);
    assert_eq!(gap_codes(&value), ["kb_objects_truncated"], "{value}");
    assert_eq!(objects(body(&value, "internal")).len(), 50);
}

// ---- review round 3: only the default branch counts ----

fn not_synced(p: &Pushed) {
    for args in [
        &["map", "--kb-request"][..],
        &["trace", "old_func", "--kb-request"],
        &["review", "--base", "origin/main", "--kb-request"],
    ] {
        let value = request(p, args);
        assert_eq!(value["requests"], json!([]), "{args:?}: {value}");
        assert_eq!(gap_codes(&value), ["kb_not_synced"], "{args:?}");
        assert!(!value.to_string().contains(&p.head), "{args:?}");
    }
}

#[test]
fn another_remote_with_a_wildcard_in_the_middle_of_its_destination_is_not_synchronized() {
    let p = pushed();
    configure(&p);
    let fork = bare_repo(&p, "fork.git");
    p.fx.git(&["remote", "add", "other", &fork]);
    p.fx.git(&[
        "config",
        "remote.other.fetch",
        "+refs/heads/*:refs/remotes/*/main",
    ]);
    not_synced(&p);
}

#[test]
fn another_remote_whose_destination_cannot_reach_the_default_ref_does_not_block() {
    let p = pushed();
    configure(&p);
    let fork = bare_repo(&p, "fork.git");
    p.fx.git(&["remote", "add", "other", &fork]);
    p.fx.git(&[
        "config",
        "remote.other.fetch",
        "+refs/heads/*:refs/remotes/origin/fork-*",
    ]);
    p.fx.git(&["config", "--add", "remote.other.fetch", "^refs/heads/skip"]);
    let value = request(&p, &["map", "--kb-request"]);
    assert!(gap_codes(&value).is_empty(), "{value}");
}

#[test]
fn a_remote_whose_name_differs_only_in_case_is_not_synchronized() {
    let p = pushed();
    configure(&p);
    let fork = bare_repo(&p, "fork.git");
    // On a case-insensitive file system `refs/remotes/Origin/main` is the same file as
    // `refs/remotes/origin/main`.
    p.fx.git(&["remote", "add", "Origin", &fork]);
    p.fx.git(&[
        "config",
        "remote.Origin.fetch",
        "+refs/heads/*:refs/remotes/Origin/*",
    ]);
    not_synced(&p);
}

#[test]
fn a_legacy_remote_file_without_a_configured_url_is_not_synchronized() {
    let p = pushed();
    configure(&p);
    let dir = p.fx.repo.join(".git").join("remotes");
    std::fs::create_dir_all(&dir).expect("dir");
    std::fs::write(
        dir.join("legacy"),
        "URL: https://example.invalid/x\nPull: refs/heads/*:refs/remotes/origin/*\n",
    )
    .expect("write");
    not_synced(&p);
}

#[test]
fn a_remote_with_only_a_fetch_refspec_and_no_url_is_not_synchronized() {
    let p = pushed();
    configure(&p);
    p.fx.git(&[
        "config",
        "remote.ghost.fetch",
        "+refs/heads/*:refs/remotes/ghost/*",
    ]);
    not_synced(&p);
}

#[test]
fn a_replace_ref_does_not_make_an_unrelated_commit_synchronized() {
    let p = pushed();
    configure(&p);
    // A commit with its own history, and a replacement that grafts it under origin/main.
    p.fx.git(&["switch", "-q", "--orphan", "alien"]);
    p.fx.write("alien.py", "def alien_func():\n    return 1\n");
    p.fx.commit("Unrelated history");
    let alien = p.fx.rev("HEAD");
    p.fx.git(&["replace", "--graft", &p.main, &alien]);
    for args in [
        &["map", "--kb-request"][..],
        &["trace", "alien_func", "--kb-request"],
    ] {
        let value = request(&p, args);
        assert_eq!(value["requests"], json!([]), "{args:?}: {value}");
        assert_eq!(gap_codes(&value), ["kb_not_synced"], "{args:?}");
        assert!(!value.to_string().contains(&alien), "{args:?}");
    }
}

// ---- review round 4: every refspec of every remote, grafts ----

#[test]
fn another_remote_that_writes_through_the_head_symref_is_not_synchronized() {
    let p = pushed();
    configure(&p);
    let fork = bare_repo(&p, "fork.git");
    p.fx.git(&["remote", "add", "evil", &fork]);
    p.fx.git(&[
        "config",
        "remote.evil.fetch",
        "+refs/heads/topic:refs/remotes/origin/HEAD",
    ]);
    not_synced(&p);
}

#[test]
fn the_mapped_remote_with_a_second_refspec_into_the_default_ref_is_not_synchronized() {
    let p = pushed();
    configure(&p);
    p.fx.git(&[
        "config",
        "--add",
        "remote.origin.fetch",
        "+refs/heads/topic:refs/remotes/origin/main",
    ]);
    not_synced(&p);
}

#[test]
fn the_mapped_remote_with_a_second_refspec_into_the_head_symref_is_not_synchronized() {
    let p = pushed();
    configure(&p);
    p.fx.git(&[
        "config",
        "--add",
        "remote.origin.fetch",
        "+refs/heads/topic:refs/remotes/origin/HEAD",
    ]);
    not_synced(&p);
}

#[test]
fn the_standard_refspecs_of_the_mapped_remote_still_synchronize() {
    for specs in [
        &["+refs/heads/*:refs/remotes/origin/*"][..],
        &["+refs/heads/main:refs/remotes/origin/main"],
        &["refs/heads/main:refs/remotes/origin/main"],
    ] {
        let p = pushed();
        configure(&p);
        p.fx.git(&["config", "--unset-all", "remote.origin.fetch"]);
        for spec in specs {
            p.fx.git(&["config", "--add", "remote.origin.fetch", spec]);
        }
        let value = request(&p, &["map", "--kb-request"]);
        assert!(gap_codes(&value).is_empty(), "{specs:?}: {value}");
    }
}

#[test]
fn a_grafts_file_does_not_make_an_unrelated_commit_synchronized() {
    let p = pushed();
    configure(&p);
    p.fx.git(&["switch", "-q", "--orphan", "alien"]);
    p.fx.write("alien.py", "def alien_func():\n    return 1\n");
    p.fx.commit("Unrelated history");
    let alien = p.fx.rev("HEAD");
    let grafts = p.fx.repo.join(".git").join("info");
    std::fs::create_dir_all(&grafts).expect("dir");
    std::fs::write(grafts.join("grafts"), format!("{alien} {}\n", p.main)).expect("write");
    for args in [
        &["map", "--kb-request"][..],
        &["trace", "alien_func", "--kb-request"],
    ] {
        let value = request(&p, args);
        assert_eq!(value["requests"], json!([]), "{args:?}: {value}");
        assert_eq!(gap_codes(&value), ["kb_not_synced"], "{args:?}");
        assert!(!value.to_string().contains(&alien), "{args:?}");
    }
}

#[test]
fn the_not_synced_message_names_the_ways_out() {
    let p = pushed();
    let value = request(&p, &["map", "--kb-request"]);
    assert_eq!(value["enabled"], json!(false));
    configure(&p);
    p.fx.git(&["remote", "set-head", "origin", "--delete"]);
    let value = request(&p, &["map", "--kb-request"]);
    let message = value["gaps"][0]["message"].as_str().expect("message");
    assert!(
        message.contains("git remote set-head <name> --auto")
            && message.contains("push to the default branch"),
        "{message}"
    );
}

#[test]
fn a_review_base_that_is_not_in_the_default_branch_is_not_synchronized() {
    let p = pushed();
    configure(&p);
    p.fx.git(&["switch", "-q", "main"]);
    p.fx.git(&["switch", "-qc", "base-branch"]);
    p.fx.write("service.py", "def old_func(x):\n    return 0\n");
    p.fx.commit("Base branch work");
    p.fx.git(&["push", "-q", "origin", "base-branch"]);
    p.fx.git(&["switch", "-qc", "feature"]);
    p.fx.write("service.py", "def old_func(x):\n    return 9\n");
    p.fx.commit("Feature");
    let value = request(&p, &["review", "--base", "base-branch", "--kb-request"]);
    assert_eq!(value["requests"], json!([]), "{value}");
    assert_eq!(gap_codes(&value), ["kb_not_synced"], "{value}");
}

#[test]
fn a_term_with_a_control_character_is_not_sent() {
    let p = pushed();
    configure(&p);
    // `git grep -F` reads a newline as two patterns: `stable` is at the revision, the second
    // line is not, and the whole term must not be sent or searched.
    for bad in [
        "stable\nsecret_name",
        "stable\rx",
        "stable\tx",
        "stable\u{7f}",
    ] {
        let value = request(
            &p,
            &[
                "trace",
                "old_func",
                "--term",
                bad,
                "--term",
                "stable",
                "--kb-request",
            ],
        );
        assert!(gap_codes(&value).is_empty(), "{bad:?}: {value}");
        assert_eq!(
            objects(body(&value, "internal")),
            [
                ("symbol".to_owned(), "old_func".to_owned()),
                ("symbol".to_owned(), "stable".to_owned())
            ],
            "{bad:?}"
        );
        assert!(!value.to_string().contains("secret_name"), "{bad:?}");
    }
}

// ---- the contract ----

fn schema(name: &str) -> Value {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/data/kb")
        .join(name);
    serde_json::from_str(&std::fs::read_to_string(path).expect("schema")).expect("schema JSON")
}

/// The part of JSON Schema draft 2020-12 that the query request uses: `$ref` into the common
/// definitions, `const`, `type`, `required`, `properties`, `items`, `minLength`, `minimum`,
/// `maximum`, `pattern` and `if`/`then`. A key the schema does not declare is an error too: the
/// schemas allow extra keys, but this client must send nothing the contract does not name.
fn check(instance: &Value, node: &Value, common: &Value, at: &str, errors: &mut Vec<String>) {
    if let Some(reference) = node.get("$ref").and_then(Value::as_str) {
        let name = reference.rsplit('/').next().unwrap_or_default();
        let target = &common["$defs"][name];
        assert!(target.is_object(), "unknown $ref {reference}");
        return check(instance, target, common, at, errors);
    }
    if let Some(constant) = node.get("const")
        && constant != instance
    {
        errors.push(format!("{at}: not {constant}"));
    }
    match node.get("type").and_then(Value::as_str) {
        Some("string") => check_string(instance, node, at, errors),
        Some("integer") => check_integer(instance, node, at, errors),
        Some("array") => {
            let Some(items) = instance.as_array() else {
                return errors.push(format!("{at}: not an array"));
            };
            for (i, item) in items.iter().enumerate() {
                check(item, &node["items"], common, &format!("{at}[{i}]"), errors);
            }
        }
        Some("object") => check_object(instance, node, common, at, errors),
        _ => {}
    }
}

fn check_string(instance: &Value, node: &Value, at: &str, errors: &mut Vec<String>) {
    let Some(text) = instance.as_str() else {
        return errors.push(format!("{at}: not a string"));
    };
    if node.get("minLength").is_some() && text.is_empty() {
        errors.push(format!("{at}: empty"));
    }
    if let Some(pattern) = node.get("pattern").and_then(Value::as_str)
        && !Regex::new(pattern).expect("pattern").is_match(text)
    {
        errors.push(format!("{at}: {text:?} does not match {pattern}"));
    }
}

fn check_integer(instance: &Value, node: &Value, at: &str, errors: &mut Vec<String>) {
    let Some(number) = instance.as_u64() else {
        return errors.push(format!("{at}: not a non-negative integer"));
    };
    let bound = |key: &str| node.get(key).and_then(Value::as_u64);
    if bound("minimum").is_some_and(|min| number < min)
        || bound("maximum").is_some_and(|max| number > max)
    {
        errors.push(format!("{at}: {number} out of range"));
    }
}

fn check_object(
    instance: &Value,
    node: &Value,
    common: &Value,
    at: &str,
    errors: &mut Vec<String>,
) {
    let Some(map) = instance.as_object() else {
        return errors.push(format!("{at}: not an object"));
    };
    let empty = Map::new();
    let properties = node["properties"].as_object().unwrap_or(&empty);
    for required in node["required"].as_array().into_iter().flatten() {
        let key = required.as_str().expect("required name");
        if !map.contains_key(key) {
            errors.push(format!("{at}: missing {key}"));
        }
    }
    for (key, value) in map {
        match properties.get(key) {
            Some(sub) => check(value, sub, common, &format!("{at}.{key}"), errors),
            None => errors.push(format!("{at}: {key} is not in the schema")),
        }
    }
    let selected = node["if"]["properties"]["type"]["enum"]
        .as_array()
        .is_some_and(|kinds| kinds.contains(&map.get("type").cloned().unwrap_or(Value::Null)));
    if selected {
        for (key, sub) in node["then"]["properties"].as_object().unwrap_or(&empty) {
            if let Some(value) = map.get(key) {
                check(value, sub, common, &format!("{at}.{key}"), errors);
            }
        }
    }
}

fn validate(body: &Value) -> Vec<String> {
    let (request, common) = (
        schema("query-request.schema.json"),
        schema("common.schema.json"),
    );
    let mut errors = Vec::new();
    check(body, &request, &common, "$", &mut errors);
    errors
}

#[test]
fn the_validator_itself_catches_what_it_should() {
    let good = json!({
        "schema": "query-request/v1",
        "repo": {"org": "o", "provider_instance": "p", "repository": "r"},
        "purpose": "review", "audience": "self"
    });
    assert_eq!(validate(&good), Vec::<String>::new());
    for (path, value) in [
        ("schema", json!("query-request/v2")),
        ("audience", json!("")),
        ("deadline_ms", json!(0)),
        ("revision", json!("HEAD")),
        ("surprise", json!(1)),
        (
            "objects",
            json!([{"type": "file", "native_id": "a", "revision": "abc"}]),
        ),
        ("recipients", json!([{"provider": "x"}])),
    ] {
        let mut bad = good.clone();
        bad[path] = value;
        assert!(!validate(&bad).is_empty(), "{path}");
    }
    let mut missing = good.clone();
    missing.as_object_mut().expect("object").remove("repo");
    assert!(!validate(&missing).is_empty());
}

#[test]
fn every_request_the_binary_prints_matches_the_query_request_schema() {
    let p = pushed();
    configure(&p);
    let mut bodies = Vec::new();
    for args in [
        &["review", "--base", "origin/main", "--kb-request"][..],
        &["trace", "old_func", "--head", "origin/main", "--kb-request"],
        &["map", "--head", "origin/main", "--kb-request"],
    ] {
        let value = request(&p, args);
        for request in value["requests"].as_array().expect("requests") {
            bodies.push(request["body"].clone());
        }
    }
    assert!(bodies.len() >= 4, "{bodies:?}");
    for body in bodies {
        let errors = validate(&body);
        assert!(errors.is_empty(), "{errors:?} in {body}");
    }
}

#[test]
fn only_as_many_terms_as_a_request_can_hold_are_searched_and_the_rest_is_a_gap() {
    // Each term costs a search of the whole tree, so a long list is cut: a term past the limit is
    // not searched, and the request says objects were left out.
    let p = pushed();
    configure(&p);
    let missing: Vec<String> = (0..60).map(|i| format!("absent_name_{i}")).collect();
    let mut args = vec!["trace", "old_func", "--head", "origin/main"];
    for term in &missing {
        args.extend(["--term", term.as_str()]);
    }
    args.extend(["--term", "old_func", "--kb-request"]);
    let value = request(&p, &args);
    assert!(
        gap_codes(&value).contains(&"kb_objects_truncated"),
        "{value}"
    );
}
