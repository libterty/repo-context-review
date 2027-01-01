//! Loading the knowledge base config from fixed, trusted places.
//!
//! The endpoint and the token file come only from two files: the user's
//! `${XDG_CONFIG_HOME:-~/.config}/repo-context-review/kb.json` and the administrator's
//! `/etc/repo-context-review/kb.json`. No environment variable names an endpoint or a
//! credential, and nothing is read from the reviewed repository: a config inside the
//! repository, or inside a project install of the skill, is refused. A file that is a symlink,
//! has another owner than the user or root, or that group or others can write is refused too,
//! and so is a config or token file inside any Git work tree.
//! The token file is only checked with `stat`; its contents are never read here.
//!
//! The administrator's file can switch the client off (`disabled`) and limit the endpoints
//! (`allowed_endpoints`, exact strings). The user's file cannot override either.
//!
//! The ownership check compares with the owner of the home directory because the standard
//! library cannot tell the current user id without `unsafe` (and the crate forbids it). The
//! transport script only passes a HOME that the current user owns, or an empty one.

use std::collections::BTreeMap;
use std::ffi::OsString;
use std::fs::{File, Metadata};
use std::io::Read as _;
use std::net::{Ipv4Addr, Ipv6Addr};
use std::path::{Component, Path, PathBuf};

use serde::Deserialize;

use crate::git::Git;

/// The administrator's file.
pub const ADMIN_PATH: &str = "/etc/repo-context-review/kb.json";
/// The variable only a `test-kb-config` build reads.
#[cfg(feature = "test-kb-config")]
const TEST_CONFIG_VAR: &str = "RCR_TEST_KB_CONFIG";
/// The default wait, in milliseconds, when the config has no `deadline_ms`.
pub const DEFAULT_DEADLINE_MS: u32 = 5000;
const MAX_DEADLINE_MS: u32 = 60_000;
/// The most excerpt characters a config may ask for.
pub const MAX_EXCERPT_CHARS: u32 = 32_000;
const MAX_CONFIG_BYTES: u64 = 64 * 1024;

/// Where the two config files are, and whose files count as the user's.
pub struct Locations {
    pub user: Option<PathBuf>,
    pub admin: PathBuf,
    /// Besides root, files of this owner are trusted.
    pub trusted_uid: Option<u32>,
}

impl Locations {
    /// The fixed places, from `HOME` and `XDG_CONFIG_HOME`.
    pub fn standard() -> Locations {
        let locations = Locations::from_env(
            std::env::var_os("HOME"),
            std::env::var_os("XDG_CONFIG_HOME"),
        );
        #[cfg(feature = "test-kb-config")]
        let locations = locations.with_test_config(std::env::var_os(TEST_CONFIG_VAR));
        locations
    }

    /// Test-only build (`test-kb-config`): an absolute `path` replaces the user's config path,
    /// and any other value (relative or empty) leaves no user config, so a mistyped override
    /// never falls back to the real one. Nothing else changes: the user stays the owner of `HOME`, the administrator's file still
    /// wins, and the file and its token pass the same trust rules. Without a trusted user
    /// there is no user config to replace.
    #[cfg(feature = "test-kb-config")]
    fn with_test_config(mut self, path: Option<OsString>) -> Locations {
        let Some(path) = path.map(PathBuf::from) else {
            return self;
        };
        self.user = (path.is_absolute() && self.trusted_uid.is_some()).then_some(path);
        self
    }

    /// Only `XDG_CONFIG_HOME` (when absolute) and `HOME` choose the user's path; the trust
    /// rules below apply wherever it points. Without a `HOME` that is an absolute path to an
    /// existing folder there is no user config and no trusted user besides root, so the client
    /// stays off. The password database is never asked (the standard
    /// library's home lookup would fall back to it), so an empty `HOME`, which the transport
    /// script sets when it finds no usable home, really means no user config.
    pub fn from_env(home: Option<OsString>, xdg: Option<OsString>) -> Locations {
        let admin = PathBuf::from(ADMIN_PATH);
        let home = home
            .map(PathBuf::from)
            .filter(|path| path.is_absolute() && path.is_dir());
        let trusted_uid = home.as_deref().and_then(owner_of);
        if trusted_uid.is_none() {
            return Locations {
                user: None,
                admin,
                trusted_uid: None,
            };
        }
        Locations {
            user: user_path(xdg, home),
            admin,
            trusted_uid,
        }
    }
}

/// `$XDG_CONFIG_HOME/repo-context-review/kb.json`, or under `~/.config`. A relative or empty
/// `XDG_CONFIG_HOME` is ignored, as the XDG specification says; so is a relative home.
fn user_path(xdg: Option<OsString>, home: Option<PathBuf>) -> Option<PathBuf> {
    let base = xdg
        .map(PathBuf::from)
        .filter(|path| path.is_absolute())
        .or_else(|| {
            home.filter(|path| path.is_absolute())
                .map(|path| path.join(".config"))
        })?;
    Some(base.join("repo-context-review").join("kb.json"))
}

/// The outcome of looking for a config.
pub enum Loaded {
    /// No config file: the client is off and says nothing.
    Absent,
    /// A config exists and the client stays off. `code` is stable; `detail` is for people.
    Disabled {
        code: &'static str,
        detail: String,
    },
    Enabled(Box<Config>),
}

/// A remote URL, the repository it stands for and the checkouts trusted to use it.
#[derive(Debug)]
pub struct Mapping {
    /// The remote URL, exactly as configured in Git.
    pub remote: String,
    pub repo: RepoRef,
    /// The absolute top-level folders of the checkouts trusted for this remote, as written.
    pub paths: Vec<PathBuf>,
}

#[derive(Debug, PartialEq, Eq)]
pub struct RepoRef {
    pub org: String,
    pub provider_instance: String,
    pub repository: String,
}

/// The model that receives the result, sent as the one recipient.
#[derive(Debug, PartialEq, Eq)]
pub struct Model {
    pub provider: String,
    pub region: String,
}

#[derive(Debug)]
pub struct Config {
    pub endpoint: String,
    pub token_file: PathBuf,
    pub repos: Vec<Mapping>,
    pub model: Model,
    /// The audience of a query for the agent's own use.
    pub audience_internal: String,
    /// The audience of a query for text that goes to a pull request, when the config has one.
    pub audience_outward: Option<String>,
    pub deadline_ms: u32,
    pub max_excerpt_chars: Option<u32>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawConfig {
    endpoint: String,
    token_file: PathBuf,
    repos: BTreeMap<String, RawRepo>,
    recipients_model: RawModel,
    audiences: RawAudiences,
    deadline_ms: Option<u64>,
    max_excerpt_chars: Option<u64>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawRepo {
    org: String,
    provider_instance: String,
    repository: String,
    /// Optional here so a missing list gets a message that says what to add.
    paths: Option<Vec<PathBuf>>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawModel {
    provider: String,
    region: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawAudiences {
    internal: String,
    outward: Option<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Admin {
    #[serde(default)]
    disabled: bool,
    allowed_endpoints: Option<Vec<String>>,
}

/// What every check compares with.
struct Trust {
    repo_top: PathBuf,
    uid: Option<u32>,
}

fn rejected(detail: String) -> Loaded {
    Loaded::Disabled {
        code: "config_rejected",
        detail,
    }
}

/// Loads the config for the checkout at `repo_top`. Anything doubtful disables the client.
pub fn load(locations: &Locations, repo_top: &Path) -> Loaded {
    let trust = Trust {
        repo_top: repo_top
            .canonicalize()
            .unwrap_or_else(|_| repo_top.to_path_buf()),
        uid: locations.trusted_uid,
    };
    let admin = match read_admin(&locations.admin, &trust) {
        Ok(admin) => admin,
        Err(detail) => return rejected(detail),
    };
    if admin.as_ref().is_some_and(|admin| admin.disabled) {
        return Loaded::Disabled {
            code: "admin_disabled",
            detail: format!("disabled by {}", locations.admin.display()),
        };
    }
    let Some(path) = locations.user.as_deref() else {
        return Loaded::Absent;
    };
    let text = match read_trusted(path, &trust) {
        Ok(Some(text)) => text,
        Ok(None) => return Loaded::Absent,
        Err(detail) => return rejected(detail),
    };
    let config = match parse(&text, &trust) {
        Ok(config) => config,
        Err(detail) => return rejected(format!("{}: {detail}", path.display())),
    };
    let allowed = admin.and_then(|admin| admin.allowed_endpoints);
    if allowed.is_some_and(|list| !list.contains(&config.endpoint)) {
        return Loaded::Disabled {
            code: "endpoint_not_allowed",
            detail: format!(
                "the endpoint is not in allowed_endpoints of {}",
                locations.admin.display()
            ),
        };
    }
    Loaded::Enabled(Box::new(config))
}

fn read_admin(path: &Path, trust: &Trust) -> Result<Option<Admin>, String> {
    let Some(text) = read_trusted(path, trust)? else {
        return Ok(None);
    };
    serde_json::from_str(&text)
        .map(Some)
        .map_err(|err| format!("{}: {err}", path.display()))
}

/// The text of a config file that passes the trust rules, or `None` when there is no file.
fn read_trusted(path: &Path, trust: &Trust) -> Result<Option<String>, String> {
    let shown = path.display();
    let before = match std::fs::symlink_metadata(path) {
        Ok(meta) => meta,
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(err) => return Err(format!("cannot read {shown}: {err}")),
    };
    if before.file_type().is_symlink() {
        return Err(format!("{shown} is a symlink"));
    }
    if !before.is_file() {
        return Err(format!("{shown} is not a regular file"));
    }
    let file = File::open(path).map_err(|err| format!("cannot read {shown}: {err}"))?;
    let meta = file
        .metadata()
        .map_err(|err| format!("cannot read {shown}: {err}"))?;
    if !same_file(&before, &meta) {
        return Err(format!("{shown} changed while it was opened"));
    }
    check_owner_and_mode(&meta, trust.uid, &format!("config {shown}"))?;
    if let Some(dir) = path.parent() {
        let dir_meta = std::fs::metadata(dir)
            .map_err(|err| format!("cannot read {}: {err}", dir.display()))?;
        check_owner_and_mode(
            &dir_meta,
            trust.uid,
            &format!("directory {}", dir.display()),
        )?;
    }
    let canonical = path
        .canonicalize()
        .map_err(|err| format!("cannot resolve {shown}: {err}"))?;
    check_placement(&canonical, trust)?;
    outside_git(&canonical, &format!("config {shown}"))?;
    if meta.len() > MAX_CONFIG_BYTES {
        return Err(format!("{shown} is larger than {MAX_CONFIG_BYTES} bytes"));
    }
    let mut text = String::new();
    file.take(MAX_CONFIG_BYTES)
        .read_to_string(&mut text)
        .map_err(|err| format!("cannot read {shown}: {err}"))?;
    Ok(Some(text))
}

/// Refuses a file inside the reviewed repository or inside a project install of the skill.
fn check_placement(canonical: &Path, trust: &Trust) -> Result<(), String> {
    if canonical.starts_with(&trust.repo_top) {
        return Err(format!(
            "{} is inside the reviewed repository",
            canonical.display()
        ));
    }
    let names: Vec<&std::ffi::OsStr> = canonical
        .components()
        .filter_map(|part| match part {
            Component::Normal(name) => Some(name),
            _ => None,
        })
        .collect();
    let installed = names.windows(3).any(|w| {
        matches!(w, [agent, skills, skill]
            if (*agent == ".claude" || *agent == ".agents")
                && *skills == "skills"
                && *skill == "repo-context-review")
    });
    if installed {
        return Err(format!(
            "{} is inside a project install of the skill",
            canonical.display()
        ));
    }
    Ok(())
}

#[cfg(unix)]
fn owner_of(path: &Path) -> Option<u32> {
    use std::os::unix::fs::MetadataExt;
    std::fs::metadata(path).ok().map(|meta| meta.uid())
}

#[cfg(not(unix))]
fn owner_of(_path: &Path) -> Option<u32> {
    None
}

#[cfg(unix)]
fn same_file(a: &Metadata, b: &Metadata) -> bool {
    use std::os::unix::fs::MetadataExt;
    a.dev() == b.dev() && a.ino() == b.ino()
}

#[cfg(not(unix))]
fn same_file(_a: &Metadata, _b: &Metadata) -> bool {
    false
}

/// Root or the trusted user must own it, and group and others must not be able to write.
#[cfg(unix)]
fn check_owner_and_mode(meta: &Metadata, uid: Option<u32>, what: &str) -> Result<(), String> {
    use std::os::unix::fs::MetadataExt;
    let owner = meta.uid();
    if owner != 0 && Some(owner) != uid {
        return Err(format!("{what} has an unexpected owner (uid {owner})"));
    }
    if meta.mode() & 0o022 != 0 {
        return Err(format!("{what} is writable by group or others"));
    }
    Ok(())
}

#[cfg(not(unix))]
fn check_owner_and_mode(_meta: &Metadata, _uid: Option<u32>, what: &str) -> Result<(), String> {
    Err(format!(
        "{what} cannot be trusted: the knowledge base client supports macOS and Linux only"
    ))
}

/// Only the mode, owner and place of the token file are checked; it is never opened.
fn check_token(path: &Path, trust: &Trust) -> Result<(), String> {
    let shown = path.display();
    if !path.is_absolute() {
        return Err(format!("token_file {shown} must be an absolute path"));
    }
    let meta = std::fs::symlink_metadata(path)
        .map_err(|err| format!("token_file {shown} cannot be read: {err}"))?;
    if meta.file_type().is_symlink() {
        return Err(format!("token_file {shown} is a symlink"));
    }
    if !meta.is_file() {
        return Err(format!("token_file {shown} is not a regular file"));
    }
    check_owner_and_mode(&meta, trust.uid, &format!("token_file {shown}"))?;
    check_token_private(&meta, &format!("token_file {shown}"))?;
    let canonical = path
        .canonicalize()
        .map_err(|err| format!("token_file {shown} cannot be resolved: {err}"))?;
    if canonical.starts_with(&trust.repo_top) {
        return Err(format!(
            "token_file {shown} is inside the reviewed repository"
        ));
    }
    outside_git(&canonical, &format!("token_file {shown}"))
}

/// Refuses a file inside any Git work tree: another checkout can be pointed at through the
/// environment (`XDG_CONFIG_HOME`, `HOME`), and what a repository holds is not the user's to
/// trust. `canonical` is the resolved path of the file.
fn outside_git(canonical: &Path, what: &str) -> Result<(), String> {
    let dir = canonical.parent().unwrap_or(canonical);
    match Git::work_tree_of(dir) {
        Ok(None) => Ok(()),
        Ok(Some(_)) => Err(format!("{what} is inside a Git repository")),
        Err(err) => Err(format!("{what}: cannot check for a repository: {err}")),
    }
}

/// No access at all for group and others.
#[cfg(unix)]
fn check_token_private(meta: &Metadata, what: &str) -> Result<(), String> {
    use std::os::unix::fs::MetadataExt;
    if meta.mode() & 0o077 != 0 {
        return Err(format!("{what} must be private (mode 0600)"));
    }
    Ok(())
}

#[cfg(not(unix))]
fn check_token_private(_meta: &Metadata, _what: &str) -> Result<(), String> {
    Ok(())
}

fn parse(text: &str, trust: &Trust) -> Result<Config, String> {
    let raw: RawConfig = serde_json::from_str(text).map_err(|err| err.to_string())?;
    validate_endpoint(&raw.endpoint).map_err(|err| format!("endpoint: {err}"))?;
    check_token(&raw.token_file, trust)?;
    let deadline_ms = match raw.deadline_ms {
        None => DEFAULT_DEADLINE_MS,
        Some(value) => bounded("deadline_ms", value, MAX_DEADLINE_MS)?,
    };
    let max_excerpt_chars = raw
        .max_excerpt_chars
        .map(|value| bounded("max_excerpt_chars", value, MAX_EXCERPT_CHARS))
        .transpose()?;
    non_empty("audiences.internal", &raw.audiences.internal)?;
    if let Some(outward) = &raw.audiences.outward {
        non_empty("audiences.outward", outward)?;
    }
    non_empty("recipients_model.provider", &raw.recipients_model.provider)?;
    non_empty("recipients_model.region", &raw.recipients_model.region)?;
    let repos = repo_map(raw.repos)?;
    Ok(Config {
        endpoint: raw.endpoint,
        token_file: raw.token_file,
        repos,
        model: Model {
            provider: raw.recipients_model.provider,
            region: raw.recipients_model.region,
        },
        audience_internal: raw.audiences.internal,
        audience_outward: raw.audiences.outward,
        deadline_ms,
        max_excerpt_chars,
    })
}

/// The remote URLs, the repositories they stand for and their trusted checkouts; at least one.
fn repo_map(raw: BTreeMap<String, RawRepo>) -> Result<Vec<Mapping>, String> {
    if raw.is_empty() {
        return Err("repos: needs at least one repository".to_owned());
    }
    raw.into_iter()
        .map(|(remote, repo)| {
            if remote.is_empty() || remote.chars().any(char::is_control) {
                return Err("repos: a remote URL is empty or has control characters".to_owned());
            }
            non_empty("repos org", &repo.org)?;
            non_empty("repos provider_instance", &repo.provider_instance)?;
            non_empty("repos repository", &repo.repository)?;
            let paths = trusted_paths(repo.paths)?;
            Ok(Mapping {
                remote,
                repo: RepoRef {
                    org: repo.org,
                    provider_instance: repo.provider_instance,
                    repository: repo.repository,
                },
                paths,
            })
        })
        .collect()
}

/// At least one absolute path. A mapping without `paths` is refused, so a remote URL alone,
/// which any checkout can claim in its own `.git/config`, never selects a repository.
fn trusted_paths(paths: Option<Vec<PathBuf>>) -> Result<Vec<PathBuf>, String> {
    let paths = paths.unwrap_or_default();
    if paths.is_empty() {
        return Err(
            "repos paths: list the absolute top-level folder of each checkout you trust for this remote"
                .to_owned(),
        );
    }
    if paths.iter().any(|path| !path.is_absolute()) {
        return Err("repos paths: each path must be absolute".to_owned());
    }
    Ok(paths)
}

fn non_empty(name: &str, value: &str) -> Result<(), String> {
    if value.trim().is_empty() {
        return Err(format!("{name}: must not be empty"));
    }
    Ok(())
}

/// `value` from 1 to `max`.
fn bounded(name: &str, value: u64, max: u32) -> Result<u32, String> {
    u32::try_from(value)
        .ok()
        .filter(|value| (1..=max).contains(value))
        .ok_or_else(|| format!("{name}: must be from 1 to {max}"))
}

/// `https`, or `http` only for a loopback host; a host and an optional port; no user name or
/// password, query, fragment, whitespace or backslash.
fn validate_endpoint(endpoint: &str) -> Result<(), String> {
    if endpoint
        .chars()
        .any(|c| c.is_control() || c.is_whitespace() || c == '\\')
    {
        return Err("has whitespace, control characters or a backslash".to_owned());
    }
    let (scheme, rest) = endpoint
        .split_once("://")
        .ok_or("must start with https://")?;
    if scheme != "https" && scheme != "http" {
        return Err("only https is allowed (http only for localhost)".to_owned());
    }
    if rest.contains(['?', '#']) {
        return Err("must not have a query or a fragment".to_owned());
    }
    let authority = rest.split('/').next().unwrap_or_default();
    if authority.contains('@') {
        return Err("must not have a user name or password".to_owned());
    }
    let (host, port) = split_host_port(authority)?;
    if let Some(port) = port {
        let valid = !port.is_empty()
            && port.bytes().all(|b| b.is_ascii_digit())
            && port.parse::<u16>().is_ok_and(|n| n != 0);
        if !valid {
            return Err("the port must be from 1 to 65535".to_owned());
        }
    }
    if scheme == "http" && !is_loopback(host) {
        return Err("http is allowed only for localhost, 127.0.0.0/8 and ::1".to_owned());
    }
    Ok(())
}

/// The host (without brackets for an IPv6 address) and the port text, if any.
fn split_host_port(authority: &str) -> Result<(&str, Option<&str>), String> {
    if let Some(inner) = authority.strip_prefix('[') {
        let (host, after) = inner
            .split_once(']')
            .ok_or("an IPv6 host needs a closing ]")?;
        host.parse::<Ipv6Addr>()
            .map_err(|_| "not an IPv6 address".to_owned())?;
        return match after {
            "" => Ok((host, None)),
            _ => after
                .strip_prefix(':')
                .map(|port| (host, Some(port)))
                .ok_or_else(|| "unexpected text after the IPv6 host".to_owned()),
        };
    }
    let (host, port) = match authority.rsplit_once(':') {
        Some((host, port)) => (host, Some(port)),
        None => (authority, None),
    };
    let valid = !host.is_empty()
        && host
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '.' || c == '-');
    if !valid {
        return Err("needs a host of letters, digits, dots and hyphens".to_owned());
    }
    Ok((host, port))
}

fn is_loopback(host: &str) -> bool {
    host.eq_ignore_ascii_case("localhost")
        || host.parse::<Ipv4Addr>().is_ok_and(|ip| ip.is_loopback())
        || host.parse::<Ipv6Addr>().is_ok_and(|ip| ip.is_loopback())
}

#[cfg(test)]
#[cfg(unix)]
#[allow(clippy::disallowed_methods)] // the tests lay out config files in a temporary folder
mod tests {
    use super::*;
    use std::os::unix::fs::{MetadataExt, PermissionsExt, symlink};

    struct Setup {
        dir: tempfile::TempDir,
        repo: PathBuf,
        token: PathBuf,
    }

    fn chmod(path: &Path, mode: u32) {
        std::fs::set_permissions(path, std::fs::Permissions::from_mode(mode)).expect("chmod");
    }

    fn setup() -> Setup {
        let dir = tempfile::tempdir().expect("tempdir");
        let base = dir.path().canonicalize().expect("canonical");
        let repo = base.join("repo");
        std::fs::create_dir(&repo).expect("repo");
        let secrets = base.join("secrets");
        std::fs::create_dir(&secrets).expect("secrets");
        let token = secrets.join("token");
        std::fs::write(&token, "synthetic-token-not-read").expect("token");
        chmod(&token, 0o600);
        let cfg = base.join("cfg");
        std::fs::create_dir(&cfg).expect("cfg");
        chmod(&cfg, 0o755);
        Setup { dir, repo, token }
    }

    impl Setup {
        fn base(&self) -> PathBuf {
            self.dir.path().canonicalize().expect("canonical")
        }
        fn user_path(&self) -> PathBuf {
            self.base().join("cfg").join("kb.json")
        }
        fn admin_path(&self) -> PathBuf {
            self.base().join("admin.json")
        }
        fn locations(&self) -> Locations {
            Locations {
                user: Some(self.user_path()),
                admin: self.admin_path(),
                trusted_uid: Some(std::fs::metadata(self.base()).expect("meta").uid()),
            }
        }
        fn put(&self, path: &Path, text: &str) {
            std::fs::write(path, text).expect("write config");
            chmod(path, 0o600);
        }
        fn put_user(&self, text: &str) {
            self.put(&self.user_path(), text);
        }
        fn valid(&self) -> serde_json::Value {
            serde_json::json!({
                "endpoint": "https://kb.example.invalid",
                "token_file": self.token,
                "repos": {
                    "https://scm.example.invalid/example-org/repo-17": {
                        "org": "example-org",
                        "provider_instance": "scm.example.invalid",
                        "repository": "repo-17",
                        "paths": [self.repo]
                    }
                },
                "recipients_model": {"provider": "example-model", "region": "example-region"},
                "audiences": {"internal": "self", "outward": "example-readers"}
            })
        }
        fn load(&self) -> Loaded {
            load(&self.locations(), &self.repo)
        }
    }

    fn rejected(loaded: &Loaded) -> &str {
        match loaded {
            Loaded::Disabled { code, detail } => {
                assert_eq!(*code, "config_rejected", "{detail}");
                detail
            }
            Loaded::Absent => panic!("expected a rejection, got Absent"),
            Loaded::Enabled(_) => panic!("expected a rejection, got Enabled"),
        }
    }

    fn enabled(loaded: Loaded) -> Box<Config> {
        match loaded {
            Loaded::Enabled(config) => config,
            Loaded::Absent => panic!("expected Enabled, got Absent"),
            Loaded::Disabled { code, detail } => panic!("expected Enabled: {code}: {detail}"),
        }
    }

    #[test]
    fn no_file_means_absent() {
        assert!(matches!(setup().load(), Loaded::Absent));
        let none = Locations {
            user: None,
            admin: PathBuf::from("/nonexistent/admin.json"),
            trusted_uid: None,
        };
        assert!(matches!(load(&none, Path::new("/")), Loaded::Absent));
    }

    #[test]
    fn a_valid_config_loads_with_defaults() {
        let s = setup();
        s.put_user(&s.valid().to_string());
        let config = enabled(s.load());
        assert_eq!(config.endpoint, "https://kb.example.invalid");
        assert_eq!(config.token_file, s.token);
        assert_eq!(config.deadline_ms, 5000);
        assert_eq!(config.max_excerpt_chars, None);
        assert_eq!(config.audience_internal, "self");
        assert_eq!(config.audience_outward.as_deref(), Some("example-readers"));
        assert_eq!(config.model.provider, "example-model");
        assert_eq!(config.model.region, "example-region");
        let mapping = config.repos.first().expect("one repo");
        assert_eq!(
            mapping.remote,
            "https://scm.example.invalid/example-org/repo-17"
        );
        assert_eq!(mapping.repo.repository, "repo-17");
        assert_eq!(mapping.paths, std::slice::from_ref(&s.repo));
    }

    #[test]
    fn a_mapping_needs_absolute_trusted_paths() {
        let remote = "https://scm.example.invalid/example-org/repo-17";
        for (paths, message) in [
            (None, "list the absolute top-level folder"),
            (
                Some(serde_json::json!([])),
                "list the absolute top-level folder",
            ),
            (
                Some(serde_json::json!(["relative/work"])),
                "must be absolute",
            ),
        ] {
            let s = setup();
            let mut config = s.valid();
            match &paths {
                None => {
                    config["repos"][remote]
                        .as_object_mut()
                        .expect("repo")
                        .remove("paths");
                }
                Some(paths) => config["repos"][remote]["paths"] = paths.clone(),
            }
            s.put_user(&config.to_string());
            let loaded = s.load();
            assert!(rejected(&loaded).contains(message), "{paths:?}");
        }
    }

    #[test]
    fn limits_are_checked() {
        for (key, value, ok) in [
            ("deadline_ms", 1, true),
            ("deadline_ms", 60_000, true),
            ("deadline_ms", 0, false),
            ("deadline_ms", 60_001, false),
            ("max_excerpt_chars", 1, true),
            ("max_excerpt_chars", 32_000, true),
            ("max_excerpt_chars", 0, false),
            ("max_excerpt_chars", 32_001, false),
        ] {
            let s = setup();
            let mut doc = s.valid();
            doc[key] = value.into();
            s.put_user(&doc.to_string());
            let loaded = s.load();
            if ok {
                let config = enabled(loaded);
                if key == "deadline_ms" {
                    assert_eq!(u64::from(config.deadline_ms), value);
                } else {
                    assert_eq!(config.max_excerpt_chars.map(u64::from), Some(value));
                }
            } else {
                assert!(rejected(&loaded).contains(key), "{key}={value}");
            }
        }
    }

    #[test]
    fn a_malformed_config_is_refused() {
        let cases: [fn(&mut serde_json::Value); 9] = [
            |d| d["surprise"] = true.into(),
            |d| {
                d.as_object_mut()
                    .expect("object")
                    .remove("recipients_model");
            },
            |d| d["recipients_model"]["provider"] = "".into(),
            |d| d["audiences"]["internal"] = "".into(),
            |d| d["audiences"]["outward"] = "".into(),
            |d| d["repos"] = serde_json::json!({}),
            |d| d["repos"]["https://scm.example.invalid/example-org/repo-17"]["org"] = "".into(),
            |d| d["endpoint"] = 5.into(),
            |d| d["token_file"] = "relative/token".into(),
        ];
        for edit in cases {
            let s = setup();
            let mut doc = s.valid();
            edit(&mut doc);
            s.put_user(&doc.to_string());
            rejected(&s.load());
        }
        let s = setup();
        s.put_user("{not json");
        rejected(&s.load());
        s.put_user("[]");
        rejected(&s.load());
    }

    #[test]
    fn endpoints_must_be_https_or_plain_http_on_loopback_without_credentials() {
        let good = [
            "https://kb.example.invalid",
            "https://kb.example.invalid/v1/",
            "https://kb.example.invalid:8443/x",
            "http://localhost",
            "http://localhost:8080/x",
            "http://127.0.0.1:9",
            "http://127.1.2.3",
            "http://[::1]:8080",
            "https://[2001:db8::1]/x",
        ];
        let bad = [
            "http://kb.example.invalid",
            "http://localhost.example.invalid",
            "http://127.0.0.1.example.invalid",
            "http://10.0.0.1",
            "https://user@kb.example.invalid",
            "https://user:pw@kb.example.invalid",
            "https://kb.example.invalid@evil.example.invalid",
            "ftp://kb.example.invalid",
            "HTTPS://kb.example.invalid",
            "https://",
            "https:///x",
            "https://kb.example.invalid?x=1",
            "https://kb.example.invalid/x#f",
            "https://kb.example.invalid/a b",
            "https://kb.example.invalid/\u{7f}",
            "https://kb.example.invalid\\x",
            "https://kb.example.invalid:0",
            "https://kb.example.invalid:99999",
            "https://kb.example.invalid:",
            "https://[::1",
            "https://[nonsense]/",
            "kb.example.invalid",
            "",
        ];
        for endpoint in good.iter().chain(&bad) {
            let result = validate_endpoint(endpoint);
            let expect_ok = good.contains(endpoint);
            assert_eq!(result.is_ok(), expect_ok, "{endpoint:?}: {result:?}");
        }
    }

    #[test]
    fn a_symlinked_config_is_refused() {
        let s = setup();
        let real = s.base().join("real.json");
        s.put(&real, &s.valid().to_string());
        symlink(&real, s.user_path()).expect("symlink");
        assert!(rejected(&s.load()).contains("symlink"));
    }

    #[test]
    fn a_config_that_others_can_write_is_refused() {
        for mode in [0o660, 0o606, 0o666, 0o620] {
            let s = setup();
            s.put_user(&s.valid().to_string());
            chmod(&s.user_path(), mode);
            assert!(rejected(&s.load()).contains("writable"), "{mode:o}");
        }
        let s = setup();
        s.put_user(&s.valid().to_string());
        chmod(&s.user_path(), 0o644);
        enabled(s.load());
    }

    #[test]
    fn a_config_in_a_directory_others_can_write_is_refused() {
        let s = setup();
        s.put_user(&s.valid().to_string());
        chmod(&s.base().join("cfg"), 0o777);
        assert!(rejected(&s.load()).contains("writable"));
    }

    #[test]
    fn a_config_owned_by_someone_else_is_refused() {
        let s = setup();
        s.put_user(&s.valid().to_string());
        let owner = std::fs::metadata(s.user_path()).expect("meta").uid();
        if owner == 0 {
            return; // Root-owned files are trusted whoever runs the test.
        }
        let mut locations = s.locations();
        locations.trusted_uid = Some(owner + 1);
        assert!(rejected(&load(&locations, &s.repo)).contains("owner"));
        locations.trusted_uid = None;
        assert!(rejected(&load(&locations, &s.repo)).contains("owner"));
    }

    #[test]
    fn a_config_inside_the_reviewed_repository_is_refused() {
        let s = setup();
        let inside = s.repo.join(".config");
        std::fs::create_dir(&inside).expect("dir");
        let planted = inside.join("kb.json");
        s.put(&planted, &s.valid().to_string());
        let mut locations = s.locations();
        locations.user = Some(planted);
        assert!(rejected(&load(&locations, &s.repo)).contains("repository"));
    }

    #[test]
    fn a_config_reached_through_a_link_into_the_repository_is_refused() {
        let s = setup();
        let planted = s.repo.join("kb.json");
        s.put(&planted, &s.valid().to_string());
        let alias = s.base().join("alias");
        symlink(&s.repo, &alias).expect("symlink");
        let mut locations = s.locations();
        locations.user = Some(alias.join("kb.json"));
        assert!(rejected(&load(&locations, &s.repo)).contains("repository"));
    }

    #[test]
    fn a_config_inside_a_project_install_is_refused() {
        let s = setup();
        for agent in [".claude", ".agents"] {
            let dir = s.base().join("other").join(agent).join("skills");
            std::fs::create_dir_all(&dir).expect("dirs");
            let dir = dir.join("repo-context-review");
            std::fs::create_dir(&dir).expect("dir");
            let planted = dir.join("kb.json");
            s.put(&planted, &s.valid().to_string());
            let mut locations = s.locations();
            locations.user = Some(planted);
            assert!(
                rejected(&load(&locations, &s.repo)).contains("install"),
                "{agent}"
            );
        }
    }

    #[test]
    fn the_token_file_is_checked_but_never_read() {
        let s = setup();
        s.put_user(&s.valid().to_string());
        chmod(&s.token, 0o000);
        // Unreadable but private: only metadata is looked at.
        enabled(s.load());
        for mode in [0o640, 0o604, 0o644, 0o660] {
            chmod(&s.token, mode);
            assert!(rejected(&s.load()).contains("token"), "{mode:o}");
        }
        chmod(&s.token, 0o600);
        std::fs::remove_file(&s.token).expect("remove");
        assert!(rejected(&s.load()).contains("token"));
        let real = s.base().join("real-token");
        std::fs::write(&real, "x").expect("write");
        chmod(&real, 0o600);
        symlink(&real, &s.token).expect("symlink");
        assert!(rejected(&s.load()).contains("symlink"));
    }

    /// Makes `dir` the top of a Git repository with files alone, so the tests start no process.
    fn fake_git_repo(dir: &Path) {
        let git = dir.join(".git");
        for sub in ["objects", "refs/heads"] {
            std::fs::create_dir_all(git.join(sub)).expect("git dir");
        }
        std::fs::write(git.join("HEAD"), "ref: refs/heads/main\n").expect("HEAD");
    }

    #[test]
    fn a_config_inside_any_git_repository_is_refused() {
        let s = setup();
        s.put_user(&s.valid().to_string());
        enabled(s.load());
        // The user's file in another checkout, for example one an attacker's XDG_CONFIG_HOME
        // points at.
        fake_git_repo(&s.base().join("cfg"));
        assert!(rejected(&s.load()).contains("Git repository"));
    }

    #[test]
    fn an_admin_config_inside_a_git_repository_is_refused() {
        let s = setup();
        s.put_user(&s.valid().to_string());
        let etc = s.base().join("etc");
        std::fs::create_dir(&etc).expect("etc");
        chmod(&etc, 0o755);
        fake_git_repo(&etc);
        let admin = etc.join("kb.json");
        s.put(&admin, "{}");
        let locations = Locations {
            admin,
            ..s.locations()
        };
        assert!(rejected(&load(&locations, &s.repo)).contains("Git repository"));
    }

    #[test]
    fn a_token_file_inside_the_reviewed_repository_is_refused() {
        let s = setup();
        let inside = s.repo.join("token");
        std::fs::write(&inside, "x").expect("write");
        chmod(&inside, 0o600);
        let mut doc = s.valid();
        doc["token_file"] = serde_json::json!(inside);
        s.put_user(&doc.to_string());
        assert!(rejected(&s.load()).contains("repository"));
    }

    #[test]
    fn the_admin_file_can_disable_everything() {
        let s = setup();
        s.put_user(&s.valid().to_string());
        s.put(&s.admin_path(), r#"{"disabled": true}"#);
        match s.load() {
            Loaded::Disabled { code, .. } => assert_eq!(code, "admin_disabled"),
            _ => panic!("expected admin_disabled"),
        }
        // Also when the user has no config at all.
        std::fs::remove_file(s.user_path()).expect("remove");
        assert!(matches!(
            s.load(),
            Loaded::Disabled {
                code: "admin_disabled",
                ..
            }
        ));
    }

    #[test]
    fn the_admin_file_restricts_endpoints_and_the_user_cannot_override_it() {
        let s = setup();
        s.put_user(&s.valid().to_string());
        s.put(
            &s.admin_path(),
            r#"{"allowed_endpoints": ["https://kb.example.invalid"]}"#,
        );
        enabled(s.load());
        s.put(
            &s.admin_path(),
            r#"{"allowed_endpoints": ["https://other.example.invalid"]}"#,
        );
        match s.load() {
            Loaded::Disabled { code, .. } => assert_eq!(code, "endpoint_not_allowed"),
            _ => panic!("expected endpoint_not_allowed"),
        }
        s.put(&s.admin_path(), r#"{"allowed_endpoints": []}"#);
        assert!(matches!(
            s.load(),
            Loaded::Disabled {
                code: "endpoint_not_allowed",
                ..
            }
        ));
        // The user file has no say: these keys are unknown there.
        let mut doc = s.valid();
        doc["allowed_endpoints"] = serde_json::json!(["https://kb.example.invalid"]);
        s.put_user(&doc.to_string());
        rejected(&s.load());
    }

    #[test]
    fn an_untrustworthy_or_malformed_admin_file_disables_instead_of_being_ignored() {
        let s = setup();
        s.put_user(&s.valid().to_string());
        s.put(&s.admin_path(), "{not json");
        rejected(&s.load());
        s.put(&s.admin_path(), r#"{"disabled": false, "surprise": 1}"#);
        rejected(&s.load());
        s.put(&s.admin_path(), r#"{"disabled": false}"#);
        chmod(&s.admin_path(), 0o666);
        assert!(rejected(&s.load()).contains("writable"));
        chmod(&s.admin_path(), 0o600);
        enabled(s.load());
    }

    /// HOME alone says where the user's config is: unset, empty, relative or missing means no
    /// user config (the client stays off), never a lookup in the password database, which
    /// would find a home the caller did not name.
    #[test]
    fn without_a_usable_home_there_is_no_user_config() {
        use std::ffi::OsString;
        let xdg = || Some(OsString::from("/xdg"));
        for home in [
            None,
            Some(""),
            Some("relative"),
            Some("/nonexistent-home-dir"),
        ] {
            let locations = Locations::from_env(home.map(OsString::from), xdg());
            assert_eq!(locations.user, None, "{home:?}");
            assert_eq!(locations.trusted_uid, None, "{home:?}");
            assert_eq!(locations.admin, PathBuf::from(ADMIN_PATH));
        }
        let s = setup();
        // A HOME that names a file, not a folder, is no home either.
        let file = s.base().join("not-a-folder");
        std::fs::write(&file, "").expect("write");
        let locations = Locations::from_env(Some(file.into_os_string()), xdg());
        assert_eq!((locations.user, locations.trusted_uid), (None, None));
        let locations = Locations::from_env(Some(s.base().into_os_string()), None);
        assert_eq!(
            locations.user,
            Some(s.base().join(".config/repo-context-review/kb.json"))
        );
        assert_eq!(
            locations.trusted_uid,
            Some(std::fs::metadata(s.base()).expect("meta").uid())
        );
        // The fallback to the password database must not come back.
        let source = include_str!("config.rs");
        let fallback = ["home", "_dir()"].concat();
        assert!(!source.contains(&fallback), "{fallback} is used");
    }

    #[test]
    fn the_user_path_comes_from_an_absolute_xdg_config_home_or_the_home_directory() {
        use std::ffi::OsString;
        let tail = Path::new("repo-context-review").join("kb.json");
        let xdg = Some(OsString::from("/xdg"));
        let home = Some(PathBuf::from("/home/u"));
        assert_eq!(
            user_path(xdg.clone(), home.clone()),
            Some(Path::new("/xdg").join(&tail))
        );
        assert_eq!(
            user_path(None, home.clone()),
            Some(Path::new("/home/u/.config").join(&tail))
        );
        for ignored in ["", "relative/dir", "."] {
            assert_eq!(
                user_path(Some(OsString::from(ignored)), home.clone()),
                Some(Path::new("/home/u/.config").join(&tail)),
                "{ignored:?}"
            );
        }
        assert_eq!(user_path(None, None), None);
        assert_eq!(user_path(None, Some(PathBuf::from("rel"))), None);
        assert_eq!(user_path(None, Some(PathBuf::new())), None);
    }

    #[cfg(feature = "test-kb-config")]
    mod test_config {
        use super::*;

        #[test]
        fn an_absolute_path_replaces_the_user_path_and_a_relative_one_leaves_none() {
            let s = setup();
            let other = s.base().join("other.json");
            let got = s.locations().with_test_config(Some(other.clone().into()));
            assert_eq!(got.user, Some(other));
            let got = s.locations().with_test_config(Some("rel.json".into()));
            assert_eq!(got.user, None);
            let got = s.locations().with_test_config(Some("".into()));
            assert_eq!(got.user, None);
            let got = s.locations().with_test_config(None);
            assert_eq!(got.user, Some(s.user_path()));
        }

        #[test]
        fn nothing_is_replaced_without_a_trusted_user() {
            let s = setup();
            let mut locations = s.locations();
            locations.user = None;
            locations.trusted_uid = None;
            let got = locations.with_test_config(Some(s.base().join("o.json").into()));
            assert_eq!(got.user, None);
        }

        #[test]
        fn the_admin_file_still_switches_the_override_off() {
            let s = setup();
            let other = s.base().join("other.json");
            s.put(&other, &s.valid().to_string());
            s.put(&s.admin_path(), r#"{"disabled": true}"#);
            let locations = s.locations().with_test_config(Some(other.into()));
            assert!(matches!(
                load(&locations, &s.repo),
                Loaded::Disabled {
                    code: "admin_disabled",
                    ..
                }
            ));
        }
    }
}
