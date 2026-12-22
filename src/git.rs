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

    pub fn changed(&self, diff: &[OsString]) -> Result<Vec<RepoPath>, String> {
        Ok(split_nul(&self.run(&changed_args(diff))?))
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
}
