//! The `paths` glob subset of references/evidence.md#profile-rules: a pattern is relative to the
//! repository root and matches the whole path. `*` matches any characters within one segment,
//! `**` matches zero or more whole segments. Every other character matches itself.

/// Whether `pattern` (already checked by `is_valid`) matches `path`.
pub fn matches(pattern: &str, path: &[u8]) -> bool {
    let names: Vec<&[u8]> = path.split(|byte| *byte == b'/').collect();
    // `reached[j]`: the pattern segments seen so far match the first `j` path segments.
    let mut reached = vec![false; names.len() + 1];
    if let Some(first) = reached.first_mut() {
        *first = true;
    }
    for part in pattern.as_bytes().split(|byte| *byte == b'/') {
        reached = if part == b"**" {
            reached
                .iter()
                .scan(false, |any, &here| {
                    *any |= here;
                    Some(*any)
                })
                .collect()
        } else {
            std::iter::once(false)
                .chain(
                    reached
                        .iter()
                        .zip(&names)
                        .map(|(&here, name)| here && segment(part, name)),
                )
                .collect()
        };
    }
    reached.last() == Some(&true)
}

/// One pattern segment with `*` wildcards against one path segment.
fn segment(pattern: &[u8], name: &[u8]) -> bool {
    let parts: Vec<&[u8]> = pattern.split(|byte| *byte == b'*').collect();
    let Some((first, rest)) = parts.split_first() else {
        return name.is_empty();
    };
    let Some((last, middle)) = rest.split_last() else {
        return name == pattern;
    };
    let Some(tail) = name.strip_prefix(*first) else {
        return false;
    };
    let Some(mut body) = tail.strip_suffix(*last) else {
        return false;
    };
    for part in middle {
        match find(body, part) {
            Some(at) => body = body.get(at + part.len()..).unwrap_or_default(),
            None => return false,
        }
    }
    true
}

fn find(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    if needle.is_empty() {
        return Some(0);
    }
    haystack
        .windows(needle.len())
        .position(|window| window == needle)
}

/// A pattern as references/evidence.md allows it: relative, `/`-separated, no empty, `.` or
/// `..` segment, `**` only as a whole segment, none of `?[]{}!\` and no space.
pub fn is_valid(pattern: &str) -> bool {
    !pattern.is_empty()
        && !pattern.starts_with('/')
        && !pattern.contains(|c: char| "?[]{}!\\".contains(c) || c.is_whitespace())
        && pattern.split('/').all(|part| {
            !part.is_empty()
                && part != "."
                && part != ".."
                && (part == "**" || !part.contains("**"))
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn star_stays_within_one_segment() {
        assert!(matches("*.md", b"README.md"));
        assert!(!matches("*.md", b"docs/README.md"));
        assert!(matches("src/*/x.rs", b"src/a/x.rs"));
        assert!(!matches("src/*/x.rs", b"src/a/b/x.rs"));
        assert!(matches("My*Docs/**", b"My Docs/a.txt"));
        assert!(matches("a*b*c", b"abc"));
        assert!(matches("a*b*c", b"aXbYbZc"));
        assert!(!matches("a*b*c", b"acb"));
        assert!(!matches("ab*ba", b"aba"));
    }

    #[test]
    fn double_star_matches_whole_segments() {
        assert!(matches("src/test/**", b"src/test/a/B.java"));
        assert!(matches("src/test/**", b"src/test/B.java"));
        assert!(!matches("src/test/**", b"src/main/B.java"));
        assert!(matches("**/*.md", b"README.md"));
        assert!(matches("**/*.md", b"a/b/c.md"));
        assert!(matches("src/**/test/*.java", b"src/test/A.java"));
        assert!(matches("src/**/test/*.java", b"src/a/b/test/A.java"));
        assert!(!matches("src/**/test/*.java", b"src/a/test/b/A.java"));
        assert!(matches("**", b"anything/at/all"));
    }

    #[test]
    fn other_characters_match_themselves() {
        assert!(matches("docs", b"docs"));
        assert!(!matches("docs", b"docs/a.md"));
        assert!(!matches("Docs", b"docs"));
        assert!(matches("a.b", b"a.b"));
        assert!(!matches("a.b", b"axb"));
    }

    #[test]
    fn invalid_patterns_are_refused() {
        for pattern in [
            "",
            "/src/**",
            "./src",
            "src/../x",
            "src//x",
            "src/**.java",
            "a?",
            "[ab]",
            "{a,b}",
            "!a",
            "a b",
            "a\\b",
        ] {
            assert!(!is_valid(pattern), "{pattern:?}");
        }
        for pattern in ["src/**", "**/*.md", "*.md", "src/**/test/*.java", "docs"] {
            assert!(is_valid(pattern), "{pattern:?}");
        }
    }
}
