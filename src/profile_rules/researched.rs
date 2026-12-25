//! The `researched:` header badge: the commit a profile was researched at and the date, as
//! `` `researched: <full sha> <yyyy-mm-dd>` `` beside the `repository:` badge. `research` writes
//! it and `refresh` updates it, so a staleness check does not have to read the header prose.

use serde::Serialize;

/// The header badge key that names the researched commit and date.
pub const RESEARCHED_KEY: &str = "researched";

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Researched {
    /// The full commit SHA in lower case, 40 or 64 hexadecimal digits.
    pub commit: String,
    /// The research date, `yyyy-mm-dd`.
    pub date: String,
}

/// Reads `<full sha> <yyyy-mm-dd>`, separated by one space. `None` for any other form,
/// including an abbreviated or upper-case SHA and a date that is not on the calendar.
pub fn parse(value: &str) -> Option<Researched> {
    let (commit, date) = value.split_once(' ')?;
    (crate::draft::is_full_sha(commit) && is_date(date)).then(|| Researched {
        commit: commit.to_owned(),
        date: date.to_owned(),
    })
}

/// A calendar date written `yyyy-mm-dd`.
fn is_date(text: &str) -> bool {
    let mut parts = text.split('-');
    let (Some(year), Some(month), Some(day), None) =
        (parts.next(), parts.next(), parts.next(), parts.next())
    else {
        return false;
    };
    let digits = |part: &str, length: usize| {
        part.len() == length && part.bytes().all(|b| b.is_ascii_digit())
    };
    if !(digits(year, 4) && digits(month, 2) && digits(day, 2)) {
        return false;
    }
    let (Ok(year), Ok(month), Ok(day)) = (
        year.parse::<u32>(),
        month.parse::<u32>(),
        day.parse::<u32>(),
    ) else {
        return false;
    };
    let leap = year % 4 == 0 && (year % 100 != 0 || year % 400 == 0);
    let last = match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 if leap => 29,
        2 => 28,
        _ => return false,
    };
    (1..=last).contains(&day)
}

#[cfg(test)]
mod tests {
    use super::*;

    const SHA: &str = "0123456789abcdef0123456789abcdef01234567";

    #[test]
    fn reads_a_full_sha_and_a_date() {
        assert_eq!(
            parse(&format!("{SHA} 2026-12-25")),
            Some(Researched {
                commit: SHA.to_owned(),
                date: "2026-12-25".to_owned()
            })
        );
        let long = "a".repeat(64);
        assert!(parse(&format!("{long} 2024-02-29")).is_some());
    }

    #[test]
    fn refuses_every_other_form() {
        for value in [
            "",
            SHA,
            "2026-12-25",
            &format!("{} 2026-12-25", &SHA[..7]),
            &format!("{} 2026-12-25", SHA.to_uppercase()),
            &format!("{SHA}  2026-12-25"),
            &format!("{SHA} 2026-12-25 extra"),
            &format!("{SHA} 2026-2-5"),
            &format!("{SHA} 2026-13-01"),
            &format!("{SHA} 2026-00-10"),
            &format!("{SHA} 2026-04-31"),
            &format!("{SHA} 2025-02-29"),
            &format!("{SHA} 1900-02-29"),
            &format!("{SHA} 2026-12-25T00:00"),
            &format!("{SHA} +026-12-25"),
        ] {
            assert_eq!(parse(value), None, "{value}");
        }
        assert!(parse(&format!("{SHA} 2000-02-29")).is_some());
    }
}
