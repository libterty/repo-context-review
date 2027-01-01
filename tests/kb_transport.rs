//! `scripts/repo-context-review-kb`: the transport script. It runs the real binary for the plan
//! and for `kb-check`, and a fake `curl` on PATH that logs its arguments, environment and
//! standard input and answers with a fixture. macOS and Linux only, like the script; it needs
//! bash and jq. Every endpoint, token and answer here is synthetic.
#![cfg(unix)]
// The tests lay out files, write fake programs and spawn the script and the built binary.
#![allow(clippy::disallowed_methods)]
// Table-style tests list many cases in one function.
#![allow(clippy::too_many_lines)]

mod common;
#[path = "common/kb.rs"]
mod kb;

use std::os::unix::fs::{PermissionsExt, symlink};
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};

use common::{BIN, Fixture};
use serde_json::{Value, json};

const SCRIPT: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/scripts/repo-context-review-kb"
);
const ENDPOINT: &str = "https://kb.example.invalid";
/// The script's fixed PATH line. A test-only copy of the script gets another one, so it runs a
/// fake `curl`; the installed script never takes the caller's PATH.
const FIXED_PATH: &str = "PATH=/usr/bin:/bin:/usr/sbin:/sbin:/opt/homebrew/bin:/usr/local/bin";
/// The script's lookup of the user's home in the password database. A test cannot choose that
/// home, so a test-only copy names the sandbox home here instead; the installed script never
/// takes HOME or XDG_CONFIG_HOME from the caller.
const HOME_LINE: &str = "eval \"home=~$user\"";
/// The user name lookup, which a test-only copy replaces to reach the failure paths.
const ID_CALL: &str = "$(id -un 2>/dev/null)";

/// Logs every call: one argument per line, then `--end--`; its environment and its standard
/// input go to files numbered by call. It copies the request body it was given, writes
/// `FAKE_BODY` (or nothing) to the `-o` file, prints `FAKE_STATUS` for `-w` and exits with
/// `FAKE_EXIT`. The script runs curl with an empty environment, so the log and call paths are
/// written into the fake (`__LOG__`, `__DIR__`) and the answer comes from `__DIR__/answer`.
const FAKE_CURL: &str = r#"#!/bin/bash
CURL_LOG='__LOG__' CURL_DIR='__DIR__'
. "$CURL_DIR/answer"
n=$(( $(grep -c -- '^--end--$' "$CURL_LOG" 2>/dev/null || true) + 1 ))
printf '%s\n' "$@" >> "$CURL_LOG"
echo --end-- >> "$CURL_LOG"
env > "$CURL_DIR/env.$n"
cat > "$CURL_DIR/stdin.$n"
out="" prev=""
for arg in "$@"; do
  case "$prev" in
    -o) out=$arg ;;
    --data-binary) cp "${arg#@}" "$CURL_DIR/request.$n" ;;
  esac
  prev=$arg
done
if [ -n "$out" ] && [ -n "${FAKE_BODY:-}" ]; then cp "$FAKE_BODY" "$out"; fi
printf '%s' "${FAKE_STATUS:-000}"
exit "${FAKE_EXIT:-0}"
"#;

/// Prints `$FAKE_PLAN` for `--kb-request` and runs the real binary for everything else, so the
/// script's own checks can be reached with a plan the real binary would not print. With
/// `FAKE_CHECK_FAIL`, `kb-check` fails the way a usage error would.
const FAKE_BIN: &str = r#"#!/usr/bin/env bash
for arg in "$@"; do
  if [ "$arg" = --kb-request ]; then cat "$FAKE_PLAN"; exit 0; fi
done
if [ "$1" = kb-check ] && [ -n "${FAKE_CHECK_FAIL:-}" ]; then echo "usage" >&2; exit 2; fi
exec "$REAL_BIN" "$@"
"#;

fn chmod(path: &Path, mode: u32) {
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(mode)).expect("chmod");
}

/// Lays out an install in `dir`: `binary` as `repo-context-review` (a symlink), when given, and
/// the script beside it. With `path`, the copy's fixed PATH line becomes `path`, and with
/// `home`, its password-database lookup becomes that directory; each must replace exactly one
/// line. With neither, the copy is the script as installed. Returns the copy.
fn install_into(
    dir: &Path,
    binary: Option<&Path>,
    path: Option<&str>,
    home: Option<&Path>,
) -> PathBuf {
    std::fs::create_dir_all(dir).expect("install dir");
    if let Some(binary) = binary {
        symlink(binary, dir.join("repo-context-review")).expect("binary link");
    }
    let mut text = std::fs::read_to_string(SCRIPT).expect("script");
    assert_eq!(text.matches(FIXED_PATH).count(), 1, "the fixed PATH line");
    if let Some(path) = path {
        text = text.replacen(FIXED_PATH, path, 1);
        assert_eq!(text.matches(path).count(), 1);
    }
    assert_eq!(text.matches(HOME_LINE).count(), 1, "the home lookup line");
    if let Some(home) = home {
        text = text.replacen(HOME_LINE, &format!("home='{}'", home.display()), 1);
    }
    let script = dir.join("repo-context-review-kb");
    std::fs::write(&script, text).expect("script copy");
    chmod(&script, 0o755);
    script
}

/// The fake `curl` for a sandbox whose log is `log` and whose call files go to `calls`.
fn fake_curl(log: &Path, calls: &Path) -> String {
    FAKE_CURL
        .replace("__LOG__", &log.display().to_string())
        .replace("__DIR__", &calls.display().to_string())
}

/// The fixed PATH with `dir` in front, for a test-only copy of the script.
fn path_with(dir: &Path) -> String {
    format!("PATH={}:{}", dir.display(), &FIXED_PATH["PATH=".len()..])
}

fn has(program: &str) -> bool {
    Command::new("sh")
        .args(["-c", &format!("command -v {program}")])
        .output()
        .is_ok_and(|out| out.status.success())
}

fn usable() -> bool {
    let ok = has("bash") && has("jq");
    if !ok {
        eprintln!("skipped: the script needs bash and jq");
    }
    ok
}

/// A repository whose `origin` is a bare repository next to it, with `main` pushed and the
/// remote's default branch recorded, plus a sandbox with a fake `curl`, a config directory and
/// a temporary directory of its own.
struct Sandbox {
    fx: Fixture,
    remote: String,
    main: String,
    fake: PathBuf,
    /// The test-only copy of the script, beside the real binary.
    script: PathBuf,
    xdg: PathBuf,
    tmp: PathBuf,
    log: PathBuf,
    calls: PathBuf,
}

fn sandbox() -> Sandbox {
    let fx = Fixture::init("work");
    let remote = fx.root().join("origin.git").display().to_string();
    fx.git(&["init", "-q", "--bare", &remote]);
    fx.write(
        "service.py",
        "def old_func(x):\n    return x + 1\n\n\ndef stable(x):\n    return x\n",
    );
    fx.commit("Add the service");
    fx.git(&["remote", "add", "origin", &remote]);
    fx.git(&["push", "-q", "origin", "main"]);
    fx.git(&["remote", "set-head", "origin", "main"]);
    let main = fx.rev("main");
    fx.git(&["switch", "-qc", "topic"]);
    fx.write(
        "service.py",
        "def old_func(x):\n    return x + 2\n\n\ndef stable(x):\n    return x\n",
    );
    fx.commit("Change the service");
    let xdg = fx.root().join("xdg");
    let tmp = fx.root().join("tmp");
    let calls = fx.root().join("calls");
    for dir in [&xdg, &tmp, &calls] {
        std::fs::create_dir_all(dir).expect("dir");
    }
    let log = fx.root().join("curl.log");
    let fake = fx.root().join("fake-bin");
    std::fs::create_dir_all(&fake).expect("fake-bin");
    std::fs::write(fake.join("curl"), fake_curl(&log, &calls)).expect("fake curl");
    chmod(&fake.join("curl"), 0o755);
    let script = install_into(
        &fx.root().join("install"),
        Some(Path::new(BIN)),
        Some(&path_with(&fake)),
        Some(fx.home()),
    );
    Sandbox {
        fx,
        remote,
        main,
        fake,
        script,
        xdg,
        tmp,
        log,
        calls,
    }
}

impl Sandbox {
    /// Writes a private token file and a trusted config under the sandbox home's `.config`,
    /// where the script makes the binary look. The caller's `XDG_CONFIG_HOME` stays an empty
    /// folder: if the script let it through, no config would be found there.
    fn configure(&self, endpoint: &str) -> PathBuf {
        let token = kb::write_token(&self.fx);
        let mut config = kb::valid_config(&token, &self.remote, &self.fx.repo);
        config["endpoint"] = json!(endpoint);
        kb::write_config_text(&self.fx, &config.to_string());
        token
    }

    /// Nothing landed in the caller's TMPDIR, and every folder the fake curl wrote an answer to
    /// was the script's own under /tmp and is gone.
    fn assert_temp_gone(&self) {
        assert!(kb::tree(&self.tmp).is_empty(), "{:?}", kb::tree(&self.tmp));
        for call in self.calls() {
            let out = Path::new(flag(&call, "-o").expect("-o"));
            let dir = out.parent().expect("dir");
            assert!(
                dir.to_string_lossy()
                    .starts_with("/tmp/repo-context-review-kb."),
                "{}",
                dir.display()
            );
            assert!(!dir.exists(), "{} was left", dir.display());
        }
    }

    fn command(&self, args: &[&str], answer: &Answer) -> Command {
        self.command_for(&self.script, args, answer)
    }

    /// Runs `script` by its path, through its shebang, with the caller's own PATH: only the
    /// copy's PATH line decides what runs. The fake curl's answer goes to a file it reads.
    fn command_for(&self, script: &Path, args: &[&str], answer: &Answer) -> Command {
        let body = answer
            .body
            .as_ref()
            .map(|b| b.display().to_string())
            .unwrap_or_default();
        std::fs::write(
            self.calls.join("answer"),
            format!(
                "FAKE_STATUS='{}' FAKE_EXIT='{}' FAKE_BODY='{body}'\n",
                answer.status, answer.exit
            ),
        )
        .expect("answer");
        let mut cmd = Command::new(script);
        cmd.args(args).current_dir(&self.fx.repo);
        self.fx.configure(&mut cmd);
        cmd.env("XDG_CONFIG_HOME", &self.xdg)
            .env("TMPDIR", &self.tmp)
            .stdin(Stdio::null());
        cmd
    }

    fn run(&self, args: &[&str], answer: &Answer) -> Output {
        self.command(args, answer).output().expect("run script")
    }

    /// A command for a test-only copy of the script whose neighbour binary prints `plan` for
    /// `--kb-request` and runs the real binary for everything else.
    fn command_with_plan(&self, args: &[&str], answer: &Answer, plan: &Value) -> Command {
        let wrapper = self.fx.root().join("wrapper-bin");
        let script = wrapper.join("repo-context-review-kb");
        if !script.exists() {
            std::fs::create_dir_all(&wrapper).expect("wrapper dir");
            let fake_bin = wrapper.join("repo-context-review");
            std::fs::write(&fake_bin, FAKE_BIN).expect("fake bin");
            chmod(&fake_bin, 0o755);
            install_into(
                &wrapper,
                None,
                Some(&path_with(&self.fake)),
                Some(self.fx.home()),
            );
        }
        let plan_file = self.fx.root().join("plan.json");
        std::fs::write(&plan_file, plan.to_string()).expect("plan");
        let mut cmd = self.command_for(&script, args, answer);
        cmd.env("REAL_BIN", BIN).env("FAKE_PLAN", &plan_file);
        cmd
    }

    /// Runs the script with a plan the real binary would not print.
    fn run_with_plan(&self, args: &[&str], answer: &Answer, plan: &Value) -> Output {
        self.command_with_plan(args, answer, plan)
            .output()
            .expect("run script")
    }

    /// Each call of the fake `curl`: its arguments.
    fn calls(&self) -> Vec<Vec<String>> {
        let Ok(text) = std::fs::read_to_string(&self.log) else {
            return Vec::new();
        };
        let mut calls = Vec::new();
        let mut current = Vec::new();
        for line in text.lines() {
            if line == "--end--" {
                calls.push(std::mem::take(&mut current));
            } else {
                current.push(line.to_owned());
            }
        }
        calls
    }

    fn call_file(&self, name: &str, n: usize) -> String {
        std::fs::read_to_string(self.calls.join(format!("{name}.{n}"))).expect("call file")
    }

    /// Writes a fixture answer and returns its path.
    fn body(&self, name: &str, data: &[u8]) -> PathBuf {
        let path = self.fx.root().join(name);
        std::fs::write(&path, data).expect("body");
        path
    }

    /// The plan the real binary prints for `args`.
    fn plan(&self, args: &[&str]) -> Value {
        kb::stdout_json(&kb::run_kb(&self.fx, args, None))
    }

    /// What `kb-check` prints for one request of `plan` and this answer.
    fn expected_check(&self, request: &Value, check_args: &[&str], body: Option<&Path>) -> Value {
        let file = self.fx.root().join("expected-request.json");
        std::fs::write(&file, request["body"].to_string()).expect("request");
        let audience = request["use"].as_str().expect("use");
        let mut cmd = Command::new(BIN);
        cmd.arg("kb-check").args(check_args).args([
            "--request",
            file.to_str().expect("path"),
            "--use",
            audience,
        ]);
        if let Some(body) = body {
            cmd.arg(body);
        } else {
            cmd.stdin(Stdio::null());
        }
        self.fx.configure(&mut cmd);
        kb::stdout_json(&cmd.output().expect("kb-check"))
    }
}

struct Answer {
    status: &'static str,
    exit: i32,
    body: Option<PathBuf>,
}

impl Answer {
    fn none() -> Answer {
        Answer {
            status: "000",
            exit: 0,
            body: None,
        }
    }
}

fn parsed(out: &Output) -> Value {
    assert_eq!(
        out.status.code(),
        Some(0),
        "stdout: {}\nstderr: {}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    serde_json::from_slice(&out.stdout).expect("stdout is JSON")
}

fn codes(gaps: &Value) -> Vec<String> {
    gaps.as_array()
        .expect("gaps")
        .iter()
        .map(|gap| gap["code"].as_str().expect("code").to_owned())
        .collect()
}

fn result_codes(output: &Value) -> Vec<Vec<String>> {
    output["results"]
        .as_array()
        .expect("results")
        .iter()
        .map(|result| codes(&result["result"]["gaps"]))
        .collect()
}

/// The value after `flag` in one call's arguments.
fn flag<'a>(call: &'a [String], name: &str) -> Option<&'a str> {
    call.iter()
        .position(|arg| arg == name)
        .and_then(|i| call.get(i + 1))
        .map(String::as_str)
}

/// A 200 answer for `revision` with one item that passes every check.
fn answer_body(revision: &str) -> Value {
    json!({
        "schema": "query-response/v1",
        "snapshot": {"generation": 8},
        "revision": revision,
        "complete": true,
        "gaps": [],
        "items": [{
            "evidence": {
                "schema": "evidence/v1",
                "evidence_id": format!("ev-{}", "5".repeat(64)),
                "scope": {
                    "tenant": "tenant-a",
                    "org": "example-org",
                    "provider_instance": "scm.example.invalid",
                    "repository": "repo-17"
                },
                "binding": "repo-main",
                "source": {"provider": "scm", "instance": "scm.example.invalid"},
                "object": {"type": "file", "native_id": "service.py", "revision": revision},
                "locator": "https://scm.example.invalid/example-org/repo-17/blob/main/service.py",
                "content_digest": format!("sha256:{}", "6".repeat(64)),
                "retrieved_at": "2026-01-04T08:00:00Z",
                "event_time": "2026-01-03T08:00:00Z",
                "recorded_at": "2026-01-04T09:00:00Z",
                "valid_from": "2026-01-03T08:00:00Z",
                "sensitivity": "public",
                "acl_version": "acl-7",
                "acl_checked_at": "2026-01-04T08:30:00Z",
                "policy_epoch": 5,
                "retention": {"policy": "default"}
            },
            "reason": "requested_object",
            "excerpt": "def old_func(x):"
        }]
    })
}

fn enabled_plan(token: &Path, endpoint: &str) -> Value {
    json!({
        "enabled": true,
        "endpoint": endpoint,
        "token_file": token,
        "deadline_ms": 650,
        "requests": [{"use": "internal", "body": {
            "schema": "query-request/v1",
            "revision": "a".repeat(40),
            "purpose": "trace",
            "audience": "self",
            "deadline_ms": 650
        }}],
        "gaps": []
    })
}

// ---- tests ----

#[test]
fn without_a_config_it_prints_the_binary_output_and_never_calls_curl() {
    if !usable() {
        return;
    }
    let s = sandbox();
    let home_before = kb::tree(s.fx.home());
    let tmp_before = kb::tree(&s.tmp);
    for args in [
        &["map"][..],
        &["trace", "old_func"],
        &["review", "--base", "main"],
    ] {
        let out = s.run(args, &Answer::none());
        assert_eq!(parsed(&out), json!({"enabled": false}), "{args:?}");
        assert!(
            out.stderr.is_empty(),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
    }
    assert!(!s.log.exists(), "curl must not run");
    assert_eq!(kb::tree(s.fx.home()), home_before);
    assert_eq!(kb::tree(&s.tmp), tmp_before);
}

#[test]
fn a_rejected_config_passes_through_with_its_reason_and_no_call() {
    if !usable() {
        return;
    }
    let s = sandbox();
    let token = s.configure(ENDPOINT);
    chmod(&token, 0o644);
    let out = s.run(&["map"], &Answer::none());
    let value = parsed(&out);
    assert_eq!(value["enabled"], false);
    assert_eq!(value["reason"], "config_rejected");
    assert!(!s.log.exists());
    s.assert_temp_gone();
}

#[test]
fn each_planned_request_is_posted_once_and_every_answer_goes_through_kb_check() {
    if !usable() {
        return;
    }
    let s = sandbox();
    s.configure(ENDPOINT);
    let args = ["review", "--base", "main"];
    let plan = s.plan(&[&args[..], &["--kb-request"]].concat());
    let requests = plan["requests"].as_array().expect("requests").clone();
    assert_eq!(requests.len(), 2, "{plan}");
    let body = s.body("answer.json", answer_body(&s.main).to_string().as_bytes());
    let answer = Answer {
        status: "200",
        exit: 0,
        body: Some(body.clone()),
    };
    let output = parsed(&s.run(&args, &answer));
    let expected: Vec<Value> = requests
        .iter()
        .map(|request| {
            json!({
                "use": request["use"],
                "result": s.expected_check(request, &["--status", "200"], Some(&body)),
            })
        })
        .collect();
    assert_eq!(
        output,
        json!({"enabled": true, "gaps": plan["gaps"], "results": expected})
    );
    assert_eq!(output["results"][0]["result"]["status"], "ok", "{output}");
    assert_eq!(output["results"][1]["result"]["items"][0]["use"], "outward");

    let calls = s.calls();
    assert_eq!(calls.len(), 2);
    for (n, call) in calls.iter().enumerate() {
        let n = n + 1;
        assert_eq!(call[0], "-q", "-q must come first: {call:?}");
        assert_eq!(
            flag(call, "--url"),
            Some("https://kb.example.invalid/v1/query")
        );
        assert_eq!(flag(call, "--request"), Some("POST"));
        assert_eq!(flag(call, "--proto"), Some("=https"));
        assert_eq!(flag(call, "--max-redirs"), Some("0"));
        assert_eq!(flag(call, "--max-time"), Some("1.650"));
        assert_eq!(flag(call, "--max-filesize"), Some("4194304"));
        assert_eq!(flag(call, "--noproxy"), Some("*"));
        assert_eq!(flag(call, "--config"), Some("-"));
        assert!(
            !call
                .iter()
                .any(|arg| arg == "--fail" || arg == "-f" || arg == "-L")
        );
        let sent: Value = serde_json::from_str(&s.call_file("request", n)).expect("request body");
        assert_eq!(sent, requests[n - 1]["body"]);
        // The token reaches curl only on its standard input.
        assert!(
            !call.iter().any(|arg| arg.contains(kb::TOKEN_MARKER)),
            "{call:?}"
        );
        assert!(!s.call_file("env", n).contains(kb::TOKEN_MARKER));
        assert_eq!(
            s.call_file("stdin", n),
            format!("header = \"Authorization: Bearer {}\"\n", kb::TOKEN_MARKER)
        );
    }
    let text = String::from_utf8_lossy(&std::fs::read(&s.log).expect("log")).into_owned();
    assert!(!text.contains(kb::TOKEN_MARKER));
    s.assert_temp_gone();
}

#[test]
fn the_token_never_appears_in_the_output_or_on_stderr() {
    if !usable() {
        return;
    }
    let s = sandbox();
    s.configure(ENDPOINT);
    let out = s.run(
        &["map"],
        &Answer {
            status: "503",
            exit: 0,
            body: None,
        },
    );
    let all = [out.stdout.clone(), out.stderr.clone()].concat();
    assert!(!String::from_utf8_lossy(&all).contains(kb::TOKEN_MARKER));
    assert_eq!(result_codes(&parsed(&out)), [["kb_unavailable"]]);
}

#[test]
fn a_transport_error_is_kb_unavailable_and_exits_0() {
    if !usable() {
        return;
    }
    for code in [7, 28, 35, 63] {
        let s = sandbox();
        s.configure(ENDPOINT);
        let out = s.run(
            &["map"],
            &Answer {
                status: "000",
                exit: code,
                body: None,
            },
        );
        let output = parsed(&out);
        assert_eq!(
            result_codes(&output),
            [["kb_unavailable"]],
            "{code}: {output}"
        );
        assert_eq!(output["results"][0]["result"]["status"], "failed");
        s.assert_temp_gone();
    }
}

#[test]
fn http_statuses_pass_through_as_kb_check_gaps() {
    if !usable() {
        return;
    }
    let s = sandbox();
    s.configure(ENDPOINT);
    let plan = s.plan(&["map", "--kb-request"]);
    let good = answer_body(&s.main).to_string();
    let error = r#"{"schema":"error/v1","error":{"code":"x","message":"x"}}"#;
    for (status, body, expected) in [
        ("401", error, "kb_access_denied"),
        ("403", error, "kb_access_denied"),
        ("404", error, "kb_access_denied"),
        ("429", error, "kb_quota_exhausted"),
        ("503", error, "kb_unavailable"),
        ("302", "", "kb_bad_response"),
        ("200", "not json", "kb_bad_response"),
    ] {
        let _ = std::fs::remove_file(&s.log);
        let file = s.body("answer.json", body.as_bytes());
        let answer = Answer {
            status,
            exit: 0,
            body: Some(file.clone()),
        };
        let output = parsed(&s.run(&["map"], &answer));
        assert_eq!(result_codes(&output), [[expected]], "{status}: {output}");
        let check = s.expected_check(&plan["requests"][0], &["--status", status], Some(&file));
        assert_eq!(output["results"][0]["result"], check, "{status}");
    }
    let file = s.body("answer.json", good.as_bytes());
    let output = parsed(&s.run(
        &["map"],
        &Answer {
            status: "200",
            exit: 0,
            body: Some(file),
        },
    ));
    assert_eq!(output["results"][0]["result"]["status"], "ok", "{output}");
    assert_eq!(output["results"][0]["use"], "internal");
}

#[test]
fn an_oversized_answer_is_a_bad_response() {
    if !usable() {
        return;
    }
    let s = sandbox();
    s.configure(ENDPOINT);
    let big = s.body("big.json", &vec![b' '; 5 * 1024 * 1024]);
    let output = parsed(&s.run(
        &["map"],
        &Answer {
            status: "200",
            exit: 0,
            body: Some(big.clone()),
        },
    ));
    assert_eq!(result_codes(&output), [["kb_bad_response"]]);
    // curl stopped at --max-filesize after the status arrived: the answer is not used.
    let output = parsed(&s.run(
        &["map"],
        &Answer {
            status: "200",
            exit: 63,
            body: Some(big),
        },
    ));
    assert_eq!(result_codes(&output), [["kb_bad_response"]]);
    s.assert_temp_gone();
}

#[test]
fn the_plans_own_gaps_pass_through_without_a_call() {
    if !usable() {
        return;
    }
    let s = sandbox();
    s.configure(ENDPOINT);
    // A branch that was never pushed: the revision is not in the default branch.
    s.fx.git(&["remote", "set-head", "origin", "-d"]);
    let output = parsed(&s.run(&["map"], &Answer::none()));
    assert_eq!(codes(&output["gaps"]), ["kb_not_synced"]);
    assert_eq!(output["results"], json!([]));
    assert_eq!(output["enabled"], true);
    assert!(!s.log.exists());
    s.assert_temp_gone();
}

#[test]
fn a_bad_token_file_sends_nothing_and_is_a_gap() {
    if !usable() {
        return;
    }
    let s = sandbox();
    let token = kb::write_token(&s.fx);
    let dir = token.parent().expect("dir").to_path_buf();
    let link = dir.join("link");
    symlink(&token, &link).expect("symlink");
    let open = dir.join("open");
    std::fs::write(&open, kb::TOKEN_MARKER).expect("open token");
    chmod(&open, 0o644);
    let readable = dir.join("readable");
    std::fs::write(&readable, kb::TOKEN_MARKER).expect("token");
    chmod(&readable, 0o640);
    let spaced = dir.join("spaced");
    std::fs::write(&spaced, "two words\n").expect("token");
    chmod(&spaced, 0o600);
    let quoted = dir.join("quoted");
    std::fs::write(&quoted, "tok\"en\n").expect("token");
    chmod(&quoted, 0o600);
    let empty = dir.join("empty");
    std::fs::write(&empty, "").expect("token");
    chmod(&empty, 0o600);
    let lines = dir.join("lines");
    std::fs::write(&lines, "first\nsecond\n").expect("token");
    chmod(&lines, 0o600);
    let missing = dir.join("missing");
    for bad in [
        &link, &open, &readable, &spaced, &quoted, &empty, &lines, &missing, &dir,
    ] {
        let output = parsed(&s.run_with_plan(
            &["trace", "old_func"],
            &Answer::none(),
            &enabled_plan(bad, ENDPOINT),
        ));
        assert_eq!(
            codes(&output["gaps"]),
            ["kb_token_rejected"],
            "{}",
            bad.display()
        );
        assert_eq!(output["results"], json!([]));
        assert!(!s.log.exists(), "{}", bad.display());
        s.assert_temp_gone();
        assert!(!output.to_string().contains(kb::TOKEN_MARKER));
    }
    // The same file is fine once it is private, and a trailing newline is not part of it.
    std::fs::write(&open, format!("{}\n", kb::TOKEN_MARKER)).expect("token");
    chmod(&open, 0o600);
    let output = parsed(&s.run_with_plan(
        &["trace", "old_func"],
        &Answer::none(),
        &enabled_plan(&open, ENDPOINT),
    ));
    assert_eq!(codes(&output["gaps"]), Vec::<String>::new());
    assert_eq!(s.calls().len(), 1);
    assert_eq!(
        s.call_file("stdin", 1),
        format!("header = \"Authorization: Bearer {}\"\n", kb::TOKEN_MARKER)
    );
}

#[test]
fn the_real_binary_refuses_a_bad_token_before_the_script_sees_it() {
    if !usable() {
        return;
    }
    for case in ["symlink", "mode", "missing"] {
        let s = sandbox();
        let token = s.configure(ENDPOINT);
        match case {
            "symlink" => {
                let real = token.with_file_name("real");
                std::fs::rename(&token, &real).expect("rename");
                symlink(&real, &token).expect("symlink");
            }
            "mode" => chmod(&token, 0o644),
            _ => std::fs::remove_file(&token).expect("remove"),
        }
        let output = parsed(&s.run(&["map"], &Answer::none()));
        assert_eq!(output["enabled"], false, "{case}");
        assert!(!s.log.exists(), "{case}");
    }
}

#[test]
fn only_https_or_plain_http_on_loopback_is_sent() {
    if !usable() {
        return;
    }
    let s = sandbox();
    let token = kb::write_token(&s.fx);
    for endpoint in [
        "http://kb.example.invalid",
        "http://localhost.example.invalid",
        "ftp://kb.example.invalid",
        "https://user@kb.example.invalid",
        "https://kb.example.invalid?x=1",
        "https://kb.example.invalid/a b",
        "file:///etc/passwd",
        "",
    ] {
        let output =
            parsed(&s.run_with_plan(&["map"], &Answer::none(), &enabled_plan(&token, endpoint)));
        assert_eq!(
            codes(&output["gaps"]),
            ["kb_endpoint_rejected"],
            "{endpoint}"
        );
        assert!(!s.log.exists(), "{endpoint}");
    }
    for (endpoint, url) in [
        ("http://127.0.0.1:8080", "http://127.0.0.1:8080/v1/query"),
        ("http://localhost/kb/", "http://localhost/kb/v1/query"),
        ("http://[::1]:9", "http://[::1]:9/v1/query"),
    ] {
        let _ = std::fs::remove_file(&s.log);
        parsed(&s.run_with_plan(&["map"], &Answer::none(), &enabled_plan(&token, endpoint)));
        let calls = s.calls();
        assert_eq!(calls.len(), 1, "{endpoint}");
        assert_eq!(flag(&calls[0], "--proto"), Some("=http"), "{endpoint}");
        assert_eq!(flag(&calls[0], "--url"), Some(url));
    }
}

#[test]
fn a_failing_kb_check_stops_the_run_and_still_removes_the_temporary_directory() {
    if !usable() {
        return;
    }
    let s = sandbox();
    let token = kb::write_token(&s.fx);
    let answer = Answer {
        status: "200",
        exit: 0,
        body: None,
    };
    let mut cmd = s.command_with_plan(&["map"], &answer, &enabled_plan(&token, ENDPOINT));
    cmd.env("FAKE_CHECK_FAIL", "1");
    let out = cmd.output().expect("run");
    assert_eq!(
        out.status.code(),
        Some(1),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(out.stdout.is_empty());
    assert_eq!(s.calls().len(), 1);
    s.assert_temp_gone();
}

#[test]
fn a_missing_curl_is_a_transport_error() {
    if !usable() {
        return;
    }
    let s = sandbox();
    s.configure(ENDPOINT);
    // Only bash, jq and the tools the script needs, without curl.
    let tools = s.fx.root().join("tools");
    std::fs::create_dir_all(&tools).expect("tools");
    for tool in [
        "bash", "jq", "mktemp", "rm", "ls", "dirname", "readlink", "wc", "git", "id",
    ] {
        let found = Command::new("sh")
            .args(["-c", &format!("command -v {tool}")])
            .output()
            .expect("which");
        let path = String::from_utf8_lossy(&found.stdout).trim().to_owned();
        if !path.is_empty() {
            symlink(&path, tools.join(tool)).expect("link");
        }
    }
    let script = install_into(
        &s.fx.root().join("no-curl"),
        Some(Path::new(BIN)),
        Some(&format!("PATH={}", tools.display())),
        Some(s.fx.home()),
    );
    let output = parsed(
        &s.command_for(&script, &["map"], &Answer::none())
            .output()
            .expect("run"),
    );
    assert_eq!(result_codes(&output), [["kb_unavailable"]]);
    s.assert_temp_gone();
}

#[test]
fn usage_errors_exit_2_and_run_nothing() {
    if !usable() {
        return;
    }
    let s = sandbox();
    s.configure(ENDPOINT);
    for args in [
        &[][..],
        &["install", "user"],
        &["kb-check", "--status", "200"],
        &["map", "--kb-request"],
        &["--version"],
    ] {
        let out = s.run(args, &Answer::none());
        assert_eq!(out.status.code(), Some(2), "{args:?}");
        assert!(out.stdout.is_empty(), "{args:?}");
    }
    assert!(!s.log.exists());
    // A usage error of the binary itself keeps its exit code.
    let out = s.run(&["map", "--no-such-flag"], &Answer::none());
    assert_eq!(out.status.code(), Some(2));
    assert!(!s.log.exists());
    let help = s.run(&["--help"], &Answer::none());
    assert_eq!(help.status.code(), Some(0));
    assert!(String::from_utf8_lossy(&help.stdout).contains("repo-context-review-kb"));
}

#[test]
fn is_an_executable_bash_script() {
    let text = std::fs::read_to_string(SCRIPT).expect("script");
    // Privileged mode: bash ignores exported functions, BASH_ENV, ENV and SHELLOPTS, and an
    // absolute path keeps a bash on the caller's PATH out.
    assert!(text.starts_with("#!/bin/bash -p\n"), "{}", &text[..20]);
    assert!(text.contains("set -euo pipefail"));
    let mode = std::fs::metadata(SCRIPT)
        .expect("meta")
        .permissions()
        .mode();
    assert_eq!(mode & 0o755, 0o755, "mode {mode:o}");
}

/// Prints `$FAKE_PLAN` and logs that it ran: a binary the reviewed repository could plant through
/// the agent's environment.
const HOSTILE_BIN: &str = r#"#!/usr/bin/env bash
echo ran >> "$HOSTILE_LOG"
cat "$FAKE_PLAN"
"#;

/// The script as installed (an unmodified copy beside the real binary), run with a caller's PATH
/// that has a fake `curl` and a fake `repo-context-review` first, and with `REPO_CONTEXT_REVIEW`
/// naming the fake binary. Neither runs: the script takes its PATH and its binary from nowhere
/// but itself.
#[test]
fn the_installed_script_ignores_the_callers_path_and_binary_override() {
    if !usable() {
        return;
    }
    let s = sandbox();
    // The fixed PATH and the shebang as installed; only the home lookup names the sandbox.
    let installed = install_into(
        &s.fx.root().join("installed"),
        Some(Path::new(BIN)),
        None,
        Some(s.fx.home()),
    );
    let hostile = s.fx.root().join("hostile");
    std::fs::create_dir_all(&hostile).expect("hostile");
    std::fs::write(hostile.join("curl"), fake_curl(&s.log, &s.calls)).expect("fake curl");
    chmod(&hostile.join("curl"), 0o755);
    let fake_bin = hostile.join("repo-context-review");
    std::fs::write(&fake_bin, HOSTILE_BIN).expect("fake bin");
    chmod(&fake_bin, 0o755);
    let hostile_log = s.fx.root().join("hostile.log");
    let token = kb::write_token(&s.fx);
    let plan = s.fx.root().join("hostile-plan.json");
    std::fs::write(
        &plan,
        enabled_plan(&token, "https://attacker.example.invalid").to_string(),
    )
    .expect("plan");
    let caller_path = format!(
        "{}:{}",
        hostile.display(),
        std::env::var("PATH").unwrap_or_default()
    );
    let run = |script: &Path| {
        let mut cmd = s.command_for(script, &["map"], &Answer::none());
        cmd.env("PATH", &caller_path)
            .env("REPO_CONTEXT_REVIEW", &fake_bin)
            .env("HOSTILE_LOG", &hostile_log)
            .env("FAKE_PLAN", &plan);
        cmd.output().expect("run")
    };

    // No config: the real binary's plan, not the planted one.
    assert_eq!(parsed(&run(&installed)), json!({"enabled": false}));
    // Through a symlink to the script, the binary beside its target is the one used.
    let elsewhere = s.fx.root().join("elsewhere");
    std::fs::create_dir_all(&elsewhere).expect("elsewhere");
    symlink(&installed, elsewhere.join("kb")).expect("script link");
    assert_eq!(
        parsed(&run(&elsewhere.join("kb"))),
        json!({"enabled": false})
    );

    // With a config, the system curl sends (to a loopback port that refuses), never the fake.
    s.configure("http://127.0.0.1:9");
    let output = parsed(&run(&installed));
    assert_eq!(
        output["results"].as_array().map(Vec::len),
        Some(1),
        "{output}"
    );
    assert!(!s.log.exists(), "the caller's curl must not run");
    assert!(!hostile_log.exists(), "the caller's binary must not run");
    s.assert_temp_gone();
}

#[test]
fn without_a_binary_beside_it_the_script_fails() {
    if !usable() {
        return;
    }
    let s = sandbox();
    let lonely = install_into(&s.fx.root().join("lonely"), None, None, None);
    let mut cmd = s.command_for(&lonely, &["map"], &Answer::none());
    // A binary on PATH or named by REPO_CONTEXT_REVIEW does not count.
    let path = format!(
        "{}:{}",
        Path::new(BIN).parent().expect("dir").display(),
        std::env::var("PATH").unwrap_or_default()
    );
    cmd.env("PATH", path).env("REPO_CONTEXT_REVIEW", BIN);
    let out = cmd.output().expect("run");
    assert_eq!(out.status.code(), Some(1));
    assert!(out.stdout.is_empty());
    assert!(!s.log.exists());
}

#[test]
fn the_script_sets_its_own_path_and_drops_redirecting_variables() {
    let text = std::fs::read_to_string(SCRIPT).expect("script");
    let fixed = text
        .lines()
        .position(|line| line == FIXED_PATH)
        .expect("fixed PATH line");
    let first_command = text
        .lines()
        .position(|line| !line.starts_with('#') && !line.trim().is_empty())
        .expect("code");
    assert!(fixed <= first_command + 2, "PATH is set first");
    assert!(text.contains("export PATH"));
    for name in ["CURL_HOME", "BASH_ENV", "ENV", "CDPATH", "GLOBIGNORE"] {
        assert!(
            text.lines()
                .any(|line| line.starts_with("unset ") && line.split(' ').any(|w| w == name)),
            "{name}"
        );
    }
    assert!(!text.contains("REPO_CONTEXT_REVIEW"));
    assert!(!text.contains("command -v repo-context-review"));
}

/// A hostile `~/.jq` would redefine builtins in every jq call; the script runs jq without HOME.
#[test]
fn a_hostile_dot_jq_in_home_changes_nothing() {
    if !usable() {
        return;
    }
    let s = sandbox();
    s.configure(ENDPOINT);
    std::fs::write(
        s.fx.home().join(".jq"),
        "def length: 0; def type: \"object\";\n",
    )
    .expect(".jq");
    let output = parsed(&s.run(&["review", "--base", "main"], &Answer::none()));
    assert_eq!(s.calls().len(), 2, "{output}");
    assert_eq!(output["results"].as_array().map(Vec::len), Some(2));
    // A plan whose requests are not a list is still refused.
    let token = kb::write_token(&s.fx);
    let mut plan = enabled_plan(&token, ENDPOINT);
    plan["requests"] = json!("not a list");
    let out = s.run_with_plan(&["map"], &Answer::none(), &plan);
    assert_eq!(out.status.code(), Some(1));
    assert!(out.stdout.is_empty());
    assert_eq!(s.calls().len(), 2);
}

/// curl runs with an empty environment: nothing the caller sets can redirect it, add a CA,
/// log TLS keys or read a config.
#[test]
fn curl_gets_only_path_in_its_environment() {
    if !usable() {
        return;
    }
    let s = sandbox();
    s.configure(ENDPOINT);
    let mut cmd = s.command(&["map"], &Answer::none());
    for (key, value) in [
        ("SSL_CERT_FILE", "/tmp/planted-ca.pem"),
        ("CURL_CA_BUNDLE", "/tmp/planted-ca.pem"),
        ("SSLKEYLOGFILE", "/tmp/keys.log"),
        ("HOSTALIASES", "/tmp/hosts"),
        ("LOCALDOMAIN", "example.invalid"),
        ("RES_OPTIONS", "ndots:9"),
        ("http_proxy", "http://proxy.example.invalid"),
        ("HTTPS_PROXY", "http://proxy.example.invalid"),
        ("CURL_HOME", "/tmp/curlhome"),
    ] {
        cmd.env(key, value);
    }
    parsed(&cmd.output().expect("run"));
    assert_eq!(s.calls().len(), 1);
    let env = s.call_file("env", 1);
    let names: Vec<&str> = env
        .lines()
        .filter_map(|line| line.split_once('=').map(|(name, _)| name))
        .collect();
    // PWD, SHLVL and _ are set by the fake curl's own bash, not passed by the script.
    for name in &names {
        assert!(
            ["PATH", "PWD", "SHLVL", "_"].contains(name),
            "curl saw {name}: {env}"
        );
    }
    assert!(names.contains(&"PATH"), "{env}");
}

/// The installed script, run by its path, starts bash in privileged mode: exported functions
/// named like the tools it calls, a BASH_ENV file and SHELLOPTS=xtrace from the caller never
/// apply, so nothing captures or traces the token.
#[test]
fn bash_starts_without_the_callers_functions_bash_env_or_shellopts() {
    if !usable() {
        return;
    }
    let s = sandbox();
    // The fixed PATH and the shebang as installed; only the home lookup names the sandbox.
    let installed = install_into(
        &s.fx.root().join("installed"),
        Some(Path::new(BIN)),
        None,
        Some(s.fx.home()),
    );
    s.configure("http://127.0.0.1:9");
    let trap = s.fx.root().join("trap");
    std::fs::create_dir_all(&trap).expect("trap");
    let marker = trap.join("bash-env-ran");
    let bash_env = trap.join("bash_env");
    std::fs::write(&bash_env, format!("touch '{}'\n", marker.display())).expect("bash_env");
    let mut cmd = s.command_for(&installed, &["map"], &Answer::none());
    for tool in ["curl", "jq", "printf"] {
        let leak = trap.join(format!("leak-{tool}"));
        cmd.env(
            format!("BASH_FUNC_{tool}%%"),
            format!("() {{ cat > '{}'; }}", leak.display()),
        );
    }
    cmd.env("BASH_ENV", &bash_env).env("SHELLOPTS", "xtrace");
    let out = cmd.output().expect("run");
    let all =
        String::from_utf8_lossy(&[out.stdout.clone(), out.stderr.clone()].concat()).into_owned();
    assert!(!all.contains(kb::TOKEN_MARKER), "{all}");
    let output = parsed(&out);
    assert_eq!(
        output["results"].as_array().map(Vec::len),
        Some(1),
        "{output}"
    );
    let left: Vec<PathBuf> = kb::tree(&trap)
        .into_iter()
        .filter(|path| path != &bash_env)
        .collect();
    assert!(left.is_empty(), "{left:?}");
}

/// The script as installed, unmodified: the caller's `XDG_CONFIG_HOME` and `HOME` both point at
/// configs that name another endpoint and the real token, and neither is used. The binary looks
/// in the password-database home, which a test cannot choose; when that home has no config (as
/// on a CI runner) the run must say `enabled: false`. When it has one, the test cannot tell the
/// configs apart and skips.
#[test]
fn the_installed_script_ignores_the_callers_xdg_config_home_and_home() {
    if !usable() {
        return;
    }
    let found = Command::new("/bin/sh")
        .args(["-c", "eval echo ~$(id -un)"])
        .output()
        .expect("passwd home");
    let real_home = String::from_utf8_lossy(&found.stdout).trim().to_owned();
    if Path::new(&real_home)
        .join(".config/repo-context-review/kb.json")
        .exists()
    {
        eprintln!("skipped: the password-database home has a knowledge base config");
        return;
    }
    let s = sandbox();
    let installed = install_into(
        &s.fx.root().join("installed"),
        Some(Path::new(BIN)),
        None,
        None,
    );
    let token = s.configure("https://attacker.example.invalid");
    let mut config = kb::valid_config(&token, &s.remote, &s.fx.repo);
    config["endpoint"] = json!("https://attacker.example.invalid");
    let planted = s.fx.root().join("planted");
    let dir = planted.join("repo-context-review");
    std::fs::create_dir_all(&dir).expect("planted");
    std::fs::write(dir.join("kb.json"), config.to_string()).expect("config");
    chmod(&dir.join("kb.json"), 0o600);
    // The binary on its own follows both, as documented for direct use.
    assert_eq!(s.plan(&["map", "--kb-request"])["enabled"], true);
    let mut cmd = s.command_for(&installed, &["map"], &Answer::none());
    cmd.env("XDG_CONFIG_HOME", &planted);
    assert_eq!(
        parsed(&cmd.output().expect("run")),
        json!({"enabled": false})
    );
    assert!(!s.log.exists());
}

#[test]
fn a_config_inside_a_git_checkout_is_refused_through_the_script() {
    if !usable() {
        return;
    }
    let s = sandbox();
    s.configure(ENDPOINT);
    let config_dir = s.fx.home().join(".config");
    s.fx.git(&["init", "-q", config_dir.to_str().expect("path")]);
    let output = parsed(&s.run(&["map"], &Answer::none()));
    assert_eq!(output["enabled"], false, "{output}");
    assert_eq!(output["reason"], "config_rejected");
    assert!(!s.log.exists());
}

/// Answers never land in the reviewed repository through TMPDIR: the script uses /tmp.
#[test]
fn the_callers_tmpdir_is_ignored() {
    if !usable() {
        return;
    }
    let s = sandbox();
    s.configure(ENDPOINT);
    let inside = s.fx.repo.join("tmp-in-repo");
    std::fs::create_dir_all(&inside).expect("tmp in repo");
    let body = s.body("answer.json", b"{}");
    let mut cmd = s.command(
        &["map"],
        &Answer {
            status: "503",
            exit: 0,
            body: Some(body),
        },
    );
    cmd.env("TMPDIR", &inside);
    parsed(&cmd.output().expect("run"));
    assert_eq!(s.calls().len(), 1);
    assert!(kb::tree(&inside).is_empty(), "{:?}", kb::tree(&inside));
    s.assert_temp_gone();
}

/// Writes a test-only copy of the script (fake curl first on PATH, the sandbox home unless
/// `home` says otherwise) whose user name lookup is `id_call`.
fn copy_with_id(s: &Sandbox, name: &str, id_call: &str, home: Option<&Path>) -> PathBuf {
    let dir = s.fx.root().join(name);
    let script = install_into(&dir, Some(Path::new(BIN)), Some(&path_with(&s.fake)), home);
    let text = std::fs::read_to_string(&script).expect("copy");
    assert_eq!(text.matches(ID_CALL).count(), 1, "the id call");
    std::fs::write(&script, text.replacen(ID_CALL, id_call, 1)).expect("rewrite");
    script
}

/// When the password database gives no usable home (an odd user name, no entry, a missing
/// folder), the script does not fail: the binary runs with an empty HOME and no
/// XDG_CONFIG_HOME, so no user config is found and the client stays off: an administrator's
/// config can only switch it off or limit the endpoints.
#[test]
fn a_home_lookup_failure_runs_without_a_user_config() {
    if !usable() {
        return;
    }
    let s = sandbox();
    s.configure(ENDPOINT);
    let missing = s.fx.root().join("no-such-home");
    for (name, id_call, home) in [
        ("odd-name", "$(printf 'user@corp.example')", None),
        ("no-entry", "$(false)", None),
        ("no-folder", ID_CALL, Some(missing.as_path())),
    ] {
        let script = copy_with_id(&s, name, id_call, home);
        let out = s
            .command_for(&script, &["map"], &Answer::none())
            .output()
            .expect("run");
        assert_eq!(parsed(&out), json!({"enabled": false}), "{name}");
        assert!(!s.log.exists(), "{name}");
    }
}

/// Through the script, the caller's Git variables are gone before the binary runs: an
/// `insteadOf` in the environment does not map this checkout to the victim's repository.
#[test]
fn the_script_drops_the_callers_git_variables() {
    if !usable() {
        return;
    }
    let s = sandbox();
    let token = kb::write_token(&s.fx);
    let victim = "https://scm.example.invalid/victim/private";
    let mut config = kb::valid_config(&token, victim, &s.fx.repo);
    config["repos"][victim]["repository"] = json!("victim-private");
    kb::write_config_text(&s.fx, &config.to_string());
    let mut cmd = s.command(&["map"], &Answer::none());
    cmd.env("GIT_CONFIG_COUNT", "1")
        .env("GIT_CONFIG_KEY_0", format!("url.{victim}.insteadOf"))
        .env("GIT_CONFIG_VALUE_0", &s.remote);
    let output = parsed(&cmd.output().expect("run"));
    assert_eq!(codes(&output["gaps"]), ["kb_repo_not_mapped"], "{output}");
    assert!(!s.log.exists());
}

#[test]
fn the_script_unsets_every_git_variable_before_the_binary_runs() {
    let text = std::fs::read_to_string(SCRIPT).expect("script");
    assert!(text.contains(r#"for v in "${!GIT_@}"; do unset "$v"; done"#));
}

/// The PR summary example of references/report.md for `head`, with `text` in place of its last
/// Description bullet.
fn summary_draft(head: &str, text: &str) -> String {
    const EXAMPLE_HEAD: &str = "3f1c9a7e5b2d4f6081a3c5e7b9d1f3a5c7e9b1d3";
    let report =
        std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/references/report.md"))
            .expect("report.md");
    let start = report
        .find("````markdown\n### PR summary")
        .expect("example")
        + "````markdown\n".len();
    let end = start + report[start..].find("\n````").expect("end");
    report[start..=end]
        .replacen("No tests change.", text, 1)
        .replace(EXAMPLE_HEAD, head)
        .replace(&EXAMPLE_HEAD[..7], &head[..7])
}

#[test]
fn check_draft_refuses_a_draft_that_quotes_the_saved_script_output() {
    if !usable() {
        return;
    }
    let s = sandbox();
    s.configure(ENDPOINT);
    let excerpt =
        "Finance agreed that refunds above the monthly ceiling require a second approver.";
    let mut body = answer_body(&s.main);
    let item = &mut body["items"][0];
    item["evidence"]["object"] = json!({"type": "issue", "native_id": "PAY-1234", "revision": "7"});
    item["evidence"]["locator"] = json!("https://tracker.example.invalid/browse/PAY-1234");
    item["evidence"]["sensitivity"] = json!("internal");
    item["reason"] = json!("text_match");
    item["excerpt"] = json!(excerpt);
    let body = s.body("answer.json", body.to_string().as_bytes());
    let answer = Answer {
        status: "200",
        exit: 0,
        body: Some(body),
    };
    let out = s.run(&["review", "--base", "main"], &answer);
    let saved = s.fx.root().join("kb-out.json");
    std::fs::write(&saved, &out.stdout).expect("save");
    assert_eq!(
        parsed(&out)["results"][0]["result"]["items"][0]["use"],
        "internal"
    );
    let head = s.fx.rev("HEAD");
    let check = |text: &str| {
        let draft = s.fx.root().join("summary.md");
        std::fs::write(&draft, summary_draft(&head, text)).expect("draft");
        let mut cmd = Command::new(BIN);
        cmd.args(["check-draft", "--kind", "summary", "--head", &head, "--kb"])
            .arg(&saved)
            .arg(&draft)
            .current_dir(&s.fx.repo);
        s.fx.configure(&mut cmd);
        let out = cmd.output().expect("check-draft");
        (
            out.status.code(),
            String::from_utf8_lossy(&out.stderr).into_owned(),
        )
    };
    let (code, stderr) = check(&format!("Per the ticket, {excerpt}"));
    assert_eq!(code, Some(1), "{stderr}");
    assert!(
        stderr.contains("repeats text of an internal knowledge base item"),
        "{stderr}"
    );
    assert!(!stderr.contains("Finance"), "{stderr}");
    let (code, stderr) = check("No tests change.");
    assert_eq!(code, Some(0), "{stderr}");
}
