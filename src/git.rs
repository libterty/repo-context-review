//! The only module that spawns a process. Every call goes through `command`, so the fixed
//! hardening prefix, the environment, the working directory and the argument order live in one
//! place. Arguments are `OsString`s handed straight to the process: no shell, no joining.
//!
//! Program lookup: `Command::new("git")` is resolved by std. Its documentation lists the search
//! order on Windows as the child's PATH if set explicitly, the directory of the current executable,
//! the system directory, the Windows directory, then the parent's PATH. The working directory
//! and the repository are not on that list. tests/hostile_input.rs locks this in on Windows.

use std::ffi::{OsStr, OsString};
use std::io::{self, BufRead, BufReader, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};
use std::sync::LazyLock;

use crate::paths::{RepoPath, os_from_bytes};

/// Settings that stop repository configuration from starting helpers or rewriting files.
pub const PREFIX: [&str; 10] = [
    "--no-pager",
    "--no-optional-locks",
    "-c",
    "core.fsmonitor=false",
    "-c",
    "core.untrackedCache=false",
    "-c",
    "diff.renames=false",
    "-c",
    "log.showSignature=false",
];
pub const ENV: [(&str, &str); 3] = [
    ("GIT_NO_LAZY_FETCH", "1"),
    ("GIT_TERMINAL_PROMPT", "0"),
    ("GIT_PAGER", "cat"),
];
pub const UNMERGED: &str = "Unmerged index. Review explicit committed refs instead.";
const MALFORMED: &str = "Malformed git output.";
const STDERR_CHARS: usize = 400;

/// The fixed prefix followed by `args`.
pub fn full_args(args: &[OsString]) -> Vec<OsString> {
    PREFIX
        .iter()
        .map(OsString::from)
        .chain(args.iter().cloned())
        .collect()
}

/// Resolves `name` to a commit id. `--end-of-options` keeps a name like `--output=x` a ref.
pub fn rev_args(name: &OsStr) -> Vec<OsString> {
    let mut spec = name.to_os_string();
    spec.push("^{commit}");
    vec![
        "rev-parse".into(),
        "--verify".into(),
        "--end-of-options".into(),
        spec,
    ]
}

/// `git diff --name-only -z` for `diff` (revisions or `--cached`), with no external diff driver,
/// text conversion, colors or rename detection.
pub fn changed_args(diff: &[OsString]) -> Vec<OsString> {
    let fixed = [
        "diff",
        "--no-ext-diff",
        "--no-textconv",
        "--no-color",
        "--no-renames",
        "--name-only",
        "-z",
    ];
    fixed
        .iter()
        .map(OsString::from)
        .chain(diff.iter().cloned())
        .chain([OsString::from("--")])
        .collect()
}

/// `git diff -U0` of one file for `diff` (revisions or `--cached`).
pub fn edits_args(diff: &[OsString], path: &RepoPath) -> Vec<OsString> {
    let fixed = [
        "diff",
        "--no-ext-diff",
        "--no-textconv",
        "--no-color",
        "--no-renames",
        "-U0",
    ];
    fixed
        .iter()
        .map(OsString::from)
        .chain(diff.iter().cloned())
        .chain([OsString::from("--"), literal_pathspec(path.as_bytes())])
        .collect()
}

/// `git log` of the newest six commits at or before `old` that touched any of `paths`.
pub fn log_args(old: &str, paths: &[RepoPath]) -> Vec<OsString> {
    let fixed = [
        "log",
        "-6",
        "--format=%h %cs",
        "--end-of-options",
        old,
        "--",
    ];
    fixed
        .iter()
        .map(OsString::from)
        .chain(paths.iter().map(|path| literal_pathspec(path.as_bytes())))
        .collect()
}

/// How many of the newest commits that touched the changed paths are searched for revert and
/// incident words. A longer history is not searched further back.
pub const REVERT_SCAN: usize = 1000;

/// `git log` of the newest `REVERT_SCAN` commits at or before `old` that touched any of
/// `paths`: short ID, committer date and full message, separated by U+001F, one commit per NUL.
pub fn revert_log_args(old: &str, paths: &[RepoPath]) -> Vec<OsString> {
    let fixed = [
        "log",
        &format!("-{REVERT_SCAN}"),
        "-z",
        "--format=%h%x1f%cs%x1f%B",
        "--end-of-options",
        old,
        "--",
    ]
    .map(OsString::from);
    fixed
        .into_iter()
        .chain(paths.iter().map(|path| literal_pathspec(path.as_bytes())))
        .collect()
}

/// A commit whose message names a revert or an incident: `[short id, date, match]`, where the
/// match is the word or phrase found first, lowercased.
pub type Revert = (String, String, String);

/// Whole words only, any case: `hotfixes`, `reverted` and `_rollback_` do not match, so a
/// message that names a `hotfixes/` branch or a `001_rollback_users` file is not listed. A
/// `hotfix/x` branch or a `rollback.sql` file still is; the Agent reads each commit.
#[allow(clippy::expect_used)] // A literal pattern; the revert tests exercise it.
static REVERT_WORD: LazyLock<regex::Regex> = LazyLock::new(|| {
    regex::Regex::new(r"(?i)\b(?:this reverts commit|revert|rollback|incident|hotfix)\b")
        .expect("literal pattern")
});

/// The commits in `revert_log_args` output whose message has a revert or incident word.
pub fn parse_reverts(out: &[u8]) -> Result<Vec<Revert>, String> {
    let text = String::from_utf8_lossy(out);
    let mut found = Vec::new();
    for record in text.split_terminator('\0') {
        let mut fields = record.splitn(3, '\u{1f}');
        let (Some(id), Some(date), Some(message)) = (fields.next(), fields.next(), fields.next())
        else {
            return Err(MALFORMED.to_owned());
        };
        if let Some(word) = REVERT_WORD.find(message) {
            found.push((id.to_owned(), date.to_owned(), word.as_str().to_lowercase()));
        }
    }
    Ok(found)
}

/// The regex for `git config --get-regexp` that selects `remote.<name>.url` and
/// `remote.<name>.pushurl`. `parse_remote_urls` checks each key again.
pub const REMOTE_URL_KEYS: &str = r"^remote\..+\.(url|pushurl)$";

/// The values of `remote.<name>.url` and `remote.<name>.pushurl` in `git config -z
/// --get-regexp` output (`key\nvalue\0` per entry). Any other key, such as
/// `remote.<name>.fetchurl`, is skipped.
pub fn parse_remote_urls(out: &[u8]) -> Vec<String> {
    out.split(|byte| *byte == 0)
        .filter_map(|entry| {
            let newline = entry.iter().position(|byte| *byte == b'\n')?;
            let key = entry.get(..newline)?.to_ascii_lowercase();
            let name = key.strip_prefix(b"remote.")?;
            let remote = name
                .strip_suffix(b".url")
                .or_else(|| name.strip_suffix(b".pushurl"))?;
            if remote.is_empty() {
                return None;
            }
            let value = entry.get(newline + 1..)?;
            Some(String::from_utf8_lossy(value).into_owned())
        })
        .collect()
}

/// A pathspec that matches exactly this path: no glob, no magic.
pub fn literal_pathspec(path: &[u8]) -> OsString {
    let mut spec = b":(literal)".to_vec();
    spec.extend_from_slice(path);
    os_from_bytes(&spec)
}

/// The one place a process is created. `dir` is the working directory; the tool never `chdir`s.
#[allow(clippy::disallowed_methods)] // git.rs is the single module allowed to spawn git.
pub fn command(dir: Option<&Path>, args: &[OsString]) -> Command {
    let mut cmd = Command::new("git");
    cmd.args(full_args(args));
    for (key, value) in ENV {
        cmd.env(key, value);
    }
    if let Some(dir) = dir {
        cmd.current_dir(dir);
    }
    cmd.stdin(Stdio::null());
    cmd
}

/// Runs git and returns stdout. A failure carries the first 400 characters of stderr.
pub fn run(dir: Option<&Path>, args: &[OsString]) -> Result<Vec<u8>, String> {
    let output = command(dir, args)
        .output()
        .map_err(|err| format!("Git failed: {err}"))?;
    if output.status.success() {
        return Ok(output.stdout);
    }
    let stderr = String::from_utf8_lossy(&output.stderr);
    let shown: String = stderr.chars().take(STDERR_CHARS).collect();
    Err(format!("Git failed: {shown}"))
}

/// Variables that point Git at another repository. A caller asking which repository holds a
/// path must not inherit them, for example from a hook or `git rebase --exec`.
const REDIRECTS: [&str; 7] = [
    "GIT_DIR",
    "GIT_WORK_TREE",
    "GIT_INDEX_FILE",
    "GIT_COMMON_DIR",
    "GIT_OBJECT_DIRECTORY",
    "GIT_ALTERNATE_OBJECT_DIRECTORIES",
    "GIT_NAMESPACE",
];

/// `command` for the checks that guard private files: no inherited repository, and English
/// messages so "not a git repository" is recognised under any locale.
fn guard_command(dir: &Path, args: &[OsString]) -> Command {
    let mut cmd = command(Some(dir), args);
    for key in REDIRECTS {
        cmd.env_remove(key);
    }
    cmd.env("LC_ALL", "C");
    cmd
}

fn git_error(stderr: &str) -> String {
    let shown: String = stderr.chars().take(STDERR_CHARS).collect();
    format!("Git failed: {shown}")
}

fn os_args(parts: &[&str]) -> Vec<OsString> {
    parts.iter().map(OsString::from).collect()
}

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
        let mut cmd = command(self.dir.as_deref(), &os_args(&["cat-file", "--batch"]));
        cmd.stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null());
        let mut child = cmd.spawn().map_err(|err| format!("Git failed: {err}"))?;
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
        let output = guard_command(dir, &os_args(&["rev-parse", "--show-toplevel"]))
            .output()
            .map_err(|err| format!("Git failed: {err}"))?;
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
        let output = guard_command(top, &args)
            .output()
            .map_err(|err| format!("Git failed: {err}"))?;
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
        let output = guard_command(top, &args)
            .output()
            .map_err(|err| format!("Git failed: {err}"))?;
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
        let output = command(self.dir.as_deref(), &args)
            .output()
            .map_err(|err| format!("Git failed: {err}"))?;
        match output.status.code() {
            Some(0) => Ok(parse_remote_urls(&output.stdout)),
            // `--get-regexp` exits 1 when no key matches.
            Some(1) if output.stdout.is_empty() => Ok(Vec::new()),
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

/// One changed line range `(first, last)`, 1-based and inclusive.
pub type Span = (u64, u64);

/// The changed line ranges of one file: `old` on the base side, `new` on the head side.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Edits {
    pub old: Vec<Span>,
    pub new: Vec<Span>,
}

impl Edits {
    /// At most this many ranges per side are listed in the report.
    pub const SHOWN: usize = 10;

    /// `[old, new]` as reported: the first `SHOWN` ranges of each side.
    pub fn shown(&self) -> [Vec<Span>; 2] {
        [&self.old, &self.new].map(|side| side.iter().take(Self::SHOWN).copied().collect())
    }
}

#[allow(clippy::expect_used)] // A literal pattern; the hunk tests exercise it.
static HUNK: LazyLock<regex::bytes::Regex> = LazyLock::new(|| {
    regex::bytes::Regex::new(
        r"(?m)^@@ -((?-u:\d)+)(?:,((?-u:\d)+))? \+((?-u:\d)+)(?:,((?-u:\d)+))? @@",
    )
    .expect("literal pattern")
});

/// The digits of one header number; `missing` when the header leaves it out, `None` when it
/// does not fit a `u32`.
fn number(digits: Option<regex::bytes::Match<'_>>, missing: u32) -> Option<u32> {
    let Some(digits) = digits else {
        return Some(missing);
    };
    std::str::from_utf8(digits.as_bytes()).ok()?.parse().ok()
}

/// Ranges from the `@@` headers of a `-U0` patch. A header without a count means one line. A
/// side with a count of 0 (pure insertion or deletion) has no lines and is left out; a hunk with
/// a number beyond `u32` is skipped.
pub fn parse_hunks(patch: &[u8]) -> Edits {
    let mut edits = Edits::default();
    for header in HUNK.captures_iter(patch) {
        let (Some(old_start), Some(old_count), Some(new_start), Some(new_count)) = (
            number(header.get(1), 0),
            number(header.get(2), 1),
            number(header.get(3), 0),
            number(header.get(4), 1),
        ) else {
            continue;
        };
        for (side, start, count) in [
            (&mut edits.old, old_start, old_count),
            (&mut edits.new, new_start, new_count),
        ] {
            if count > 0 {
                let (start, count) = (u64::from(start), u64::from(count));
                side.push((start, start + count - 1));
            }
        }
    }
    edits
}

const MISSING_OBJECT: &str = "Missing Git object. Check snapshot availability.";
const TRUNCATED_OBJECT: &str = "Truncated Git object";

/// What one `cat-file --batch` request returned.
#[derive(Debug, PartialEq, Eq)]
pub enum Object {
    Blob(Vec<u8>),
    /// Bigger than the limit; its content was read past, not kept.
    Oversize,
}

/// One running `git cat-file --batch`. Requests and replies alternate, so nothing is ever left
/// unread in the pipe; dropping the stream closes both pipes and reaps the process.
pub struct ObjectStream {
    child: Child,
    stdin: Option<ChildStdin>,
    stdout: Option<BufReader<ChildStdout>>,
}

impl ObjectStream {
    /// The blob `id`, or `Oversize` when it is bigger than `limit` bytes (the stream then stays
    /// aligned for the next request). Anything that is not a blob is an error.
    pub fn blob(&mut self, id: &str, limit: usize) -> Result<Object, String> {
        let (Some(stdin), Some(stdout)) = (self.stdin.as_mut(), self.stdout.as_mut()) else {
            return Err(TRUNCATED_OBJECT.to_owned());
        };
        stdin
            .write_all(id.as_bytes())
            .and_then(|()| stdin.write_all(b"\n"))
            .and_then(|()| stdin.flush())
            .map_err(|err| format!("Git failed: {err}"))?;
        let mut header = Vec::new();
        stdout
            .read_until(b'\n', &mut header)
            .map_err(|err| format!("Git failed: {err}"))?;
        let size = parse_blob_header(&header).ok_or(MISSING_OBJECT)?;
        if size > limit as u64 {
            // The content plus the newline git writes after it.
            let skipped = io::copy(
                &mut stdout.by_ref().take(size.saturating_add(1)),
                &mut io::sink(),
            )
            .map_err(|err| format!("Git failed: {err}"))?;
            return if skipped == size.saturating_add(1) {
                Ok(Object::Oversize)
            } else {
                Err(TRUNCATED_OBJECT.to_owned())
            };
        }
        let mut data = vec![0; usize::try_from(size).map_err(|_| TRUNCATED_OBJECT)?];
        stdout
            .read_exact(&mut data)
            .map_err(|_| TRUNCATED_OBJECT.to_owned())?;
        let mut newline = [0u8; 1];
        match stdout.read_exact(&mut newline) {
            Ok(()) if newline == *b"\n" => Ok(Object::Blob(data)),
            _ => Err(TRUNCATED_OBJECT.to_owned()),
        }
    }
}

impl Drop for ObjectStream {
    fn drop(&mut self) {
        // Closing stdin ends git's loop; closing stdout first means a reply nobody reads cannot
        // block it.
        self.stdin.take();
        self.stdout.take();
        let _ = self.child.wait();
    }
}

/// `<id> blob <size>` gives the size; `<id> missing` and other types give `None`.
fn parse_blob_header(header: &[u8]) -> Option<u64> {
    let fields: Vec<&[u8]> = header
        .split(u8::is_ascii_whitespace)
        .filter(|field| !field.is_empty())
        .collect();
    let [_, b"blob", size] = fields.as_slice() else {
        return None;
    };
    std::str::from_utf8(size).ok()?.parse().ok()
}

/// Parses `ls-files --stage -z` (`cached`: `mode sha stage<TAB>name`) or `ls-tree -r -z`
/// (`mode type sha<TAB>name`). Keeps regular files (mode 100xxx), so symlinks and submodules drop out.
pub fn parse_inventory(data: &[u8], cached: bool) -> Result<Vec<(RepoPath, String)>, String> {
    let mut files = Vec::new();
    for item in data.split(|b| *b == 0).filter(|item| !item.is_empty()) {
        let (meta, name) = item
            .iter()
            .position(|b| *b == b'\t')
            .and_then(|at| Some((item.get(..at)?, item.get(at + 1..)?)))
            .ok_or(MALFORMED)?;
        let fields: Vec<&[u8]> = meta
            .split(u8::is_ascii_whitespace)
            .filter(|field| !field.is_empty())
            .collect();
        let [mode, middle, last] = fields.as_slice() else {
            return Err(MALFORMED.to_owned());
        };
        if cached && *last != b"0" {
            return Err(UNMERGED.to_owned());
        }
        if mode.starts_with(b"100") {
            let sha = if cached { middle } else { last };
            files.push((
                RepoPath::from_bytes(name),
                String::from_utf8_lossy(sha).into_owned(),
            ));
        }
    }
    Ok(files)
}

/// Splits `-z` output into paths, skipping empty entries.
pub fn split_nul(data: &[u8]) -> Vec<RepoPath> {
    data.split(|b| *b == 0)
        .filter(|item| !item.is_empty())
        .map(RepoPath::from_bytes)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn os(parts: &[&str]) -> Vec<OsString> {
        parts.iter().map(OsString::from).collect()
    }

    fn matched(message: &str) -> Option<String> {
        let out = format!("abc1234\u{1f}2026-01-02\u{1f}{message}\0");
        let found = parse_reverts(out.as_bytes()).expect("well formed");
        found.into_iter().next().map(|(_, _, word)| word)
    }

    #[test]
    fn revert_words_match_whole_words_in_any_case() {
        assert_eq!(
            matched("Revert \"x\"\n\nThis reverts commit abc.\n").as_deref(),
            Some("revert")
        );
        assert_eq!(
            matched("Undo x\n\nthis Reverts Commit abc.\n").as_deref(),
            Some("this reverts commit")
        );
        assert_eq!(matched("ROLLBACK the deploy").as_deref(), Some("rollback"));
        assert_eq!(
            matched("Fix\n\nSee incident #4.").as_deref(),
            Some("incident")
        );
        assert_eq!(matched("hotfix/cart: guard").as_deref(), Some("hotfix"));
        for quiet in [
            "Merge hotfixes/cart",
            "Add 001_rollback_users.sql",
            "Reverted the copy",
            "incidental cleanup",
            "Nothing to see",
        ] {
            assert_eq!(matched(quiet), None, "{quiet}");
        }
    }

    #[test]
    fn revert_log_output_keeps_the_order_and_rejects_bad_records() {
        let out = b"a1\x1f2026-01-03\x1fRevert y\n\0b2\x1f2026-01-02\x1fplain\n\0c3\x1f2026-01-01\x1fhotfix\n\0";
        let got = parse_reverts(out).expect("well formed");
        assert_eq!(
            got,
            vec![
                ("a1".into(), "2026-01-03".into(), "revert".into()),
                ("c3".into(), "2026-01-01".into(), "hotfix".into()),
            ]
        );
        assert_eq!(parse_reverts(b""), Ok(Vec::new()));
        assert!(parse_reverts(b"a1 no fields\0").is_err());
    }

    #[test]
    fn fixed_prefix_precedes_every_command() {
        let got = full_args(&os(&["status"]));
        assert_eq!(
            got,
            os(&[
                "--no-pager",
                "--no-optional-locks",
                "-c",
                "core.fsmonitor=false",
                "-c",
                "core.untrackedCache=false",
                "-c",
                "diff.renames=false",
                "-c",
                "log.showSignature=false",
                "status",
            ])
        );
    }

    #[test]
    fn environment_is_pinned() {
        assert_eq!(
            ENV,
            [
                ("GIT_NO_LAZY_FETCH", "1"),
                ("GIT_TERMINAL_PROMPT", "0"),
                ("GIT_PAGER", "cat")
            ]
        );
    }

    #[test]
    fn refs_come_after_end_of_options() {
        for name in [
            "main",
            "--output=pwned",
            "-x",
            "--upload-pack=touch pwned",
            "",
        ] {
            let got = rev_args(OsStr::new(name));
            assert_eq!(
                got,
                os(&[
                    "rev-parse",
                    "--verify",
                    "--end-of-options",
                    &format!("{name}^{{commit}}")
                ])
            );
        }
    }

    #[test]
    fn changed_files_are_listed_without_helpers_or_renames() {
        let got = changed_args(&os(&["--cached", "abc"]));
        assert_eq!(
            got,
            os(&[
                "diff",
                "--no-ext-diff",
                "--no-textconv",
                "--no-color",
                "--no-renames",
                "--name-only",
                "-z",
                "--cached",
                "abc",
                "--",
            ])
        );
    }

    #[test]
    fn pathspecs_are_literal() {
        assert_eq!(
            literal_pathspec(b"a b/:(glob)*"),
            OsString::from(":(literal)a b/:(glob)*")
        );
        assert_eq!(literal_pathspec(b"-x"), OsString::from(":(literal)-x"));
    }

    #[cfg(unix)]
    #[test]
    fn pathspecs_keep_raw_bytes() {
        use std::os::unix::ffi::OsStrExt;
        let got = literal_pathspec(b"\xff\n.py");
        assert_eq!(got.as_bytes(), b":(literal)\xff\n.py");
    }

    #[test]
    fn command_has_prefix_env_and_directory_and_no_shell() {
        let root = PathBuf::from("/some/root");
        let cmd = command(Some(&root), &os(&["rev-parse", "--is-shallow-repository"]));
        assert_eq!(cmd.get_program(), OsStr::new("git"));
        let args: Vec<&OsStr> = cmd.get_args().collect();
        let expected = full_args(&os(&["rev-parse", "--is-shallow-repository"]));
        assert_eq!(
            args,
            expected.iter().map(OsString::as_os_str).collect::<Vec<_>>()
        );
        assert_eq!(cmd.get_current_dir(), Some(root.as_path()));
        for (key, value) in ENV {
            let found = cmd.get_envs().find(|(k, _)| *k == OsStr::new(key));
            assert_eq!(
                found,
                Some((OsStr::new(key), Some(OsStr::new(value)))),
                "{key}"
            );
        }
        assert!(command(None, &[]).get_current_dir().is_none());
    }

    #[test]
    fn arguments_are_never_joined_or_interpreted() {
        let hostile = "a b; touch pwned $(x) `y`";
        let cmd = command(None, &os(&["diff", hostile]));
        assert_eq!(cmd.get_args().last(), Some(OsStr::new(hostile)));
    }

    #[test]
    fn index_inventory_lists_regular_files_with_blob_ids() {
        let data =
            b"100644 aaa 0\ta.py\x00100755 bbb 0\tb sh\x00120000 ccc 0\tlink\x00160000 ddd 0\tsub\0";
        let got = parse_inventory(data, true).expect("parse");
        let names: Vec<_> = got
            .iter()
            .map(|(p, s)| (p.display().into_owned(), s.clone()))
            .collect();
        assert_eq!(
            names,
            [
                ("a.py".to_owned(), "aaa".to_owned()),
                ("b sh".to_owned(), "bbb".to_owned())
            ]
        );
    }

    #[test]
    fn tree_inventory_reads_the_blob_id_from_the_last_field() {
        let data = b"100644 blob aaa\ta.py\x00040000 tree ttt\tdir\x00100644 blob bbb\tdir/x.py\0";
        let got = parse_inventory(data, false).expect("parse");
        let ids: Vec<_> = got.iter().map(|(_, s)| s.as_str()).collect();
        assert_eq!(ids, ["aaa", "bbb"]);
    }

    #[test]
    fn unmerged_entries_fail_for_the_index_only() {
        let data = b"100644 aaa 1\ta.py\x00100644 bbb 2\ta.py\0";
        assert_eq!(parse_inventory(data, true), Err(UNMERGED.to_owned()));
        // The same bytes read as a tree listing are not an index and are not checked for stages.
        assert!(parse_inventory(b"100644 blob 1\ta.py\0", false).is_ok());
    }

    #[test]
    fn inventory_keeps_odd_names_and_raw_bytes() {
        let data = b"100644 aaa 0\t\xff\n-:(glob).py\0";
        let got = parse_inventory(data, true).expect("parse");
        assert_eq!(got.len(), 1);
        assert_eq!(got[0].0.as_bytes(), b"\xff\n-:(glob).py");
    }

    #[test]
    fn only_url_and_pushurl_keys_are_read() {
        let out = b"remote.origin.url\ngit@example.com:o/r.git\0\
remote.up.pushurl\nhttps://example.com/o/s\0\
remote.my.mirror.url\nhttps://example.com/o/t\0\
remote.origin.fetchurl\nhttps://example.com/x/fetch\0\
remote.origin.proxyurl\nhttps://example.com/x/proxy\0\
remote..url\nhttps://example.com/x/empty\0";
        assert_eq!(
            parse_remote_urls(out),
            [
                "git@example.com:o/r.git",
                "https://example.com/o/s",
                "https://example.com/o/t"
            ]
        );
        assert!(parse_remote_urls(b"").is_empty());
        assert_eq!(REMOTE_URL_KEYS, r"^remote\..+\.(url|pushurl)$");
    }

    #[test]
    fn malformed_inventory_is_an_error_not_a_panic() {
        assert!(parse_inventory(b"garbage\0", true).is_err());
        assert!(parse_inventory(b"100644 aaa\ta.py\0", true).is_err());
        assert_eq!(parse_inventory(b"", true), Ok(vec![]));
    }

    #[test]
    fn blob_headers_must_be_three_fields_with_a_blob_type() {
        assert_eq!(parse_blob_header(b"abc blob 12\n"), Some(12));
        assert_eq!(parse_blob_header(b"abc blob 0\n"), Some(0));
        for bad in [
            &b"abc missing\n"[..],
            b"abc tree 12\n",
            b"abc blob\n",
            b"abc blob x\n",
            b"abc blob -1\n",
            b"abc blob 1 2\n",
            b"",
        ] {
            assert_eq!(parse_blob_header(bad), None, "{bad:?}");
        }
    }

    #[test]
    fn nul_separated_lists_skip_empty_entries() {
        let got = split_nul(b"a\0\0b c\0");
        let names: Vec<_> = got.iter().map(|p| p.display().into_owned()).collect();
        assert_eq!(names, ["a", "b c"]);
        assert!(split_nul(b"").is_empty());
    }

    fn spans(patch: &str) -> (Vec<Span>, Vec<Span>) {
        let edits = parse_hunks(patch.as_bytes());
        (edits.old, edits.new)
    }

    #[test]
    fn a_header_without_counts_is_one_line_on_each_side() {
        assert_eq!(spans("@@ -3 +3 @@\n-a\n+b\n"), (vec![(3, 3)], vec![(3, 3)]));
    }

    #[test]
    fn a_zero_count_leaves_that_side_out() {
        assert_eq!(spans("@@ -0,0 +1,3 @@\n"), (vec![], vec![(1, 3)]));
        assert_eq!(spans("@@ -5,2 +4,0 @@\n"), (vec![(5, 6)], vec![]));
    }

    #[test]
    fn several_hunks_keep_their_order() {
        let patch = "@@ -1,2 +1,2 @@\n-a\n-b\n+c\n+d\n@@ -10 +9,4 @@ fn context\n";
        assert_eq!(
            spans(patch),
            (vec![(1, 2), (10, 10)], vec![(1, 2), (9, 12)])
        );
    }

    #[test]
    fn headers_count_only_at_the_start_of_a_line() {
        let patch = "+@@ -9 +9 @@\n x @@ -8 +8 @@\n@@@ -7 +7 @@\n@@ -6 +6 @@\n";
        assert_eq!(spans(patch), (vec![(6, 6)], vec![(6, 6)]));
        assert_eq!(spans(""), (vec![], vec![]));
        assert_eq!(spans("@@ -1 +1\n@@ -2,x +2 @@\n"), (vec![], vec![]));
    }

    #[test]
    fn numbers_beyond_u32_skip_the_hunk_without_panicking() {
        let patch = "@@ -4294967296 +1 @@\n@@ -2 +2 @@\n@@ -3,4294967296 +3 @@\n\
                     @@ -4 +99999999999999999999999 @@\n@@ -5 +5 @@\n";
        assert_eq!(spans(patch), (vec![(2, 2), (5, 5)], vec![(2, 2), (5, 5)]));
        // The largest u32 is still a number, and the end of its range does not wrap.
        assert_eq!(
            spans("@@ -4294967295,4294967295 +1 @@\n").0,
            vec![(4_294_967_295, 8_589_934_589)]
        );
    }

    #[test]
    fn each_side_lists_at_most_ten_ranges_but_keeps_them_all() {
        let patch: String = (1..=12).map(|n| format!("@@ -{n} +{n},2 @@\n")).collect();
        let edits = parse_hunks(patch.as_bytes());
        assert_eq!((edits.old.len(), edits.new.len()), (12, 12));
        let [old, new] = edits.shown();
        assert_eq!((old.len(), new.len()), (10, 10));
        assert_eq!((old.first(), old.last()), (Some(&(1, 1)), Some(&(10, 10))));
        assert_eq!(new.last(), Some(&(10, 11)));
    }

    #[test]
    fn edits_ask_for_zero_context_of_one_literal_path() {
        let got = edits_args(
            &os(&["--cached", "abc"]),
            &RepoPath::from_bytes(b"-x :(glob)*"),
        );
        assert_eq!(
            got,
            os(&[
                "diff",
                "--no-ext-diff",
                "--no-textconv",
                "--no-color",
                "--no-renames",
                "-U0",
                "--cached",
                "abc",
                "--",
                ":(literal)-x :(glob)*",
            ])
        );
    }

    #[test]
    fn history_is_limited_to_six_commits_and_literal_paths() {
        let paths = [
            RepoPath::from_bytes(b"a.py"),
            RepoPath::from_bytes(b"--out=x"),
        ];
        assert_eq!(
            log_args("0123abc", &paths),
            os(&[
                "log",
                "-6",
                "--format=%h %cs",
                "--end-of-options",
                "0123abc",
                "--",
                ":(literal)a.py",
                ":(literal)--out=x",
            ])
        );
    }
}
