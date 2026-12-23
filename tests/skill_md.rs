// SKILL.md is embedded into the binary in a later phase. On Windows a checkout with
// core.autocrlf=true would turn it into CRLF; .gitattributes must prevent that.
const SKILL_MD: &[u8] = include_bytes!("../SKILL.md");

#[test]
fn skill_md_starts_with_lf_front_matter() {
    assert!(SKILL_MD.starts_with(b"---\nname: repo-context-review\n"));
}

#[test]
fn skill_md_has_no_crlf() {
    assert!(!SKILL_MD.windows(2).any(|w| w == b"\r\n"));
}

#[test]
fn skill_md_points_both_languages_to_the_report_format() {
    let text = std::str::from_utf8(SKILL_MD).expect("utf8");
    let (english, chinese) = text
        .split_once("# 從變更追到受影響的行為")
        .expect("both language sections");
    for (language, half) in [("English", english), ("Chinese", chinese)] {
        for needle in [
            "references/report.md",
            "Confidence Score",
            "Mermaid",
            "`P0`",
        ] {
            assert!(half.contains(needle), "{language} section lacks {needle}");
        }
    }
}
