//! Finds the profiles to match against the reviewed repository, read-only and without the
//! network. The binary installed at `<skill>/bin/` reads `<skill>/references/projects/
//! {public,secrets}/*/profile.md`. Any other binary, such as one run by `cargo run`, reads the
//! public profiles embedded at build time. `list-profiles DIR` reads the same layout under a
//! checkout or skill folder it is given. Symlinks are refused at every level, and so are
//! files over `MAX_BYTES` or beyond the first `MAX_PROFILES`.

use std::fs;
use std::io::{ErrorKind, Read};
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
    /// `installed`, `embedded`, or `given` for a folder named on the command line.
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

/// The profiles under `<dir>/references/projects/{public,secrets}`, for a checkout or a skill
/// folder named on the command line. Fails when `dir` has no real `references/projects` folder.
pub fn at(dir: &Path) -> Result<Found, String> {
    let projects = dir.join(PROJECTS[0]).join(PROJECTS[1]);
    let real = [dir.join(PROJECTS[0]), projects.clone()]
        .iter()
        .all(|layer| fs::symlink_metadata(layer).is_ok_and(|meta| meta.is_dir()));
    if !fs::metadata(dir).is_ok_and(|meta| meta.is_dir()) || !real {
        return Err(format!(
            "No profiles folder at {}: it must be a real directory",
            projects.display()
        ));
    }
    Ok(Found {
        source: "given",
        ..installed(dir)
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
    let mut candidates: Vec<(String, PathBuf)> = Vec::new();
    let projects = root.join(PROJECTS[0]).join(PROJECTS[1]);
    let layers_ok = [root.join(PROJECTS[0]), projects.clone()]
        .iter()
        .all(|layer| fs::symlink_metadata(layer).is_ok_and(|meta| meta.is_dir()));
    if layers_ok {
        for group in GROUPS {
            list_group(&projects, group, &mut candidates, &mut unread);
        }
    }
    // Only folders that hold a profile.md reach the cap.
    candidates.sort();
    unread += candidates.len().saturating_sub(MAX_PROFILES);
    candidates.truncate(MAX_PROFILES);
    let mut profiles = Vec::new();
    for (name, path) in candidates {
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

/// Adds the name and path of `references/projects/<group>/<dir>/profile.md` for every real
/// directory in the group that holds one. A folder without a profile.md is not a profile. A
/// missing group is normal (`secrets` usually is); a symlinked one, a symlinked folder or a
/// profile.md that cannot be inspected counts as unread.
fn list_group(projects: &Path, group: &str, out: &mut Vec<(String, PathBuf)>, unread: &mut usize) {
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
            let path = entry.path().join(FILE);
            match fs::symlink_metadata(&path) {
                Ok(_) => {
                    let folder = entry.file_name().to_string_lossy().into_owned();
                    let name = format!("{}/{}/{group}/{folder}/{FILE}", PROJECTS[0], PROJECTS[1]);
                    out.push((name, path));
                }
                Err(err) if err.kind() == ErrorKind::NotFound => {}
                Err(_) => *unread += 1,
            }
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

#[cfg(test)]
#[allow(clippy::disallowed_methods)] // the tests lay out a fake install in a temporary folder
mod tests {
    use super::*;

    fn folder(root: &Path, group: &str, name: &str, profile: bool) {
        let dir = root.join("references/projects").join(group).join(name);
        fs::create_dir_all(&dir).expect("mkdir");
        if profile {
            fs::write(dir.join(FILE), format!("# {name}\n")).expect("write");
        }
    }

    #[test]
    fn empty_folders_neither_use_the_cap_nor_count_as_unread() {
        let root = tempfile::tempdir().expect("tempdir");
        for index in 0..MAX_PROFILES + 20 {
            folder(root.path(), "public", &format!("a{index:03}"), false);
        }
        folder(root.path(), "public", "zz-shop", true);
        folder(root.path(), "secrets", "zz-private", true);
        let found = installed(root.path());
        let names: Vec<&str> = found.profiles.iter().map(|p| p.name.as_str()).collect();
        assert_eq!(
            names,
            [
                "references/projects/public/zz-shop/profile.md",
                "references/projects/secrets/zz-private/profile.md"
            ]
        );
        assert_eq!(found.unread, 0);
    }

    #[test]
    fn profiles_beyond_the_cap_count_as_unread() {
        let root = tempfile::tempdir().expect("tempdir");
        for index in 0..MAX_PROFILES + 3 {
            folder(root.path(), "public", &format!("p{index:03}"), true);
        }
        folder(root.path(), "public", "empty", false);
        let found = installed(root.path());
        assert_eq!(found.profiles.len(), MAX_PROFILES);
        assert_eq!(found.unread, 3);
    }
}
