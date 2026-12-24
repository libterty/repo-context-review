// Fixtures write files and spawn git, which the crate itself bans outside git/command.rs and install.rs.
#![allow(clippy::disallowed_methods)]

mod common;

use common::Fixture;
use repo_context_review::blobs::{self, BUDGET, LIMIT, Source};
use repo_context_review::git::Git;
use repo_context_review::output::Counter;
use repo_context_review::paths::RepoPath;
use serde_json::{Value, json};

fn counts(stats: &Counter) -> Value {
    serde_json::to_value(stats).expect("counter json")
}

/// Scans every file of the HEAD commit in tree order. Returns `(path, text length)` per visit.
fn scan_head(fx: &Fixture) -> Result<(Vec<(String, usize)>, Counter), String> {
    let git = Git::at(fx.repo.clone());
    let inventory = git.inventory(Some(&fx.rev("HEAD")))?;
    let mut seen = Vec::new();
    let mut stats = Counter::new();
    blobs::scan(
        &Source::Objects(&git),
        inventory.iter().map(|(path, id)| (path, id.as_str())),
        &mut stats,
        |path, text, _| seen.push((path.display().into_owned(), text.len())),
    )?;
    Ok((seen, stats))
}

fn filled(size: usize, byte: u8) -> String {
    String::from_utf8(vec![byte; size]).expect("ascii")
}

#[test]
fn a_file_of_exactly_the_limit_is_scanned() {
    let fx = Fixture::init("repo");
    fx.write("a.txt", &filled(LIMIT, b'x'));
    fx.commit("one");
    let (seen, stats) = scan_head(&fx).expect("scan");
    assert_eq!(seen, [("a.txt".to_owned(), LIMIT)]);
    assert_eq!(counts(&stats), json!({"bytes": LIMIT, "scanned": 1}));
}

#[test]
fn one_byte_over_the_limit_is_oversize_and_the_next_object_still_reads() {
    let fx = Fixture::init("repo");
    fx.write("a-big.txt", &filled(LIMIT + 1, b'x'));
    fx.write("b-small.txt", "hello\n");
    fx.write("c-big.txt", &filled(LIMIT * 2, b'y'));
    fx.write("d-small.txt", "after\n");
    fx.commit("one");
    let (seen, stats) = scan_head(&fx).expect("scan");
    assert_eq!(
        seen,
        [("b-small.txt".to_owned(), 6), ("d-small.txt".to_owned(), 6)]
    );
    assert_eq!(
        counts(&stats),
        json!({"oversize": 2, "bytes": 12, "scanned": 2})
    );
}

#[test]
fn nul_bytes_mark_a_file_binary() {
    let fx = Fixture::init("repo");
    fx.write("a.bin.txt", "abc\0def");
    fx.write("b.txt", "text");
    fx.commit("one");
    let (seen, stats) = scan_head(&fx).expect("scan");
    assert_eq!(seen, [("b.txt".to_owned(), 4)]);
    assert_eq!(
        counts(&stats),
        json!({"binary": 1, "bytes": 4, "scanned": 1})
    );
}

#[test]
fn invalid_utf8_is_decoded_lossily() {
    let fx = Fixture::init("repo");
    std::fs::write(fx.repo.join("a.txt"), b"a\xffb").expect("write");
    fx.commit("one");
    let git = Git::at(fx.repo.clone());
    let inventory = git.inventory(Some(&fx.rev("HEAD"))).expect("inventory");
    let mut texts = Vec::new();
    blobs::scan(
        &Source::Objects(&git),
        inventory.iter().map(|(p, id)| (p, id.as_str())),
        &mut Counter::new(),
        |_, text, _| texts.push(text.to_owned()),
    )
    .expect("scan");
    assert_eq!(texts, ["a\u{fffd}b"]);
}

#[test]
fn the_total_budget_stops_reading_after_32_mib() {
    let fx = Fixture::init("repo");
    assert_eq!(BUDGET, 64 * LIMIT);
    for index in 0..65 {
        // Different content per file so git stores 65 distinct blobs.
        let name = format!("f{index:02}.txt");
        fx.write(&name, &format!("{index:04}{}", filled(LIMIT - 4, b'z')));
    }
    fx.commit("many");
    let (seen, stats) = scan_head(&fx).expect("scan");
    assert_eq!(seen.len(), 64);
    assert_eq!(
        counts(&stats),
        json!({"bytes": BUDGET, "scanned": 64, "budget_skips": 1})
    );
}

#[test]
fn a_missing_object_is_an_error() {
    let fx = Fixture::minimal();
    let git = Git::at(fx.repo.clone());
    let path = RepoPath::from_bytes(b"README.md");
    let missing = "0123456789012345678901234567890123456789";
    let mut stats = Counter::new();
    let err = blobs::scan(
        &Source::Objects(&git),
        [(&path, missing)],
        &mut stats,
        |_, _, _| {},
    )
    .expect_err("missing");
    assert_eq!(err, "Missing Git object. Check snapshot availability.");
}

#[test]
fn nothing_is_spawned_or_read_for_an_empty_list() {
    let fx = Fixture::minimal();
    let git = Git::at(fx.repo.clone());
    let mut stats = Counter::new();
    blobs::scan(&Source::Objects(&git), Vec::new(), &mut stats, |_, _, _| {}).expect("scan");
    assert_eq!(counts(&stats), json!({}));
}

fn worktree_stats(fx: &Fixture, names: &[&str]) -> (Vec<String>, Value) {
    let paths: Vec<RepoPath> = names
        .iter()
        .map(|n| RepoPath::from_bytes(n.as_bytes()))
        .collect();
    let mut seen = Vec::new();
    let mut stats = Counter::new();
    blobs::scan(
        &Source::Worktree(&fx.repo),
        paths.iter().map(|p| (p, "")),
        &mut stats,
        |path, _, _| seen.push(path.display().into_owned()),
    )
    .expect("scan");
    (seen, counts(&stats))
}

#[test]
fn worktree_files_follow_the_same_limits() {
    let fx = Fixture::init("repo");
    fx.write("ok.txt", "fine");
    fx.write("exact.txt", &filled(LIMIT, b'x'));
    fx.write("big.txt", &filled(LIMIT + 1, b'x'));
    std::fs::write(fx.repo.join("bin.dat"), b"a\0b").expect("write");
    let (seen, stats) = worktree_stats(&fx, &["ok.txt", "exact.txt", "big.txt", "bin.dat"]);
    assert_eq!(seen, ["ok.txt", "exact.txt"]);
    assert_eq!(
        stats,
        json!({"bytes": LIMIT + 4, "scanned": 2, "oversize": 1, "binary": 1})
    );
}

#[test]
fn worktree_deleted_files_and_directories_are_missing_or_link() {
    let fx = Fixture::init("repo");
    fx.write("dir/inner.txt", "x");
    fx.write("ok.txt", "fine");
    let (seen, stats) = worktree_stats(
        &fx,
        &["gone.txt", "dir", "dir/gone.txt", "ok.txt", "ok.txt/below"],
    );
    assert_eq!(seen, ["ok.txt"]);
    assert_eq!(stats["missing_or_link"], 4);
}

#[test]
fn dot_segments_never_leave_the_repository() {
    let fx = Fixture::init("repo");
    fx.write("ok.txt", "fine");
    std::fs::write(fx.root().join("outside.txt"), "secret").expect("write");
    let (seen, stats) = worktree_stats(&fx, &["../outside.txt", "./ok.txt", "a/../ok.txt", "a//b"]);
    assert!(seen.is_empty(), "{seen:?}");
    assert_eq!(stats["missing_or_link"], 4);
}

#[cfg(unix)]
#[test]
fn worktree_links_are_never_followed() {
    use std::os::unix::fs::symlink;
    let fx = Fixture::init("repo");
    fx.write("real/inner.txt", "inside");
    fx.write("target.txt", "target");
    symlink("target.txt", fx.repo.join("last-link.txt")).expect("symlink");
    symlink("real", fx.repo.join("dir-link")).expect("symlink");
    symlink("/etc/hostname", fx.repo.join("abs-link")).expect("symlink");
    symlink("nowhere", fx.repo.join("dangling")).expect("symlink");
    let (seen, stats) = worktree_stats(
        &fx,
        &[
            "last-link.txt",
            "dir-link/inner.txt",
            "abs-link",
            "dangling",
            "real/inner.txt",
            "target.txt",
        ],
    );
    assert_eq!(seen, ["real/inner.txt", "target.txt"]);
    assert_eq!(stats["missing_or_link"], 4);
}

#[cfg(unix)]
#[test]
fn a_repository_below_a_linked_directory_still_works() {
    // /var -> /private/var on macOS: only segments below the root are checked.
    use std::os::unix::fs::symlink;
    let fx = Fixture::init("repo");
    fx.write("ok.txt", "fine");
    let alias = fx.root().join("alias");
    symlink(&fx.repo, &alias).expect("symlink");
    assert!(blobs::is_plain_file(
        &alias,
        &RepoPath::from_bytes(b"ok.txt")
    ));
    assert!(!blobs::is_plain_file(
        &alias,
        &RepoPath::from_bytes(b"missing")
    ));
}

// APFS (macOS) refuses to create a file whose name is not UTF-8, so this runs on Linux only.
#[cfg(target_os = "linux")]
#[test]
fn worktree_reads_non_utf8_names_by_their_raw_bytes() {
    use std::os::unix::ffi::OsStrExt;
    let fx = Fixture::init("repo");
    let name = std::ffi::OsStr::from_bytes(b"\xff.py");
    std::fs::write(fx.repo.join(name), "x = 1\n").expect("write");
    let path = RepoPath::from_bytes(b"\xff.py");
    let mut texts = Vec::new();
    blobs::scan(
        &Source::Worktree(&fx.repo),
        [(&path, "")],
        &mut Counter::new(),
        |_, t, _| {
            texts.push(t.to_owned());
        },
    )
    .expect("scan");
    assert_eq!(texts, ["x = 1\n"]);
}
