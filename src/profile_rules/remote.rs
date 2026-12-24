//! Turns Git remote URLs and profile `repository:` values into one comparable form: the path
//! after the host, lower-cased, without `.git`, such as `owner/repo`. The host, user name,
//! password, port, query and fragment are dropped, so a token in a remote URL never reaches the
//! output. Azure DevOps remotes become `org/project/repo`: the `v3` segment of the SSH form on
//! `ssh.dev.azure.com` and the `_git` segment of the HTTPS form on `dev.azure.com` are removed.
//! On every other host those segments are kept.

/// Schemes that name a server. `file://` and plain paths point at a local repository.
const SCHEMES: [&str; 6] = ["https", "http", "ssh", "git", "git+ssh", "ssh+git"];
/// The Azure DevOps SSH host, whose paths start with the API version segment `v3`.
const AZURE_SSH_HOST: &str = "ssh.dev.azure.com";
/// The Azure DevOps HTTPS host, whose paths are `org/project/_git/repo`.
const AZURE_HTTPS_HOST: &str = "dev.azure.com";

/// The repository path of a remote URL, or `None` for a local path or an unknown form.
pub fn from_url(url: &str) -> Option<String> {
    // A query or fragment can carry a token; neither is part of the repository path.
    let url = url.trim();
    let url = url.split(['?', '#']).next().unwrap_or_default();
    let mut web = false;
    let (authority, path) = match url.split_once("://") {
        Some((scheme, rest)) => {
            let scheme = scheme.to_ascii_lowercase();
            if !SCHEMES.contains(&scheme.as_str()) {
                return None;
            }
            web = scheme == "https" || scheme == "http";
            rest.split_once('/')?
        }
        // scp-like `[user@]host:path`. One letter before the colon is a Windows drive.
        None => {
            let (authority, path) = url.split_once(':')?;
            if authority.contains('/') || authority.len() < 2 {
                return None;
            }
            (authority, path)
        }
    };
    let host = authority.rsplit('@').next().unwrap_or(authority);
    let host = host.split(':').next().unwrap_or(host);
    let path = path.trim_matches('/');
    let path = path
        .strip_suffix(".git")
        .unwrap_or(path)
        .trim_end_matches('/');
    let mut parts: Vec<&str> = path.split('/').collect();
    let is_segment = |at: usize, name: &str| {
        parts
            .get(at)
            .is_some_and(|part| part.eq_ignore_ascii_case(name))
    };
    if host.eq_ignore_ascii_case(AZURE_SSH_HOST) && is_segment(0, "v3") {
        parts.remove(0);
    } else if web && host.eq_ignore_ascii_case(AZURE_HTTPS_HOST) && is_segment(2, "_git") {
        parts.remove(2);
    }
    repository(&parts.join("/"))
}

/// A `repository:` value in its comparable form: at least two `/`-separated segments, none
/// empty, `.` or `..`, with no whitespace, backtick, `?`, `#`, `@` or `:`, so neither a query,
/// a fragment nor credentials can pass. `None` when it is not one.
pub fn repository(value: &str) -> Option<String> {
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

    #[test]
    fn github_forms_become_owner_and_repo() {
        for url in [
            "https://github.com/Example-Org/Example-Repo.git",
            "https://github.com/example-org/example-repo",
            "https://github.com/example-org/example-repo/",
            "http://github.com/example-org/example-repo.git",
            "https://user:token@github.com/example-org/example-repo.git",
            "ssh://git@github.com/example-org/example-repo.git",
            "ssh://git@github.com:22/example-org/example-repo.git",
            "git@github.com:example-org/example-repo.git",
            "git@github.com:example-org/example-repo",
            "github.com:example-org/example-repo.git",
            "git://github.com/example-org/example-repo.git",
        ] {
            assert_eq!(
                from_url(url).as_deref(),
                Some("example-org/example-repo"),
                "{url}"
            );
        }
    }

    #[test]
    fn azure_devops_forms_become_org_project_and_repo() {
        for url in [
            "git@ssh.dev.azure.com:v3/example-org/example-project/example-repo",
            "ssh://git@ssh.dev.azure.com/v3/example-org/example-project/example-repo",
            "https://dev.azure.com/example-org/example-project/_git/example-repo",
            "https://example-org@dev.azure.com/example-org/example-project/_git/example-repo",
            "https://dev.azure.com/Example-Org/Example-Project/_git/Example-Repo/",
        ] {
            assert_eq!(
                from_url(url).as_deref(),
                Some("example-org/example-project/example-repo"),
                "{url}"
            );
        }
    }

    #[test]
    fn queries_and_fragments_never_reach_the_output() {
        for url in [
            "https://git.example/org/repo.git?token=SECRET",
            "https://git.example/org/repo.git#frag-SECRET",
            "https://git.example/org/repo?a=1#SECRET",
            "git@git.example:org/repo.git?token=SECRET",
        ] {
            let got = from_url(url);
            assert_eq!(got.as_deref(), Some("org/repo"), "{url}");
            assert!(!got.unwrap_or_default().contains("secret"), "{url}");
        }
        // Whatever slips past the URL parsing is refused, not printed.
        for url in [
            "https://git.example/org/re@po",
            "https://git.example/org:SECRET/repo",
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
            from_url("https://git.example/org/_git/repo.git").as_deref(),
            Some("org/_git/repo")
        );
        assert_eq!(
            from_url("git@git.example:v3/org/repo.git").as_deref(),
            Some("v3/org/repo")
        );
        // `v3` only for the SSH host, `_git` only for the HTTPS host.
        assert_eq!(
            from_url("https://dev.azure.com/v3/org/repo").as_deref(),
            Some("v3/org/repo")
        );
        assert_eq!(
            from_url("git@ssh.dev.azure.com:org/project/_git/repo").as_deref(),
            Some("org/project/_git/repo")
        );
    }

    #[test]
    fn nested_groups_keep_every_segment() {
        assert_eq!(
            from_url("https://gitlab.example.com/group/sub/repo.git").as_deref(),
            Some("group/sub/repo")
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
    fn repository_values_are_lower_cased_and_checked() {
        assert_eq!(
            repository("Floci-IO/Floci").as_deref(),
            Some("floci-io/floci")
        );
        assert_eq!(
            repository("example-org/example-project/example-repo").as_deref(),
            Some("example-org/example-project/example-repo")
        );
        for value in ["floci", "a//b", "/a/b", "a/b/", "a/../b", "a b/c", ""] {
            assert_eq!(repository(value), None, "{value}");
        }
    }
}
