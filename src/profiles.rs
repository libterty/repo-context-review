//! `sync-profiles`: mirror a checkout's private review profiles into both user skill installs.
//!
//! The profiles under `references/projects/secrets/` are local-only: Git ignores them in the
//! checkout and the binary never embeds them. This copies them into
//! `~/.agents/skills/repo-context-review` and `~/.claude/skills/repo-context-review`, replacing
//! whatever profiles were there. Every check runs before anything is written: the source holds
//! only directories and regular files, both installs exist with no symlink on the way down, the
//! source is not an install, and a target inside a Git work tree is ignored there.

use std::fs;
use std::path::{Path, PathBuf};

use crate::git::Git;
use crate::install::{AGENT_DIRS, SKILL_DIR};

/// Where the profiles live, relative to a checkout or an installed skill.
const SECRETS: [&str; 3] = ["references", "projects", "secrets"];

/// Mirrors the profiles of `checkout` (default: the current Git root) and returns the
/// directories written, in order.
pub fn run(checkout: Option<PathBuf>) -> Result<Vec<PathBuf>, String> {
    let root = match checkout {
        Some(dir) => dir,
        None => Git::toplevel()?,
    };
    let source = join(&root, &SECRETS);
    let home = std::env::home_dir()
        .filter(|path| !path.as_os_str().is_empty())
        .ok_or("Cannot determine the home directory")?;
    sync(&source, &home)
}

/// Copies `source` to `references/projects/secrets` in both installs under `home`.
pub fn sync(source: &Path, home: &Path) -> Result<Vec<PathBuf>, String> {
    let meta = fs::symlink_metadata(source)
        .map_err(|_| format!("No private profiles at {}", source.display()))?;
    if meta.file_type().is_symlink() || !meta.is_dir() {
        return Err(format!(
            "Not a real directory: {}. Nothing synced.",
            source.display()
        ));
    }
    let entries = walk(source)?;
    let skills: Vec<PathBuf> = AGENT_DIRS
        .iter()
        .map(|dir| join(&home.join(dir), &SKILL_DIR))
        .collect();
    let mut targets = Vec::new();
    for skill in &skills {
        check_install(home, skill)?;
        let target = join(skill, &SECRETS);
        check_not_source(source, skill)?;
        check_ignored(skill, &target, &entries)?;
        targets.push(target);
    }
    for target in &targets {
        replace(source, &entries, target)?;
    }
    Ok(targets)
}

fn join(base: &Path, parts: &[&str]) -> PathBuf {
    parts
        .iter()
        .fold(base.to_path_buf(), |path, part| path.join(part))
}

/// Every directory and file below `root`, relative to it, parents before children. Anything
/// else (a symlink, a socket) is refused: it could point outside the checkout.
fn walk(root: &Path) -> Result<Vec<(PathBuf, bool)>, String> {
    let mut out = Vec::new();
    let mut pending = vec![PathBuf::new()];
    while let Some(relative) = pending.pop() {
        let dir = root.join(&relative);
        let mut children: Vec<PathBuf> = fs::read_dir(&dir)
            .map_err(|err| format!("Cannot read {}: {err}", dir.display()))?
            .map(|entry| entry.map(|e| e.file_name()))
            .collect::<Result<Vec<_>, _>>()
            .map_err(|err| format!("Cannot read {}: {err}", dir.display()))?
            .into_iter()
            .map(|name| relative.join(name))
            .collect();
        children.sort();
        for child in children {
            let path = root.join(&child);
            let meta = fs::symlink_metadata(&path)
                .map_err(|err| format!("Cannot inspect {}: {err}", path.display()))?;
            if meta.is_dir() {
                out.push((child.clone(), true));
                pending.push(child);
            } else if meta.is_file() {
                out.push((child, false));
            } else {
                return Err(format!(
                    "Refusing a symlink or special file: {}. Nothing synced.",
                    path.display()
                ));
            }
        }
    }
    out.sort_by(|a, b| a.0.cmp(&b.0));
    Ok(out)
}

/// The skill must be installed, and no layer from `home` down to `references/projects` may be
/// a symlink, so the copy cannot land outside the install.
fn check_install(home: &Path, skill: &Path) -> Result<(), String> {
    if !fs::symlink_metadata(skill).is_ok_and(|meta| meta.is_dir()) {
        return Err(format!(
            "Not installed: {}. Run `repo-context-review install user` first. Nothing synced.",
            skill.display()
        ));
    }
    let target = join(skill, &SECRETS);
    let relative = target.strip_prefix(home).map_err(|err| err.to_string())?;
    let mut layer = home.to_path_buf();
    for part in relative.components() {
        layer.push(part);
        match fs::symlink_metadata(&layer) {
            Ok(meta) if meta.file_type().is_symlink() => {
                return Err(format!(
                    "Refusing a symlink: {}. Nothing synced.",
                    layer.display()
                ));
            }
            Ok(meta) if !meta.is_dir() => {
                return Err(format!(
                    "Not a directory: {}. Nothing synced.",
                    layer.display()
                ));
            }
            Ok(_) | Err(_) => {}
        }
    }
    Ok(())
}

/// Syncing from an install into the installs would delete the source first.
fn check_not_source(source: &Path, skill: &Path) -> Result<(), String> {
    let canonical = |path: &Path| fs::canonicalize(path).map_err(|err| err.to_string());
    let source = canonical(source)?;
    let skill = canonical(skill)?;
    if source.starts_with(&skill) || skill.starts_with(&source) {
        return Err(format!(
            "The source is an installed skill: {}. Run sync-profiles from your checkout. Nothing synced.",
            source.display()
        ));
    }
    Ok(())
}

/// A target inside a Git work tree (for example a dotfiles repository holding `~/.claude`)
/// must be ignored there, file by file, and hold nothing Git already tracks, or a later
/// `git add` would commit the private profiles. Bare-repository dotfiles setups
/// (`--git-dir=... --work-tree=$HOME`) are invisible to this check.
fn check_ignored(skill: &Path, target: &Path, entries: &[(PathBuf, bool)]) -> Result<(), String> {
    let Some(top) = Git::work_tree_of(skill)? else {
        return Ok(());
    };
    if Git::tracks_any(&top, target)? {
        return Err(format!(
            "{} holds files tracked by the Git repository {}. Remove them from the index (`git rm -r --cached`) first. Nothing synced.",
            target.display(),
            top.display()
        ));
    }
    // Every file that will be written must be ignored; with no files, ask about the directory
    // through a probe, since it may not exist yet.
    let mut files: Vec<PathBuf> = entries
        .iter()
        .filter(|(_, is_dir)| !is_dir)
        .map(|(relative, _)| target.join(relative))
        .collect();
    if files.is_empty() {
        files.push(target.join("profile.md"));
    }
    for file in &files {
        if !Git::is_ignored(&top, file)? {
            return Err(not_ignored(skill, target, &top, file));
        }
    }
    Ok(())
}

fn not_ignored(skill: &Path, target: &Path, top: &Path, file: &Path) -> String {
    let canonical_top = fs::canonicalize(top).unwrap_or(top.to_path_buf());
    let canonical_skill = fs::canonicalize(skill).unwrap_or(skill.to_path_buf());
    let relative = canonical_skill
        .strip_prefix(&canonical_top)
        .map(|rel| join(rel, &SECRETS))
        .unwrap_or_else(|_| target.to_path_buf());
    format!(
        "{} is inside the Git repository {} and not ignored there. Add `{}/` to {}, then run again. Nothing synced.",
        file.display(),
        top.display(),
        relative.display().to_string().replace('\\', "/"),
        join(top, &[".git", "info", "exclude"]).display()
    )
}

/// Deletes `target` and copies `entries` from `source` into it: directories 0700, files 0600.
/// Not atomic: a failure midway leaves a partial copy, which the next run replaces. The source
/// (the checkout, or the upgrade's stash) is untouched, so nothing is lost. A staging directory
/// beside the target would sit outside the ignore rule this module checks.
fn replace(source: &Path, entries: &[(PathBuf, bool)], target: &Path) -> Result<(), String> {
    if fs::symlink_metadata(target).is_ok() {
        fs::remove_dir_all(target)
            .map_err(|err| format!("Cannot remove {}: {err}", target.display()))?;
    }
    make_dir(target)?;
    for (relative, is_dir) in entries {
        let to = target.join(relative);
        if *is_dir {
            make_dir(&to)?;
        } else {
            let from = source.join(relative);
            fs::copy(&from, &to).map_err(|err| format!("Cannot copy {}: {err}", from.display()))?;
            private(&to, 0o600)?;
        }
    }
    Ok(())
}

fn make_dir(path: &Path) -> Result<(), String> {
    #[allow(clippy::disallowed_methods)] // sync-profiles writes only inside the user's installs
    fs::create_dir(path).map_err(|err| format!("Cannot create {}: {err}", path.display()))?;
    private(path, 0o700)
}

#[cfg(unix)]
fn private(path: &Path, mode: u32) -> Result<(), String> {
    use std::os::unix::fs::PermissionsExt;
    fs::set_permissions(path, fs::Permissions::from_mode(mode))
        .map_err(|err| format!("Cannot set permissions on {}: {err}", path.display()))
}

#[cfg(not(unix))]
fn private(_path: &Path, _mode: u32) -> Result<(), String> {
    Ok(())
}
