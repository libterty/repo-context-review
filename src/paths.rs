//! Repository paths. Git hands out raw bytes; JSON needs text. Keep the bytes for every git
//! call and derive a lossy display string (U+FFFD for invalid UTF-8) only for output.

use std::borrow::Cow;

use serde::{Serialize, Serializer};

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct RepoPath(Vec<u8>);

impl RepoPath {
    pub fn from_bytes(bytes: &[u8]) -> Self {
        RepoPath(bytes.to_vec())
    }

    pub fn as_bytes(&self) -> &[u8] {
        &self.0
    }

    /// The path as text; invalid UTF-8 becomes U+FFFD.
    pub fn display(&self) -> Cow<'_, str> {
        String::from_utf8_lossy(&self.0)
    }

    pub fn is_utf8(&self) -> bool {
        std::str::from_utf8(&self.0).is_ok()
    }

    /// Whether any path segment is a Windows reserved device name (`aux`, `con.md`, ...).
    pub fn has_device_segment(&self) -> bool {
        self.0.split(|b| *b == b'/').any(is_device_name)
    }
}

/// The bytes as an OS string, for process arguments and file opens: exact on Unix, lossy
/// elsewhere (git prints UTF-8 on Windows, and anything else cannot be a Windows path).
#[cfg(unix)]
pub fn os_from_bytes(bytes: &[u8]) -> std::ffi::OsString {
    std::os::unix::ffi::OsStringExt::from_vec(bytes.to_vec())
}

#[cfg(not(unix))]
pub fn os_from_bytes(bytes: &[u8]) -> std::ffi::OsString {
    std::ffi::OsString::from(String::from_utf8_lossy(bytes).into_owned())
}

/// Windows opens `aux`, `con.txt`, `COM1.x` and friends as devices, whatever the extension.
fn is_device_name(segment: &[u8]) -> bool {
    let base = segment.split(|b| *b == b'.').next().unwrap_or_default();
    let base = base.trim_ascii_end();
    let lower = base.to_ascii_lowercase();
    match lower.as_slice() {
        b"aux" | b"con" | b"nul" | b"prn" => true,
        [b'c', b'o', b'm', digit] | [b'l', b'p', b't', digit] => (b'1'..=b'9').contains(digit),
        _ => false,
    }
}

/// `PurePosixPath.parts` of a repository-relative path: empty and `.` segments are dropped.
pub fn parts(path: &[u8]) -> Vec<&[u8]> {
    path.split(|b| *b == b'/')
        .filter(|segment| !segment.is_empty() && *segment != b".")
        .collect()
}

/// `PurePosixPath.name`.
pub fn name(path: &[u8]) -> &[u8] {
    parts(path).last().copied().unwrap_or_default()
}

/// Index of the dot that starts a suffix, if there is one.
fn suffix_start(name: &[u8]) -> Option<usize> {
    let dot = name.iter().rposition(|b| *b == b'.')?;
    (dot > 0 && dot + 1 < name.len()).then_some(dot)
}

/// `PurePosixPath.suffix`: the last dot counts only when it is neither first nor last.
pub fn suffix(path: &[u8]) -> &[u8] {
    let name = name(path);
    suffix_start(name)
        .and_then(|dot| name.get(dot..))
        .unwrap_or_default()
}

/// `PurePosixPath.stem`.
pub fn stem(path: &[u8]) -> &[u8] {
    let name = name(path);
    suffix_start(name)
        .and_then(|dot| name.get(..dot))
        .unwrap_or(name)
}

/// `PurePosixPath.parent`; `.` for a top-level name and for `.` itself.
pub fn parent(path: &[u8]) -> Vec<u8> {
    let parts = parts(path);
    join(
        parts
            .get(..parts.len().saturating_sub(1))
            .unwrap_or_default(),
    )
}

fn join(parts: &[&[u8]]) -> Vec<u8> {
    if parts.is_empty() {
        return b".".to_vec();
    }
    parts.join(&b'/')
}

/// `PurePosixPath.parents`: every ancestor, ending with `.` (empty for `.`).
pub fn parents(path: &[u8]) -> Vec<Vec<u8>> {
    let parts = parts(path);
    (0..parts.len())
        .rev()
        .map(|keep| join(parts.get(..keep).unwrap_or_default()))
        .collect()
}

impl Serialize for RepoPath {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(&self.display())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn utf8_paths_round_trip() {
        let path = RepoPath::from_bytes("orders/測試 a.py".as_bytes());
        assert_eq!(path.as_bytes(), "orders/測試 a.py".as_bytes());
        assert_eq!(path.display(), "orders/測試 a.py");
        assert!(path.is_utf8());
    }

    #[test]
    fn invalid_utf8_keeps_bytes_and_shows_replacement_characters() {
        let path = RepoPath::from_bytes(b"\xff-bad\xc3.py");
        assert_eq!(path.as_bytes(), b"\xff-bad\xc3.py");
        assert_eq!(path.display(), "\u{fffd}-bad\u{fffd}.py");
        assert!(!path.is_utf8());
    }

    #[test]
    fn serializes_as_the_display_string() {
        let json = serde_json::to_string(&RepoPath::from_bytes(b"a\xffb")).expect("json");
        assert_eq!(json, "\"a\u{fffd}b\"");
    }

    fn text(bytes: &[u8]) -> String {
        String::from_utf8_lossy(bytes).into_owned()
    }

    #[test]
    fn suffix_and_stem_follow_purepath() {
        // (path, suffix, stem), checked against python3.13 PurePosixPath.
        let table: [(&str, &str, &str); 9] = [
            ("a.py", ".py", "a"),
            ("b.tar.gz", ".gz", "b.tar"),
            (".py", "", ".py"),
            ("a.", "", "a."),
            ("a", "", "a"),
            ("x/y/.hidden", "", ".hidden"),
            ("a/b/", "", "b"),
            ("a//b.c", ".c", "b"),
            (".", "", ""),
        ];
        for (path, want_suffix, want_stem) in table {
            assert_eq!(text(suffix(path.as_bytes())), want_suffix, "suffix {path}");
            assert_eq!(text(stem(path.as_bytes())), want_stem, "stem {path}");
        }
    }

    #[test]
    fn parent_and_parents_end_at_dot() {
        assert_eq!(parent(b"x"), b".");
        assert_eq!(parent(b"a/b"), b"a");
        assert_eq!(parent(b"a//b/"), b"a");
        assert_eq!(parent(b"."), b".");
        assert_eq!(parents(b"a/b"), [b"a".to_vec(), b".".to_vec()]);
        assert_eq!(
            parents(b"a/b/c"),
            [b"a/b".to_vec(), b"a".to_vec(), b".".to_vec()]
        );
        assert_eq!(parents(b"x"), [b".".to_vec()]);
        assert!(parents(b".").is_empty());
    }

    #[test]
    fn parts_and_name_drop_empty_and_dot_segments() {
        assert_eq!(parts(b"a//b/./c/"), [&b"a"[..], b"b", b"c"]);
        assert!(parts(b".").is_empty());
        assert!(parts(b"").is_empty());
        assert_eq!(name(b"x/y/z.txt"), b"z.txt");
        assert_eq!(name(b"."), b"");
        assert_eq!(parts(b"\xff/a").len(), 2);
    }

    #[test]
    fn device_names_are_reserved_with_any_extension_and_case() {
        for reserved in [
            "aux",
            "AUX.c",
            "con.md",
            "a/nul",
            "x/PRN.txt",
            "com1",
            "COM9.x",
            "lpt1",
            "d/LPT9.a.b",
        ] {
            assert!(
                RepoPath::from_bytes(reserved.as_bytes()).has_device_segment(),
                "{reserved}"
            );
        }
        for fine in [
            "auxiliary.c",
            "com0",
            "com10",
            "lpt",
            "a/b.aux",
            "console",
            "src/main.rs",
            "\u{fffd}",
        ] {
            assert!(
                !RepoPath::from_bytes(fine.as_bytes()).has_device_segment(),
                "{fine}"
            );
        }
    }

    #[test]
    fn equal_bytes_are_equal_paths() {
        assert_eq!(RepoPath::from_bytes(b"a"), RepoPath::from_bytes(b"a"));
        assert_ne!(RepoPath::from_bytes(b"\xff"), RepoPath::from_bytes(b"\xfe"));
    }
}
