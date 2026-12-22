// Some fixtures write files with names the crate's own code never creates.
#![allow(clippy::disallowed_methods)]

mod common;

use common::Fixture;
use serde_json::Value;

fn strings(value: &Value) -> Vec<String> {
    value
        .as_array()
        .expect("array")
        .iter()
        .map(|item| item.as_str().expect("string").to_owned())
        .collect()
}

fn names(result: &Value) -> Vec<String> {
    let mut found = strings(
        &result["project_context"]["signals"]["items"]
            .as_array()
            .map_or(Value::Array(vec![]), |rows| {
                Value::Array(rows.iter().map(|row| row["name"].clone()).collect())
            }),
    );
    found.sort();
    found
}

/// Directory names that break naive handling: newline, leading dash, git pathspec magic, quotes,
/// spaces, CJK. Each directory holds a manifest, so its path is listed and its content is read.
const ODD_DIRS: [&str; 6] = [
    "line\nbreak",
    "-dash",
    ":(glob)*",
    "quo\"te",
    "it's a dir",
    "中文",
];

/// Option-looking refs must reach git as refs (after --end-of-options), never as options.
#[test]
fn option_like_refs_cannot_inject_git_options() {
    let fx = Fixture::minimal();
    let sub = fx.mkdir("sub");
    for args in [
        vec!["review", "--base=--output=pwned"],
        vec!["review", "--base", "--output=pwned"],
        vec!["map", "--head=--upload-pack=touch pwned"],
        vec!["map", "--head", "--upload-pack=touch pwned"],
        vec!["review", "--base=HEAD", "--head=--output=pwned"],
        vec!["review", "--base=--exec=touch pwned"],
    ] {
        let out = common::failure(fx.run_in(&sub, &args));
        assert_ne!(out.code, Some(0), "{args:?} must fail");
        assert!(!out.stderr.contains("panicked"), "{}", out.stderr);
        for dir in [&fx.repo, &sub] {
            assert!(
                !dir.join("pwned").exists(),
                "{args:?} created a file in {dir:?}"
            );
        }
    }
}

#[test]
fn option_like_refs_are_reported_as_git_failures() {
    let fx = Fixture::minimal();
    let out = fx.call_fail(&["map", "--head=--output=pwned"]);
    assert_eq!(out.code, Some(1), "{}", out.stderr);
    assert!(out.stderr.starts_with("Git failed: "), "{}", out.stderr);
}

#[test]
fn outside_a_repository_is_a_bounded_git_failure() {
    let fx = Fixture::plain("plain");
    let out = fx.call_fail(&["map"]);
    assert_eq!(out.code, Some(1), "{}", out.stderr);
    assert!(out.stdout.is_empty());
    assert!(out.stderr.starts_with("Git failed:"), "{}", out.stderr);
    let message = out.stderr.trim_end();
    assert!(
        message.chars().count() <= "Git failed: ".chars().count() + 400,
        "{} chars",
        message.chars().count()
    );
}

#[test]
fn long_git_stderr_is_cut_to_400_characters() {
    let fx = Fixture::minimal();
    let name = "x".repeat(3000);
    let out = fx.call_fail(&["map", "--head", &name]);
    assert_eq!(out.code, Some(1), "{}", out.stderr);
    let message = out.stderr.trim_end_matches('\n');
    assert!(message.starts_with("Git failed: "));
    assert!(
        message.chars().count() <= "Git failed: ".chars().count() + 400,
        "{} chars",
        message.chars().count()
    );
}

/// std resolves the program itself on Windows. A git.exe or git.bat planted in the repository
/// (the working directory) must never run; the real git on PATH must.
#[cfg(windows)]
#[test]
fn windows_does_not_run_git_from_the_repository() {
    let fx = Fixture::minimal();
    let marker = fx.repo.join("marker");
    std::fs::write(
        fx.repo.join("git.bat"),
        format!("@echo off\r\necho x > \"{}\"\r\n", marker.display()),
    )
    .expect("bat");
    // A real executable that is not git: if it ran, git output would be missing and map would fail.
    std::fs::copy(
        std::env::current_exe().expect("exe"),
        fx.repo.join("git.exe"),
    )
    .expect("exe");
    let out = fx.call_fail(&["map"]);
    assert_eq!(out.code, Some(0), "{}", out.stderr);
    assert!(out.stdout.contains("\"snapshot\""), "{}", out.stdout);
    assert!(!marker.exists(), "planted git ran");
}

#[test]
fn odd_file_names_are_listed_verbatim_from_a_commit() {
    // Index entries only: no file system has to accept these names.
    let fx = Fixture::init("repo");
    for dir in ODD_DIRS {
        fx.stage_raw(
            "100644",
            format!("{dir}/requirements.txt").as_bytes(),
            b"flask==1\n",
        );
    }
    fx.stage_raw("100644", "中文/main.py".as_bytes(), b"x = 1\n");
    fx.commit_index("odd names");
    let result = fx.call(&["map", "--head", "HEAD", "--limit", "200"]);
    let mut listed = strings(&result["project_context"]["manifests"]["items"]);
    listed.sort();
    let mut want: Vec<String> = ODD_DIRS
        .iter()
        .map(|d| format!("{d}/requirements.txt"))
        .collect();
    want.sort();
    assert_eq!(listed, want);
    // One Flask signal per directory proves each manifest was read by blob id, not by name.
    assert_eq!(result["project_context"]["signals"]["total"], 6);
    assert_eq!(result["project_context"]["coverage"]["scanned"], 6);
    assert_eq!(
        strings(&result["entry_candidates"]["items"]),
        ["中文/main.py"]
    );
    assert!(result["coverage"].get("non_utf8_paths").is_none());
}

#[test]
fn odd_names_missing_from_disk_are_counted_not_fatal_in_the_worktree() {
    let fx = Fixture::init("repo");
    for dir in ODD_DIRS {
        fx.stage_raw(
            "100644",
            format!("{dir}/requirements.txt").as_bytes(),
            b"flask==1\n",
        );
    }
    fx.commit_index("odd names");
    let result = fx.call(&["map"]);
    let coverage = &result["project_context"]["coverage"];
    assert_eq!(coverage["manifest_count"], 0);
    assert!(
        result["project_context"]["signals"]["items"]
            .as_array()
            .expect("array")
            .is_empty()
    );
}

#[cfg(unix)]
#[test]
fn odd_names_on_disk_are_read_in_the_worktree() {
    let fx = Fixture::init("repo");
    for dir in ODD_DIRS {
        fx.write(&format!("{dir}/requirements.txt"), "redis\n");
    }
    fx.commit("odd names");
    let result = fx.call(&["map", "--limit", "200"]);
    assert_eq!(result["project_context"]["signals"]["total"], 6);
    assert_eq!(names(&result), vec!["Redis"; 6]);
    let review = fx.call(&["review", "--worktree"]);
    assert_eq!(review["changed"]["total"], 0);
    for path in ["-dash", "line\nbreak"] {
        fx.append(&format!("{path}/requirements.txt"), "pg\n");
    }
    let review = fx.call(&["review", "--worktree", "--limit", "200"]);
    assert_eq!(
        strings(&review["security_review"]["dependency_changes"]["items"]).len(),
        2
    );
}

#[cfg(unix)]
#[test]
fn invalid_utf8_names_are_shown_with_replacement_characters_and_still_scanned() {
    let fx = Fixture::init("repo");
    fx.stage_raw("100644", b"ok.py", b"x = 1\n");
    fx.stage_raw("100644", b"\xff.py", b"y = 1\n");
    fx.stage_raw("100644", b"\xfe.py", b"z = 1\n");
    fx.stage_raw("100644", b"\xff/requirements.txt", b"flask==1\n");
    fx.stage_raw("100644", b"\xfe/requirements.txt", b"redis\n");
    fx.commit_index("non-utf8");
    let result = fx.call(&["map", "--head", "HEAD"]);
    let context = &result["project_context"];
    // Two raw paths that look identical after lossy conversion are both kept.
    assert_eq!(
        strings(&context["manifests"]["items"]),
        ["\u{fffd}/requirements.txt", "\u{fffd}/requirements.txt"].map(str::to_owned)
    );
    assert_eq!(names(&result), ["Flask", "Redis"]);
    assert_eq!(
        context["languages"][0],
        serde_json::json!({"name": "Python", "files": 3, "example": "ok.py"})
    );
    assert_eq!(result["coverage"]["non_utf8_paths"], 4);
    assert_eq!(result["coverage"]["regular_files"], 5);
}

#[cfg(unix)]
#[test]
fn a_non_utf8_python_file_alone_still_yields_the_language() {
    let fx = Fixture::init("repo");
    fx.stage_raw("100644", b"\xff.py", b"y = 1\n");
    fx.commit_index("non-utf8");
    let result = fx.call(&["map", "--head", "HEAD"]);
    assert_eq!(
        result["project_context"]["languages"][0],
        serde_json::json!({"name": "Python", "files": 1, "example": "\u{fffd}.py"})
    );
    assert_eq!(result["coverage"]["non_utf8_paths"], 1);
}

#[cfg(unix)]
#[test]
fn non_utf8_paths_are_counted_once_across_snapshot_and_changes() {
    let fx = Fixture::init("repo");
    fx.stage_raw("100644", b"\xff.py", b"y = 1\n");
    fx.stage_raw("100644", b"\xfe.py", b"z = 1\n");
    fx.stage_raw("100644", b"ok.py", b"x = 1\n");
    fx.commit_index("base");
    fx.git(&["switch", "-qc", "topic"]);
    fx.stage_raw("100644", b"\xff.py", b"y = 2\n");
    fx.unstage_raw(b"\xfe.py");
    fx.commit_index("change one, delete one");
    let result = fx.call(&["review", "--base", "main"]);
    assert_eq!(result["changed"]["total"], 2);
    assert_eq!(
        strings(&result["changed"]["items"]),
        ["\u{fffd}.py", "\u{fffd}.py"].map(str::to_owned)
    );
    // \xff.py is in the snapshot and in the change; \xfe.py only in the change.
    assert_eq!(result["coverage"]["non_utf8_paths"], 2);
    assert_eq!(result["security_review"]["status"], "review_required");
}

// APFS refuses non-UTF-8 names; Linux accepts them, which lets the working tree path be read by raw bytes.
#[cfg(target_os = "linux")]
#[test]
fn a_non_utf8_manifest_is_read_from_the_worktree_by_its_raw_bytes() {
    use std::os::unix::ffi::OsStrExt;
    let fx = Fixture::init("repo");
    let dir = fx.repo.join(std::ffi::OsStr::from_bytes(b"\xff"));
    std::fs::create_dir(&dir).expect("dir");
    std::fs::write(dir.join("requirements.txt"), "flask==1\n").expect("write");
    fx.git(&["add", "-A"]);
    fx.git(&["commit", "-qm", "non-utf8"]);
    let result = fx.call(&["map"]);
    assert_eq!(names(&result), ["Flask"]);
    assert_eq!(result["coverage"]["non_utf8_paths"], 1);
}

/// `aux.c` and friends are devices on Windows. The index may list them (git on Linux allows it),
/// and a working tree scan must refuse them instead of opening one. Not run on this machine's
/// platform; it runs in the windows job of the rust-test matrix.
#[cfg(windows)]
#[test]
fn windows_device_names_are_never_opened() {
    let fx = Fixture::init("repo");
    for name in ["aux.c", "con.py", "sub/prn.go", "aux/package.json", "ok.py"] {
        fx.stage_raw("100644", name.as_bytes(), b"x\n");
    }
    // Only ok.py exists on disk; the others are index entries, as git on Linux can create them.
    fx.write("ok.py", "x\n");
    fx.commit_index("devices");
    let result = fx.call(&["map"]);
    let coverage = &result["project_context"]["coverage"];
    assert_eq!(coverage["missing_or_link"], 4);
    assert_eq!(
        result["project_context"]["languages"][0]["example"],
        "ok.py"
    );
}
