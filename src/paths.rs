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

    #[test]
    fn equal_bytes_are_equal_paths() {
        assert_eq!(RepoPath::from_bytes(b"a"), RepoPath::from_bytes(b"a"));
        assert_ne!(RepoPath::from_bytes(b"\xff"), RepoPath::from_bytes(b"\xfe"));
    }
}
