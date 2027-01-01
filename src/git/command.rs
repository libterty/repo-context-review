//! Builds git argument lists and the one `Command` every git call starts from, and is the only
//! place that creates or runs a git process.

use std::ffi::{OsStr, OsString};
use std::path::Path;
use std::process::{Child, Command, Output, Stdio};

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

/// `git grep` for the fixed string `text` in the tree of `commit`: quiet, without text
/// conversion or submodules. `-e` keeps a text like `--x` a pattern.
pub fn grep_args(commit: &str, text: &str) -> Vec<OsString> {
    grep_with("-q", commit, text)
}

/// Like [`grep_args`], but lists the matching files as `<commit>:<path>` entries ending in NUL.
/// Only whole words match (`-w`: `charge` is not in `discharge_ledger`), and a file Git takes
/// for binary (`-I`) is not searched.
pub fn grep_files_args(commit: &str, text: &str) -> Vec<OsString> {
    let mut args = grep_with("-l", commit, text);
    args.splice(2..2, ["-z", "-w", "-I"].map(OsString::from));
    args
}

fn grep_with(mode: &str, commit: &str, text: &str) -> Vec<OsString> {
    [
        "grep",
        mode,
        "-F",
        "--no-textconv",
        "--no-recurse-submodules",
        "-e",
        text,
        "--end-of-options",
        commit,
        "--",
    ]
    .map(OsString::from)
    .to_vec()
}

/// A pathspec that matches exactly this path: no glob, no magic.
pub fn literal_pathspec(path: &[u8]) -> OsString {
    let mut spec = b":(literal)".to_vec();
    spec.extend_from_slice(path);
    os_from_bytes(&spec)
}

/// The one place a process is created. `dir` is the working directory; the tool never `chdir`s.
#[allow(clippy::disallowed_methods)] // git/command.rs is the single module allowed to spawn git.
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
    run_command(command(dir, args))
}

/// Runs a command made by [`command`] and returns stdout, as [`run`] does.
pub(super) fn run_command(mut cmd: Command) -> Result<Vec<u8>, String> {
    let output = cmd.output().map_err(|err| format!("Git failed: {err}"))?;
    if output.status.success() {
        return Ok(output.stdout);
    }
    let stderr = String::from_utf8_lossy(&output.stderr);
    let shown: String = stderr.chars().take(STDERR_CHARS).collect();
    Err(format!("Git failed: {shown}"))
}

/// Variables through which a caller's environment picks the repository, hides one, adds Git
/// configuration (an `insteadOf` can make one repository's URL look like another's) or picks
/// Git's helpers. The environment may come from a hook, `git rebase --exec` or the reviewed
/// repository itself (`.envrc`, agent settings). Isolated commands remove these and every other
/// inherited `GIT_*` variable, such as `GIT_CONFIG_KEY_<n>` and `GIT_CONFIG_VALUE_<n>`.
pub(super) const CALLER_GIT: [&str; 16] = [
    "GIT_DIR",
    "GIT_WORK_TREE",
    "GIT_INDEX_FILE",
    "GIT_COMMON_DIR",
    "GIT_OBJECT_DIRECTORY",
    "GIT_ALTERNATE_OBJECT_DIRECTORIES",
    "GIT_NAMESPACE",
    "GIT_CEILING_DIRECTORIES",
    "GIT_DISCOVERY_ACROSS_FILESYSTEM",
    "GIT_CONFIG",
    "GIT_CONFIG_COUNT",
    "GIT_CONFIG_PARAMETERS",
    "GIT_CONFIG_GLOBAL",
    "GIT_CONFIG_SYSTEM",
    "GIT_CONFIG_NOSYSTEM",
    "GIT_EXEC_PATH",
];

/// `command` without the caller's Git environment: for the knowledge base path, whose result
/// must not depend on it, and for the checks that guard private files. Other commands keep the
/// environment, so the report is unchanged.
///
/// The commit graph is off too: it is a cache that a repository can ship with parents or
/// generation numbers other than the commits', and ancestry read from it would be fake.
///
/// Every transport is disallowed (`GIT_ALLOW_PROTOCOL` empty), so a Git that ignores
/// `GIT_NO_LAZY_FETCH` (before 2.45.0, except the maintenance releases 2.39.4, 2.40.2,
/// 2.41.1, 2.42.2, 2.43.4 and 2.44.1) cannot fetch the missing objects of a partial clone
/// either, now that the caller's own `GIT_ALLOW_PROTOCOL` is removed with the rest.
pub(super) fn isolated_command(dir: Option<&Path>, args: &[OsString]) -> Command {
    let no_graph = ["-c", "core.commitGraph=false"].map(OsString::from);
    let args: Vec<OsString> = no_graph.into_iter().chain(args.iter().cloned()).collect();
    let mut cmd = command(dir, &args);
    for key in CALLER_GIT {
        cmd.env_remove(key);
    }
    for (key, _) in std::env::vars_os() {
        if key.as_encoded_bytes().starts_with(b"GIT_") {
            cmd.env_remove(&key);
        }
    }
    for (key, value) in ENV {
        cmd.env(key, value);
    }
    cmd.env("GIT_ALLOW_PROTOCOL", "");
    cmd
}

/// `isolated_command` for the checks that guard private files, with English messages so "not a
/// git repository" is recognised under any locale, and discovery across file systems on, so a
/// folder mounted inside a checkout from another file system still counts as inside it.
pub(super) fn guard_command(dir: &Path, args: &[OsString]) -> Command {
    let mut cmd = isolated_command(Some(dir), args);
    cmd.env("LC_ALL", "C");
    cmd.env("GIT_DISCOVERY_ACROSS_FILESYSTEM", "1");
    cmd
}

/// Runs `cmd` to completion and returns its output, whatever the exit status.
pub(super) fn output_of(mut cmd: Command) -> Result<Output, String> {
    cmd.output().map_err(|err| format!("Git failed: {err}"))
}

/// Starts `cmd` with piped stdin and stdout and discarded stderr.
pub(super) fn spawn_piped(mut cmd: Command) -> Result<Child, String> {
    cmd.stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    cmd.spawn().map_err(|err| format!("Git failed: {err}"))
}

pub(super) fn git_error(stderr: &str) -> String {
    let shown: String = stderr.chars().take(STDERR_CHARS).collect();
    format!("Git failed: {shown}")
}

pub(super) fn os_args(parts: &[&str]) -> Vec<OsString> {
    parts.iter().map(OsString::from).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn env_of(cmd: &Command) -> Vec<(String, Option<String>)> {
        cmd.get_envs()
            .map(|(k, v)| {
                (
                    k.to_string_lossy().into_owned(),
                    v.map(|v| v.to_string_lossy().into_owned()),
                )
            })
            .collect()
    }

    #[test]
    fn isolated_commands_drop_the_callers_git_environment() {
        let dir = Path::new(".");
        for cmd in [
            guard_command(dir, &os(&["status"])),
            isolated_command(Some(dir), &os(&["status"])),
        ] {
            let env = env_of(&cmd);
            for key in CALLER_GIT {
                // The guard sets this one itself; see below.
                let set_by_guard = key == "GIT_DISCOVERY_ACROSS_FILESYSTEM"
                    && env.contains(&(key.to_owned(), Some("1".to_owned())));
                assert!(
                    env.contains(&(key.to_owned(), None)) || set_by_guard,
                    "{key} is not removed: {env:?}"
                );
            }
            for (key, value) in ENV {
                assert!(
                    env.contains(&(key.to_owned(), Some(value.to_owned()))),
                    "{key}"
                );
            }
            // No transport is allowed, so a Git that ignores GIT_NO_LAZY_FETCH cannot fetch.
            let no_transport = ("GIT_ALLOW_PROTOCOL".to_owned(), Some(String::new()));
            assert!(env.contains(&no_transport), "{env:?}");
        }
        // A config dir mounted under a checkout on another file system is still inside it.
        let env = env_of(&guard_command(dir, &os(&["status"])));
        assert!(env.contains(&(
            "GIT_DISCOVERY_ACROSS_FILESYSTEM".to_owned(),
            Some("1".to_owned())
        )));
        // Plain commands, which the report uses, keep the caller's environment as before.
        assert!(
            !env_of(&command(Some(dir), &os(&["status"])))
                .iter()
                .any(|(_, v)| v.is_none())
        );
    }

    #[test]
    fn isolated_commands_ignore_the_commit_graph() {
        let args = |cmd: &Command| cmd.get_args().map(OsString::from).collect::<Vec<_>>();
        let dir = Path::new(".");
        for cmd in [
            isolated_command(Some(dir), &os(&["merge-base", "a", "b"])),
            guard_command(dir, &os(&["status"])),
        ] {
            let args = args(&cmd);
            assert!(
                args.windows(2)
                    .any(|w| w == os(&["-c", "core.commitGraph=false"])),
                "{args:?}"
            );
        }
        // The report keeps the caller's configuration.
        assert!(
            !args(&command(Some(dir), &os(&["status"])))
                .iter()
                .any(|a| a == "core.commitGraph=false")
        );
    }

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
    fn grep_searches_one_fixed_string_in_one_commit() {
        assert_eq!(
            grep_args("0123abc", "--output=x"),
            os(&[
                "grep",
                "-q",
                "-F",
                "--no-textconv",
                "--no-recurse-submodules",
                "-e",
                "--output=x",
                "--end-of-options",
                "0123abc",
                "--",
            ])
        );
    }

    #[test]
    fn grep_files_lists_nul_separated_names_for_a_fixed_string() {
        assert_eq!(
            grep_files_args("0123abc", "--x"),
            os(&[
                "grep",
                "-l",
                "-z",
                "-w",
                "-I",
                "-F",
                "--no-textconv",
                "--no-recurse-submodules",
                "-e",
                "--x",
                "--end-of-options",
                "0123abc",
                "--",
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
