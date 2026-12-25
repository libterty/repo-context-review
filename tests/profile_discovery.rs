//! `profile_rules` in the review JSON: profiles found by remote (embedded or from the install
//! the binary runs from) and the one named by `--profile`. Every profile here is synthetic.

// Table-style tests list many cases in one function, so they may run past the 50-line limit.
#![allow(clippy::too_many_lines)]
// The tests copy the built binary into a fake install, write fixture files and run them.
#![allow(clippy::disallowed_methods)]

mod common;

use std::path::{Path, PathBuf};
use std::process::Command;

use common::{BIN, Fixture};
use serde_json::{Value, json};

const FLOCI: &str = "references/projects/public/floci/profile.md";

const SHOP: &str = "# Shop profile\n\n`repository: https://github.com/example-org/shop`\n\n\
- **T1** Tests.\n  `paths: src/test/**`\n\
- **D1** Docs.\n  `paths: docs/**`\n\
- **C1** Everything.\n\
- **P1** Pending.\n  `status: pending`\n\
- **X1** Typo.\n  `status: actve` `severity: high`\n";

/// A repository with one commit, then a staged change to `src/test/A.java`.
fn changed_repo(remotes: &[(&str, &str)]) -> Fixture {
    let fx = Fixture::minimal();
    for (name, url) in remotes {
        fx.git(&["remote", "add", name, url]);
    }
    fx.write("src/test/A.java", "class A {}\n");
    fx.git(&["add", "-A"]);
    fx
}

fn rules(report: &Value) -> &Value {
    report.get("profile_rules").expect("profile_rules")
}

#[test]
fn no_matching_profile_gives_an_empty_list() {
    let fx = changed_repo(&[("origin", "git@github.com:example-org/other.git")]);
    let report = fx.call(&["review", "--staged"]);
    assert_eq!(
        rules(&report),
        &json!({
            "source": "embedded",
            "repositories": ["example-org/other"],
            "profiles": [],
            "unread": 0
        })
    );
    let bare = changed_repo(&[]);
    assert_eq!(
        rules(&bare.call(&["review", "--staged"]))["repositories"],
        json!([])
    );
}

#[test]
fn only_remote_url_and_pushurl_keys_are_read() {
    let fx = changed_repo(&[("origin", "git@github.com:example-org/fork.git")]);
    fx.git(&[
        "config",
        "remote.origin.pushurl",
        "https://example.com/example-org/push.git",
    ]);
    // Other keys that end in `url` are not remotes, and must not make Floci match.
    fx.git(&[
        "config",
        "remote.origin.fetchurl",
        "https://github.com/floci-io/floci.git",
    ]);
    fx.git(&[
        "config",
        "remote.origin.proxyurl",
        "https://example.com/proxy/x",
    ]);
    fx.git(&["config", "remote.url", "https://example.com/not/remote"]);
    let report = fx.call(&["review", "--staged"]);
    assert_eq!(
        rules(&report)["repositories"],
        json!(["example-org/fork", "example-org/push"])
    );
    assert_eq!(rules(&report)["profiles"], json!([]));
}

#[test]
fn a_token_in_a_remote_query_never_reaches_the_output() {
    let fx = changed_repo(&[(
        "origin",
        "https://example.com/example-org/shop.git?token=SECRET#frag",
    )]);
    let out = fx.run(&["review", "--staged"]);
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(!stdout.contains("SECRET"), "{stdout}");
    let report: Value = serde_json::from_str(&stdout).expect("JSON");
    assert_eq!(rules(&report)["repositories"], json!(["example-org/shop"]));
}

#[test]
fn an_embedded_profile_matches_by_its_repository_line() {
    let fx = changed_repo(&[
        ("origin", "git@github.com:example-org/fork.git"),
        ("upstream", "https://github.com/Floci-IO/floci.git"),
    ]);
    let report = fx.call(&["review", "--staged"]);
    let rules = rules(&report);
    assert_eq!(rules["source"], "embedded");
    let [profile] = rules["profiles"].as_array().expect("profiles").as_slice() else {
        panic!("{rules}");
    };
    assert_eq!(profile["profile"], FLOCI);
    assert_eq!(profile["repository"], "https://github.com/floci-io/floci");
    let applicable: Vec<&str> = profile["applicable"]
        .as_array()
        .expect("applicable")
        .iter()
        .filter_map(Value::as_str)
        .collect();
    // T5 has `paths: src/test/**`, T1 has no paths, C4 does not exist under a Java test path...
    assert!(
        applicable.contains(&"T5") && applicable.contains(&"T1"),
        "{applicable:?}"
    );
    // ...and no rule text reaches the output.
    let text = serde_json::to_string(rules).expect("json");
    assert!(!text.contains("Thread.sleep"), "{text}");
}

#[test]
fn profile_names_one_file_and_skips_discovery() {
    let fx = changed_repo(&[("upstream", "https://github.com/floci-io/floci.git")]);
    let path = fx.tempdir().join("shop.md");
    std::fs::write(&path, SHOP).expect("write profile");
    let given = path.to_str().expect("utf8 path");
    let report = fx.call(&["review", "--staged", "--profile", given]);
    assert_eq!(
        rules(&report),
        &json!({
            "source": "given",
            "repositories": ["floci-io/floci"],
            "profiles": [{
                "profile": given.replace('\\', "/"),
                "repository": null,
                "rules": 5,
                "applicable": ["T1", "C1"],
                "applicable_by_path": ["T1"],
                "applicable_by_default": ["C1"],
                "not_active": [
                    {"id": "P1", "status": "pending"},
                    {"id": "X1", "status": "invalid"}
                ],
                "invalid_fields": [
                    {"id": "X1", "key": "status", "reason": "invalid_value"},
                    {"id": "X1", "key": "severity", "reason": "invalid_value"}
                ],
                "sections": []
            }],
            "unread": 0
        })
    );
}

#[test]
fn sections_list_headings_in_order_and_which_mention_the_change() {
    let fx = changed_repo(&[]);
    let path = fx.tempdir().join("prose.md");
    let profile = format!(
        "{SHOP}\n## Architecture\nTests live under `src/test/A.java`.\n\n\
## Cross-repository consumers\nexample-org/infra adds the healthCheck in `locals.tf`.\n\n\
```markdown\n## Not a section\n```\n\n\
## Review history\nPRIVATE-BODY-TEXT stays out.\n\n\
# 商店設定檔\n\n## 架構\n`A.java` 的測試。\n"
    );
    std::fs::write(&path, profile).expect("write profile");
    let given = path.to_str().expect("utf8 path");
    let call = |terms: &[&str]| {
        let mut args = vec!["review", "--staged", "--profile", given];
        for term in terms {
            args.extend(["--term", term]);
        }
        let out = fx.run(&args);
        let stdout = String::from_utf8_lossy(&out.stdout).into_owned();
        assert!(!stdout.contains("PRIVATE-BODY-TEXT"), "{stdout}");
        let report: Value = serde_json::from_str(&stdout).expect("JSON");
        rules(&report)["profiles"][0]["sections"].clone()
    };
    let sections = |marks: [bool; 4]| {
        let headings = [
            "Architecture",
            "Cross-repository consumers",
            "Review history",
            "架構",
        ];
        Value::Array(
            headings
                .iter()
                .zip(marks)
                .map(|(heading, mark)| json!({"heading": heading, "mentions_changed": mark}))
                .collect(),
        )
    };
    // The changed path marks the first section, its file name the Chinese one.
    assert_eq!(call(&[]), sections([true, false, false, true]));
    assert_eq!(call(&["healthCheck"]), sections([true, true, false, true]));
    assert_eq!(call(&["missing"]), sections([true, false, false, true]));
}

#[test]
fn sections_are_marked_by_the_files_the_review_reads() {
    let fx = Fixture::minimal();
    // The lockfile sorts first but is skipped; the focused file sorts after 60 others.
    fx.write("a/Cargo.lock", "# lock\n");
    for i in 0..60 {
        fx.write(&format!("gen/f{i:02}.txt"), "x\n");
    }
    fx.write("zz/focus.rs", "fn f() {}\n");
    fx.git(&["add", "-A"]);
    let path = fx.tempdir().join("prose.md");
    let profile = format!(
        "{SHOP}\n## Locks\nSee `a/Cargo.lock`.\n\n## Last generated\nSee `gen/f59.txt`.\n\n\
## Focus\nSee `zz/focus.rs`.\n"
    );
    std::fs::write(&path, profile).expect("write profile");
    let given = path.to_str().expect("utf8 path");
    let marks = |extra: &[&str]| -> Vec<bool> {
        let mut args = vec!["review", "--staged", "--profile", given];
        args.extend(extra);
        let report = fx.call(&args);
        rules(&report)["profiles"][0]["sections"]
            .as_array()
            .expect("sections")
            .iter()
            .map(|s| s["mentions_changed"].as_bool().expect("bool"))
            .collect()
    };
    // The skipped lockfile takes no slot, so all 60 generated files are read; its path still
    // marks its section.
    assert_eq!(marks(&[]), [true, true, false]);
    // The focused file comes first and pushes out the last generated file.
    assert_eq!(marks(&["--focus", "zz"]), [true, false, true]);
}

#[test]
fn a_skipped_file_still_marks_the_section_that_names_it() {
    let fx = Fixture::minimal();
    fx.write("config/secrets.yaml", "token: synthetic\n");
    fx.git(&["add", "-A"]);
    let path = fx.tempdir().join("prose.md");
    let profile = format!(
        "{SHOP}\n## Secrets\nRotate `config/secrets.yaml` after a change.\n\n\
## Names\nThe file `secrets.yaml` is generated.\n\n## Other\nNothing.\n"
    );
    std::fs::write(&path, profile).expect("write profile");
    let report = fx.call(&[
        "review",
        "--staged",
        "--profile",
        path.to_str().expect("utf8"),
    ]);
    let stdout = report.to_string();
    assert!(!stdout.contains("synthetic"), "{stdout}");
    let marks: Vec<bool> = rules(&report)["profiles"][0]["sections"]
        .as_array()
        .expect("sections")
        .iter()
        .map(|s| s["mentions_changed"].as_bool().expect("bool"))
        .collect();
    // The skipped file is not read, but its path and its name still mark sections.
    assert_eq!(marks, [true, true, false]);
}

#[test]
fn an_unreadable_profile_fails_the_run() {
    let fx = changed_repo(&[]);
    let missing = fx.tempdir().join("missing.md");
    let out = fx.call_fail(&[
        "review",
        "--staged",
        "--profile",
        missing.to_str().expect("utf8"),
    ]);
    assert_eq!(out.code, Some(1), "{out:?}");
    assert!(out.stderr.contains("Cannot read profile"), "{}", out.stderr);
    assert!(out.stdout.is_empty());
    #[cfg(unix)]
    {
        let real = fx.tempdir().join("real.md");
        std::fs::write(&real, SHOP).expect("write");
        let link = fx.tempdir().join("link.md");
        std::os::unix::fs::symlink(&real, &link).expect("symlink");
        let out = fx.call_fail(&[
            "review",
            "--staged",
            "--profile",
            link.to_str().expect("utf8"),
        ]);
        assert_eq!(out.code, Some(1), "{out:?}");
    }
}

/// `<tempdir>/skill` laid out like an install, with the built binary in `bin/`.
fn fake_install(fx: &Fixture) -> PathBuf {
    let skill = fx.tempdir().join("skill");
    let write = |relative: &str, text: &str| {
        let path = skill.join(relative);
        std::fs::create_dir_all(path.parent().expect("parent")).expect("mkdir");
        std::fs::write(path, text).expect("write");
    };
    write("SKILL.md", "synthetic\n");
    write("references/projects/public/shop/profile.md", SHOP);
    // The folder name says nothing: only the repository line counts.
    write(
        "references/projects/secrets/example-repo/profile.md",
        "# Other\n\n`repository: https://github.com/example-org/not-this-one`\n\n- **Z1** x\n",
    );
    write(
        "references/projects/secrets/azure/profile.md",
        "# Azure\n\n`repository: https://dev.azure.com/example-org/example-project/_git/example-repo`\n\n- **A1** x\n  `paths: src/**`\n",
    );
    write(
        "references/projects/secrets/empty/notes.txt",
        "not a profile\n",
    );
    std::fs::create_dir_all(skill.join("bin")).expect("bin");
    let name = Path::new(BIN).file_name().expect("binary name");
    std::fs::copy(BIN, skill.join("bin").join(name)).expect("copy binary");
    skill
}

fn run_installed(fx: &Fixture, skill: &Path, args: &[&str]) -> Value {
    let name = Path::new(BIN).file_name().expect("binary name");
    let mut cmd = Command::new(skill.join("bin").join(name));
    cmd.args(args).current_dir(&fx.repo);
    fx.configure(&mut cmd);
    let out = cmd.output().expect("run installed binary");
    assert_eq!(
        out.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    serde_json::from_slice(&out.stdout).expect("JSON")
}

#[test]
fn an_installed_binary_reads_the_profiles_beside_it() {
    let fx = changed_repo(&[
        (
            "origin",
            "https://example-org@dev.azure.com/example-org/example-project/_git/example-repo",
        ),
        ("shop", "git@github.com:example-org/shop.git"),
    ]);
    let skill = fake_install(&fx);
    #[cfg(unix)]
    std::os::unix::fs::symlink(
        skill.join("references/projects/public/shop"),
        skill.join("references/projects/public/linked"),
    )
    .expect("symlink");
    let report = run_installed(&fx, &skill, &["review", "--staged"]);
    let rules = rules(&report);
    assert_eq!(rules["source"], "installed");
    assert_eq!(
        rules["repositories"],
        json!([
            "example-org/example-project/example-repo",
            "example-org/shop"
        ])
    );
    let found: Vec<(&str, &str, &Value)> = rules["profiles"]
        .as_array()
        .expect("profiles")
        .iter()
        .map(|p| {
            (
                p["profile"].as_str().unwrap_or_default(),
                p["repository"].as_str().unwrap_or_default(),
                &p["applicable"],
            )
        })
        .collect();
    let azure = json!(["A1"]);
    let shop = json!(["T1", "C1"]);
    assert_eq!(
        found,
        [
            (
                "references/projects/public/shop/profile.md",
                "https://github.com/example-org/shop",
                &shop
            ),
            (
                "references/projects/secrets/azure/profile.md",
                "https://dev.azure.com/example-org/example-project/_git/example-repo",
                &azure
            ),
        ]
    );
    let unread = if cfg!(unix) { 1 } else { 0 };
    assert_eq!(rules["unread"], unread);
    // Profiles that did not match are not named.
    let text = serde_json::to_string(rules).expect("json");
    assert!(!text.contains("not-this-one") && !text.contains("secrets/example-repo"));
}

#[test]
fn every_github_and_azure_form_matches_the_canonical_header() {
    let fx = changed_repo(&[
        ("shop", "https://example.com/placeholder/shop"),
        ("azure", "https://example.com/placeholder/azure"),
    ]);
    let skill = fake_install(&fx);
    for (shop, azure) in [
        (
            "https://github.com/example-org/shop.git",
            "https://example-org@dev.azure.com/example-org/example-project/_git/example-repo",
        ),
        (
            "ssh://git@github.com:22/Example-Org/Shop.git",
            "git@ssh.dev.azure.com:v3/example-org/example-project/example-repo",
        ),
        (
            "git@github.com:example-org/shop",
            "ssh://git@ssh.dev.azure.com/v3/Example-Org/Example-Project/Example-Repo",
        ),
    ] {
        fx.git(&["remote", "set-url", "shop", shop]);
        fx.git(&["remote", "set-url", "azure", azure]);
        let report = run_installed(&fx, &skill, &["review", "--staged"]);
        let matched: Vec<&str> = rules(&report)["profiles"]
            .as_array()
            .expect("profiles")
            .iter()
            .filter_map(|p| p["repository"].as_str())
            .collect();
        assert_eq!(
            matched,
            [
                "https://github.com/example-org/shop",
                "https://dev.azure.com/example-org/example-project/_git/example-repo"
            ],
            "{shop} {azure}"
        );
    }
}

#[test]
fn the_same_path_on_another_host_does_not_match() {
    let fx = changed_repo(&[("origin", "https://gitlab.example/floci-io/floci.git")]);
    let report = fx.call(&["review", "--staged"]);
    assert_eq!(rules(&report)["repositories"], json!(["floci-io/floci"]));
    assert_eq!(rules(&report)["profiles"], json!([]));
}

#[test]
fn a_bare_path_header_is_invalid_and_never_matches() {
    let fx = changed_repo(&[("origin", "git@github.com:example-org/shop.git")]);
    let path = fx.tempdir().join("old.md");
    std::fs::write(
        &path,
        "# Old\n\n`repository: example-org/shop`\n\n- **T1** x\n",
    )
    .expect("write profile");
    let report = fx.call(&[
        "review",
        "--staged",
        "--profile",
        path.to_str().expect("utf8"),
    ]);
    let [profile] = rules(&report)["profiles"]
        .as_array()
        .expect("profiles")
        .as_slice()
    else {
        panic!("{report}");
    };
    assert_eq!(profile["repository"], Value::Null);
    assert_eq!(
        profile["invalid_fields"],
        json!([{"id": "", "key": "repository", "reason": "invalid_value"}])
    );
}

#[test]
fn credentials_in_a_remote_never_reach_the_output() {
    let fx = changed_repo(&[(
        "origin",
        "https://user:SECRET@github.com/floci-io/floci.git?token=SECRET#SECRET",
    )]);
    let out = fx.run(&["review", "--staged"]);
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(
        !stdout.contains("SECRET") && !stdout.contains("user:"),
        "{stdout}"
    );
    let report: Value = serde_json::from_str(&stdout).expect("JSON");
    assert_eq!(rules(&report)["repositories"], json!(["floci-io/floci"]));
    assert_eq!(
        rules(&report)["profiles"][0]["repository"],
        "https://github.com/floci-io/floci"
    );
}

/// Runs the installed binary and returns its JSON and stderr.
fn run_installed_with_stderr(fx: &Fixture, skill: &Path, args: &[&str]) -> (Value, String) {
    let name = Path::new(BIN).file_name().expect("binary name");
    let mut cmd = Command::new(skill.join("bin").join(name));
    cmd.args(args).current_dir(&fx.repo);
    fx.configure(&mut cmd);
    let out = cmd.output().expect("run installed binary");
    let stderr = String::from_utf8_lossy(&out.stderr).into_owned();
    assert_eq!(out.status.code(), Some(0), "{stderr}");
    (serde_json::from_slice(&out.stdout).expect("JSON"), stderr)
}

#[test]
fn skipped_profiles_with_an_invalid_header_are_counted_on_stderr() {
    let fx = changed_repo(&[("origin", "git@github.com:example-org/legacy.git")]);
    let skill = fake_install(&fx);
    for (folder, header) in [
        ("legacy-one", "example-org/legacy"),
        ("legacy-two", "git@github.com:example-org/legacy-two.git"),
    ] {
        let dir = skill.join("references/projects/secrets").join(folder);
        std::fs::create_dir_all(&dir).expect("mkdir");
        std::fs::write(
            dir.join("profile.md"),
            format!("# Legacy\n\n`repository: {header}`\n\n- **L1** x\n"),
        )
        .expect("write");
    }
    let (report, stderr) = run_installed_with_stderr(&fx, &skill, &["review", "--staged"]);
    assert_eq!(rules(&report)["profiles"], json!([]));
    assert_eq!(
        stderr.trim_end(),
        "repo-context-review: 2 profiles skipped: repository header is not a canonical \
         HTTPS URL; see references/evidence.md#profile-rules"
    );
    assert!(
        !stderr.contains("legacy") && !stderr.contains("example-org"),
        "{stderr}"
    );
    // Valid headers that do not match print nothing.
    let clean = changed_repo(&[("origin", "git@github.com:example-org/other.git")]);
    let out = clean.run(&["review", "--staged"]);
    assert!(
        out.stderr.is_empty(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
}

#[test]
fn a_git_suffix_in_upper_case_still_matches() {
    let fx = changed_repo(&[("origin", "https://github.com/Floci-IO/floci.GIT")]);
    let report = fx.call(&["review", "--staged"]);
    assert_eq!(
        rules(&report)["profiles"][0]["repository"],
        "https://github.com/floci-io/floci"
    );
}

#[test]
fn github_ssh_on_port_443_matches_github() {
    let fx = changed_repo(&[("origin", "ssh://git@ssh.github.com:443/floci-io/floci.git")]);
    let report = fx.call(&["review", "--staged"]);
    assert_eq!(
        rules(&report)["profiles"][0]["repository"],
        "https://github.com/floci-io/floci"
    );
}

#[test]
fn an_ssh_alias_matches_only_a_header_that_declares_it() {
    let fx = changed_repo(&[("origin", "git@github-work:example-org/shop.git")]);
    let path = fx.tempdir().join("alias.md");
    let given = path.to_str().expect("utf8");
    let header = "`repository: https://github.com/example-org/shop` \
`repository: https://github-work/example-org/shop`";
    std::fs::write(&path, format!("# Shop\n\n{header}\n\n- **T1** x\n")).expect("write");
    let report = fx.call(&["review", "--staged", "--profile", given]);
    let profile = &rules(&report)["profiles"][0];
    assert_eq!(
        profile["repository"],
        "https://github-work/example-org/shop"
    );
    assert_eq!(profile["invalid_fields"], json!([]));
    // Without the alias badge, the alias remote is another host.
    std::fs::write(
        &path,
        "# Shop\n\n`repository: https://github.com/example-org/shop`\n\n- **T1** x\n",
    )
    .expect("write");
    let report = fx.call(&["review", "--staged", "--profile", given]);
    assert_eq!(rules(&report)["profiles"][0]["repository"], Value::Null);
}
