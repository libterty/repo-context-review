// Integration tests must spawn git and the built binary, which the crate bans in src/
// outside git/command.rs. They also write fixture files.
#![allow(clippy::disallowed_methods)]
// Every test file uses a different subset of these helpers.
#![allow(dead_code)]

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use serde_json::Value;
use tempfile::TempDir;

pub const BIN: &str = env!("CARGO_BIN_EXE_repo-context-review");

#[derive(Debug)]
pub struct Failure {
    pub code: Option<i32>,
    pub stdout: String,
    pub stderr: String,
}

/// A throwaway directory holding one repository plus an isolated git configuration.
pub struct Fixture {
    dir: TempDir,
    root: PathBuf,
    home: PathBuf,
    config: PathBuf,
    pub repo: PathBuf,
}

impl Fixture {
    /// Isolated HOME and git config, but no repository yet.
    pub fn bare(name: &str) -> Fixture {
        let dir = tempfile::tempdir().expect("tempdir");
        // Canonical, so GIT_CEILING_DIRECTORIES matches what git sees on macOS (/var -> /private/var).
        let root = without_verbatim_prefix(dir.path().canonicalize().expect("canonicalize"));
        let home = root.join("home");
        std::fs::create_dir(&home).expect("home");
        // An empty file rather than /dev/null, which Windows does not have.
        let config = root.join("gitconfig");
        std::fs::write(&config, "").expect("config");
        let repo = root.join(name);
        Fixture {
            dir,
            root,
            home,
            config,
            repo,
        }
    }

    /// A plain directory that is not a repository.
    pub fn plain(name: &str) -> Fixture {
        let fx = Fixture::bare(name);
        std::fs::create_dir(&fx.repo).expect("dir");
        fx
    }

    pub fn mkdir(&self, relative: &str) -> PathBuf {
        let dir = self.repo.join(relative);
        std::fs::create_dir(&dir).expect("mkdir");
        dir
    }

    /// An initialised repository on branch `main` with no commits.
    pub fn init(name: &str) -> Fixture {
        let fx = Fixture::bare(name);
        std::fs::create_dir(&fx.repo).expect("repo dir");
        fx.git(&["init", "-q", "-b", "main"]);
        fx.git(&["config", "user.name", "Fixture"]);
        fx.git(&["config", "user.email", "test@example.org"]);
        fx
    }

    /// One commit with one file.
    pub fn minimal() -> Fixture {
        let fx = Fixture::init("repo");
        fx.write("README.md", "hello\n");
        fx.commit("Initial");
        fx
    }

    /// The first fixture of the Python smoke tests: main with orders and analytics, a `feature` branch
    /// that changes pricing.py, a staged notes.md and an unstaged edit to orders/api.py.
    pub fn payment() -> Fixture {
        let fx = Fixture::init("example");
        fx.write(
            "orders/pricing.py",
            "def payable_cents(items):\n    return sum(items)\n",
        );
        fx.write(
            "orders/checkout.py",
            "from .pricing import payable_cents as due\n\n\
             def checkout(items, gateway):\n    cents = due(items)\n\
             \x20   return gateway.charge(amount_cents=cents)\n",
        );
        fx.write(
            "orders/api.py",
            "from .checkout import checkout\n\ndef submit(request, gateway):\n\
             \x20   return checkout(request['lines'], gateway)\n",
        );
        fx.write(
            "analytics/report.py",
            "def payable_cents(total):\n    return total * 100\n\n\
             def report(total):\n    return payable_cents(total)\n",
        );
        fx.write(
            "docs/adr/004-payment.md",
            "Order lines and gateway amounts use integer cents.\n",
        );
        fx.write(
            "tests/test_order.py",
            "from orders.pricing import payable_cents\n\n\
             def test_empty():\n    assert payable_cents([]) == 0\n",
        );
        fx.commit("Keep payments in cents per ADR 004");
        fx.git(&["switch", "-qc", "feature"]);
        fx.write(
            "orders/pricing.py",
            "def payable_cents(items):\n    return round(sum(items) / 100, 2)\n",
        );
        fx.commit("Normalize pricing amounts");
        fx.write("notes.md", "Unrelated\n");
        fx.git(&["add", "notes.md"]);
        fx.append("orders/api.py", "# local\n");
        fx
    }

    /// The second fixture of the Python smoke tests, up to the point where `local` is untracked.
    pub fn event() -> Fixture {
        let fx = Fixture::init("event example");
        fx.write("old name.py", "def archived():\n    pass\n");
        fx.write(
            "service.ts",
            "export function emitOrder() {\n   publish(\"order.created\", { orderId: 1 })\n}\n",
        );
        fx.write(
            "consumer.py",
            "def receive(msg):\n    return msg[\"orderId\"] # order.created\n",
        );
        fx.write(".env.prod", "order.created");
        fx.write("測試 test.txt", "not a match");
        #[cfg(unix)]
        std::os::unix::fs::symlink(".env.prod", fx.repo.join("link")).expect("symlink");
        fx.commit("First event");
        fx.git(&["switch", "-qc", "topic"]);
        fx.write(
            "service.ts",
            "export function emitOrder() {\n   publish(\"order.created\", { order_id: 1 })\n}\n",
        );
        std::fs::remove_file(fx.repo.join("old name.py")).expect("remove");
        fx.write("renamed.py", "def active():\n    pass\n");
        fx.commit("Change event field");
        fx.write("test.py", "def malformed(:\n");
        fx.git(&["add", "test.py"]);
        fx.write("test.py", "def fixed():\n    pass\n");
        fx.write("local", "order.created");
        fx
    }

    /// The third fixture of the Python smoke tests, on a new branch `update` just before the first `map`:
    /// independent components (web, worker, infra, api, db) that each name different technologies.
    pub fn polyglot() -> Fixture {
        let fx = Fixture::init("polyglot");
        fx.write(
            "web/package.json",
            &serde_json::json!({
                "name": "express", "description": "Django Redis",
                "dependencies": {"react": "1", "pg": "1"},
                "devDependencies": {"vue": "2"},
                "scripts": {"dev": "echo DO_NOT_EMIT"},
            })
            .to_string(),
        );
        fx.write("web/main.tsx", "export const title = 'example'\n");
        fx.write(
            "worker/go.mod",
            "module example.org/worker\nrequire github.com/gin-gonic/gin v1.0.0\n",
        );
        fx.write("worker/job.go", "package worker\n");
        fx.write("infra/main.tf", "# infrastructure marker\n");
        fx.write("infra/service/Dockerfile", "FROM scratch\n");
        fx.write("docs/README.md", "FastAPI and MySQL are examples only\n");
        fx.write(
            "secrets/package.json",
            r#"{"dependencies":{"mongoose":"1"}}"#,
        );
        fx.write(
            "api/requirements.txt",
            "# Django\nflask==1\npsycopg[binary]==2\n",
        );
        fx.write("api/app.py", "value = 1\n");
        fx.write("db/Cargo.toml", "[dependencies]\nrusqlite = \"1\"\n");
        fx.write("db/lib.rs", "pub fn run() {}\n");
        fx.commit("Set up independent components");
        fx.git(&["switch", "-qc", "update"]);
        fx
    }

    /// The fourth fixture of the Python smoke tests: one file in a language nobody recognises,
    /// committed, then edited in the working tree.
    pub fn unknown() -> Fixture {
        let fx = Fixture::init("unknown");
        fx.write("src/main.custom", "value\n");
        fx.commit("Unrecognized language");
        fx.write("src/main.custom", "new value\n");
        fx
    }

    /// Writes `data` into the object database and returns its id.
    pub fn blob(&self, data: &[u8]) -> String {
        let scratch = self.root().join("blob.tmp");
        std::fs::write(&scratch, data).expect("write blob");
        let id = self.git(&["hash-object", "-w", scratch.to_str().expect("utf8 path")]);
        std::fs::remove_file(&scratch).expect("remove");
        id.trim().to_owned()
    }

    /// Puts an entry into the index without a file on disk: names that no file system accepts
    /// (invalid UTF-8, newlines, `*`) and links that need no symlink privilege.
    pub fn stage_raw(&self, mode: &str, path: &[u8], data: &[u8]) {
        let spec = std::ffi::OsString::from(format!("{mode},{},", self.blob(data)));
        let mut arg = spec;
        arg.push(repo_context_review::paths::os_from_bytes(path));
        let mut cmd = Command::new("git");
        // Git for Windows sets core.protectNTFS, which refuses these names in the index. The
        // fixture needs them there, as a repository created on Linux would have them.
        cmd.args([
            "-c",
            "core.protectNTFS=false",
            "update-index",
            "--add",
            "--cacheinfo",
        ])
        .arg(arg)
        .current_dir(&self.repo);
        self.configure(&mut cmd);
        let out = cmd.output().expect("spawn git");
        assert!(
            out.status.success(),
            "update-index failed: {}",
            String::from_utf8_lossy(&out.stderr)
        );
    }

    /// Puts many entries with the same content into the index in one git call (`--index-info`
    /// reads them from stdin), for tests that need thousands of files. Nothing is written to disk.
    pub fn stage_many(&self, paths: &[String], data: &[u8]) {
        use std::io::Write as _;
        let id = self.blob(data);
        let mut cmd = Command::new("git");
        cmd.args([
            "-c",
            "core.protectNTFS=false",
            "update-index",
            "--index-info",
        ])
        .current_dir(&self.repo)
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::piped());
        self.configure(&mut cmd);
        let mut child = cmd.spawn().expect("spawn git");
        let mut stdin = child.stdin.take().expect("stdin");
        let input: String = paths
            .iter()
            .map(|path| format!("100644 {id} 0\t{path}\n"))
            .collect();
        // Writing happens on this thread: the entries are far smaller than a pipe buffer's
        // worth of git output, which is discarded.
        stdin.write_all(input.as_bytes()).expect("write index info");
        drop(stdin);
        let out = child.wait_with_output().expect("wait for git");
        assert!(
            out.status.success(),
            "update-index failed: {}",
            String::from_utf8_lossy(&out.stderr)
        );
    }

    /// Drops an entry from the index, whatever its name.
    pub fn unstage_raw(&self, path: &[u8]) {
        let mut cmd = Command::new("git");
        cmd.args([
            "-c",
            "core.protectNTFS=false",
            "update-index",
            "--force-remove",
            "--",
        ])
        .arg(repo_context_review::paths::os_from_bytes(path))
        .current_dir(&self.repo);
        self.configure(&mut cmd);
        let out = cmd.output().expect("spawn git");
        assert!(
            out.status.success(),
            "update-index failed: {}",
            String::from_utf8_lossy(&out.stderr)
        );
    }

    /// Commits the index as it is: `commit()` would run `add -A` and drop raw entries that have no file.
    pub fn commit_index(&self, message: &str) {
        self.git(&["commit", "-qm", message]);
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    pub fn home(&self) -> &Path {
        &self.home
    }

    pub fn tempdir(&self) -> &Path {
        self.dir.path()
    }

    /// Environment shared by git and the binary under test: no inherited GIT_*, no system or
    /// global config, HOME and USERPROFILE (Windows) inside the sandbox.
    pub fn configure<'a>(&self, cmd: &'a mut Command) -> &'a mut Command {
        for (key, _) in std::env::vars_os() {
            if key.to_string_lossy().starts_with("GIT_") {
                cmd.env_remove(&key);
            }
        }
        cmd.env("HOME", &self.home)
            .env("USERPROFILE", &self.home)
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .env("GIT_CONFIG_GLOBAL", &self.config)
            .env("GIT_CEILING_DIRECTORIES", &self.root)
    }

    pub fn git_output(&self, args: &[&str]) -> Output {
        let mut cmd = Command::new("git");
        cmd.args(args).current_dir(&self.repo);
        self.configure(&mut cmd);
        cmd.output().expect("spawn git")
    }

    /// Runs git, panics when it fails, returns stdout.
    pub fn git(&self, args: &[&str]) -> String {
        let out = self.git_output(args);
        assert!(
            out.status.success(),
            "git {args:?} failed: {}",
            String::from_utf8_lossy(&out.stderr)
        );
        String::from_utf8(out.stdout).expect("utf8")
    }

    pub fn rev(&self, name: &str) -> String {
        self.git(&["rev-parse", name]).trim().to_owned()
    }

    pub fn write(&self, path: &str, content: &str) {
        let target = self.repo.join(path);
        if let Some(parent) = target.parent() {
            std::fs::create_dir_all(parent).expect("mkdir");
        }
        std::fs::write(target, content).expect("write");
    }

    /// Writes a file next to the repository, in no work tree, and returns its path.
    pub fn write_outside(&self, name: &str, content: &str) -> PathBuf {
        let target = self.root.join(name);
        std::fs::write(&target, content).expect("write");
        target
    }

    pub fn append(&self, path: &str, content: &str) {
        let old = std::fs::read_to_string(self.repo.join(path)).expect("read");
        self.write(path, &format!("{old}{content}"));
    }

    pub fn commit(&self, message: &str) {
        self.git(&["add", "-A"]);
        self.git(&["commit", "-qm", message]);
    }

    /// Runs the built binary in `cwd` and returns the raw output.
    pub fn run_in(&self, cwd: &Path, args: &[&str]) -> Output {
        let mut cmd = Command::new(BIN);
        cmd.args(args).current_dir(cwd);
        self.configure(&mut cmd);
        cmd.output().expect("spawn binary")
    }

    pub fn run(&self, args: &[&str]) -> Output {
        self.run_in(&self.repo, args)
    }

    /// Runs the binary, expects exit 0 and ASCII-only JSON on stdout, returns the parsed value.
    pub fn call(&self, args: &[&str]) -> Value {
        let out = self.run(args);
        assert_eq!(
            out.status.code(),
            Some(0),
            "{args:?} failed: {}",
            String::from_utf8_lossy(&out.stderr)
        );
        let stdout = String::from_utf8(out.stdout).expect("utf8 stdout");
        assert!(stdout.is_ascii(), "stdout must be ASCII: {stdout}");
        serde_json::from_str(&stdout).expect("stdout is JSON")
    }

    /// Runs the binary and returns its exit code, stdout and stderr whatever they are.
    pub fn call_fail(&self, args: &[&str]) -> Failure {
        failure(self.run(args))
    }

    /// `git status --porcelain` and the bytes of `.git/index`, without touching the index.
    pub fn state(&self) -> (String, Vec<u8>) {
        let status = self.git(&["--no-optional-locks", "status", "--porcelain"]);
        let index = std::fs::read(self.repo.join(".git/index")).expect("index");
        (status, index)
    }
}

/// Windows canonical paths start with `\\?\`, which git does not accept in environment variables.
fn without_verbatim_prefix(path: PathBuf) -> PathBuf {
    match path.to_str().and_then(|text| text.strip_prefix(r"\\?\")) {
        Some(rest) => PathBuf::from(rest),
        None => path,
    }
}

pub fn failure(out: Output) -> Failure {
    Failure {
        code: out.status.code(),
        stdout: String::from_utf8_lossy(&out.stdout).into_owned(),
        stderr: String::from_utf8_lossy(&out.stderr).into_owned(),
    }
}
