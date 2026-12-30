//! `install user` / `install project`: the only module that writes to disk.
//!
//! The six documents are embedded at compile time. `install user` also copies the running
//! binary into `bin/`, and on macOS and Linux the upgrade, stale-profiles and knowledge base
//! transport scripts beside it. Both targets are checked before anything is written, and nothing
//! that already exists is ever replaced.

use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};

use crate::cli::Target;
use crate::git::Git;

pub(crate) const SKILL_DIR: [&str; 2] = ["skills", "repo-context-review"];
pub(crate) const AGENT_DIRS: [&str; 2] = [".agents", ".claude"];

/// Relative path inside the skill directory and the embedded bytes. `review` also reads the
/// embedded public profiles when the binary does not run from an install.
pub(crate) const DOCS: [(&str, &[u8]); 10] = [
    ("SKILL.md", include_bytes!("../SKILL.md")),
    (
        "references/evidence.md",
        include_bytes!("../references/evidence.md"),
    ),
    (
        "references/security.md",
        include_bytes!("../references/security.md"),
    ),
    (
        "references/writing.md",
        include_bytes!("../references/writing.md"),
    ),
    (
        "references/tickets.md",
        include_bytes!("../references/tickets.md"),
    ),
    (
        "references/report.md",
        include_bytes!("../references/report.md"),
    ),
    ("references/map.md", include_bytes!("../references/map.md")),
    (
        "references/profiles.md",
        include_bytes!("../references/profiles.md"),
    ),
    ("references/kb.md", include_bytes!("../references/kb.md")),
    (
        "references/projects/public/floci/profile.md",
        include_bytes!("../references/projects/public/floci/profile.md"),
    ),
];
/// Downloads and verifies a release, then reinstalls. Network use stays in this script, which the
/// user runs on purpose: the binary itself never reaches the network.
/// The stale-profiles script reports which profiles are behind their repositories, with
/// read-only `gh` calls; it never writes. Like the upgrade script, it is the only network user.
/// The knowledge base transport script sends the requests that `--kb-request` plans and hands
/// every answer to `kb-check`; with no trusted config it opens no connection.
const SCRIPTS: [(&str, &[u8]); 3] = [
    (
        "repo-context-review-upgrade",
        include_bytes!("../scripts/repo-context-review-upgrade"),
    ),
    (
        "repo-context-review-stale-profiles",
        include_bytes!("../scripts/repo-context-review-stale-profiles"),
    ),
    (
        "repo-context-review-kb",
        include_bytes!("../scripts/repo-context-review-kb"),
    ),
];

/// Installs for `target` and returns the directories written, in order.
pub fn run(target: Target) -> Result<Vec<PathBuf>, String> {
    match target {
        Target::User => {
            if cfg!(feature = "test-kb-config") {
                return Err("This is a test-only build (cargo feature test-kb-config) and cannot be installed; build without the feature.".to_owned());
            }
            let home = std::env::home_dir()
                .filter(|path| !path.as_os_str().is_empty())
                .ok_or("Cannot determine the home directory")?;
            let exe = std::env::current_exe()
                .map_err(|err| format!("Cannot locate the running binary: {err}"))?;
            let bytes =
                fs::read(&exe).map_err(|err| format!("Cannot read {}: {err}", exe.display()))?;
            let name = format!("repo-context-review{}", std::env::consts::EXE_SUFFIX);
            install(&home, Some((&name, &bytes)))
        }
        Target::Project => {
            let top = Git::toplevel()?;
            install(&top, None)
        }
    }
}

/// Writes the skill under `base/.agents` and `base/.claude`. `binary` is the file name and
/// content for `bin/`, when wanted.
pub fn install(base: &Path, binary: Option<(&str, &[u8])>) -> Result<Vec<PathBuf>, String> {
    let targets: Vec<PathBuf> = AGENT_DIRS
        .iter()
        .map(|dir| {
            SKILL_DIR
                .iter()
                .fold(base.join(dir), |p, part| p.join(part))
        })
        .collect();
    for target in &targets {
        check_target(base, target)?;
    }
    let mut created: Vec<(PathBuf, bool)> = Vec::new();
    for target in &targets {
        if let Err(err) = write_target(base, target, binary, &mut created) {
            rollback(&created);
            return Err(err);
        }
    }
    Ok(targets)
}

/// Refuses when any layer from `base/.agents` down is a symlink, when a layer is not a
/// directory, or when the target exists.
fn check_target(base: &Path, target: &Path) -> Result<(), String> {
    let refuse = || {
        format!(
            "Existing directory or symlink. Nothing installed: {}",
            target.display()
        )
    };
    let relative = target.strip_prefix(base).map_err(|err| err.to_string())?;
    let mut layer = base.to_path_buf();
    let depth = relative.components().count();
    for (index, part) in relative.components().enumerate() {
        layer.push(part);
        match fs::symlink_metadata(&layer) {
            Ok(meta) if meta.file_type().is_symlink() => return Err(refuse()),
            Ok(_) if index + 1 == depth => return Err(refuse()),
            Ok(meta) if !meta.is_dir() => {
                return Err(format!(
                    "Not a directory: {}. Nothing installed: {}",
                    layer.display(),
                    target.display()
                ));
            }
            Ok(_) => {}
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => return Ok(()),
            Err(err) => {
                return Err(format!(
                    "Cannot inspect {}: {err}. Nothing installed: {}",
                    layer.display(),
                    target.display()
                ));
            }
        }
    }
    Ok(())
}

fn write_target(
    base: &Path,
    target: &Path,
    binary: Option<(&str, &[u8])>,
    created: &mut Vec<(PathBuf, bool)>,
) -> Result<(), String> {
    // Parents are created one level at a time; `make_dir` refuses a symlink at any level.
    let relative = target.strip_prefix(base).map_err(|err| err.to_string())?;
    let mut layer = base.to_path_buf();
    let depth = relative.components().count();
    for (index, part) in relative.components().enumerate() {
        layer.push(part);
        let last = index + 1 == depth;
        if last || !is_real_dir(&layer) {
            make_dir(&layer)?;
            created.push((layer.clone(), last));
        }
    }
    for (relative, data) in DOCS {
        make_parents(target, relative)?;
        write_new(&target.join(relative), data, false)?;
    }
    if let Some((name, data)) = binary {
        let bin = target.join("bin");
        make_dir(&bin)?;
        write_new(&bin.join(name), data, true)?;
        if !cfg!(windows) {
            for (script, bytes) in SCRIPTS {
                write_new(&bin.join(script), bytes, true)?;
            }
        }
    }
    Ok(())
}

/// Creates the missing folders between `target` and the file at `relative`, one level at a
/// time, so a new entry in `DOCS` needs no separate folder list. `make_dir` refuses a symlink.
fn make_parents(target: &Path, relative: &str) -> Result<(), String> {
    let mut layer = target.to_path_buf();
    let parent = Path::new(relative).parent().unwrap_or(Path::new(""));
    for part in parent.components() {
        layer.push(part);
        if !is_real_dir(&layer) {
            make_dir(&layer)?;
        }
    }
    Ok(())
}

fn is_real_dir(path: &Path) -> bool {
    fs::symlink_metadata(path).is_ok_and(|meta| meta.is_dir())
}

fn make_dir(path: &Path) -> Result<(), String> {
    // `create_dir` fails when the path exists, even as a symlink, so nothing is followed.
    #[allow(clippy::disallowed_methods)] // install is the one module allowed to create directories
    fs::create_dir(path).map_err(|err| format!("Cannot create {}: {err}", path.display()))
}

/// Creates `path` exclusively (O_EXCL) and writes `data`; an existing file is an error.
fn write_new(path: &Path, data: &[u8], executable: bool) -> Result<(), String> {
    let fail = |err: std::io::Error| format!("Cannot write {}: {err}", path.display());
    let mut options = OpenOptions::new();
    options.write(true).create_new(true);
    #[allow(clippy::disallowed_methods)] // install is the one module allowed to write files
    let mut file = options.open(path).map_err(fail)?;
    file.write_all(data).map_err(fail)?;
    #[cfg(unix)]
    if executable {
        use std::os::unix::fs::PermissionsExt;
        file.set_permissions(fs::Permissions::from_mode(0o755))
            .map_err(fail)?;
    }
    #[cfg(not(unix))]
    let _ = executable;
    file.flush().map_err(fail)
}

/// Removes what this run created (skill directories with their content, parents only when
/// empty), so a failure does not leave half an install. Best effort: the original error is the
/// one worth reporting.
fn rollback(created: &[(PathBuf, bool)]) {
    for (dir, skill) in created.iter().rev() {
        let _ = if *skill {
            fs::remove_dir_all(dir)
        } else {
            fs::remove_dir(dir)
        };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[allow(clippy::disallowed_methods)] // seeds a file to prove write_new keeps it
    fn write_new_refuses_an_existing_file_and_keeps_it() {
        let dir = tempfile::tempdir().expect("tempdir");
        let path = dir.path().join("file");
        fs::write(&path, "original").expect("seed");
        let err = write_new(&path, b"new", false).expect_err("must fail");
        assert!(err.contains("Cannot write"), "{err}");
        assert_eq!(fs::read(&path).expect("read"), b"original");
    }

    #[test]
    fn write_new_creates_a_missing_file() {
        let dir = tempfile::tempdir().expect("tempdir");
        let path = dir.path().join("file");
        write_new(&path, b"data", false).expect("write");
        assert_eq!(fs::read(&path).expect("read"), b"data");
    }
}
