//! Turns Git remote URLs and profile `repository:` values into one comparable form: the path
//! after the host, lower-cased, without `.git`, such as `owner/repo`. The host, user name,
//! password and port are dropped, so a token in a remote URL never reaches the output. Azure
//! DevOps remotes become `org/project/repo`: the `v3` segment of its SSH form and the `_git`
//! segment of its HTTPS form are removed.

/// Schemes that name a server. `file://` and plain paths point at a local repository.
const SCHEMES: [&str; 6] = ["https", "http", "ssh", "git", "git+ssh", "ssh+git"];
/// SSH hosts whose paths start with an API version segment.
const AZURE_SSH_HOSTS: [&str; 2] = ["ssh.dev.azure.com", "vs-ssh.visualstudio.com"];

/// The repository path of a remote URL, or `None` for a local path or an unknown form.
pub fn from_url(url: &str) -> Option<String> {
    let url = url.trim();
    let (authority, path) = match url.split_once("://") {
        Some((scheme, rest)) => {
            if !SCHEMES.contains(&scheme.to_ascii_lowercase().as_str()) {
                return None;
            }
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
    let mut parts: Vec<&str> = path.split('/').filter(|part| *part != "_git").collect();
    let azure_ssh = AZURE_SSH_HOSTS
        .iter()
        .any(|known| host.eq_ignore_ascii_case(known));
    if azure_ssh
        && parts
            .first()
            .is_some_and(|first| first.eq_ignore_ascii_case("v3"))
    {
        parts.remove(0);
    }
    repository(&parts.join("/"))
}

/// A `repository:` value in its comparable form: at least two `/`-separated segments, none
/// empty, `.` or `..`, with no whitespace or backtick. `None` when it is not one.
pub fn repository(value: &str) -> Option<String> {
    let parts: Vec<&str> = value.split('/').collect();
    let valid = parts.len() >= 2
        && parts.iter().all(|part| {
            !part.is_empty()
                && *part != "."
                && *part != ".."
                && !part.contains(|c: char| c.is_whitespace() || c == '`')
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
