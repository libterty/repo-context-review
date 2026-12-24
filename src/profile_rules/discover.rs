//! Finds the profiles to match against the reviewed repository, read-only and without the
//! network. The binary installed at `<skill>/bin/` reads `<skill>/references/projects/
//! {public,secrets}/*/profile.md`. Any other binary, such as one run by `cargo run`, reads the
//! public profiles embedded at build time. Symlinks are refused at every level, and so are
//! files over `MAX_BYTES` or beyond the first `MAX_PROFILES`.

use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};

use crate::install::DOCS;

/// Profile files read per run; the rest, by path, are counted as unread.
pub const MAX_PROFILES: usize = 100;
/// Bytes per profile file.
pub const MAX_BYTES: u64 = 512 * 1024;

const PROJECTS: [&str; 2] = ["references", "projects"];
const GROUPS: [&str; 2] = ["public", "secrets"];
const FILE: &str = "profile.md";

/// A profile's name (its path relative to the skill, or the path given) and its text.
pub struct Loaded {
    pub name: String,
    pub text: String,
}

pub struct Found {
    /// `installed` or `embedded`.
    pub source: &'static str,
    pub profiles: Vec<Loaded>,
    /// Profiles skipped: a symlink, too large, not UTF-8, unreadable or over the count limit.
    pub unread: usize,
}

/// The profiles of the install this binary runs from, or the embedded ones.
pub fn discover() -> Found {
    match skill_root() {
        Some(root) => installed(&root),
        None => embedded(),
    }
}

/// The one profile named by `--profile`.
pub fn given(path: &Path) -> Result<Loaded, String> {
    let text = read_capped(path)
        .map_err(|reason| format!("Cannot read profile {}: {reason}", path.display()))?;
    Ok(Loaded {
        name: path.display().to_string(),
        text,
    })
}

/// `<skill>` when the running binary is `<skill>/bin/<name>` beside a `<skill>/SKILL.md`.
fn skill_root() -> Option<PathBuf> {
    let exe = fs::canonicalize(std::env::current_exe().ok()?).ok()?;
    let bin = exe.parent()?;
    if bin.file_name()? != "bin" {
        return None;
    }
    let root = bin.parent()?;
    let skill = fs::symlink_metadata(root.join("SKILL.md")).ok()?;
    skill.is_file().then(|| root.to_path_buf())
}

fn embedded() -> Found {
    let profiles = DOCS
        .iter()
        .filter(|(path, _)| path.starts_with("references/projects/") && path.ends_with(FILE))
        .filter_map(|(path, bytes)| {
            Some(Loaded {
                name: (*path).to_owned(),
                text: String::from_utf8(bytes.to_vec()).ok()?,
            })
        })
        .collect();
    Found {
        source: "embedded",
        profiles,
        unread: 0,
    }
}

fn installed(root: &Path) -> Found {
    let mut unread = 0;
    let mut candidates: Vec<String> = Vec::new();
    let projects = root.join(PROJECTS[0]).join(PROJECTS[1]);
    let layers_ok = [root.join(PROJECTS[0]), projects.clone()]
        .iter()
        .all(|layer| fs::symlink_metadata(layer).is_ok_and(|meta| meta.is_dir()));
    if layers_ok {
        for group in GROUPS {
            list_group(&projects, group, &mut candidates, &mut unread);
        }
    }
    candidates.sort();
    unread += candidates.len().saturating_sub(MAX_PROFILES);
    candidates.truncate(MAX_PROFILES);
    let mut profiles = Vec::new();
    for name in candidates {
        let path = root.join(&name);
        // A folder without a profile.md holds no profile.
        if fs::symlink_metadata(&path).is_err_and(|err| err.kind() == std::io::ErrorKind::NotFound)
        {
            continue;
        }
        match read_capped(&path) {
            Ok(text) => profiles.push(Loaded { name, text }),
            Err(_) => unread += 1,
        }
    }
    Found {
        source: "installed",
        profiles,
        unread,
    }
}

/// Adds `references/projects/<group>/<dir>/profile.md` for every real directory in the group.
/// A missing group is normal (`secrets` usually is); a symlinked one counts as unread.
fn list_group(projects: &Path, group: &str, out: &mut Vec<String>, unread: &mut usize) {
    let dir = projects.join(group);
    match fs::symlink_metadata(&dir) {
        Ok(meta) if meta.is_dir() => {}
        Ok(_) => {
            *unread += 1;
            return;
        }
        Err(_) => return,
    }
    let Ok(entries) = fs::read_dir(&dir) else {
        *unread += 1;
        return;
    };
    for entry in entries.flatten() {
        let Ok(meta) = fs::symlink_metadata(entry.path()) else {
            *unread += 1;
            continue;
        };
        if meta.file_type().is_symlink() {
            *unread += 1;
        } else if meta.is_dir() {
            let name = entry.file_name().to_string_lossy().into_owned();
            out.push(format!(
                "{}/{}/{group}/{name}/{FILE}",
                PROJECTS[0], PROJECTS[1]
            ));
        }
    }
}

/// Reads a regular file (not a symlink) of at most `MAX_BYTES` as UTF-8.
fn read_capped(path: &Path) -> Result<String, String> {
    let meta = fs::symlink_metadata(path).map_err(|err| err.to_string())?;
    if !meta.is_file() {
        return Err("not a regular file".to_owned());
    }
    if meta.len() > MAX_BYTES {
        return Err(format!("larger than {MAX_BYTES} bytes"));
    }
    let file = fs::File::open(path).map_err(|err| err.to_string())?;
    let mut bytes = Vec::new();
    file.take(MAX_BYTES + 1)
        .read_to_end(&mut bytes)
        .map_err(|err| err.to_string())?;
    if bytes.len() as u64 > MAX_BYTES {
        return Err(format!("larger than {MAX_BYTES} bytes"));
    }
    String::from_utf8(bytes).map_err(|_| "not UTF-8".to_owned())
}
