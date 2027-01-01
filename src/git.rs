//! Git access. Only `git/command.rs` creates and runs processes. Every call goes through
//! `command`, so the fixed hardening prefix, the environment, the working directory and the
//! argument order live in one place. Arguments are `OsString`s handed straight to the process:
//! no shell, no joining.
//!
//! Program lookup: `Command::new("git")` is resolved by std. Its documentation lists the search
//! order on Windows as the child's PATH if set explicitly, the directory of the current executable,
//! the system directory, the Windows directory, then the parent's PATH. The working directory
//! and the repository are not on that list. tests/hostile_input.rs locks this in on Windows.

mod command;
mod objects;
mod parse;

use std::ffi::{OsStr, OsString};
use std::io::BufReader;
use std::path::{Path, PathBuf};
use std::process::Command;

use crate::paths::{RepoPath, os_from_bytes};

pub use command::{
    ENV, PREFIX, REVERT_SCAN, changed_args, command, edits_args, full_args, grep_args,
    grep_files_args, literal_pathspec, log_args, rev_args, revert_log_args, run,
};
use command::{
    git_error, guard_command, isolated_command, os_args, output_of, run_command, spawn_piped,
};
pub use objects::{Object, ObjectStream};
pub use parse::{
    Edits, REMOTE_FETCH_KEYS, REMOTE_URL_KEYS, RemoteUrl, Revert, Span, UNMERGED,
    parse_fetch_refspecs, parse_hunks, parse_inventory, parse_remote_entries, parse_remote_urls,
    parse_reverts, split_nul,
};

/// Calls git inside one repository root, or in the current directory for the first lookup.
pub struct Git {
    dir: Option<PathBuf>,
    /// The knowledge base path: real objects only (`refs/replace/` cannot add or hide history,
    /// which could make a local commit look published), and none of the caller's Git
    /// environment (`GIT_DIR`, `GIT_CONFIG_*` and the like), which could make this checkout
    /// look like another repository.
    plain: bool,
}

impl Git {
    pub fn at(root: PathBuf) -> Git {
        Git {
            dir: Some(root),
            plain: false,
        }
    }

    /// The same repository for the knowledge base path: replace objects ignored and the
    /// caller's Git environment removed in every call.
    pub fn isolated(&self) -> Git {
        Git {
            dir: self.dir.clone(),
            plain: true,
        }
    }

    fn cmd(&self, args: &[OsString]) -> Command {
        if self.plain {
            let mut cmd = isolated_command(self.dir.as_deref(), args);
            cmd.env("GIT_NO_REPLACE_OBJECTS", "1");
            return cmd;
        }
        command(self.dir.as_deref(), args)
    }

    fn run(&self, args: &[OsString]) -> Result<Vec<u8>, String> {
        run_command(self.cmd(args))
    }

    /// The repository root, or `.` when this value was made without one.
    pub fn dir(&self) -> &Path {
        self.dir.as_deref().unwrap_or(Path::new("."))
    }

    /// Starts `git cat-file --batch`, which answers one object id per request.
    pub fn object_stream(&self) -> Result<ObjectStream, String> {
        let mut child = spawn_piped(self.cmd(&os_args(&["cat-file", "--batch"])))?;
        let (Some(stdin), Some(stdout)) = (child.stdin.take(), child.stdout.take()) else {
            return Err("Git failed: no pipe to cat-file".to_owned());
        };
        Ok(ObjectStream {
            child,
            stdin: Some(stdin),
            stdout: Some(BufReader::new(stdout)),
        })
    }

    /// Repository root of the current directory.
    pub fn toplevel() -> Result<PathBuf, String> {
        let out = run(None, &os_args(&["rev-parse", "--show-toplevel"]))?;
        let trimmed = out.strip_suffix(b"\n").unwrap_or(&out);
        Ok(PathBuf::from(os_from_bytes(trimmed)))
    }

    /// Repository root of the current directory for the knowledge base path, found without the
    /// caller's Git environment, so `GIT_DIR` or `GIT_WORK_TREE` cannot name another checkout.
    pub fn isolated_toplevel() -> Result<PathBuf, String> {
        let out = run_command(isolated_command(
            None,
            &os_args(&["rev-parse", "--show-toplevel"]),
        ))?;
        let trimmed = out.strip_suffix(b"\n").unwrap_or(&out);
        Ok(PathBuf::from(os_from_bytes(trimmed)))
    }

    /// The top-level folder and the Git directory of the current directory for the knowledge
    /// base path, both from one discovery without the caller's Git environment, with symlinks
    /// resolved. A path with a line break in it fails to resolve.
    pub fn isolated_location() -> Result<(PathBuf, PathBuf), String> {
        let out = run_command(isolated_command(
            None,
            &os_args(&["rev-parse", "--show-toplevel", "--absolute-git-dir"]),
        ))?;
        let text = out.strip_suffix(b"\n").unwrap_or(&out);
        let mut lines = text.splitn(2, |&b| b == b'\n');
        let (Some(top), Some(git_dir)) = (lines.next(), lines.next()) else {
            return Err("Git printed no Git directory".to_owned());
        };
        Ok((resolved(top)?, resolved(git_dir)?))
    }

    /// The Git directory of the repository this value reads, with symlinks resolved.
    pub fn absolute_git_dir(&self) -> Result<PathBuf, String> {
        let out = self.run(&os_args(&["rev-parse", "--absolute-git-dir"]))?;
        resolved(&out)
    }

    /// The work tree that contains `dir`, or `None` when `dir` is in no repository. Any other
    /// Git failure is an error, so a caller guarding private files fails closed.
    pub fn work_tree_of(dir: &Path) -> Result<Option<PathBuf>, String> {
        let output = output_of(guard_command(
            dir,
            &os_args(&["rev-parse", "--show-toplevel"]),
        ))?;
        if output.status.success() {
            let out = output.stdout;
            let trimmed = out.strip_suffix(b"\n").unwrap_or(&out);
            return Ok(Some(PathBuf::from(os_from_bytes(trimmed))));
        }
        let stderr = String::from_utf8_lossy(&output.stderr);
        if stderr.contains("not a git repository") {
            return Ok(None);
        }
        Err(git_error(&stderr))
    }

    /// Whether Git ignores `path` in the work tree at `top`. A tracked path is not ignored.
    pub fn is_ignored(top: &Path, path: &Path) -> Result<bool, String> {
        let mut args = os_args(&["check-ignore", "-q", "--"]);
        args.push(path.as_os_str().to_owned());
        let output = output_of(guard_command(top, &args))?;
        match output.status.code() {
            Some(0) => Ok(true),
            Some(1) => Ok(false),
            _ => Err(git_error(&String::from_utf8_lossy(&output.stderr))),
        }
    }

    /// Whether the index of the work tree at `top` tracks anything at or below `path`.
    pub fn tracks_any(top: &Path, path: &Path) -> Result<bool, String> {
        let mut args = os_args(&["ls-files", "-z", "--"]);
        args.push(path.as_os_str().to_owned());
        let output = output_of(guard_command(top, &args))?;
        if !output.status.success() {
            return Err(git_error(&String::from_utf8_lossy(&output.stderr)));
        }
        Ok(!output.stdout.is_empty())
    }

    /// Commit id for a ref name.
    pub fn rev(&self, name: &OsStr) -> Result<String, String> {
        let out = self.run(&rev_args(name))?;
        Ok(String::from_utf8_lossy(&out).trim().to_owned())
    }

    pub fn is_shallow(&self) -> Result<bool, String> {
        let out = self.run(&os_args(&["rev-parse", "--is-shallow-repository"]))?;
        Ok(out.trim_ascii() == b"true")
    }

    pub fn untracked_count(&self) -> Result<usize, String> {
        let out = self.run(&os_args(&[
            "ls-files",
            "--others",
            "--exclude-standard",
            "-z",
        ]))?;
        Ok(split_nul(&out).len())
    }

    /// All best common ancestors of two commits.
    pub fn merge_bases(&self, tip: &str, head: &str) -> Result<Vec<String>, String> {
        let out = self.run(&os_args(&["merge-base", "--all", tip, head]))?;
        Ok(String::from_utf8_lossy(&out)
            .split_ascii_whitespace()
            .map(str::to_owned)
            .collect())
    }

    /// Every `remote.<name>.url` and `remote.<name>.pushurl` value, as configured (no
    /// `insteadOf` rewriting). No remote is an empty list.
    pub fn remote_urls(&self) -> Result<Vec<String>, String> {
        let args = os_args(&["config", "-z", "--get-regexp", REMOTE_URL_KEYS]);
        let output = output_of(self.cmd(&args))?;
        match output.status.code() {
            Some(0) => Ok(parse_remote_urls(&output.stdout)),
            // `--get-regexp` exits 1 when no key matches.
            Some(1) if output.stdout.is_empty() => Ok(Vec::new()),
            _ => Err(git_error(&String::from_utf8_lossy(&output.stderr))),
        }
    }

    /// Every `remote.<name>.url` and `remote.<name>.pushurl`, as configured, each marked as
    /// a fetch or a push URL.
    pub fn remote_entries(&self) -> Result<Vec<RemoteUrl>, String> {
        let args = os_args(&["config", "-z", "--get-regexp", REMOTE_URL_KEYS]);
        let output = output_of(self.cmd(&args))?;
        match output.status.code() {
            Some(0) => Ok(parse_remote_entries(&output.stdout)),
            Some(1) if output.stdout.is_empty() => Ok(Vec::new()),
            _ => Err(git_error(&String::from_utf8_lossy(&output.stderr))),
        }
    }

    /// The URLs `git` would use for `remote`, with `url.<base>.insteadOf` and
    /// `pushInsteadOf` applied: the fetch URLs, or with `push` the push URLs.
    pub fn resolved_urls(&self, remote: &str, push: bool) -> Result<Vec<String>, String> {
        let mut args = os_args(&["remote", "get-url", "--all"]);
        if push {
            args.push(OsString::from("--push"));
        }
        args.push(OsString::from("--"));
        args.push(OsString::from(remote));
        Ok(String::from_utf8_lossy(&self.run(&args)?)
            .lines()
            .map(str::to_owned)
            .collect())
    }

    /// The names `git remote` lists: every remote with a `remote.<name>` key in the config.
    pub fn remote_names(&self) -> Result<Vec<String>, String> {
        Ok(String::from_utf8_lossy(&self.run(&os_args(&["remote"]))?)
            .lines()
            .map(str::to_owned)
            .collect())
    }

    /// Whether `.git/remotes` or `.git/branches` holds a file. Git still reads those legacy
    /// remote definitions, and `git remote` does not list them.
    pub fn has_legacy_remote_files(&self) -> Result<bool, String> {
        for name in ["remotes", "branches"] {
            let out = self.run(&os_args(&["rev-parse", "--git-path", name]))?;
            let relative = PathBuf::from(os_from_bytes(out.strip_suffix(b"\n").unwrap_or(&out)));
            let Ok(mut entries) = std::fs::read_dir(self.dir().join(relative)) else {
                continue;
            };
            if entries.next().is_some() {
                return Ok(true);
            }
        }
        Ok(false)
    }

    /// Whether the repository has a `info/grafts` file, which can fake ancestry and which
    /// `GIT_NO_REPLACE_OBJECTS` does not switch off in every Git version.
    pub fn has_grafts(&self) -> Result<bool, String> {
        let out = self.run(&os_args(&["rev-parse", "--git-path", "info/grafts"]))?;
        let relative = PathBuf::from(os_from_bytes(out.strip_suffix(b"\n").unwrap_or(&out)));
        Ok(self.dir().join(relative).exists())
    }

    /// Whether the repository has a non-empty `objects/info/alternates` file, which lets the
    /// commits and trees of another repository stand in; Git strips the environment variable
    /// for it but not the file.
    pub fn has_alternates(&self) -> Result<bool, String> {
        let out = self.run(&os_args(&[
            "rev-parse",
            "--git-path",
            "objects/info/alternates",
        ]))?;
        let relative = PathBuf::from(os_from_bytes(out.strip_suffix(b"\n").unwrap_or(&out)));
        match std::fs::metadata(self.dir().join(relative)) {
            Ok(meta) => Ok(meta.len() > 0),
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => Ok(false),
            Err(err) => Err(format!("cannot check objects/info/alternates: {err}")),
        }
    }

    /// `(remote name, refspec)` for every `remote.<name>.fetch` value.
    pub fn fetch_refspecs(&self) -> Result<Vec<(String, String)>, String> {
        let args = os_args(&["config", "-z", "--get-regexp", REMOTE_FETCH_KEYS]);
        let output = output_of(self.cmd(&args))?;
        match output.status.code() {
            Some(0) => Ok(parse_fetch_refspecs(&output.stdout)),
            Some(1) if output.stdout.is_empty() => Ok(Vec::new()),
            _ => Err(git_error(&String::from_utf8_lossy(&output.stderr))),
        }
    }

    /// The ref `refs/remotes/<remote>/HEAD` points to, or `None` when it is missing or not a
    /// symbolic ref.
    pub fn remote_head_target(&self, remote: &str) -> Result<Option<String>, String> {
        let args = os_args(&[
            "symbolic-ref",
            "--quiet",
            &format!("refs/remotes/{remote}/HEAD"),
        ]);
        let output = output_of(self.cmd(&args))?;
        match output.status.code() {
            Some(0) => Ok(Some(
                String::from_utf8_lossy(&output.stdout).trim().to_owned(),
            )),
            Some(1) => Ok(None),
            _ => Err(git_error(&String::from_utf8_lossy(&output.stderr))),
        }
    }

    /// The commit a ref name points to, or `None` when there is no such ref.
    pub fn resolve_commit(&self, name: &str) -> Result<Option<String>, String> {
        let args = os_args(&[
            "rev-parse",
            "--verify",
            "--quiet",
            "--end-of-options",
            &format!("{name}^{{commit}}"),
        ]);
        let output = output_of(self.cmd(&args))?;
        match output.status.code() {
            Some(0) => Ok(Some(
                String::from_utf8_lossy(&output.stdout).trim().to_owned(),
            )),
            Some(1) => Ok(None),
            _ => Err(git_error(&String::from_utf8_lossy(&output.stderr))),
        }
    }

    /// The merge base of two commits, or `None` when their histories are unrelated.
    pub fn merge_base(&self, a: &str, b: &str) -> Result<Option<String>, String> {
        let output = output_of(self.cmd(&os_args(&["merge-base", a, b])))?;
        match output.status.code() {
            Some(0) => Ok(Some(
                String::from_utf8_lossy(&output.stdout).trim().to_owned(),
            )),
            Some(1) => Ok(None),
            _ => Err(git_error(&String::from_utf8_lossy(&output.stderr))),
        }
    }

    /// Whether `ancestor` is `descendant` or reachable from it.
    pub fn is_ancestor(&self, ancestor: &str, descendant: &str) -> Result<bool, String> {
        let args = os_args(&["merge-base", "--is-ancestor", ancestor, descendant]);
        let output = output_of(self.cmd(&args))?;
        match output.status.code() {
            Some(0) => Ok(true),
            Some(1) => Ok(false),
            _ => Err(git_error(&String::from_utf8_lossy(&output.stderr))),
        }
    }

    /// Whether a file in the tree of `commit` contains the fixed string `text`.
    pub fn grep_finds(&self, commit: &str, text: &str) -> Result<bool, String> {
        let output = output_of(self.cmd(&grep_args(commit, text)))?;
        match output.status.code() {
            Some(0) => Ok(true),
            Some(1) => Ok(false),
            _ => Err(git_error(&String::from_utf8_lossy(&output.stderr))),
        }
    }

    /// The files in the tree of `commit` that contain the fixed string `text`.
    pub fn grep_files(&self, commit: &str, text: &str) -> Result<Vec<RepoPath>, String> {
        let output = output_of(self.cmd(&grep_files_args(commit, text)))?;
        match output.status.code() {
            // Each entry is `<commit>:<path>`; an entry without that prefix is dropped.
            Some(0) => Ok(split_nul(&output.stdout)
                .into_iter()
                .filter_map(|entry| {
                    let rest = entry.as_bytes().strip_prefix(commit.as_bytes())?;
                    Some(RepoPath::from_bytes(rest.strip_prefix(b":")?))
                })
                .collect()),
            Some(1) => Ok(Vec::new()),
            _ => Err(git_error(&String::from_utf8_lossy(&output.stderr))),
        }
    }

    pub fn changed(&self, diff: &[OsString]) -> Result<Vec<RepoPath>, String> {
        Ok(split_nul(&self.run(&changed_args(diff))?))
    }

    /// The changed line ranges of one file between the sides of `diff`.
    pub fn edits(&self, diff: &[OsString], path: &RepoPath) -> Result<Edits, String> {
        Ok(parse_hunks(&self.run(&edits_args(diff, path))?))
    }

    /// `<short id> <date>` of the newest commits at or before `old` that touched `paths`.
    pub fn prior_commits(&self, old: &str, paths: &[RepoPath]) -> Result<Vec<String>, String> {
        let out = self.run(&log_args(old, paths))?;
        Ok(String::from_utf8_lossy(&out)
            .split_terminator('\n')
            .map(str::to_owned)
            .collect())
    }

    /// The newest commits at or before `old` that touched `paths` and whose message names a
    /// revert, rollback, incident or hotfix, newest first. Only `REVERT_SCAN` commits are read.
    pub fn prior_reverts(&self, old: &str, paths: &[RepoPath]) -> Result<Vec<Revert>, String> {
        parse_reverts(&self.run(&revert_log_args(old, paths))?)
    }

    /// Regular files with blob ids: the index for `WORKTREE` and `INDEX`, a tree for a commit.
    pub fn inventory(&self, commit: Option<&str>) -> Result<Vec<(RepoPath, String)>, String> {
        match commit {
            None => parse_inventory(&self.run(&os_args(&["ls-files", "--stage", "-z"]))?, true),
            Some(sha) => {
                parse_inventory(&self.run(&os_args(&["ls-tree", "-r", "-z", sha]))?, false)
            }
        }
    }
}

/// The path of one line of Git output, with symlinks resolved.
fn resolved(out: &[u8]) -> Result<PathBuf, String> {
    let path = PathBuf::from(os_from_bytes(out.strip_suffix(b"\n").unwrap_or(out)));
    path.canonicalize()
        .map_err(|err| format!("Cannot resolve {}: {err}", path.display()))
}
