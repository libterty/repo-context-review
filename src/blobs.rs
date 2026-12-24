//! Reading file contents for scanning: blobs through one `git cat-file --batch` process, or
//! files of the working tree. Both enforce the size limit per file and the total budget, skip
//! binary content and decode as lossy UTF-8.

use std::fs::{File, Metadata};
use std::io::Read as _;
use std::path::{Path, PathBuf};

use crate::git::{Git, Object, ObjectStream};
use crate::output::Counter;
use crate::paths::{RepoPath, os_from_bytes};

/// Largest file that is scanned: exactly this many bytes are read, one more is `oversize`.
pub const LIMIT: usize = 512 * 1024;
/// Once this many bytes were scanned, later files count as `budget_skips`.
pub const BUDGET: usize = 32 * 1024 * 1024;

/// Where file contents come from.
pub enum Source<'a> {
    /// Tracked files on disk below this root, never following links.
    Worktree(&'a Path),
    /// Blobs of the index or of a commit, by object id.
    Objects(&'a Git),
}

/// Whether `path` is a regular file below `root`, with no link on the way (`root` itself and
/// everything above it are trusted).
pub fn is_plain_file(root: &Path, path: &RepoPath) -> bool {
    checked_file(root, path).is_some()
}

/// The full path and its `lstat` result when every segment is an ordinary directory or, for
/// the last one, a regular file.
fn checked_file(root: &Path, path: &RepoPath) -> Option<(PathBuf, Metadata)> {
    // Windows would open `aux` or `con.md` as a device instead of failing.
    if cfg!(windows) && path.has_device_segment() {
        return None;
    }
    let mut full = root.to_path_buf();
    let mut segments = path.as_bytes().split(|b| *b == b'/').peekable();
    while let Some(segment) = segments.next() {
        // Git never lists these; a hostile index must not walk out of the repository anyway.
        if segment.is_empty() || segment == b"." || segment == b".." {
            return None;
        }
        full.push(os_from_bytes(segment));
        let meta = std::fs::symlink_metadata(&full).ok()?;
        let kind = meta.file_type();
        let ok = if segments.peek().is_some() {
            kind.is_dir()
        } else {
            kind.is_file()
        };
        if kind.is_symlink() || !ok {
            return None;
        }
        if segments.peek().is_none() {
            return Some((full, meta));
        }
    }
    None
}

enum Read {
    Data(Vec<u8>),
    Oversize,
    MissingOrLink,
}

/// At most `LIMIT + 1` bytes of a plain file. The file is `lstat`ed first, and after opening
/// (which follows links) the handle must be that same file, so a link swapped in between is
/// refused instead of followed.
fn read_worktree(root: &Path, path: &RepoPath) -> Read {
    let Some((full, before)) = checked_file(root, path) else {
        return Read::MissingOrLink;
    };
    let Ok(file) = File::open(&full) else {
        return Read::MissingOrLink;
    };
    if !same_file(&file, &before) {
        return Read::MissingOrLink;
    }
    let mut data = Vec::new();
    match file.take(LIMIT as u64 + 1).read_to_end(&mut data) {
        Ok(_) if data.len() > LIMIT => Read::Oversize,
        Ok(_) => Read::Data(data),
        Err(_) => Read::MissingOrLink,
    }
}

/// At most `LIMIT` bytes of a blob. `stream` is started here, on the first blob that is really
/// requested.
fn read_object(stream: &mut Option<ObjectStream>, git: &Git, id: &str) -> Result<Read, String> {
    if stream.is_none() {
        *stream = Some(git.object_stream()?);
    }
    match stream.as_mut() {
        Some(stream) => match stream.blob(id, LIMIT)? {
            Object::Blob(data) => Ok(Read::Data(data)),
            Object::Oversize => Ok(Read::Oversize),
        },
        None => Err("Git failed: no object stream".to_owned()),
    }
}

#[cfg(unix)]
fn same_file(file: &File, before: &Metadata) -> bool {
    use std::os::unix::fs::MetadataExt;
    file.metadata()
        .is_ok_and(|now| now.dev() == before.dev() && now.ino() == before.ino())
}

// Windows exposes no stable file id in std. The segment checks above are all there is.
#[cfg(not(unix))]
fn same_file(file: &File, _before: &Metadata) -> bool {
    file.metadata().is_ok_and(|now| now.is_file())
}

/// Calls `visit` for every file that can be scanned, in order, counting the rest in `stats`:
/// `missing_or_link` (working tree), `oversize`, `binary`, `budget_skips`, plus `bytes` and
/// `scanned` for files that were read. A missing Git object stops the scan with an error.
pub fn scan<'a, I, F>(
    source: &Source<'_>,
    items: I,
    stats: &mut Counter,
    mut visit: F,
) -> Result<(), String>
where
    I: IntoIterator<Item = (&'a RepoPath, &'a str)>,
    F: FnMut(&RepoPath, &str, &mut Counter),
{
    // Started on the first blob that is really requested.
    let mut stream: Option<ObjectStream> = None;
    for (path, id) in items {
        if stats.get("bytes") >= BUDGET {
            stats.add("budget_skips", 1);
            continue;
        }
        let read = match source {
            Source::Worktree(root) => read_worktree(root, path),
            Source::Objects(git) => read_object(&mut stream, git, id)?,
        };
        let data = match read {
            Read::MissingOrLink => {
                stats.add("missing_or_link", 1);
                continue;
            }
            Read::Oversize => {
                stats.add("oversize", 1);
                continue;
            }
            Read::Data(data) => data,
        };
        if data.contains(&0) {
            stats.add("binary", 1);
            continue;
        }
        stats.add("bytes", data.len());
        stats.add("scanned", 1);
        visit(path, &String::from_utf8_lossy(&data), stats);
    }
    Ok(())
}
