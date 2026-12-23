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

// Hostile Python sources. The syntax tree of a file is untrusted input: nesting, size and
// parse time are bounded, and a file that breaks a bound counts as a parse error instead of
// stopping the run.

/// Commits `source` as the file `name`, searches for a term nothing contains, and returns the
/// output of the successful run together with how long it took.
fn trace_hostile(name: &str, source: &[u8]) -> (serde_json::Value, std::time::Duration) {
    trace_hostile_term(name, source, "nothing_matches_this")
}

/// Like `trace_hostile`, searching for `term`.
fn trace_hostile_term(
    name: &str,
    source: &[u8],
    term: &str,
) -> (serde_json::Value, std::time::Duration) {
    let fx = Fixture::init("hostile");
    std::fs::write(fx.repo.join(name), source).expect("write");
    fx.commit("Hostile source");
    let started = std::time::Instant::now();
    let out = fx.run(&["trace", term, "--head", "HEAD"]);
    let elapsed = started.elapsed();
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert_eq!(out.status.code(), Some(0), "{stderr}");
    assert!(!stderr.contains("panicked"), "{stderr}");
    let value = serde_json::from_slice(&out.stdout).expect("json");
    (value, elapsed)
}

fn assert_one_parse_error(source: &[u8]) {
    assert_one_parse_error_in("hostile.py", "python", source);
}

fn assert_one_parse_error_in(name: &str, language: &str, source: &[u8]) {
    let (value, elapsed) = trace_hostile(name, source);
    let coverage = &value["coverage"];
    assert_eq!(coverage["scanned"], 1, "the file must be read: {coverage}");
    assert_eq!(coverage["parse_errors"][language], 1, "{coverage}");
    // One file may use at most its 2 second parse limit; anything near a minute is a hang.
    assert!(elapsed < std::time::Duration::from_secs(30), "{elapsed:?}");
    for hop in ["call_candidates_hop_1", "call_candidates_hop_2"] {
        assert_eq!(value[hop], serde_json::json!({"total": 0, "items": []}));
    }
}

#[test]
fn ten_thousand_nested_parentheses_are_a_parse_error() {
    let balanced = format!("x = {}1{}\n", "(".repeat(10_000), ")".repeat(10_000));
    assert_one_parse_error(balanced.as_bytes());
    assert_one_parse_error("(".repeat(10_000).as_bytes());
}

#[test]
fn two_thousand_nested_conditional_expressions_are_a_parse_error() {
    let source = format!(
        "x = {}1{}\n",
        "1 if a else (".repeat(2_000),
        ")".repeat(2_000)
    );
    assert_one_parse_error(source.as_bytes());
}

#[test]
fn a_thousand_nested_if_statements_are_a_parse_error() {
    // Each level adds a tab, so 1,000 levels are the most that fit in the 512 KiB file limit.
    let source: String = (0..1_000)
        .map(|n| format!("{}if x:\n", "\t".repeat(n)))
        .collect();
    let source = format!("{source}{}pass\n", "\t".repeat(1_000));
    assert!(source.len() < 512 * 1024, "{} bytes", source.len());
    assert_one_parse_error(source.as_bytes());
}

#[test]
fn a_file_of_512_kib_of_open_parentheses_is_a_parse_error() {
    assert_one_parse_error("(".repeat(512 * 1024).as_bytes());
}

#[test]
fn random_bytes_in_a_python_file_are_a_parse_error() {
    // A fixed pseudo-random sequence without NUL, which would make the file binary instead.
    let mut state: u32 = 0x1234_5678;
    let bytes: Vec<u8> = (0..100_000)
        .map(|_| {
            state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            let byte = state.to_be_bytes()[0];
            if byte == 0 { 1 } else { byte }
        })
        .collect();
    assert_one_parse_error(&bytes);
}

#[test]
fn a_hostile_file_does_not_hide_the_calls_of_its_neighbours() {
    let fx = Fixture::init("hostile");
    std::fs::write(fx.repo.join("a_bad.py"), "(".repeat(10_000)).expect("write");
    fx.write("z_good.py", "def run():\n    target()\n");
    fx.commit("One bad file, one good");
    let value = fx.call(&["trace", "target", "--head", "HEAD"]);
    assert_eq!(value["coverage"]["parse_errors"]["python"], 1);
    assert_eq!(
        value["call_candidates_hop_1"],
        serde_json::json!({"total": 1, "items": [["z_good.run", "target", "z_good.py", 2]]})
    );
}

#[test]
fn a_bad_file_on_either_side_of_a_review_is_counted_on_that_side_only() {
    let fx = Fixture::init("hostile");
    fx.write("service.py", "def f():\n    pass\n");
    fx.commit("Base");
    fx.git(&["switch", "-qc", "topic"]);
    fx.write("service.py", &"(".repeat(5_000));
    fx.commit("Break it");
    let value = fx.call(&["review", "--base", "main"]);
    assert!(value["before_scan"].get("parse_errors").is_none());
    assert_eq!(value["after_scan"]["parse_errors"]["python"], 1);
    assert_eq!(value["coverage"]["parse_errors"]["python"], 1);
}

fn assert_one_go_parse_error(source: &str) {
    assert!(source.len() < 512 * 1024, "{} bytes", source.len());
    assert_one_parse_error_in("hostile.go", "go", source.as_bytes());
}

#[test]
fn deeply_nested_go_function_literals_are_a_parse_error() {
    let source = format!(
        "package a\nfunc F() {{\n{}x(){}\n}}\n",
        "func() {".repeat(5_000),
        "}()".repeat(5_000)
    );
    assert_one_go_parse_error(&source);
}

#[test]
fn deeply_nested_go_parentheses_are_a_parse_error() {
    let source = format!(
        "package a\nvar x = {}1{}\n",
        "(".repeat(20_000),
        ")".repeat(20_000)
    );
    assert_one_go_parse_error(&source);
}

#[test]
fn a_file_of_512_kib_of_open_parentheses_is_a_go_parse_error() {
    assert_one_go_parse_error(&format!("package a\nvar x = {}", "(".repeat(500 * 1024)));
}

#[test]
fn a_bad_go_file_does_not_hide_the_calls_of_its_neighbours() {
    let fx = Fixture::init("hostile");
    std::fs::write(fx.repo.join("a_bad.go"), "(".repeat(10_000)).expect("write");
    fx.write("z_good.go", "package z\n\nfunc run() {\n\ttarget()\n}\n");
    fx.commit("One bad file, one good");
    let value = fx.call(&["trace", "target", "--head", "HEAD"]);
    assert_eq!(value["coverage"]["parse_errors"]["go"], 1);
    assert_eq!(
        value["call_candidates_hop_1"],
        serde_json::json!({"total": 1, "items": [["run", "target", "z_good.go", 4]]})
    );
}

// Hostile JavaScript and TypeScript sources: the same bounds as for Python.

fn nested_arrays(levels: usize) -> String {
    format!("x = {}1{};\n", "[".repeat(levels), "]".repeat(levels))
}

#[test]
fn a_hundred_thousand_nested_arrays_in_js_are_a_parse_error() {
    // Two bytes a level: 200,000 bytes, within the 512 KiB file limit.
    let source = nested_arrays(100_000);
    assert!(source.len() < 512 * 1024, "{} bytes", source.len());
    assert_one_parse_error_in("hostile.js", "javascript", source.as_bytes());
}

#[test]
fn a_hundred_thousand_nested_arrays_in_ts_are_a_parse_error() {
    assert_one_parse_error_in(
        "hostile.ts",
        "typescript",
        nested_arrays(100_000).as_bytes(),
    );
}

#[test]
fn a_file_of_512_kib_of_open_brackets_in_js_is_a_parse_error() {
    let source = "[".repeat(512 * 1024);
    assert_one_parse_error_in("hostile.js", "javascript", source.as_bytes());
}

#[test]
fn a_512_kib_minified_line_finishes_without_a_timeout() {
    // `.min.js` files are skipped, so the name is plain. One line of about 500,000 bytes.
    let mut source = String::new();
    let mut n = 0;
    while source.len() < 500_000 {
        source.push_str(&format!("function f{n}(a){{return g{n}(a)+1}}"));
        n += 1;
    }
    source.push_str("function run(){target()}\n");
    assert!(source.len() < 512 * 1024, "{} bytes", source.len());
    assert_eq!(source.lines().count(), 1);
    let (value, elapsed) = trace_hostile_term("bundle.js", source.as_bytes(), "target");
    let coverage = &value["coverage"];
    assert_eq!(coverage["scanned"], 1, "{coverage}");
    // Either the file parses and its call is found, or it counts as one parse error.
    match coverage.get("parse_errors") {
        None => assert_eq!(
            value["call_candidates_hop_1"]["items"],
            serde_json::json!([["bundle.run", "target", "bundle.js", 1]]),
        ),
        Some(errors) => assert_eq!(errors, &serde_json::json!({"javascript": 1})),
    }
    assert!(elapsed < std::time::Duration::from_secs(30), "{elapsed:?}");
}

#[test]
fn a_hostile_js_file_does_not_hide_the_calls_of_its_neighbours() {
    let fx = Fixture::init("hostile");
    std::fs::write(fx.repo.join("a_bad.js"), "[".repeat(10_000)).expect("write");
    fx.write("z_good.js", "function run() {\n  target();\n}\n");
    fx.commit("One bad file, one good");
    let value = fx.call(&["trace", "target", "--head", "HEAD"]);
    assert_eq!(value["coverage"]["parse_errors"]["javascript"], 1);
    assert_eq!(
        value["call_candidates_hop_1"],
        serde_json::json!({"total": 1, "items": [["z_good.run", "target", "z_good.js", 2]]})
    );
}

// Hostile Rust sources: the same bounds as for the other languages.

fn assert_one_rust_parse_error(source: &str) {
    assert!(source.len() < 512 * 1024, "{} bytes", source.len());
    assert_one_parse_error_in("hostile.rs", "rust", source.as_bytes());
}

#[test]
fn deeply_nested_rust_closures_are_a_parse_error() {
    let source = format!(
        "fn f() {{\n{}x(){}\n}}\n",
        "(|| {".repeat(5_000),
        "})();".repeat(5_000)
    );
    assert_one_rust_parse_error(&source);
}

#[test]
fn deeply_nested_rust_parentheses_are_a_parse_error() {
    let source = format!(
        "const X: u8 = {}1{};\n",
        "(".repeat(20_000),
        ")".repeat(20_000)
    );
    assert_one_rust_parse_error(&source);
}

#[test]
fn a_file_of_512_kib_of_open_braces_is_a_rust_parse_error() {
    assert_one_rust_parse_error(&format!("fn f() {}", "{".repeat(500 * 1024)));
}

#[test]
fn a_bad_rust_file_does_not_hide_the_calls_of_its_neighbours() {
    let fx = Fixture::init("hostile");
    std::fs::write(fx.repo.join("a_bad.rs"), "(".repeat(10_000)).expect("write");
    fx.write("z_good.rs", "fn run() {\n    target();\n}\n");
    fx.commit("One bad file, one good");
    let value = fx.call(&["trace", "target", "--head", "HEAD"]);
    assert_eq!(value["coverage"]["parse_errors"]["rust"], 1);
    assert_eq!(
        value["call_candidates_hop_1"],
        serde_json::json!({"total": 1, "items": [["z_good.run", "target", "z_good.rs", 2]]})
    );
}
