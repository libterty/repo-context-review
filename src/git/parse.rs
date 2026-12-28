//! Parses git output: revert logs, remote URLs, `-U0` hunks and file inventories.

use std::sync::LazyLock;

use crate::paths::RepoPath;

pub const UNMERGED: &str = "Unmerged index. Review explicit committed refs instead.";
const MALFORMED: &str = "Malformed git output.";

/// A commit whose message names a revert or an incident: `[short id, date, match]`, where the
/// match is the word or phrase found first, lowercased.
pub type Revert = (String, String, String);

/// Whole words only, any case: `hotfixes`, `reverted` and `_rollback_` do not match, so a
/// message that names a `hotfixes/` branch or a `001_rollback_users` file is not listed. A
/// `hotfix/x` branch or a `rollback.sql` file still is; the Agent reads each commit.
#[allow(clippy::expect_used)] // A literal pattern; the revert tests exercise it.
static REVERT_WORD: LazyLock<regex::Regex> = LazyLock::new(|| {
    regex::Regex::new(r"(?i)\b(?:this reverts commit|revert|rollback|incident|hotfix)\b")
        .expect("literal pattern")
});

/// The commits in `revert_log_args` output whose message has a revert or incident word.
pub fn parse_reverts(out: &[u8]) -> Result<Vec<Revert>, String> {
    let text = String::from_utf8_lossy(out);
    let mut found = Vec::new();
    for record in text.split_terminator('\0') {
        let mut fields = record.splitn(3, '\u{1f}');
        let (Some(id), Some(date), Some(message)) = (fields.next(), fields.next(), fields.next())
        else {
            return Err(MALFORMED.to_owned());
        };
        if let Some(word) = REVERT_WORD.find(message) {
            found.push((id.to_owned(), date.to_owned(), word.as_str().to_lowercase()));
        }
    }
    Ok(found)
}

/// The regex for `git config --get-regexp` that selects `remote.<name>.url` and
/// `remote.<name>.pushurl`. `parse_remote_urls` checks each key again.
pub const REMOTE_URL_KEYS: &str = r"^remote\..+\.(url|pushurl)$";

/// The values of `remote.<name>.url` and `remote.<name>.pushurl` in `git config -z
/// --get-regexp` output (`key\nvalue\0` per entry). Any other key, such as
/// `remote.<name>.fetchurl`, is skipped.
pub fn parse_remote_urls(out: &[u8]) -> Vec<String> {
    out.split(|byte| *byte == 0)
        .filter_map(|entry| {
            let newline = entry.iter().position(|byte| *byte == b'\n')?;
            let key = entry.get(..newline)?.to_ascii_lowercase();
            let name = key.strip_prefix(b"remote.")?;
            let remote = name
                .strip_suffix(b".url")
                .or_else(|| name.strip_suffix(b".pushurl"))?;
            if remote.is_empty() {
                return None;
            }
            let value = entry.get(newline + 1..)?;
            Some(String::from_utf8_lossy(value).into_owned())
        })
        .collect()
}

/// One `remote.<name>.url` or `remote.<name>.pushurl` value.
#[derive(Debug, PartialEq, Eq)]
pub struct RemoteUrl {
    pub name: String,
    /// True for `pushurl`, false for `url`.
    pub push: bool,
    pub url: String,
}

/// Each `remote.<name>.url` and `remote.<name>.pushurl` in `git config -z --get-regexp`
/// output. The name keeps its case, because Git lower-cases only the section and the
/// variable. Any other key is skipped.
pub fn parse_remote_entries(out: &[u8]) -> Vec<RemoteUrl> {
    out.split(|byte| *byte == 0)
        .filter_map(|entry| {
            let newline = entry.iter().position(|byte| *byte == b'\n')?;
            let key = entry.get(..newline)?;
            let lower = key.to_ascii_lowercase();
            let inner = lower.strip_prefix(b"remote.")?;
            let (suffix, push) = if inner.ends_with(b".pushurl") {
                (b".pushurl".len(), true)
            } else if inner.ends_with(b".url") {
                (b".url".len(), false)
            } else {
                return None;
            };
            let name = key.get(b"remote.".len()..key.len() - suffix)?;
            if name.is_empty() {
                return None;
            }
            let value = entry.get(newline + 1..)?;
            Some(RemoteUrl {
                name: String::from_utf8_lossy(name).into_owned(),
                push,
                url: String::from_utf8_lossy(value).into_owned(),
            })
        })
        .collect()
}

/// The `git config --get-regexp` pattern for every `remote.<name>.fetch`.
pub const REMOTE_FETCH_KEYS: &str = r"^remote\..+\.fetch$";

/// The remote-tracking refs a fetch refspec writes to, as a ref prefix (`refs/remotes/o/` for
/// `+refs/heads/*:refs/remotes/o/*`) or an exact ref. `None` for a refspec that writes
/// elsewhere than `refs/remotes/`, has no destination, is a negative refspec, or uses a
/// pattern anywhere but at the very end.
pub fn tracking_destination(refspec: &str) -> Option<String> {
    let (_, dst) = refspec.trim_start_matches('+').split_once(':')?;
    let (stem, wildcard) = match dst.strip_suffix('*') {
        Some(stem) if stem.ends_with('/') => (stem, true),
        Some(_) => return None,
        None => (dst, false),
    };
    let ok = stem.starts_with("refs/remotes/")
        && stem.len() > "refs/remotes/".len()
        && !stem.contains(['*', '?', '[', '\\']);
    if !ok || (!wildcard && stem.ends_with('/')) {
        return None;
    }
    Some(stem.to_owned())
}

/// `(remote name, destination)` for each fetch refspec in `git config -z --get-regexp` output
/// whose destination [`tracking_destination`] accepts. The name keeps its case.
pub fn parse_fetch_destinations(out: &[u8]) -> Vec<(String, String)> {
    out.split(|byte| *byte == 0)
        .filter_map(|entry| {
            let newline = entry.iter().position(|byte| *byte == b'\n')?;
            let key = entry.get(..newline)?;
            let lower = key.to_ascii_lowercase();
            let inner = lower.strip_prefix(b"remote.")?;
            inner.strip_suffix(b".fetch")?;
            let name = key.get(b"remote.".len()..key.len() - b".fetch".len())?;
            if name.is_empty() {
                return None;
            }
            let value = String::from_utf8_lossy(entry.get(newline + 1..)?).into_owned();
            Some((
                String::from_utf8_lossy(name).into_owned(),
                tracking_destination(&value)?,
            ))
        })
        .collect()
}

/// One changed line range `(first, last)`, 1-based and inclusive.
pub type Span = (u64, u64);

/// The changed line ranges of one file: `old` on the base side, `new` on the head side.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Edits {
    pub old: Vec<Span>,
    pub new: Vec<Span>,
}

impl Edits {
    /// At most this many ranges per side are listed in the report.
    pub const SHOWN: usize = 10;

    /// `[old, new]` as reported: the first `SHOWN` ranges of each side.
    pub fn shown(&self) -> [Vec<Span>; 2] {
        [&self.old, &self.new].map(|side| side.iter().take(Self::SHOWN).copied().collect())
    }
}

#[allow(clippy::expect_used)] // A literal pattern; the hunk tests exercise it.
static HUNK: LazyLock<regex::bytes::Regex> = LazyLock::new(|| {
    regex::bytes::Regex::new(
        r"(?m)^@@ -((?-u:\d)+)(?:,((?-u:\d)+))? \+((?-u:\d)+)(?:,((?-u:\d)+))? @@",
    )
    .expect("literal pattern")
});

/// The digits of one header number; `missing` when the header leaves it out, `None` when it
/// does not fit a `u32`.
fn number(digits: Option<regex::bytes::Match<'_>>, missing: u32) -> Option<u32> {
    let Some(digits) = digits else {
        return Some(missing);
    };
    std::str::from_utf8(digits.as_bytes()).ok()?.parse().ok()
}

/// Ranges from the `@@` headers of a `-U0` patch. A header without a count means one line. A
/// side with a count of 0 (pure insertion or deletion) has no lines and is left out; a hunk with
/// a number beyond `u32` is skipped.
pub fn parse_hunks(patch: &[u8]) -> Edits {
    let mut edits = Edits::default();
    for header in HUNK.captures_iter(patch) {
        let (Some(old_start), Some(old_count), Some(new_start), Some(new_count)) = (
            number(header.get(1), 0),
            number(header.get(2), 1),
            number(header.get(3), 0),
            number(header.get(4), 1),
        ) else {
            continue;
        };
        for (side, start, count) in [
            (&mut edits.old, old_start, old_count),
            (&mut edits.new, new_start, new_count),
        ] {
            if count > 0 {
                let (start, count) = (u64::from(start), u64::from(count));
                side.push((start, start + count - 1));
            }
        }
    }
    edits
}

/// Parses `ls-files --stage -z` (`cached`: `mode sha stage<TAB>name`) or `ls-tree -r -z`
/// (`mode type sha<TAB>name`). Keeps regular files (mode 100xxx), so symlinks and submodules drop out.
pub fn parse_inventory(data: &[u8], cached: bool) -> Result<Vec<(RepoPath, String)>, String> {
    let mut files = Vec::new();
    for item in data.split(|b| *b == 0).filter(|item| !item.is_empty()) {
        let (meta, name) = item
            .iter()
            .position(|b| *b == b'\t')
            .and_then(|at| Some((item.get(..at)?, item.get(at + 1..)?)))
            .ok_or(MALFORMED)?;
        let fields: Vec<&[u8]> = meta
            .split(u8::is_ascii_whitespace)
            .filter(|field| !field.is_empty())
            .collect();
        let [mode, middle, last] = fields.as_slice() else {
            return Err(MALFORMED.to_owned());
        };
        if cached && *last != b"0" {
            return Err(UNMERGED.to_owned());
        }
        if mode.starts_with(b"100") {
            let sha = if cached { middle } else { last };
            files.push((
                RepoPath::from_bytes(name),
                String::from_utf8_lossy(sha).into_owned(),
            ));
        }
    }
    Ok(files)
}

/// Splits `-z` output into paths, skipping empty entries.
pub fn split_nul(data: &[u8]) -> Vec<RepoPath> {
    data.split(|b| *b == 0)
        .filter(|item| !item.is_empty())
        .map(RepoPath::from_bytes)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn matched(message: &str) -> Option<String> {
        let out = format!("abc1234\u{1f}2026-01-02\u{1f}{message}\0");
        let found = parse_reverts(out.as_bytes()).expect("well formed");
        found.into_iter().next().map(|(_, _, word)| word)
    }

    #[test]
    fn revert_words_match_whole_words_in_any_case() {
        assert_eq!(
            matched("Revert \"x\"\n\nThis reverts commit abc.\n").as_deref(),
            Some("revert")
        );
        assert_eq!(
            matched("Undo x\n\nthis Reverts Commit abc.\n").as_deref(),
            Some("this reverts commit")
        );
        assert_eq!(matched("ROLLBACK the deploy").as_deref(), Some("rollback"));
        assert_eq!(
            matched("Fix\n\nSee incident #4.").as_deref(),
            Some("incident")
        );
        assert_eq!(matched("hotfix/cart: guard").as_deref(), Some("hotfix"));
        for quiet in [
            "Merge hotfixes/cart",
            "Add 001_rollback_users.sql",
            "Reverted the copy",
            "incidental cleanup",
            "Nothing to see",
        ] {
            assert_eq!(matched(quiet), None, "{quiet}");
        }
    }

    #[test]
    fn revert_log_output_keeps_the_order_and_rejects_bad_records() {
        let out = b"a1\x1f2026-01-03\x1fRevert y\n\0b2\x1f2026-01-02\x1fplain\n\0c3\x1f2026-01-01\x1fhotfix\n\0";
        let got = parse_reverts(out).expect("well formed");
        assert_eq!(
            got,
            vec![
                ("a1".into(), "2026-01-03".into(), "revert".into()),
                ("c3".into(), "2026-01-01".into(), "hotfix".into()),
            ]
        );
        assert_eq!(parse_reverts(b""), Ok(Vec::new()));
        assert!(parse_reverts(b"a1 no fields\0").is_err());
    }

    #[test]
    fn index_inventory_lists_regular_files_with_blob_ids() {
        let data =
            b"100644 aaa 0\ta.py\x00100755 bbb 0\tb sh\x00120000 ccc 0\tlink\x00160000 ddd 0\tsub\0";
        let got = parse_inventory(data, true).expect("parse");
        let names: Vec<_> = got
            .iter()
            .map(|(p, s)| (p.display().into_owned(), s.clone()))
            .collect();
        assert_eq!(
            names,
            [
                ("a.py".to_owned(), "aaa".to_owned()),
                ("b sh".to_owned(), "bbb".to_owned())
            ]
        );
    }

    #[test]
    fn tree_inventory_reads_the_blob_id_from_the_last_field() {
        let data = b"100644 blob aaa\ta.py\x00040000 tree ttt\tdir\x00100644 blob bbb\tdir/x.py\0";
        let got = parse_inventory(data, false).expect("parse");
        let ids: Vec<_> = got.iter().map(|(_, s)| s.as_str()).collect();
        assert_eq!(ids, ["aaa", "bbb"]);
    }

    #[test]
    fn unmerged_entries_fail_for_the_index_only() {
        let data = b"100644 aaa 1\ta.py\x00100644 bbb 2\ta.py\0";
        assert_eq!(parse_inventory(data, true), Err(UNMERGED.to_owned()));
        // The same bytes read as a tree listing are not an index and are not checked for stages.
        assert!(parse_inventory(b"100644 blob 1\ta.py\0", false).is_ok());
    }

    #[test]
    fn inventory_keeps_odd_names_and_raw_bytes() {
        let data = b"100644 aaa 0\t\xff\n-:(glob).py\0";
        let got = parse_inventory(data, true).expect("parse");
        assert_eq!(got.len(), 1);
        assert_eq!(got[0].0.as_bytes(), b"\xff\n-:(glob).py");
    }

    #[test]
    fn only_url_and_pushurl_keys_are_read() {
        let out = b"remote.origin.url\ngit@example.com:o/r.git\0\
remote.up.pushurl\nhttps://example.com/o/s\0\
remote.my.mirror.url\nhttps://example.com/o/t\0\
remote.origin.fetchurl\nhttps://example.com/x/fetch\0\
remote.origin.proxyurl\nhttps://example.com/x/proxy\0\
remote..url\nhttps://example.com/x/empty\0";
        assert_eq!(
            parse_remote_urls(out),
            [
                "git@example.com:o/r.git",
                "https://example.com/o/s",
                "https://example.com/o/t"
            ]
        );
        assert!(parse_remote_urls(b"").is_empty());
        assert_eq!(REMOTE_URL_KEYS, r"^remote\..+\.(url|pushurl)$");
    }

    #[test]
    fn remote_entries_keep_the_remote_name_and_its_case() {
        let out = b"remote.Origin.url\ngit@example.com:o/r.git\0\
remote.up.pushurl\nhttps://example.com/o/s\0\
remote.my.mirror.URL\nhttps://example.com/o/t\0\
remote.origin.fetchurl\nhttps://example.com/x/fetch\0\
remote..url\nhttps://example.com/x/empty\0";
        let entry = |name: &str, push: bool, url: &str| RemoteUrl {
            name: name.to_owned(),
            push,
            url: url.to_owned(),
        };
        assert_eq!(
            parse_remote_entries(out),
            [
                entry("Origin", false, "git@example.com:o/r.git"),
                entry("up", true, "https://example.com/o/s"),
                entry("my.mirror", false, "https://example.com/o/t"),
            ]
        );
        assert!(parse_remote_entries(b"").is_empty());
    }

    #[test]
    fn a_fetch_refspec_gives_the_tracking_refs_it_writes() {
        let dest = tracking_destination;
        assert_eq!(
            dest("+refs/heads/*:refs/remotes/origin/*").as_deref(),
            Some("refs/remotes/origin/")
        );
        assert_eq!(
            dest("refs/heads/main:refs/remotes/o/main").as_deref(),
            Some("refs/remotes/o/main")
        );
        for refused in [
            "refs/heads/*:refs/heads/*",
            "refs/heads/*:refs/remotes/*",
            "refs/heads/*:refs/remotes/o*",
            "refs/heads/*:refs/remotes/*/x/*",
            "refs/heads/main:refs/remotes/o/",
            "refs/heads/main",
            "^refs/heads/x",
            "refs/heads/*:refs/remotes/o/[a]*",
        ] {
            assert_eq!(dest(refused), None, "{refused}");
        }
        let out = b"remote.Origin.fetch\n+refs/heads/*:refs/remotes/Origin/*\0\
remote.my.mirror.fetch\n+refs/heads/*:refs/remotes/my.mirror/*\0\
remote.x.fetch\n+refs/heads/*:refs/heads/*\0\
remote.x.url\nhttps://example.com/o/r\0";
        assert_eq!(
            parse_fetch_destinations(out),
            [
                ("Origin".to_owned(), "refs/remotes/Origin/".to_owned()),
                ("my.mirror".to_owned(), "refs/remotes/my.mirror/".to_owned()),
            ]
        );
    }

    #[test]
    fn malformed_inventory_is_an_error_not_a_panic() {
        assert!(parse_inventory(b"garbage\0", true).is_err());
        assert!(parse_inventory(b"100644 aaa\ta.py\0", true).is_err());
        assert_eq!(parse_inventory(b"", true), Ok(vec![]));
    }

    #[test]
    fn nul_separated_lists_skip_empty_entries() {
        let got = split_nul(b"a\0\0b c\0");
        let names: Vec<_> = got.iter().map(|p| p.display().into_owned()).collect();
        assert_eq!(names, ["a", "b c"]);
        assert!(split_nul(b"").is_empty());
    }

    fn spans(patch: &str) -> (Vec<Span>, Vec<Span>) {
        let edits = parse_hunks(patch.as_bytes());
        (edits.old, edits.new)
    }

    #[test]
    fn a_header_without_counts_is_one_line_on_each_side() {
        assert_eq!(spans("@@ -3 +3 @@\n-a\n+b\n"), (vec![(3, 3)], vec![(3, 3)]));
    }

    #[test]
    fn a_zero_count_leaves_that_side_out() {
        assert_eq!(spans("@@ -0,0 +1,3 @@\n"), (vec![], vec![(1, 3)]));
        assert_eq!(spans("@@ -5,2 +4,0 @@\n"), (vec![(5, 6)], vec![]));
    }

    #[test]
    fn several_hunks_keep_their_order() {
        let patch = "@@ -1,2 +1,2 @@\n-a\n-b\n+c\n+d\n@@ -10 +9,4 @@ fn context\n";
        assert_eq!(
            spans(patch),
            (vec![(1, 2), (10, 10)], vec![(1, 2), (9, 12)])
        );
    }

    #[test]
    fn headers_count_only_at_the_start_of_a_line() {
        let patch = "+@@ -9 +9 @@\n x @@ -8 +8 @@\n@@@ -7 +7 @@\n@@ -6 +6 @@\n";
        assert_eq!(spans(patch), (vec![(6, 6)], vec![(6, 6)]));
        assert_eq!(spans(""), (vec![], vec![]));
        assert_eq!(spans("@@ -1 +1\n@@ -2,x +2 @@\n"), (vec![], vec![]));
    }

    #[test]
    fn numbers_beyond_u32_skip_the_hunk_without_panicking() {
        let patch = "@@ -4294967296 +1 @@\n@@ -2 +2 @@\n@@ -3,4294967296 +3 @@\n\
                     @@ -4 +99999999999999999999999 @@\n@@ -5 +5 @@\n";
        assert_eq!(spans(patch), (vec![(2, 2), (5, 5)], vec![(2, 2), (5, 5)]));
        // The largest u32 is still a number, and the end of its range does not wrap.
        assert_eq!(
            spans("@@ -4294967295,4294967295 +1 @@\n").0,
            vec![(4_294_967_295, 8_589_934_589)]
        );
    }

    #[test]
    fn each_side_lists_at_most_ten_ranges_but_keeps_them_all() {
        let patch: String = (1..=12).map(|n| format!("@@ -{n} +{n},2 @@\n")).collect();
        let edits = parse_hunks(patch.as_bytes());
        assert_eq!((edits.old.len(), edits.new.len()), (12, 12));
        let [old, new] = edits.shown();
        assert_eq!((old.len(), new.len()), (10, 10));
        assert_eq!((old.first(), old.last()), (Some(&(1, 1)), Some(&(10, 10))));
        assert_eq!(new.last(), Some(&(10, 11)));
    }
}
