//! `sync-profiles`: mirror a checkout's private profiles into both user skill installs.
// The setup runs `install user`, which a `test-kb-config` build refuses.
#![cfg(not(feature = "test-kb-config"))]
// Tests spawn the binary and write fixture files, which the crate bans in src/.
#![allow(clippy::disallowed_methods)]

mod common;

use std::path::{Path, PathBuf};
use std::process::Output;

use common::Fixture;

const SECRETS: [&str; 3] = ["references", "projects", "secrets"];

fn join(base: &Path, parts: &[&str]) -> PathBuf {
    // Join segment by segment: a "/" inside one join stays "/" on Windows.
    parts
        .iter()
        .fold(base.to_path_buf(), |path, part| path.join(part))
}

fn installs(fx: &Fixture) -> [PathBuf; 2] {
    [".agents", ".claude"].map(|dir| join(fx.home(), &[dir, "skills", "repo-context-review"]))
}

fn secrets_in(skill: &Path) -> PathBuf {
    join(skill, &SECRETS)
}

fn stderr(out: &Output) -> String {
    String::from_utf8_lossy(&out.stderr).into_owned()
}

fn stdout(out: &Output) -> String {
    String::from_utf8_lossy(&out.stdout).into_owned()
}

/// A checkout with two private profiles, and the skill installed for the user.
fn setup() -> Fixture {
    let fx = Fixture::event();
    fx.write("references/projects/secrets/alpha/profile.md", "alpha\n");
    fx.write("references/projects/secrets/beta/profile.md", "beta\n");
    assert_eq!(fx.run(&["install", "user"]).status.code(), Some(0));
    fx
}

fn read(path: &Path) -> String {
    std::fs::read_to_string(path).unwrap_or_else(|err| panic!("{}: {err}", path.display()))
}

#[test]
fn mirrors_profiles_into_both_installs_and_drops_stale_ones() {
    let fx = setup();
    let out = fx.run(&["sync-profiles"]);
    assert_eq!(out.status.code(), Some(0), "{}", stderr(&out));
    for skill in installs(&fx) {
        let dest = secrets_in(&skill);
        assert!(
            stdout(&out).contains(&dest.display().to_string()),
            "{}",
            stdout(&out)
        );
        assert_eq!(read(&join(&dest, &["alpha", "profile.md"])), "alpha\n");
        assert_eq!(read(&join(&dest, &["beta", "profile.md"])), "beta\n");
    }

    // A profile removed from the checkout disappears from the installs; a new one appears.
    std::fs::remove_dir_all(fx.repo.join("references/projects/secrets/beta")).expect("rm");
    fx.write("references/projects/secrets/gamma/notes.md", "gamma\n");
    let out = fx.run(&["sync-profiles"]);
    assert_eq!(out.status.code(), Some(0), "{}", stderr(&out));
    for skill in installs(&fx) {
        let dest = secrets_in(&skill);
        assert!(!dest.join("beta").exists(), "stale profile kept");
        assert_eq!(read(&join(&dest, &["gamma", "notes.md"])), "gamma\n");
        // The rest of the install is untouched.
        assert!(skill.join("SKILL.md").is_file());
    }
}

#[cfg(unix)]
#[test]
fn synced_profiles_are_private_to_the_user() {
    use std::os::unix::fs::PermissionsExt;
    let fx = setup();
    assert_eq!(fx.run(&["sync-profiles"]).status.code(), Some(0));
    for skill in installs(&fx) {
        let dest = secrets_in(&skill);
        let mode =
            |path: &Path| std::fs::metadata(path).expect("meta").permissions().mode() & 0o777;
        assert_eq!(mode(&dest), 0o700);
        assert_eq!(mode(&dest.join("alpha")), 0o700);
        assert_eq!(mode(&join(&dest, &["alpha", "profile.md"])), 0o600);
    }
}

#[test]
fn defaults_to_the_git_root_and_accepts_an_explicit_checkout() {
    let fx = setup();
    std::fs::create_dir_all(fx.repo.join("src/deep")).expect("mkdir");
    let out = fx.run_in(&fx.repo.join("src/deep"), &["sync-profiles"]);
    assert_eq!(out.status.code(), Some(0), "{}", stderr(&out));

    let checkout = fx.repo.display().to_string();
    let out = fx.run_in(fx.tempdir(), &["sync-profiles", &checkout]);
    assert_eq!(out.status.code(), Some(0), "{}", stderr(&out));
    for skill in installs(&fx) {
        assert!(join(&secrets_in(&skill), &["alpha", "profile.md"]).is_file());
    }
}

#[test]
fn a_checkout_without_profiles_is_an_error() {
    let fx = Fixture::event();
    assert_eq!(fx.run(&["install", "user"]).status.code(), Some(0));
    let out = fx.run(&["sync-profiles"]);
    assert_eq!(out.status.code(), Some(1));
    assert!(
        stderr(&out).contains("No private profiles"),
        "{}",
        stderr(&out)
    );
}

#[test]
fn refuses_when_the_skill_is_not_installed_and_writes_nothing() {
    let fx = Fixture::event();
    fx.write("references/projects/secrets/alpha/profile.md", "alpha\n");
    let out = fx.run(&["sync-profiles"]);
    assert_eq!(out.status.code(), Some(1));
    assert!(stderr(&out).contains("install user"), "{}", stderr(&out));
    for skill in installs(&fx) {
        assert!(!skill.exists(), "created {}", skill.display());
    }
}

#[test]
fn refuses_a_target_tracked_by_git_until_it_is_ignored() {
    let fx = setup();
    // ~/.claude is a Git repository (dotfiles) that does not ignore the profiles.
    let claude = fx.home().join(".claude");
    assert!(
        fx.git_output(&["-C", &claude.display().to_string(), "init", "-q"])
            .status
            .success()
    );
    let out = fx.run(&["sync-profiles"]);
    assert_eq!(out.status.code(), Some(1));
    let err = stderr(&out);
    assert!(err.contains("not ignored") && err.contains("info"), "{err}");
    // Checked before anything is written: neither install has profiles.
    for skill in installs(&fx) {
        assert!(!secrets_in(&skill).exists(), "wrote {}", skill.display());
    }

    let exclude = join(&claude, &[".git", "info", "exclude"]);
    std::fs::write(
        &exclude,
        "skills/repo-context-review/references/projects/secrets/\n",
    )
    .expect("exclude");
    let out = fx.run(&["sync-profiles"]);
    assert_eq!(out.status.code(), Some(0), "{}", stderr(&out));
}

#[test]
fn refuses_an_installed_skill_as_the_source() {
    let fx = setup();
    assert_eq!(fx.run(&["sync-profiles"]).status.code(), Some(0));
    let installed = installs(&fx)[1].display().to_string();
    let out = fx.run_in(fx.tempdir(), &["sync-profiles", &installed]);
    assert_eq!(out.status.code(), Some(1));
    assert!(stderr(&out).contains("installed skill"), "{}", stderr(&out));
    // The installed copy is still there.
    assert!(join(&secrets_in(&installs(&fx)[1]), &["alpha", "profile.md"]).is_file());
}

#[cfg(unix)]
#[test]
fn refuses_a_symlink_in_the_source_and_writes_nothing() {
    let fx = setup();
    std::os::unix::fs::symlink(
        "/etc/hosts",
        fx.repo.join("references/projects/secrets/alpha/link.md"),
    )
    .expect("symlink");
    let out = fx.run(&["sync-profiles"]);
    assert_eq!(out.status.code(), Some(1));
    assert!(stderr(&out).contains("symlink"), "{}", stderr(&out));
    for skill in installs(&fx) {
        assert!(!secrets_in(&skill).exists(), "wrote {}", skill.display());
    }
}

#[test]
fn rejects_inspection_arguments() {
    let fx = setup();
    let out = fx.run(&["sync-profiles", "--staged"]);
    assert_eq!(out.status.code(), Some(2));
    assert!(stdout(&out).is_empty());
}

/// A rule that ignores some profile files but not others still lets `git add` stage the rest.
#[test]
fn refuses_when_only_some_profile_files_are_ignored() {
    let fx = setup();
    fx.write("references/projects/secrets/alpha/rules.yml", "rules\n");
    let claude = fx.home().join(".claude");
    assert!(
        fx.git_output(&["-C", &claude.display().to_string(), "init", "-q"])
            .status
            .success()
    );
    std::fs::write(join(&claude, &[".git", "info", "exclude"]), "*.md\n").expect("exclude");
    let out = fx.run(&["sync-profiles"]);
    assert_eq!(out.status.code(), Some(1), "{}", stdout(&out));
    assert!(stderr(&out).contains("not ignored"), "{}", stderr(&out));
}

/// A profile already tracked in the dotfiles repository is not protected by any ignore rule.
#[test]
fn refuses_a_target_with_tracked_files() {
    let fx = setup();
    let claude = fx.home().join(".claude");
    let c = claude.display().to_string();
    assert!(fx.git_output(&["-C", &c, "init", "-q"]).status.success());
    let tracked = join(
        &claude,
        &[
            "skills",
            "repo-context-review",
            "references",
            "projects",
            "secrets",
            "old.md",
        ],
    );
    std::fs::create_dir_all(tracked.parent().expect("parent")).expect("mkdir");
    std::fs::write(&tracked, "old\n").expect("write");
    assert!(
        fx.git_output(&["-C", &c, "add", "-f", "--", "."])
            .status
            .success()
    );
    std::fs::write(
        join(&claude, &[".git", "info", "exclude"]),
        "skills/repo-context-review/references/projects/secrets/\n",
    )
    .expect("exclude");
    let out = fx.run(&["sync-profiles"]);
    assert_eq!(out.status.code(), Some(1), "{}", stdout(&out));
    assert!(stderr(&out).contains("tracked"), "{}", stderr(&out));
    assert!(tracked.is_file(), "tracked file removed");
}

/// GIT_DIR from a hook or `git rebase --exec` must not make Git judge the target against the
/// checkout's rules.
#[test]
fn ignores_an_inherited_git_dir() {
    let fx = setup();
    let claude = fx.home().join(".claude");
    assert!(
        fx.git_output(&["-C", &claude.display().to_string(), "init", "-q"])
            .status
            .success()
    );
    // The checkout ignores everything; the dotfiles repository ignores nothing.
    std::fs::write(fx.repo.join(".git/info/exclude"), "*\n").expect("exclude");
    let mut cmd = std::process::Command::new(common::BIN);
    cmd.arg("sync-profiles").current_dir(&fx.repo);
    fx.configure(&mut cmd);
    cmd.env("GIT_DIR", fx.repo.join(".git"))
        .env("GIT_WORK_TREE", &fx.repo);
    let out = cmd.output().expect("spawn");
    assert_eq!(out.status.code(), Some(1), "{}", stdout(&out));
    assert!(stderr(&out).contains("not ignored"), "{}", stderr(&out));
}
