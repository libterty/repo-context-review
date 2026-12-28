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

use crate::paths::{RepoPath, os_from_bytes};

pub use command::{
    ENV, PREFIX, REVERT_SCAN, changed_args, command, edits_args, full_args, grep_args,
    grep_files_args, literal_pathspec, log_args, rev_args, revert_log_args, run,
};
use command::{git_error, guard_command, os_args, output_of, spawn_piped};
pub use objects::{Object, ObjectStream};
pub use parse::{
    Edits, REMOTE_FETCH_KEYS, REMOTE_URL_KEYS, RemoteUrl, Revert, Span, UNMERGED,
    parse_fetch_destinations, parse_hunks, parse_inventory, parse_remote_entries,
    parse_remote_urls, parse_reverts, split_nul,
};

/// Calls git inside one repository root, or in the current directory for the first lookup.
pub struct Git {
    dir: Option<PathBuf>,
}

impl Git {
    pub fn at(root: PathBuf) -> Git {
        Git { dir: Some(root) }
    }

    fn run(&self, args: &[OsString]) -> Result<Vec<u8>, String> {
        run(self.dir.as_deref(), args)
    }

    /// The repository root, or `.` when this value was made without one.
    pub fn dir(&self) -> &Path {
        self.dir.as_deref().unwrap_or(Path::new("."))
    }

    /// Starts `git cat-file --batch`, which answers one object id per request.
    pub fn object_stream(&self) -> Result<ObjectStream, String> {
        let mut child = spawn_piped(command(
            self.dir.as_deref(),
            &os_args(&["cat-file", "--batch"]),
        ))?;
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
        let output = output_of(command(self.dir.as_deref(), &args))?;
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
        let output = output_of(command(self.dir.as_deref(), &args))?;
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

    /// Whether `commit` is an ancestor of, or the same as, a remote-tracking ref that one of
    /// the `remotes` fetches into, as of the last fetch or push. Reads local refs only.
    ///
    /// The refs of a remote are the destinations of its fetch refspecs, not a name prefix. A
    /// remote counts as none when another remote is named below it (`origin/fork` below
    /// `origin`) or fetches into overlapping refs, because then a ref in that range may
    /// come from the other remote.
    pub fn in_remote_tracking(&self, commit: &str, remotes: &[&str]) -> Result<bool, String> {
        let names = String::from_utf8_lossy(&self.run(&os_args(&["remote"]))?).into_owned();
        let output = output_of(command(
            self.dir.as_deref(),
            &os_args(&["config", "-z", "--get-regexp", REMOTE_FETCH_KEYS]),
        ))?;
        let fetched = match output.status.code() {
            Some(0) => parse_fetch_destinations(&output.stdout),
            Some(1) if output.stdout.is_empty() => Vec::new(),
            _ => return Err(git_error(&String::from_utf8_lossy(&output.stderr))),
        };
        for remote in remotes {
            let below = format!("{remote}/");
            if names.lines().any(|other| other.starts_with(&below)) {
                continue;
            }
            let own: Vec<&str> = fetched
                .iter()
                .filter(|(name, _)| name == remote)
                .map(|(_, dest)| dest.as_str())
                .collect();
            let shared = fetched.iter().any(|(name, other)| {
                name != remote
                    && own
                        .iter()
                        .any(|mine| mine.starts_with(other.as_str()) || other.starts_with(mine))
            });
            if shared {
                continue;
            }
            for dest in own {
                let out = self.run(&os_args(&[
                    "for-each-ref",
                    "--count=1",
                    "--format=%(refname)",
                    &format!("--contains={commit}"),
                    dest,
                ]))?;
                if !out.trim_ascii().is_empty() {
                    return Ok(true);
                }
            }
        }
        Ok(false)
    }

    /// Whether a file in the tree of `commit` contains the fixed string `text`.
    pub fn grep_finds(&self, commit: &str, text: &str) -> Result<bool, String> {
        let output = output_of(command(self.dir.as_deref(), &grep_args(commit, text)))?;
        match output.status.code() {
            Some(0) => Ok(true),
            Some(1) => Ok(false),
            _ => Err(git_error(&String::from_utf8_lossy(&output.stderr))),
        }
    }

    /// The files in the tree of `commit` that contain the fixed string `text`.
    pub fn grep_files(&self, commit: &str, text: &str) -> Result<Vec<RepoPath>, String> {
        let output = output_of(command(self.dir.as_deref(), &grep_files_args(commit, text)))?;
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
