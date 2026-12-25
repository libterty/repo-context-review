//! `list-profiles [DIR]`: every profile with its `repository:` and `researched:` header values,
//! as JSON, so a staleness check (`scripts/repo-context-review-stale-profiles`) or the `refresh`
//! flow does not have to read header prose. Offline and read-only, like discovery itself.
//! Unlike `profile_rules` in a review, this prints the header values of every profile found:
//! it is a local listing the user asked for, and it still never prints rule text.

use std::path::Path;

use serde::Serialize;

use super::discover::{self, Found};
use super::parse::{self, InvalidField};
use super::researched::Researched;

#[derive(Debug, Serialize)]
pub struct ProfileList {
    /// `installed`, `embedded` or `given`, as discovery reports it.
    pub source: &'static str,
    /// Every profile read, by path.
    pub profiles: Vec<Listed>,
    /// Profiles that could not be read; their paths are not written.
    pub unread: usize,
}

#[derive(Debug, Serialize)]
pub struct Listed {
    /// The path relative to the skill folder or DIR.
    pub profile: String,
    /// The valid `repository:` values as canonical HTTPS URLs, in order, without repeats.
    pub repositories: Vec<String>,
    /// The first valid `researched:` value; `null` when there is none.
    pub researched: Option<Researched>,
    /// Header badges whose value was not valid (`repository` or `researched`).
    pub invalid_fields: Vec<InvalidField>,
}

/// The listing for `dir`, or for the install this binary runs from (else the embedded
/// profiles) when `dir` is `None`.
pub fn run(dir: Option<&Path>) -> Result<ProfileList, String> {
    let found = match dir {
        Some(dir) => discover::at(dir)?,
        None => discover::discover(),
    };
    Ok(list(found))
}

fn list(found: Found) -> ProfileList {
    let mut profiles: Vec<Listed> = found
        .profiles
        .into_iter()
        .map(|loaded| {
            let parsed = parse::parse(&loaded.text);
            Listed {
                profile: loaded.name.replace('\\', "/"),
                repositories: parsed.repositories,
                researched: parsed.researched,
                invalid_fields: parsed
                    .invalid_fields
                    .into_iter()
                    .filter(|field| field.id.is_empty())
                    .collect(),
            }
        })
        .collect();
    profiles.sort_by(|a, b| a.profile.cmp(&b.profile));
    ProfileList {
        source: found.source,
        profiles,
        unread: found.unread,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::profile_rules::discover::Loaded;

    #[test]
    fn lists_header_values_and_only_header_problems() {
        let sha = "0123456789abcdef0123456789abcdef01234567";
        let found = Found {
            source: "given",
            profiles: vec![
                Loaded {
                    name: "references/projects/secrets/b/profile.md".to_owned(),
                    text: "# B\n\n`repository: o/r` `researched: nope`\n\n- **T1** x\n  `status: on`\n"
                        .to_owned(),
                },
                Loaded {
                    name: "references/projects/public/a/profile.md".to_owned(),
                    text: format!(
                        "# A\n\n`repository: https://github.com/O/R` `researched: {sha} 2026-12-01`\n"
                    ),
                },
            ],
            unread: 2,
        };
        let got = list(found);
        assert_eq!((got.source, got.unread), ("given", 2));
        let [a, b] = got.profiles.as_slice() else {
            panic!("{got:?}");
        };
        assert_eq!(a.profile, "references/projects/public/a/profile.md");
        assert_eq!(a.repositories, ["https://github.com/o/r"]);
        assert_eq!(
            a.researched
                .as_ref()
                .map(|r| (r.commit.as_str(), r.date.as_str())),
            Some((sha, "2026-12-01"))
        );
        assert!(a.invalid_fields.is_empty());
        assert!(b.repositories.is_empty() && b.researched.is_none());
        let keys: Vec<Option<&str>> = b.invalid_fields.iter().map(|f| f.key).collect();
        assert_eq!(keys, [Some("repository"), Some("researched")]);
    }
}
