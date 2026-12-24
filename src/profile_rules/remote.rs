//! Turns Git remote URLs into two forms: the repository path, such as `owner/repo`, written to
//! `profile_rules.repositories`, and the canonical HTTPS URL, such as
//! `https://github.com/owner/repo`, compared with the `repository:` headers of the profiles.
//! Both are lower-cased and drop the user name, password, port, query, fragment and `.git`, so a
//! token in a remote URL never reaches the output.
//!
//! Azure DevOps remotes become the path `org/project/repo` and the URL
//! `https://dev.azure.com/org/project/_git/repo`: the `v3` segment of the SSH form on
//! `ssh.dev.azure.com` and the `_git` segment of the HTTPS form on `dev.azure.com` are recognized.
//! On every other host those segments are kept as part of the path.
//! `ssh.github.com` (GitHub's SSH on port 443) becomes `github.com`. Any other host, an SSH
//! config alias such as `github-work` included, is compared as written.

/// Schemes that name a server. `file://` and plain paths point at a local repository.
const SCHEMES: [&str; 6] = ["https", "http", "ssh", "git", "git+ssh", "ssh+git"];
/// The Azure DevOps SSH host, whose paths start with the API version segment `v3`.
const AZURE_SSH_HOST: &str = "ssh.dev.azure.com";
/// The Azure DevOps HTTPS host, whose paths are `org/project/_git/repo`.
const AZURE_HTTPS_HOST: &str = "dev.azure.com";
const GITHUB_HOST: &str = "github.com";
/// GitHub's SSH host for port 443, mapped to `github.com`.
const GITHUB_SSH_443_HOST: &str = "ssh.github.com";
const HTTPS: &str = "https://";

/// A remote in the two forms the binary uses.
#[derive(Debug, PartialEq, Eq)]
pub struct Remote {
    /// The repository path, such as `owner/repo` or `org/project/repo`.
    pub path: String,
    /// The canonical HTTPS URL, such as `https://github.com/owner/repo`.
    pub url: String,
}

/// The repository path and canonical URL of a remote URL, or `None` for a local path or an
/// unknown form.
pub fn from_url(url: &str) -> Option<Remote> {
    // A query or fragment can carry a token; neither is part of the repository path.
    let url = url.trim();
    let url = url.split(['?', '#']).next().unwrap_or_default();
    let (web, authority, path) = split_url(url)?;
    let host = remote_host(authority)?;
    let path = path.trim_matches('/');
    let path = strip_git_suffix(path).trim_end_matches('/');
    let mut parts: Vec<&str> = path.split('/').collect();
    let azure = azure_segment(&host, web, &parts);
    if let Some(at) = azure {
        parts.remove(at);
    }
    let path = repository(&parts.join("/"))?;
    let url = if azure.is_some() {
        // `org/project/repo` becomes `org/project/_git/repo`.
        let (org_project, repo) = path.rsplit_once('/')?;
        format!("{HTTPS}{AZURE_HTTPS_HOST}/{org_project}/_git/{repo}")
    } else {
        format!("{HTTPS}{host}/{path}")
    };
    Some(Remote { path, url })
}

/// Whether the URL is `http(s)://`, its authority and its path, or `None` for a scheme that
/// names no server or a local path.
fn split_url(url: &str) -> Option<(bool, &str, &str)> {
    let Some((scheme, rest)) = url.split_once("://") else {
        // scp-like `[user@]host:path`. One letter before the colon is a Windows drive.
        let (authority, path) = url.split_once(':')?;
        if authority.contains('/') || authority.len() < 2 {
            return None;
        }
        return Some((false, authority, path));
    };
    let scheme = scheme.to_ascii_lowercase();
    if !SCHEMES.contains(&scheme.as_str()) {
        return None;
    }
    let web = scheme == "https" || scheme == "http";
    let (authority, path) = rest.split_once('/')?;
    Some((web, authority, path))
}

/// The lower-cased host of an authority, without user name, password or port.
fn remote_host(authority: &str) -> Option<String> {
    let host = authority.rsplit('@').next().unwrap_or(authority);
    let host = host.split(':').next().unwrap_or(host);
    let host = valid_host(host)?;
    // GitHub's SSH endpoint on port 443 serves the same repositories as `github.com`.
    if host == GITHUB_SSH_443_HOST {
        Some(GITHUB_HOST.to_owned())
    } else {
        Some(host)
    }
}

/// On Azure DevOps, the index of the `v3` or `_git` segment that the repository path drops.
fn azure_segment(host: &str, web: bool, parts: &[&str]) -> Option<usize> {
    let is_segment = |at: usize, name: &str| {
        parts
            .get(at)
            .is_some_and(|part| part.eq_ignore_ascii_case(name))
    };
    if parts.len() != 4 {
        None
    } else if host == AZURE_SSH_HOST && is_segment(0, "v3") {
        Some(0)
    } else if web && host == AZURE_HTTPS_HOST && is_segment(2, "_git") {
        Some(2)
    } else {
        None
    }
}

/// A `repository:` header value in its comparable form, lower-cased: a canonical HTTPS URL with
/// no user name, port, query, fragment, trailing `/` or `.git`. On `github.com` the path is
/// `owner/repo`, on `dev.azure.com` it is `org/project/_git/repo`. `None` when it is not one,
/// such as a bare `owner/repo`.
pub fn header(value: &str) -> Option<String> {
    let rest = value.strip_prefix(HTTPS)?;
    let (host, path) = rest.split_once('/')?;
    let host = valid_host(host)?;
    if strip_git_suffix(path).len() != path.len() {
        return None;
    }
    let path = repository(path)?;
    let parts: Vec<&str> = path.split('/').collect();
    let canonical = match host.as_str() {
        GITHUB_HOST => parts.len() == 2,
        AZURE_HTTPS_HOST => parts.len() == 4 && parts.get(2) == Some(&"_git"),
        _ => true,
    };
    canonical.then(|| format!("{HTTPS}{host}/{path}"))
}

/// `path` without a trailing `.git`, in any case.
fn strip_git_suffix(path: &str) -> &str {
    let cut = path.len().saturating_sub(4);
    match (path.get(..cut), path.get(cut..)) {
        (Some(rest), Some(suffix)) if suffix.eq_ignore_ascii_case(".git") => rest,
        _ => path,
    }
}

/// A host name, lower-cased: ASCII letters, digits, `-` and `.`, so neither a user name nor a
/// port can pass.
fn valid_host(host: &str) -> Option<String> {
    let valid = !host.is_empty()
        && host
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '.');
    valid.then(|| host.to_ascii_lowercase())
}

/// A repository path in its comparable form: at least two `/`-separated segments, none empty,
/// `.` or `..`, with no whitespace, backtick, `?`, `#`, `@` or `:`, so neither a query, a
/// fragment nor credentials can pass. `None` when it is not one.
fn repository(value: &str) -> Option<String> {
    let parts: Vec<&str> = value.split('/').collect();
    let valid = parts.len() >= 2
        && parts.iter().all(|part| {
            !part.is_empty()
                && *part != "."
                && *part != ".."
                && !part.contains(|c: char| c.is_whitespace() || "`?#@:".contains(c))
        });
    valid.then(|| value.to_lowercase())
}

#[cfg(test)]
mod tests {
    use super::*;

    const GITHUB_URL: &str = "https://github.com/example-org/example-repo";
    const AZURE_URL: &str = "https://dev.azure.com/example-org/example-project/_git/example-repo";

    fn forms(url: &str) -> Option<(String, String)> {
        from_url(url).map(|remote| (remote.path, remote.url))
    }

    #[test]
    fn github_forms_become_owner_and_repo_and_the_canonical_url() {
        for url in [
            "https://github.com/Example-Org/Example-Repo.git",
            "https://github.com/example-org/example-repo",
            "https://github.com/example-org/example-repo/",
            "http://github.com/example-org/example-repo.git",
            "https://user:token@github.com/example-org/example-repo.git",
            "ssh://git@github.com/example-org/example-repo.git",
            "ssh://git@github.com:22/example-org/example-repo.git",
            "ssh://git@GitHub.com/example-org/example-repo",
            "git@github.com:example-org/example-repo.git",
            "git@github.com:example-org/example-repo",
            "github.com:example-org/example-repo.git",
            "git://github.com/example-org/example-repo",
            "git://github.com/example-org/example-repo.git",
        ] {
            assert_eq!(
                forms(url),
                Some(("example-org/example-repo".to_owned(), GITHUB_URL.to_owned())),
                "{url}"
            );
        }
    }

    #[test]
    fn a_git_suffix_in_any_case_is_dropped() {
        for url in [
            "https://github.com/example-org/example-repo.GIT",
            "git@github.com:Example-Org/Example-Repo.Git",
        ] {
            assert_eq!(
                forms(url),
                Some(("example-org/example-repo".to_owned(), GITHUB_URL.to_owned())),
                "{url}"
            );
        }
        assert_eq!(header("https://github.com/o/r.GIT"), None);
    }

    #[test]
    fn github_ssh_on_port_443_is_github() {
        assert_eq!(
            forms("ssh://git@ssh.github.com:443/Example-Org/Example-Repo.git"),
            Some(("example-org/example-repo".to_owned(), GITHUB_URL.to_owned()))
        );
    }

    #[test]
    fn an_ssh_alias_host_is_compared_literally() {
        let alias = from_url("git@github-work:example-org/example-repo.git").expect("alias");
        assert_eq!(alias.url, "https://github-work/example-org/example-repo");
        assert_ne!(alias.url, GITHUB_URL);
        assert_eq!(
            header("https://github-work/example-org/example-repo").as_ref(),
            Some(&alias.url)
        );
    }

    #[test]
    fn azure_devops_forms_become_org_project_and_repo_and_the_canonical_url() {
        for url in [
            "git@ssh.dev.azure.com:v3/example-org/example-project/example-repo",
            "ssh://git@ssh.dev.azure.com/v3/example-org/example-project/example-repo",
            "ssh://git@ssh.dev.azure.com:22/v3/example-org/example-project/example-repo",
            "https://dev.azure.com/example-org/example-project/_git/example-repo",
            "https://example-org@dev.azure.com/example-org/example-project/_git/example-repo",
            "https://dev.azure.com/Example-Org/Example-Project/_git/Example-Repo/",
        ] {
            assert_eq!(
                forms(url),
                Some((
                    "example-org/example-project/example-repo".to_owned(),
                    AZURE_URL.to_owned()
                )),
                "{url}"
            );
        }
    }

    #[test]
    fn other_hosts_keep_their_host_and_path() {
        assert_eq!(
            forms("git@gitlab.example:Example-Org/Example-Repo.git"),
            Some((
                "example-org/example-repo".to_owned(),
                "https://gitlab.example/example-org/example-repo".to_owned()
            ))
        );
        assert_eq!(
            forms("ssh://git@gitlab.example:2222/group/sub/repo.git").map(|f| f.1),
            Some("https://gitlab.example/group/sub/repo".to_owned())
        );
    }

    #[test]
    fn queries_fragments_and_credentials_never_reach_the_output() {
        for url in [
            "https://git.example/org/repo.git?token=SECRET",
            "https://git.example/org/repo.git#frag-SECRET",
            "https://git.example/org/repo?a=1#SECRET",
            "git@git.example:org/repo.git?token=SECRET",
            "https://user:SECRET@git.example/org/repo.git",
        ] {
            let got = forms(url);
            assert_eq!(
                got,
                Some((
                    "org/repo".to_owned(),
                    "https://git.example/org/repo".to_owned()
                )),
                "{url}"
            );
        }
        // Whatever slips past the URL parsing is refused, not printed.
        for url in [
            "https://git.example/org/re@po",
            "https://git.example/org:SECRET/repo",
            "https://bad%host/org/repo",
        ] {
            assert_eq!(from_url(url), None, "{url}");
        }
        for value in ["o/r?x", "o/r#x", "u@o/r", "o:t/r"] {
            assert_eq!(repository(value), None, "{value}");
        }
    }

    #[test]
    fn azure_segments_are_kept_on_other_hosts() {
        assert_eq!(
            forms("https://git.example/org/_git/repo.git"),
            Some((
                "org/_git/repo".to_owned(),
                "https://git.example/org/_git/repo".to_owned()
            ))
        );
        assert_eq!(
            forms("git@git.example:v3/org/repo.git").map(|f| f.0),
            Some("v3/org/repo".to_owned())
        );
        // `v3` only for the SSH host, `_git` only for the HTTPS host.
        assert_eq!(
            forms("https://dev.azure.com/v3/org/repo").map(|f| f.0),
            Some("v3/org/repo".to_owned())
        );
        assert_eq!(
            forms("git@ssh.dev.azure.com:org/project/_git/repo").map(|f| f.0),
            Some("org/project/_git/repo".to_owned())
        );
    }

    #[test]
    fn local_paths_and_unknown_forms_are_skipped() {
        for url in [
            "/srv/git/repo.git",
            "../repo",
            "file:///srv/git/example-org/repo.git",
            "C:\\repos\\repo",
            "C:/repos/repo",
            "https://github.com/only-owner",
            "https://github.com",
            "ftp://example.com/a/b",
            "",
        ] {
            assert_eq!(from_url(url), None, "{url}");
        }
    }

    #[test]
    fn header_values_must_be_canonical_https_urls() {
        assert_eq!(
            header("https://github.com/Floci-IO/Floci").as_deref(),
            Some("https://github.com/floci-io/floci")
        );
        assert_eq!(header(AZURE_URL).as_deref(), Some(AZURE_URL));
        assert_eq!(
            header("https://gitlab.example/group/sub/repo").as_deref(),
            Some("https://gitlab.example/group/sub/repo")
        );
        for value in [
            "floci-io/floci",
            "example-org/example-project/example-repo",
            "http://github.com/o/r",
            "git@github.com:o/r.git",
            "ssh://git@github.com/o/r",
            "https://github.com/o/r.git",
            "https://github.com/o/r/",
            "https://github.com/o/r/tree",
            "https://github.com/o",
            "https://user@github.com/o/r",
            "https://github.com:443/o/r",
            "https://github.com/o/r?x=1",
            "https://github.com/o/r#x",
            "https://dev.azure.com/org/project/repo",
            "https://dev.azure.com/org/project/_git/repo.git",
            "HTTPS://github.com/o/r",
            "",
        ] {
            assert_eq!(header(value), None, "{value}");
        }
    }

    #[test]
    fn remotes_match_the_header_of_the_same_host_only() {
        let header = header(GITHUB_URL).expect("valid header");
        for url in [
            "https://github.com/example-org/example-repo.git",
            "ssh://git@github.com/example-org/example-repo.git",
            "git@github.com:Example-Org/Example-Repo.git",
        ] {
            assert_eq!(
                from_url(url).map(|r| r.url).as_ref(),
                Some(&header),
                "{url}"
            );
        }
        for url in [
            "https://gitlab.example/example-org/example-repo.git",
            "git@git.example:example-org/example-repo.git",
        ] {
            assert_ne!(
                from_url(url).map(|r| r.url).as_ref(),
                Some(&header),
                "{url}"
            );
        }
    }
}
