//! Validation of `--ticket` URLs. The CLI never fetches them: it only checks that a URL is safe
//! to hand to a browser and echoes it. The rules follow `urlsplit` in Python 3.13 and 3.14 for the
//! subset that matters here, so behavior matches `ticket_problem` in scripts/repo_context.py.
//! Python 3.9 is more lenient about bracketed hosts and non-ASCII port digits; it is not the target.

use std::net::Ipv6Addr;

pub const LIMIT: usize = 10;
pub const MAX_LENGTH: usize = 2048;
pub const CHECKS: [&str; 3] = ["acceptance_criteria", "scope_changes", "spec_conflicts"];

const INVALID_HOST: &str = "invalid host";

/// Non-ASCII characters whose NFKC form contains one of `/ ? # @ :`. Python rejects a netloc
/// containing one (`urllib.parse._checknetloc`). Generated with Python's `unicodedata`
/// (Unicode 15.1 and 16.0 give the same list) rather than adding a normalization crate:
/// `[c for c in map(chr, range(0x80, 0x110000)) if any(x in unicodedata.normalize('NFKC', c) for x in '/?#@:')]`
const NFKC_DELIMITERS: [char; 19] = [
    '\u{2047}', '\u{2048}', '\u{2049}', '\u{2100}', '\u{2101}', '\u{2105}', '\u{2106}', '\u{2a74}',
    '\u{fe13}', '\u{fe16}', '\u{fe55}', '\u{fe56}', '\u{fe5f}', '\u{fe6b}', '\u{ff03}', '\u{ff0f}',
    '\u{ff1a}', '\u{ff1f}', '\u{ff20}',
];

/// Why `url` is unsafe to open, or `None`. Never fetches anything.
pub fn problem(url: &str) -> Option<&'static str> {
    if url.chars().count() > MAX_LENGTH {
        return Some("longer than 2048 characters");
    }
    if url
        .chars()
        .any(|c| c.is_whitespace() || u32::from(c) < 32 || u32::from(c) == 127)
    {
        return Some("contains whitespace or control characters");
    }
    if url.ends_with(',') {
        return Some("pass each URL with its own --ticket");
    }
    let Ok((scheme, netloc)) = split(url) else {
        return Some(INVALID_HOST);
    };
    if scheme != "http" && scheme != "https" {
        return Some("only http and https URLs are allowed");
    }
    if netloc.contains('@') {
        return Some("remove credentials from the URL");
    }
    // urlsplit drops text after "]", so "[::1]x" would otherwise pass as host ::1.
    if netloc.starts_with('[')
        && !netloc
            .split_once(']')
            .is_some_and(|(_, after)| after.is_empty() || after.starts_with(':'))
    {
        return Some(INVALID_HOST);
    }
    let (hostname, port) = host_info(netloc);
    if port.is_some_and(|p| !valid_port(p)) {
        return Some("invalid port");
    }
    if hostname.is_empty() {
        return Some("missing host");
    }
    None
}

/// Deduplicates (keeping first-seen order) and validates. The error names the position, never the
/// URL, because a rejected URL may carry credentials.
pub fn validate(urls: &[String]) -> Result<Vec<String>, String> {
    let mut items: Vec<String> = Vec::new();
    for url in urls {
        if !items.contains(url) {
            items.push(url.clone());
        }
    }
    if items.len() > LIMIT {
        return Err(format!("Use at most {LIMIT} distinct --ticket URLs."));
    }
    for (index, url) in items.iter().enumerate() {
        if let Some(reason) = problem(url) {
            return Err(format!("Invalid --ticket #{}: {reason}.", index + 1));
        }
    }
    Ok(items)
}

/// The scheme (lowercased, empty when absent) and netloc of `urlsplit`, or `Err` where
/// `urlsplit` raises ValueError.
fn split(url: &str) -> Result<(String, &str), ()> {
    let mut scheme = String::new();
    let mut rest = url;
    if let Some((head, tail)) = url.split_once(':') {
        let mut chars = head.chars();
        let starts_alpha = chars.next().is_some_and(|c| c.is_ascii_alphabetic());
        if starts_alpha
            && head
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || "+-.".contains(c))
        {
            scheme = head.to_ascii_lowercase();
            rest = tail;
        }
    }
    let Some(after) = rest.strip_prefix("//") else {
        return Ok((scheme, ""));
    };
    let netloc = after.split(['/', '?', '#']).next().unwrap_or("");
    if netloc.contains('[') != netloc.contains(']') {
        return Err(());
    }
    if netloc.contains('[') {
        check_bracketed_netloc(netloc)?;
    }
    if !netloc.is_ascii() && netloc.chars().any(|c| NFKC_DELIMITERS.contains(&c)) {
        return Err(());
    }
    Ok((scheme, netloc))
}

/// `urllib.parse._check_bracketed_netloc`.
fn check_bracketed_netloc(netloc: &str) -> Result<(), ()> {
    let host_and_port = netloc.rsplit_once('@').map_or(netloc, |(_, tail)| tail);
    let hostname = match host_and_port.split_once('[') {
        Some((before, bracketed)) => {
            // No data is allowed before a bracket.
            if !before.is_empty() {
                return Err(());
            }
            let (hostname, port) = bracketed.split_once(']').unwrap_or((bracketed, ""));
            // No data is allowed after the bracket but before the port delimiter.
            if !port.is_empty() && !port.starts_with(':') {
                return Err(());
            }
            hostname
        }
        None => host_and_port.split(':').next().unwrap_or(""),
    };
    check_bracketed_host(hostname)
}

/// `urllib.parse._check_bracketed_host`: an IPvFuture literal or an IPv6 address (with optional
/// zone id). An IPv4 address in brackets is rejected.
fn check_bracketed_host(host: &str) -> Result<(), ()> {
    if let Some(rest) = host.strip_prefix(['v', 'V']) {
        // \A[vV][a-fA-F0-9]+\..+\Z
        let hex = rest.chars().take_while(char::is_ascii_hexdigit).count();
        let tail = rest.get(hex..).and_then(|t| t.strip_prefix('.'));
        return match tail {
            Some(t) if hex > 0 && !t.is_empty() && !t.contains('\n') => Ok(()),
            _ => Err(()),
        };
    }
    let addr = match host.split_once('%') {
        Some((_, zone)) if zone.is_empty() || zone.contains('%') => return Err(()),
        Some((addr, _)) => addr,
        None => host,
    };
    addr.parse::<Ipv6Addr>().map(|_| ()).map_err(|_| ())
}

/// `_hostinfo`: hostname and port text of a netloc without credentials.
fn host_info(netloc: &str) -> (&str, Option<&str>) {
    let host_and_port = netloc.rsplit_once('@').map_or(netloc, |(_, tail)| tail);
    let (hostname, port) = match host_and_port.split_once('[') {
        Some((_, bracketed)) => {
            let (hostname, after) = bracketed.split_once(']').unwrap_or((bracketed, ""));
            (hostname, after.split_once(':').map_or("", |(_, port)| port))
        }
        None => host_and_port.split_once(':').unwrap_or((host_and_port, "")),
    };
    (hostname, (!port.is_empty()).then_some(port))
}

/// ASCII digits only (no sign, no other scripts), at most 65535.
fn valid_port(port: &str) -> bool {
    if !port.chars().all(|c| c.is_ascii_digit()) {
        return false;
    }
    let digits = port.trim_start_matches('0');
    digits.len() <= 5
        && digits
            .parse::<u32>()
            .map_or(digits.is_empty(), |n| n <= 65535)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn p(url: &str) -> Option<&'static str> {
        problem(url)
    }

    #[test]
    fn accepts_plain_http_and_https() {
        for url in [
            "https://tickets.example.org/browse/#17",
            "http://example.org",
            "HTTPS://h/1",
            "HtTp://h/1",
            "https://h:/1",
            "https://h:0/1",
            "https://h:65535/1",
            "https://[::1]/17",
            "https://[::1]:8080/17",
            "https://[fe80::1%eth0]/",
            "https://h/path?x=1#frag",
            "https://h?x=1",
            "https://h#frag",
        ] {
            assert_eq!(p(url), None, "{url}");
        }
    }

    #[test]
    fn rejects_other_schemes() {
        for url in [
            "file:///etc/passwd",
            "javascript:alert(1)",
            "ftp://h/1",
            "//h/1",
            "h/1",
            "",
            ":https://h",
            "1http://h",
            "ht tp://h",
        ] {
            let got = p(url);
            // "ht tp" and "" fail earlier or later for other reasons; the scheme rule is the
            // only one that applies to the rest.
            if url == "ht tp://h" {
                assert_eq!(got, Some("contains whitespace or control characters"));
            } else {
                assert_eq!(got, Some("only http and https URLs are allowed"), "{url}");
            }
        }
    }

    #[test]
    fn rejects_credentials() {
        for url in ["https://user:pw@h/1", "https://u@h/", "https://@h/"] {
            assert_eq!(p(url), Some("remove credentials from the URL"), "{url}");
        }
        // An @ after the authority is only path text.
        assert_eq!(p("https://h/a@b"), None);
        assert_eq!(p("https://h/?a=b@c#d@e"), None);
    }

    #[test]
    fn rejects_bad_hosts() {
        for url in [
            "https://[::1/17",
            "https://::1]/17",
            "https://[::1]x/17",
            "https://[::1]x:80/17",
            "https://[]/",
            "https://[abc]/",
            "https://[1.2.3.4]/",
            "https://[::1%]/",
            "https://[::1%a%b]/",
            "https://a[b]/",
        ] {
            assert_eq!(p(url), Some("invalid host"), "{url}");
        }
    }

    #[test]
    fn bracketed_hosts_follow_python_3_13() {
        // Verified against python3.13 and python3.14 `urlsplit`; python3.9 is more lenient.
        for url in [
            "https://[v1.fe]/",
            "https://[V1.a]/",
            "https://[v1.\u{e9}]/",
            "https://[::1%\u{e9}]/",
            "https://[::ffff:1.2.3.4]/",
            "https://[0:0:0:0:0:0:0:1]/",
            "https://[::1]:8080/",
        ] {
            assert_eq!(p(url), None, "{url}");
        }
        for url in [
            "https://a[::1]/",
            "https://[vz.fe]/",
            "https://[v1.]/",
            "https://[v.fe]/",
            "https://[::\u{661}]/",
            "https://[1::2::3]/",
            "https://[::1%eth0%x]/",
        ] {
            assert_eq!(p(url), Some("invalid host"), "{url}");
        }
    }

    #[test]
    fn host_errors_win_over_credentials() {
        // urlsplit raises before the credential rule looks at the netloc.
        for url in [
            "https://u@a[::1]/",
            "https://u:pw@[::1/x",
            "https://u:pw@[::1]x/",
        ] {
            assert_eq!(p(url), Some("invalid host"), "{url}");
        }
        assert_eq!(
            p("https://u:pw@[::1]/"),
            Some("remove credentials from the URL")
        );
    }

    #[test]
    fn characters_that_normalize_to_delimiters_are_invalid_hosts() {
        // NFKC turns these into / ? # @ or :, which would let a host smuggle a path or userinfo.
        for c in [
            '\u{2100}', '\u{2101}', '\u{2105}', '\u{2106}', '\u{2047}', '\u{2048}', '\u{2049}',
            '\u{2a74}', '\u{fe13}', '\u{fe16}', '\u{fe55}', '\u{fe56}', '\u{fe5f}', '\u{fe6b}',
            '\u{ff03}', '\u{ff0f}', '\u{ff1a}', '\u{ff1f}', '\u{ff20}',
        ] {
            let url = format!("https://example.org{c}x/");
            assert_eq!(p(&url), Some("invalid host"), "U+{:04X}", c as u32);
        }
        // Only the netloc is checked, and ordinary non-ASCII hosts are fine.
        assert_eq!(p("https://example.org/\u{ff0f}"), None);
        assert_eq!(p("https://\u{6e2c}\u{8a66}.example/"), None);
    }

    #[test]
    fn rejects_bad_ports() {
        for url in [
            "https://h:+1/",
            "https://h:\u{661}/",
            "https://h:65536/",
            "https://h:99999/",
            "https://h:x/",
            "https://h:-1/",
            "https://h:1 /",
            "https://h:99999999999999999999999999/",
            "https://[::1]:70000/",
            "https://:99999/",
        ] {
            let want = if url.ends_with(" /") {
                "contains whitespace or control characters"
            } else {
                "invalid port"
            };
            assert_eq!(p(url), Some(want), "{url}");
        }
        assert_eq!(p("https://h:00080/"), None);
    }

    #[test]
    fn rejects_missing_hosts() {
        for url in [
            "https:///17",
            "https://",
            "https://:80/",
            "https://?x",
            "https://#x",
            "http:host",
            "http:/host",
            "https:",
        ] {
            assert_eq!(p(url), Some("missing host"), "{url}");
        }
    }

    #[test]
    fn rejects_whitespace_and_control_characters() {
        for url in [
            "https://h/a b",
            "https://h/a\u{a0}b",
            "https://h/a\u{3000}b",
            "https://h/a\u{85}b",
            "https://h/a\u{2028}b",
            "https://h/a\u{7f}b",
            "https://h/a\tb",
            "https://h/a\nb",
            "https://h/a\u{0}b",
            "https://h/a\u{1f}b",
            " https://h/",
            "https://h/ ",
        ] {
            assert_eq!(
                p(url),
                Some("contains whitespace or control characters"),
                "{url:?}"
            );
        }
    }

    #[test]
    fn rejects_a_trailing_comma() {
        assert_eq!(
            p("https://tickets.example.org/browse/#17,"),
            Some("pass each URL with its own --ticket")
        );
    }

    #[test]
    fn length_limit_counts_characters() {
        let head = "https://h/";
        let at = format!("{head}{}", "a".repeat(MAX_LENGTH - head.len()));
        let over = format!("{head}{}", "a".repeat(MAX_LENGTH + 1 - head.len()));
        let cjk = format!("{head}{}", "測".repeat(MAX_LENGTH - head.len()));
        assert_eq!(p(&at), None);
        assert_eq!(p(&cjk), None);
        assert_eq!(p(&over), Some("longer than 2048 characters"));
    }

    #[test]
    fn checks_run_in_the_python_order() {
        // Length before whitespace, whitespace before comma, scheme before credentials,
        // credentials before port, port before host.
        let long_space = format!("https://h/{} ", "a".repeat(MAX_LENGTH));
        assert_eq!(p(&long_space), Some("longer than 2048 characters"));
        assert_eq!(
            p("ftp://h/ ,"),
            Some("contains whitespace or control characters")
        );
        assert_eq!(p("ftp://h/,"), Some("pass each URL with its own --ticket"));
        assert_eq!(
            p("ftp://u@h/"),
            Some("only http and https URLs are allowed")
        );
        assert_eq!(
            p("https://u@:99999/"),
            Some("remove credentials from the URL")
        );
        assert_eq!(p("https://:99999/"), Some("invalid port"));
        assert_eq!(p("https://[::1]x:99999/"), Some("invalid host"));
    }

    fn owned(urls: &[&str]) -> Vec<String> {
        urls.iter().map(|u| (*u).to_owned()).collect()
    }

    #[test]
    fn validate_dedupes_in_first_seen_order() {
        let got = validate(&owned(&["https://h/b", "https://h/a", "https://h/b"]));
        assert_eq!(got, Ok(owned(&["https://h/b", "https://h/a"])));
    }

    #[test]
    fn validate_limits_distinct_urls_to_ten() {
        let urls: Vec<String> = (0..11).map(|i| format!("https://h/{i}")).collect();
        assert_eq!(
            validate(&urls),
            Err("Use at most 10 distinct --ticket URLs.".to_owned())
        );
        assert_eq!(validate(&urls[..10]).map(|v| v.len()), Ok(10));
        let mut repeated = urls[..10].to_vec();
        repeated.push(urls[0].clone());
        assert_eq!(validate(&repeated).map(|v| v.len()), Ok(10));
    }

    #[test]
    fn validate_names_the_position_not_the_url() {
        let got = validate(&owned(&["https://h/1", "https://u:pw@h/2"]));
        assert_eq!(
            got,
            Err("Invalid --ticket #2: remove credentials from the URL.".to_owned())
        );
        // Position counts after deduplication.
        let got = validate(&owned(&["https://h/1", "https://h/1", "ftp://x"]));
        assert_eq!(
            got,
            Err("Invalid --ticket #2: only http and https URLs are allowed.".to_owned())
        );
    }

    #[test]
    fn validate_checks_the_count_before_the_urls() {
        let mut urls: Vec<String> = (0..11).map(|i| format!("ftp://h/{i}")).collect();
        urls.push("ftp://h/0".to_owned());
        assert_eq!(
            validate(&urls),
            Err("Use at most 10 distinct --ticket URLs.".to_owned())
        );
    }
}
