//! Text copied from a knowledge base excerpt. Both sides are folded (see `normalize`) and cut
//! into tokens; a shared run long enough is a copy, unless the very same text is in the
//! repository at `--head` or `--base`, which every reader of the pull request can open.

use std::collections::HashMap;

use super::super::names::{Lookup, MAX_LOOKUPS};
use super::super::parse::{INLINE_CODE, Line};
use super::normalize::{fold, strip_layout_tags, strip_tags};
use super::{KbItem, Needles};
use crate::git::Git;
use regex::Regex;
use std::sync::LazyLock;

/// A run is copied when it reaches this weight: 8 words (3 each) or 12 characters of a script
/// written without spaces (2 each), or a mix in proportion.
const COPIED_WEIGHT: u32 = 24;
const WORD_WEIGHT: u32 = 3;
const UNSPACED_WEIGHT: u32 = 2;
/// An excerpt too short to hold a copied run is matched whole when it has at least this many
/// characters after normalization.
const MIN_WHOLE_EXCERPT: usize = 20;
/// A key-like value in an excerpt: at least 16 of these characters, with letters and digits.
static KEY: LazyLock<Regex> = LazyLock::new(|| super::super::rx(r"[A-Za-z0-9+/=_.-]{16,}"));
/// Letters and digits a key-like value keeps once separators are dropped; fewer than this is
/// not compared, as it would match ordinary text.
const MIN_SQUASHED_KEY: usize = 12;
/// Markdown emphasis marks, dropped so `**rounds** down` reads as `rounds down`.
const EMPHASIS: [char; 3] = ['*', '_', '~'];
/// The most files a multi-line quote is compared with.
const MAX_FILES: usize = 10;

/// One token: a lower-case word, or one character of a script written without spaces, with its
/// byte range in the folded text it came from.
#[derive(Debug, Clone)]
struct Token {
    text: String,
    unspaced: bool,
    start: usize,
    end: usize,
}

impl Token {
    fn weight(&self) -> u32 {
        if self.unspaced {
            UNSPACED_WEIGHT
        } else {
            WORD_WEIGHT
        }
    }
}

/// Han, Kana, Hangul, Yi, and the scripts of Southeast Asia that put no space between words
/// (Thai, Lao, Khmer, Myanmar): one token per character.
pub(super) fn is_unspaced(c: char) -> bool {
    matches!(c,
        '\u{0E00}'..='\u{0EFF}'
        | '\u{1000}'..='\u{109F}'
        | '\u{1100}'..='\u{11FF}'
        | '\u{1780}'..='\u{17FF}'
        | '\u{19E0}'..='\u{19FF}'
        | '\u{3040}'..='\u{30FF}'
        | '\u{3130}'..='\u{318F}'
        | '\u{3400}'..='\u{4DBF}'
        | '\u{4E00}'..='\u{9FFF}'
        | '\u{A000}'..='\u{A4CF}'
        | '\u{A9E0}'..='\u{A9FF}'
        | '\u{AA60}'..='\u{AA7F}'
        | '\u{AC00}'..='\u{D7AF}'
        | '\u{F900}'..='\u{FAFF}'
        | '\u{20000}'..='\u{3FFFF}')
}

/// `µ` and `μ` compared as `u`, which they can stand in for.
fn micro_as_u(c: char) -> char {
    if matches!(c, '\u{B5}' | '\u{3BC}') {
        'u'
    } else {
        c
    }
}

fn tokens(text: &str) -> Vec<Token> {
    let mut out = Vec::new();
    let mut word: Option<Token> = None;
    for (at, c) in text.char_indices() {
        if EMPHASIS.contains(&c) {
            continue;
        }
        let end = at + c.len_utf8();
        if is_unspaced(c) {
            out.extend(word.take());
            out.push(Token {
                text: c.to_string(),
                unspaced: true,
                start: at,
                end,
            });
        } else if c.is_alphanumeric() {
            let c = micro_as_u(c);
            let token = word.get_or_insert_with(|| Token {
                text: String::new(),
                unspaced: false,
                start: at,
                end,
            });
            token.text.extend(c.to_lowercase());
            token.end = end;
        } else {
            out.extend(word.take());
        }
    }
    out.extend(word);
    out
}

/// The end of the shortest run from `start` that reaches `COPIED_WEIGHT`.
fn run_end(tokens: &[Token], start: usize) -> Option<usize> {
    let mut weight = 0;
    for (index, token) in tokens.iter().enumerate().skip(start) {
        weight += token.weight();
        if weight >= COPIED_WEIGHT {
            return Some(index + 1);
        }
    }
    None
}

fn key<'a>(tokens: impl Iterator<Item = &'a Token>) -> String {
    tokens
        .map(|t| t.text.as_str())
        .collect::<Vec<_>>()
        .join("\u{1}")
}

/// The characters of the tokens as normalized text: words separated by one space, characters
/// of unspaced scripts by none.
fn normalized_len(tokens: &[Token]) -> usize {
    let chars: usize = tokens.iter().map(|t| t.text.chars().count()).sum();
    let spaces = tokens
        .windows(2)
        .filter(|w| matches!(w, [a, b] if !a.unspaced && !b.unspaced))
        .count();
    chars + spaces
}

/// Lower-case letters and digits of `text`, nothing else.
fn squash(text: &str) -> String {
    text.chars()
        .filter(|c| c.is_alphanumeric())
        .flat_map(char::to_lowercase)
        .collect()
}

/// The key-like values of an excerpt: each as written, and squashed.
fn key_values(excerpt: &str) -> Vec<(String, String)> {
    // Each value, and each of its parts between separators that is long enough by itself, so
    // part of a dotted token (a JWT segment) is found too.
    let parts = |v: &str| {
        let mut all = vec![v.to_owned()];
        all.extend(
            v.split(['+', '/', '=', '_', '.', '-'])
                .filter(|p| p.len() >= 16 && *p != v)
                .map(str::to_owned),
        );
        all
    };
    KEY.find_iter(excerpt)
        .flat_map(|m| parts(m.as_str()))
        .filter(|v| {
            v.chars().any(|c| c.is_ascii_alphabetic()) && v.chars().any(|c| c.is_ascii_digit())
        })
        .map(|v| (v.clone(), squash(&v)))
        .filter(|(_, squashed)| squashed.len() >= MIN_SQUASHED_KEY)
        .collect()
}

/// What a draft is matched against, from every blocked excerpt: each shortest copied run, the
/// whole excerpt when it is too short to hold one (by length in tokens), and its key-like
/// values (squashed, labelled with the item and the value as written). Values index the
/// blocked items.
struct Excerpts {
    runs: HashMap<String, usize>,
    whole: HashMap<usize, HashMap<String, usize>>,
    keys: Needles<(usize, String)>,
}

impl Excerpts {
    fn new(items: &[&KbItem]) -> Excerpts {
        let mut runs = HashMap::new();
        let mut whole: HashMap<usize, HashMap<String, usize>> = HashMap::new();
        let mut keys = Vec::new();
        for (index, item) in items.iter().enumerate() {
            let Some(excerpt) = &item.excerpt else {
                continue;
            };
            let toks = tokens(&fold(&strip_tags(excerpt, " "), true));
            let mut any = false;
            for start in 0..toks.len() {
                let Some(run) = run_end(&toks, start).and_then(|end| toks.get(start..end)) else {
                    break;
                };
                any = true;
                runs.entry(key(run.iter())).or_insert(index);
            }
            if !any && normalized_len(&toks) >= MIN_WHOLE_EXCERPT {
                let by_len = whole.entry(toks.len()).or_default();
                by_len.entry(key(toks.iter())).or_insert(index);
            }
            for (written, squashed) in key_values(excerpt) {
                keys.push((squashed, (index, written)));
            }
        }
        Excerpts {
            runs,
            whole,
            keys: Needles::new(keys),
        }
    }

    fn is_empty(&self) -> bool {
        self.runs.is_empty() && self.whole.is_empty() && self.keys.words.is_empty()
    }

    /// Every `(start, end, item)` where the draft repeats an excerpt.
    fn matches(&self, draft: &[Placed]) -> Vec<(usize, usize, usize)> {
        let toks: Vec<Token> = draft.iter().map(|p| p.token.clone()).collect();
        let mut out = Vec::new();
        for start in 0..toks.len() {
            let end = run_end(&toks, start);
            let run = end.and_then(|end| toks.get(start..end));
            let item = run.and_then(|r| self.runs.get(&key(r.iter())));
            if let (Some(end), Some(&item)) = (end, item) {
                out.push((start, end, item));
            }
            for (&len, keys) in &self.whole {
                let end = start + len;
                if let Some(&item) = toks.get(start..end).and_then(|w| keys.get(&key(w.iter()))) {
                    out.push((start, end, item));
                }
            }
        }
        out
    }
}

/// Where a draft token is: its segment, and the token itself.
struct Placed {
    token: Token,
    segment: usize,
}

/// A piece of one draft line: a stretch of prose, an inline code span, or one line of a fenced
/// block (with the index of the block's opening line), folded.
struct Segment {
    line: usize,
    text: String,
    fence: Option<usize>,
}

/// The draft cut into segments, and their tokens.
#[derive(Default)]
struct Cut {
    placed: Vec<Placed>,
    segments: Vec<Segment>,
}

impl Cut {
    fn push(&mut self, line: usize, text: String, fence: Option<usize>) {
        let segment = self.segments.len();
        let toks = tokens(&text).into_iter();
        self.placed
            .extend(toks.map(|token| Placed { token, segment }));
        self.segments.push(Segment { line, text, fence });
    }

    /// A prose line: stretches of prose, with tags dropped as a reader sees them and character
    /// references decoded, between inline code spans, shown as written.
    fn push_prose(&mut self, line: usize, raw: &str) {
        let prose = |text: &str| fold(&strip_layout_tags(text), true);
        let mut last = 0;
        for span in INLINE_CODE.find_iter(raw) {
            self.push(line, prose(raw.get(last..span.start()).unwrap_or("")), None);
            let inner = span.as_str().trim_matches('`').trim();
            self.push(line, fold(inner, false), None);
            last = span.end();
        }
        self.push(line, prose(raw.get(last..).unwrap_or("")), None);
    }
}

/// The draft's tokens and segments. Fence lines hold no tokens; each line inside a fence is a
/// segment of its own, marked with the fence's opening line.
fn draft_tokens(lines: &[Line]) -> Cut {
    let mut cut = Cut::default();
    let mut block = 0;
    for (index, line) in lines.iter().enumerate() {
        if line.prose {
            cut.push_prose(index, &line.text);
            continue;
        }
        let trimmed = line.text.trim();
        if trimmed.starts_with("```") || trimmed.starts_with("~~~") {
            block = index;
        } else {
            cut.push(index, fold(trimmed, false), Some(block));
        }
    }
    cut
}

/// Whether text is in the repository at `head` or `base`. Each `git grep` counts against
/// `MAX_LOOKUPS`; past it, and when a search fails, the text counts as not found.
struct CodeCheck<'a> {
    at: Vec<Lookup<'a>>,
    greps: usize,
    found: HashMap<String, bool>,
}

impl CodeCheck<'_> {
    fn has_text(&mut self, text: &str) -> bool {
        self.cached(text.to_owned(), |at| at.contains_text(text))
    }

    fn has_lines(&mut self, lines: &[&str]) -> bool {
        self.cached(lines.join("\n"), |at| at.contains_lines(lines, MAX_FILES))
    }

    fn cached(&mut self, cache_key: String, find: impl Fn(&Lookup<'_>) -> bool) -> bool {
        if let Some(&known) = self.found.get(&cache_key) {
            return known;
        }
        let mut found = false;
        for at in &self.at {
            if self.greps >= MAX_LOOKUPS {
                break;
            }
            self.greps += 1;
            if find(at) {
                found = true;
                break;
            }
        }
        self.found.insert(cache_key, found);
        found
    }
}

/// `head` and `base` in the repository, when there is one and they are commits there.
fn lookups<'a>(git: Option<&'a Git>, head: &str, base: Option<&str>) -> Vec<Lookup<'a>> {
    git.into_iter()
        .flat_map(|git| {
            [Some(head), base]
                .into_iter()
                .flatten()
                .filter_map(move |commit| Lookup::open(git, commit))
        })
        .collect()
}

/// The repository text a run must match to be public: the run itself when it lies in one
/// segment, or every whole line of a fenced block it spans. `None` when it crosses segments
/// any other way.
enum Public<'a> {
    Text(&'a str),
    Lines(Vec<&'a str>),
}

fn public_text<'a>(run: &[Placed], segments: &'a [Segment]) -> Option<Public<'a>> {
    let (first, last) = (run.first()?, run.last()?);
    let (from, to) = (first.segment, last.segment);
    if from == to {
        let text = segments
            .get(from)?
            .text
            .get(first.token.start..last.token.end)?;
        return Some(Public::Text(text));
    }
    let spanned = segments.get(from..=to)?;
    let block = spanned.first()?.fence?;
    let one_block = spanned.windows(2).all(|w| match w {
        [a, b] => a.fence == Some(block) && b.fence == Some(block) && b.line == a.line + 1,
        _ => true,
    });
    one_block.then(|| Public::Lines(spanned.iter().map(|s| s.text.as_str()).collect()))
}

/// One line per place the draft repeats a blocked item's excerpt or key-like value, unless the
/// same text is in the repository `git` reads at `head` or `base`. Without a repository, no
/// text counts as public.
pub(super) fn problems(
    lines: &[Line],
    blocked: &[&KbItem],
    head: &str,
    base: Option<&str>,
    git: Option<&Git>,
) -> Vec<String> {
    let excerpts = Excerpts::new(blocked);
    if excerpts.is_empty() {
        return Vec::new();
    }
    let mut code = CodeCheck {
        at: lookups(git, head, base),
        greps: 0,
        found: HashMap::new(),
    };
    let mut problems = copies(lines, &excerpts, blocked, &mut code);
    problems.extend(keys(lines, &excerpts, blocked, &mut code));
    problems
}

fn copies(
    lines: &[Line],
    excerpts: &Excerpts,
    blocked: &[&KbItem],
    code: &mut CodeCheck<'_>,
) -> Vec<String> {
    let Cut { placed, segments } = draft_tokens(lines);
    let mut seen: Vec<(usize, usize)> = Vec::new();
    let mut problems = Vec::new();
    for (start, end, item) in excerpts.matches(&placed) {
        let (Some(run), Some(blocked_item)) = (placed.get(start..end), blocked.get(item)) else {
            continue;
        };
        let Some(line) = run
            .first()
            .and_then(|p| segments.get(p.segment))
            .map(|s| s.line)
        else {
            continue;
        };
        if seen.contains(&(line, item)) {
            continue;
        }
        let public = match public_text(run, &segments) {
            Some(Public::Text(text)) => code.has_text(text),
            Some(Public::Lines(lines)) => code.has_lines(&lines),
            None => false,
        };
        if !public {
            seen.push((line, item));
            problems.push(format!(
                "line {}: repeats text of an internal knowledge base item ({}); restate it with code public in this PR or leave it out.",
                line + 1,
                blocked_item.short_id()
            ));
        }
    }
    problems
}

/// Key-like values, compared squashed with the whole draft squashed, so spaces, hyphens,
/// slashes, emphasis or line breaks inside one do not hide it. A value passes only when it is
/// in the repository exactly as the excerpt writes it.
fn keys(
    lines: &[Line],
    excerpts: &Excerpts,
    blocked: &[&KbItem],
    code: &mut CodeCheck<'_>,
) -> Vec<String> {
    if excerpts.keys.words.is_empty() {
        return Vec::new();
    }
    // The squashed draft, and for each of its bytes the line it came from.
    let mut squashed = String::new();
    let mut line_of: Vec<usize> = Vec::new();
    for (index, line) in lines.iter().enumerate() {
        // Layout tags leave nothing a reader sees, as in `copies`.
        let text = if line.prose {
            strip_layout_tags(&line.text)
        } else {
            line.text.clone()
        };
        let part = squash(&fold(&text, line.prose));
        line_of.extend(std::iter::repeat_n(index, part.len()));
        squashed.push_str(&part);
    }
    let mut seen: Vec<(usize, usize)> = Vec::new();
    let mut problems = Vec::new();
    for ((item, written), start, _) in excerpts.keys.find(&squashed) {
        let (Some(&line), Some(blocked_item)) = (line_of.get(start), blocked.get(*item)) else {
            continue;
        };
        if seen.contains(&(line, *item)) || code.has_text(written) {
            continue;
        }
        seen.push((line, *item));
        problems.push(format!(
            "line {}: repeats a key-like value of an internal knowledge base item ({}); leave it out.",
            line + 1,
            blocked_item.short_id()
        ));
    }
    problems
}

#[cfg(test)]
mod tests {
    use super::*;

    fn words(text: &str) -> Vec<String> {
        tokens(text).into_iter().map(|t| t.text).collect()
    }

    #[test]
    fn tokens_ignore_case_spacing_punctuation_and_emphasis() {
        assert_eq!(
            words("> **Refunds**\n  above, the _monthly_ CEILING."),
            ["refunds", "above", "the", "monthly", "ceiling"]
        );
        assert_eq!(words("old_func(x)"), ["oldfunc", "x"]);
        let mixed = tokens("退款 API 需要");
        assert_eq!(mixed.len(), 5);
        assert!(mixed[0].unspaced && !mixed[2].unspaced && mixed[4].unspaced);
        assert_eq!((mixed[2].start, mixed[2].end), (7, 10));
        assert_eq!(tokens("การคืน").len(), "การคืน".chars().count());
    }

    #[test]
    fn a_copied_run_needs_eight_words_or_twelve_unspaced_characters() {
        let latin = tokens("a b c d e f g h");
        assert_eq!(run_end(&latin, 0), Some(8));
        assert_eq!(run_end(&latin, 1), None);
        let cjk = tokens("一二三四五六七八九十百千");
        assert_eq!(run_end(&cjk, 0), Some(12));
        assert_eq!(run_end(&cjk, 1), None);
        assert_eq!(run_end(&tokens("a b c d e f 一二三"), 0), Some(9));
    }

    #[test]
    fn normalized_length_counts_characters_and_word_spaces() {
        assert_eq!(normalized_len(&tokens("a bb cc dd ee ff gg")), 19);
        assert_eq!(normalized_len(&tokens("財務同意每月")), 6);
        assert_eq!(normalized_len(&tokens("ab 財務 cd")), 6);
    }

    #[test]
    fn key_like_values_mix_letters_and_digits() {
        let keys =
            key_values("prod: wJalrXUtnFEMI/K7MDENG/bPxRfiCYEXAMPLEKEY, AKIAIOSFODNN7EXAMPLE");
        assert_eq!(
            keys,
            [
                (
                    "wJalrXUtnFEMI/K7MDENG/bPxRfiCYEXAMPLEKEY".to_owned(),
                    "wjalrxutnfemik7mdengbpxrficyexamplekey".to_owned()
                ),
                (
                    "AKIAIOSFODNN7EXAMPLE".to_owned(),
                    "akiaiosfodnn7example".to_owned()
                ),
            ]
        );
        assert!(key_values("abcdefghijklmnopqrst and 2026-01-04T09:00:00Z").is_empty());
        assert_eq!(squash("AKIA IOSF-odnn_7/x"), "akiaiosfodnn7x");
    }
}
