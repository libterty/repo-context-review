//! `diagram`: Mermaid in, terminal text out. Limits are checked before layout.

// Tests spawn the built binary, which the crate bans in src/.
#![allow(clippy::disallowed_methods)]

use std::io::Write;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

const BIN: &str = env!("CARGO_BIN_EXE_repo-context-review");
/// A rejection must not reach layout, which can take tens of seconds on these inputs.
const FAST: Duration = Duration::from_secs(5);
const BOX_CHARS: &str = "┌┐└┘─│╭╮╯╰▸◂┆┄┬┴├┤┼";

struct Out {
    code: Option<i32>,
    stdout: String,
    stderr: String,
}

fn run_args(args: &[&str], stdin: &[u8]) -> (Out, Duration) {
    let started = Instant::now();
    let mut child = Command::new(BIN)
        .arg("diagram")
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("spawn");
    let mut input = child.stdin.take().expect("stdin");
    let bytes = stdin.to_vec();
    // Feed from a thread so a large input cannot deadlock against an early exit.
    let feeder = std::thread::spawn(move || {
        let _ = input.write_all(&bytes);
    });
    let out = child.wait_with_output().expect("wait");
    let _ = feeder.join();
    let elapsed = started.elapsed();
    (
        Out {
            code: out.status.code(),
            stdout: String::from_utf8_lossy(&out.stdout).into_owned(),
            stderr: String::from_utf8_lossy(&out.stderr).into_owned(),
        },
        elapsed,
    )
}

fn run(source: &str) -> Out {
    run_args(&[], source.as_bytes()).0
}

fn assert_ok(out: &Out) {
    assert_eq!(out.code, Some(0), "stderr: {}", out.stderr);
    assert!(!out.stdout.trim().is_empty());
    assert!(!out.stderr.contains("panicked"), "{}", out.stderr);
}

fn assert_rejected(source: &str, message: &str) {
    let (out, elapsed) = run_args(&[], source.as_bytes());
    assert_eq!(out.code, Some(1), "stdout: {}", out.stdout);
    assert!(out.stderr.contains(message), "{}", out.stderr);
    assert!(out.stdout.is_empty());
    assert!(!out.stderr.contains("panicked"), "{}", out.stderr);
    assert!(elapsed < FAST, "took {elapsed:?}");
}

fn chain(nodes: usize) -> String {
    let mut text = String::from("flowchart LR\n");
    for i in 1..nodes {
        text.push_str(&format!("  n{} --> n{i}\n", i - 1));
    }
    text
}

fn sequence(participants: usize, messages: usize) -> String {
    let mut text = String::from("sequenceDiagram\n");
    for i in 0..participants {
        text.push_str(&format!("  participant P{i}\n"));
    }
    for _ in 0..messages {
        text.push_str("  P0->>P1: call\n");
    }
    text
}

fn er(entities: usize, relationships: usize) -> String {
    let mut text = String::from("erDiagram\n");
    for i in 0..entities {
        text.push_str(&format!("  E{i} {{\n    int id\n  }}\n"));
    }
    for _ in 0..relationships {
        text.push_str("  E0 ||--o{ E1 : has\n");
    }
    text
}

#[test]
fn renders_a_flowchart() {
    let out = run("flowchart TD\n  A[Start] --> B[End]\n  A -.->|?| C[Maybe]\n");
    assert_ok(&out);
    for word in ["Start", "End", "Maybe"] {
        assert!(out.stdout.contains(word), "{}", out.stdout);
    }
}

#[test]
fn graph_is_a_flowchart() {
    assert_ok(&run("graph LR\n  A --> B\n"));
}

#[test]
fn renders_a_sequence_diagram() {
    let out = run(
        "sequenceDiagram\n  participant A as api.py:18\n  A->>B: place_order\n  Note over A,B: changed\n",
    );
    assert_ok(&out);
    assert!(out.stdout.contains("api.py:18") && out.stdout.contains("place_order"));
}

#[test]
fn renders_an_er_diagram() {
    let out = run("erDiagram\n  ORDER ||--o{ LINE : has\n  ORDER {\n    int id\n  }\n");
    assert_ok(&out);
    assert!(out.stdout.contains("ORDER") && out.stdout.contains("LINE"));
}

#[test]
fn unicode_output_uses_box_drawing_and_ascii_flag_does_not() {
    let source = "flowchart LR\n  A[Start] --> B[End]\n";
    let plain = run(source);
    assert_ok(&plain);
    assert!(plain.stdout.chars().any(|c| BOX_CHARS.contains(c)));
    let (ascii, _) = run_args(&["--ascii"], source.as_bytes());
    assert_ok(&ascii);
    assert!(
        !ascii.stdout.chars().any(|c| BOX_CHARS.contains(c)),
        "{}",
        ascii.stdout
    );
    assert!(ascii.stdout.contains("Start"));
}

#[test]
fn ascii_flag_covers_sequence_and_er() {
    for source in [sequence(2, 1), er(2, 1)] {
        let (out, _) = run_args(&["--ascii"], source.as_bytes());
        assert_ok(&out);
        assert!(!out.stdout.chars().any(|c| BOX_CHARS.contains(c)));
    }
}

#[test]
fn chinese_labels_render() {
    let out = run("flowchart LR\n  A[結帳] --> B[金額換算]\n");
    assert_ok(&out);
    assert!(out.stdout.contains("結帳") && out.stdout.contains("金額換算"));
}

#[test]
fn a_leading_bom_is_ignored() {
    let (out, _) = run_args(&[], "\u{feff}flowchart LR\n  A --> B\n".as_bytes());
    assert_ok(&out);
    let (md, _) = run_args(
        &[],
        "\u{feff}# Report\n\n```mermaid\ngraph LR\n  A --> B\n```\n".as_bytes(),
    );
    assert_ok(&md);
}

#[test]
fn unsupported_kinds_exit_1() {
    for source in [
        "pie\n  \"a\" : 1\n",
        "classDiagram\n  A <|-- B\n",
        "stateDiagram-v2\n  [*] --> A\n",
        "gantt\n  title x\n",
        "nonsense\n",
    ] {
        let (out, _) = run_args(&[], source.as_bytes());
        assert_eq!(out.code, Some(1), "{source}");
        assert!(
            out.stderr.contains("unsupported diagram type"),
            "{}",
            out.stderr
        );
        assert!(out.stdout.is_empty());
    }
}

#[test]
fn empty_input_exits_1() {
    for source in ["", "  \n\n", "%% only a comment\n"] {
        let out = run(source);
        assert_eq!(out.code, Some(1), "{source:?}");
        assert!(!out.stderr.is_empty());
    }
}

#[test]
fn flowchart_limits() {
    assert_ok(&run(&chain(40)));
    assert_rejected(&chain(41), "more than 40 nodes");
    let mut edges = chain(40);
    for _ in 0..12 {
        edges.push_str("  n0 --> n39\n");
    }
    assert_rejected(&edges, "more than 50 edges");
    let mut fifty = chain(40);
    for _ in 0..11 {
        fifty.push_str("  n0 --> n39\n");
    }
    assert_ok(&run(&fifty));
    let mut subgraphs = String::from("flowchart LR\n");
    for i in 0..13 {
        subgraphs.push_str(&format!("  subgraph s{i}\n    a{i} --> b{i}\n  end\n"));
    }
    assert_rejected(&subgraphs, "more than 12 subgraphs");
}

#[test]
fn sequence_limits() {
    assert_ok(&run(&sequence(20, 100)));
    assert_rejected(&sequence(21, 1), "more than 20 participants");
    assert_rejected(&sequence(2, 101), "more than 100 messages");
    let mut mixed = sequence(2, 60);
    for _ in 0..41 {
        mixed.push_str("  Note over P0,P1: n\n");
    }
    assert_rejected(&mixed, "more than 100 messages");
}

#[test]
fn er_limits() {
    assert_ok(&run(&er(30, 5)));
    assert_rejected(&er(31, 1), "more than 30 entities");
    assert_rejected(&er(2, 61), "more than 60 relationships");
}

#[test]
fn input_over_64_kib_is_rejected() {
    let mut big = chain(3);
    big.push_str(&format!("%% {}\n", "x".repeat(64 * 1024)));
    assert_rejected(&big, "64 KiB");
    let exact = format!("flowchart LR\n  A --> B\n%% {}\n", "x".repeat(100));
    let mut padded = exact.clone();
    padded.push_str(&"x".repeat(64 * 1024 - exact.len()));
    assert_eq!(padded.len(), 64 * 1024);
    assert_ok(&run(&padded));
}

#[test]
fn markdown_blocks_are_rendered_in_order() {
    let md = "# Report\n\ntext\n\n```mermaid\ngraph LR\n  First --> Second\n```\n\nmore\n\n```mermaid\nsequenceDiagram\n  X->>Y: Third\n```\n\n```python\nprint('x')\n```\n";
    let out = run(md);
    assert_ok(&out);
    let first = out.stdout.find("First").expect("first");
    let third = out.stdout.find("Third").expect("third");
    assert!(first < third);
    assert!(!out.stdout.contains("print"));
}

#[test]
fn ten_blocks_are_fine_and_eleven_are_not() {
    let block = "```mermaid\ngraph LR\n  A --> B\n```\n\n";
    assert_ok(&run(&block.repeat(10)));
    assert_rejected(&block.repeat(11), "more than 10 mermaid blocks");
}

#[test]
fn a_block_over_a_limit_rejects_the_whole_input() {
    let md = format!(
        "```mermaid\ngraph LR\n  A --> B\n```\n\n```mermaid\n{}```\n",
        chain(41)
    );
    assert_rejected(&md, "more than 40 nodes");
}

#[test]
fn markdown_without_a_mermaid_block_exits_1() {
    let (out, _) = run_args(&[], b"```python\nx = 1\n```\n");
    assert_eq!(out.code, Some(1));
    assert!(
        out.stderr.contains("unsupported diagram type"),
        "{}",
        out.stderr
    );
}

#[test]
fn reads_a_file_and_dash_means_stdin() {
    let dir = tempfile::tempdir().expect("tempdir");
    let path = dir.path().join("report.md");
    std::fs::write(&path, "```mermaid\ngraph LR\n  FromFile --> B\n```\n").expect("write");
    let path = path.to_str().expect("utf8");
    let (out, _) = run_args(&[path], b"");
    assert_ok(&out);
    assert!(out.stdout.contains("FromFile"));
    let (dash, _) = run_args(&["-"], b"graph LR\n  FromStdin --> B\n");
    assert_ok(&dash);
    assert!(dash.stdout.contains("FromStdin"));
    let missing = dir.path().join("nope.md");
    let (out, _) = run_args(&[missing.to_str().expect("utf8")], b"");
    assert_eq!(out.code, Some(1));
    assert!(out.stderr.contains("nope.md"), "{}", out.stderr);
    let (out, _) = run_args(&[dir.path().to_str().expect("utf8")], b"");
    assert_eq!(out.code, Some(1));
}

#[test]
fn invalid_utf8_exits_1() {
    let (out, _) = run_args(&[], &[0x67, 0x72, 0xff, 0xfe]);
    assert_eq!(out.code, Some(1));
    assert!(out.stderr.contains("UTF-8"), "{}", out.stderr);
}

#[test]
fn malformed_input_never_panics() {
    let long = "A".repeat(20_000);
    let cases = [
        "flowchart",
        "graph LR\n  A --> \n",
        "graph LR\n  A[unclosed --> B\n",
        "graph LR\n  subgraph\n",
        "graph LR\n  end\n  end\n",
        "sequenceDiagram\n  ->>: \n",
        "sequenceDiagram\n  loop\n",
        "sequenceDiagram\n  Note over : x\n",
        "erDiagram\n  A ||--o{\n",
        "erDiagram\n  A {\n",
        "erDiagram\n  ((( ---\n",
        "flowchart LR\n  \u{0}\u{1} --> \u{7f}\n",
        "flowchart LR\n  A[😀 'quote\" ; DROP TABLE] --> B\n",
        &format!("flowchart LR\n  A[{long}] --> B\n"),
    ];
    for source in cases {
        let (out, elapsed) = run_args(&[], source.as_bytes());
        assert!(
            !out.stderr.contains("panicked"),
            "{source:?}: {}",
            out.stderr
        );
        assert!(
            matches!(out.code, Some(0 | 1)),
            "{source:?}: {:?}",
            out.code
        );
        assert!(elapsed < FAST, "{source:?}");
    }
}

#[test]
fn diagram_cannot_be_combined_with_inspection_flags() {
    for args in [
        vec!["diagram", "--term", "x"],
        vec!["diagram", "--plan", "basic"],
        vec!["diagram", "--base", "main"],
        vec!["map", "--ascii"],
        vec!["diagram", "a", "b"],
    ] {
        let out = Command::new(BIN).args(&args).output().expect("spawn");
        assert_eq!(out.status.code(), Some(2), "{args:?}");
        assert!(out.stdout.is_empty());
    }
}
