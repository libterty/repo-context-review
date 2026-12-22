mod common;

use common::Fixture;

/// Option-looking refs must reach git as refs (after --end-of-options), never as options.
#[test]
fn option_like_refs_cannot_inject_git_options() {
    let fx = Fixture::minimal();
    let sub = fx.mkdir("sub");
    for args in [
        vec!["review", "--base=--output=pwned"],
        vec!["review", "--base", "--output=pwned"],
        vec!["map", "--head=--upload-pack=touch pwned"],
        vec!["map", "--head", "--upload-pack=touch pwned"],
        vec!["review", "--base=HEAD", "--head=--output=pwned"],
        vec!["review", "--base=--exec=touch pwned"],
    ] {
        let out = common::failure(fx.run_in(&sub, &args));
        assert_ne!(out.code, Some(0), "{args:?} must fail");
        assert!(!out.stderr.contains("panicked"), "{}", out.stderr);
        for dir in [&fx.repo, &sub] {
            assert!(
                !dir.join("pwned").exists(),
                "{args:?} created a file in {dir:?}"
            );
        }
    }
}

#[test]
fn option_like_refs_are_reported_as_git_failures() {
    let fx = Fixture::minimal();
    let out = fx.call_fail(&["map", "--head=--output=pwned"]);
    assert_eq!(out.code, Some(1), "{}", out.stderr);
    assert!(out.stderr.starts_with("Git failed: "), "{}", out.stderr);
}

#[test]
fn outside_a_repository_is_a_bounded_git_failure() {
    let fx = Fixture::plain("plain");
    let out = fx.call_fail(&["map"]);
    assert_eq!(out.code, Some(1), "{}", out.stderr);
    assert!(out.stdout.is_empty());
    assert!(out.stderr.starts_with("Git failed:"), "{}", out.stderr);
    let message = out.stderr.trim_end();
    assert!(
        message.chars().count() <= "Git failed: ".chars().count() + 400,
        "{} chars",
        message.chars().count()
    );
}

#[test]
fn long_git_stderr_is_cut_to_400_characters() {
    let fx = Fixture::minimal();
    let name = "x".repeat(3000);
    let out = fx.call_fail(&["map", "--head", &name]);
    assert_eq!(out.code, Some(1), "{}", out.stderr);
    let message = out.stderr.trim_end_matches('\n');
    assert!(message.starts_with("Git failed: "));
    assert!(
        message.chars().count() <= "Git failed: ".chars().count() + 400,
        "{} chars",
        message.chars().count()
    );
}

/// std resolves the program itself on Windows. A git.exe or git.bat planted in the repository
/// (the working directory) must never run; the real git on PATH must.
#[cfg(windows)]
#[test]
fn windows_does_not_run_git_from_the_repository() {
    let fx = Fixture::minimal();
    let marker = fx.repo.join("marker");
    std::fs::write(
        fx.repo.join("git.bat"),
        format!("@echo off\r\necho x > \"{}\"\r\n", marker.display()),
    )
    .expect("bat");
    // A real executable that is not git: if it ran, git output would be missing and map would fail.
    std::fs::copy(
        std::env::current_exe().expect("exe"),
        fx.repo.join("git.exe"),
    )
    .expect("exe");
    let out = fx.call_fail(&["map"]);
    assert_eq!(out.code, Some(0), "{}", out.stderr);
    assert!(out.stdout.contains("\"snapshot\""), "{}", out.stdout);
    assert!(!marker.exists(), "planted git ran");
}
