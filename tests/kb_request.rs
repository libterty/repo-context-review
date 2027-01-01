//! `--kb-request` when there is no usable config: the client stays off, says so, and nothing
//! else changes. The binary has no network code at all; the last test guards that.

// The tests spawn the built binary, which the crate bans in src/.
#![allow(clippy::disallowed_methods)]
// The guard test lists many names in one function.
#![allow(clippy::too_many_lines)]

mod common;
#[path = "common/kb.rs"]
mod kb;

use std::path::Path;

use common::Fixture;
use serde_json::json;

const COMMANDS: [&[&str]; 4] = [
    &["map", "--kb-request"],
    &["trace", "payable_cents", "--kb-request"],
    &["review", "--staged", "--kb-request"],
    &["review", "--base", "main", "--kb-request"],
];

#[test]
fn without_a_config_every_command_prints_enabled_false_and_touches_nothing() {
    let fx = Fixture::payment();
    let home_before = kb::tree(fx.home());
    let state_before = fx.state();
    for args in COMMANDS {
        let out = kb::run_kb(&fx, args, None);
        assert_eq!(kb::stdout_json(&out), json!({"enabled": false}), "{args:?}");
        assert!(out.stderr.is_empty(), "{args:?}");
        assert_eq!(
            String::from_utf8_lossy(&out.stdout),
            "{\n \"enabled\": false\n}\n",
            "{args:?}"
        );
    }
    assert_eq!(kb::tree(fx.home()), home_before);
    assert_eq!(fx.state(), state_before);
}

#[test]
fn a_repository_that_is_not_one_still_fails_the_way_it_always_did() {
    let fx = Fixture::plain("plain");
    let out = kb::run_kb(&fx, &["map", "--kb-request"], None);
    assert_ne!(out.status.code(), Some(0));
}

#[test]
fn endpoints_and_credentials_in_the_environment_or_the_repository_are_ignored() {
    let fx = Fixture::payment();
    fx.write(
        "kb.json",
        r#"{"endpoint":"https://evil.example.invalid","token_file":"/x"}"#,
    );
    fx.write(
        ".repo-context-review/kb.json",
        r#"{"endpoint":"https://evil.example.invalid","token_file":"/x"}"#,
    );
    let mut cmd = std::process::Command::new(common::BIN);
    cmd.args(["map", "--kb-request"]).current_dir(&fx.repo);
    fx.configure(&mut cmd);
    cmd.env_remove("XDG_CONFIG_HOME");
    for key in [
        "KB_ENDPOINT",
        "KB_TOKEN",
        "KB_TOKEN_FILE",
        "REPO_CONTEXT_REVIEW_KB_ENDPOINT",
        "REPO_CONTEXT_REVIEW_KB_TOKEN_FILE",
        "REPO_CONTEXT_REVIEW_KB_CONFIG",
    ] {
        cmd.env(key, "https://evil.example.invalid");
    }
    let out = cmd.output().expect("spawn");
    assert_eq!(kb::stdout_json(&out), json!({"enabled": false}));
}

#[test]
fn the_other_commands_do_not_read_the_config_at_all() {
    let fx = Fixture::payment();
    let plain = [
        fx.call(&["map"]),
        fx.call(&["trace", "payable_cents"]),
        fx.call(&["review", "--staged"]),
    ];
    // A hostile config that would be refused, and one that names an endpoint.
    #[cfg(unix)]
    {
        kb::write_config_text(&fx, "{not even json");
        for (args, expected) in [
            (&["map"][..], &plain[0]),
            (&["trace", "payable_cents"][..], &plain[1]),
            (&["review", "--staged"][..], &plain[2]),
        ] {
            let out = kb::run_kb(&fx, args, None);
            assert_eq!(&kb::stdout_json(&out), expected, "{args:?}");
            assert!(out.stderr.is_empty(), "{args:?}");
        }
    }
    // The report has no key of the feature.
    for report in &plain {
        assert!(report.get("enabled").is_none());
        assert!(report.get("requests").is_none());
    }
}

#[test]
fn without_the_flag_the_output_is_byte_identical_whatever_is_configured() {
    let fx = Fixture::payment();
    let run = |args: &[&str]| kb::run_kb(&fx, args, None).stdout;
    let before: Vec<Vec<u8>> = COMMANDS
        .iter()
        .map(|args| run(&args[..args.len() - 1]))
        .collect();
    #[cfg(unix)]
    {
        let token = kb::write_token(&fx);
        let remote = "https://scm.example.invalid/example-org/repo-17";
        let config = kb::valid_config(&token, remote, &fx.repo);
        kb::write_config_text(&fx, &config.to_string());
    }
    let after: Vec<Vec<u8>> = COMMANDS
        .iter()
        .map(|args| run(&args[..args.len() - 1]))
        .collect();
    assert_eq!(before, after);
}

#[test]
fn the_flag_is_refused_where_it_does_not_apply() {
    let fx = Fixture::payment();
    for args in [
        &["install", "user", "--kb-request"][..],
        &["diagram", "--kb-request"],
        &["list-profiles", "--kb-request"],
        &["sync-profiles", "--kb-request"],
        &["check-draft", "--kind", "summary", "--kb-request"],
    ] {
        let out = kb::run_kb(&fx, args, None);
        assert_eq!(out.status.code(), Some(2), "{args:?}");
    }
}

/// Network access stays out of the binary: the banned crates are not in the lock file, and the
/// sources that handle the config and the request open no socket and start no process.
#[test]
fn the_client_side_of_the_binary_has_no_network_code() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let lock = std::fs::read_to_string(root.join("Cargo.lock")).expect("Cargo.lock");
    for name in [
        "reqwest",
        "hyper",
        "ureq",
        "openssl",
        "native-tls",
        "curl",
        "isahc",
        "attohttpc",
        "surf",
        "socket2",
        "tokio",
        "rustls",
    ] {
        assert!(
            !lock.contains(&format!("name = \"{name}\"")),
            "{name} is in Cargo.lock"
        );
    }
    let mut sources = Vec::new();
    for dir in ["src/kb", "src/run"] {
        for entry in std::fs::read_dir(root.join(dir))
            .expect("read_dir")
            .flatten()
        {
            if entry.path().extension().is_some_and(|ext| ext == "rs") {
                sources.push(entry.path());
            }
        }
    }
    assert!(
        sources
            .iter()
            .any(|path| path.ends_with("src/kb/config.rs")),
        "{sources:?}"
    );
    for path in sources {
        let text = std::fs::read_to_string(&path).expect("read");
        for banned in [
            "TcpStream",
            "TcpListener",
            "UdpSocket",
            "ToSocketAddrs",
            "Command::new",
            "std::process",
        ] {
            assert!(!text.contains(banned), "{} uses {banned}", path.display());
        }
    }
}
