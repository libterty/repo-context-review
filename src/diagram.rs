//! `diagram`: render the Mermaid diagrams of a report as terminal text.
//!
//! The input is a bare diagram or a Markdown file with fenced `mermaid` blocks. Only flowcharts,
//! sequence diagrams and ER diagrams are drawn. The layout of the renderer grows faster than
//! linearly with the size of a diagram, so every block is counted with the crate's own parser
//! and rejected above a limit before any layout runs.

use std::io::Read;
use std::panic::{self, AssertUnwindSafe};

use mermaid_text::detect::{self, DiagramKind};
use mermaid_text::parser;
use mermaid_text::{Error, RenderOptions};

/// Input bytes, all blocks together.
pub const MAX_INPUT: usize = 64 * 1024;
pub const MAX_BLOCKS: usize = 10;
pub const MAX_NODES: usize = 40;
pub const MAX_EDGES: usize = 50;
pub const MAX_SUBGRAPHS: usize = 12;
pub const MAX_PARTICIPANTS: usize = 20;
/// Messages plus notes.
pub const MAX_MESSAGES: usize = 100;
pub const MAX_ENTITIES: usize = 30;
pub const MAX_RELATIONSHIPS: usize = 60;

/// Read the file, or standard input when `path` is `None` or `-`, and render it.
pub fn run(path: Option<&str>, ascii: bool) -> Result<String, String> {
    let bytes = match path {
        None | Some("-") => read_limited(std::io::stdin().lock(), "standard input")?,
        Some(path) => {
            let file =
                std::fs::File::open(path).map_err(|err| format!("Cannot read {path}: {err}"))?;
            read_limited(file, path)?
        }
    };
    let text = String::from_utf8(bytes).map_err(|_| "The input is not valid UTF-8.".to_owned())?;
    render_input(&text, ascii)
}

fn read_limited(reader: impl Read, name: &str) -> Result<Vec<u8>, String> {
    let mut bytes = Vec::new();
    reader
        .take(MAX_INPUT as u64 + 1)
        .read_to_end(&mut bytes)
        .map_err(|err| format!("Cannot read {name}: {err}"))?;
    if bytes.len() > MAX_INPUT {
        return Err(format!(
            "The input is larger than 64 KiB ({MAX_INPUT} bytes)."
        ));
    }
    Ok(bytes)
}

/// Render every block of `text`, separated by a blank line.
pub fn render_input(text: &str, ascii: bool) -> Result<String, String> {
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let blocks = blocks(text);
    if blocks.len() > MAX_BLOCKS {
        return Err(format!(
            "The input has more than {MAX_BLOCKS} mermaid blocks."
        ));
    }
    // Check every block before drawing any, so a rejection never follows partial work.
    for block in &blocks {
        check(block)?;
    }
    let mut drawn = Vec::with_capacity(blocks.len());
    for block in &blocks {
        drawn.push(render_block(block, ascii)?);
    }
    Ok(drawn.join("\n\n"))
}

/// The fenced `mermaid` blocks, or the whole text when it has none. An unclosed fence runs to
/// the end of the input.
fn blocks(text: &str) -> Vec<String> {
    let mut found: Vec<String> = Vec::new();
    let mut open: Option<String> = None;
    // Inside a fence of another language, so a ```mermaid line there is only text.
    let mut in_other = false;
    for line in text.lines() {
        let trimmed = line.trim();
        match open.as_mut() {
            Some(_) if trimmed == "```" => {
                found.extend(open.take());
            }
            Some(body) => {
                body.push_str(line);
                body.push('\n');
            }
            None if in_other => in_other = trimmed != "```",
            None => match trimmed.strip_prefix("```") {
                Some(rest) if rest.trim() == "mermaid" => open = Some(String::new()),
                Some(_) => in_other = true,
                None => {}
            },
        }
    }
    found.extend(open);
    if found.is_empty() {
        found.push(text.to_owned());
    }
    found
}

fn check(block: &str) -> Result<(), String> {
    guarded(|| check_unguarded(block))
}

fn check_unguarded(block: &str) -> Result<(), String> {
    match detect::detect(block).map_err(describe)? {
        DiagramKind::Flowchart => {
            let graph = parser::flowchart::parse(block).map_err(describe)?;
            limit(graph.nodes.len(), MAX_NODES, "nodes")?;
            limit(graph.edges.len(), MAX_EDGES, "edges")?;
            limit(graph.subgraphs.len(), MAX_SUBGRAPHS, "subgraphs")
        }
        DiagramKind::Sequence => {
            let diagram = parser::sequence::parse(block).map_err(describe)?;
            limit(diagram.participants.len(), MAX_PARTICIPANTS, "participants")?;
            limit(
                diagram.messages.len() + diagram.notes.len(),
                MAX_MESSAGES,
                "messages",
            )
        }
        DiagramKind::Er => {
            let diagram = parser::er::parse(block).map_err(describe)?;
            limit(diagram.entities.len(), MAX_ENTITIES, "entities")?;
            limit(
                diagram.relationships.len(),
                MAX_RELATIONSHIPS,
                "relationships",
            )
        }
        _ => Err(unsupported(block)),
    }
}

fn limit(count: usize, max: usize, what: &str) -> Result<(), String> {
    if count > max {
        return Err(format!("The diagram has more than {max} {what} ({count})."));
    }
    Ok(())
}

fn unsupported(block: &str) -> String {
    let keyword = block
        .lines()
        .map(str::trim)
        .find(|line| !line.is_empty() && !line.starts_with("%%"))
        .and_then(|line| line.split_whitespace().next())
        .unwrap_or("");
    format!(
        "unsupported diagram type: '{keyword}'. Supported: flowchart, graph, sequenceDiagram, erDiagram."
    )
}

fn describe(err: Error) -> String {
    match err {
        Error::UnsupportedDiagram(keyword) => format!(
            "unsupported diagram type: '{keyword}'. Supported: flowchart, graph, sequenceDiagram, erDiagram."
        ),
        other => format!("Cannot draw the diagram: {other}."),
    }
}

fn render_block(block: &str, ascii: bool) -> Result<String, String> {
    let options = RenderOptions {
        ascii,
        ..RenderOptions::default()
    };
    guarded(|| mermaid_text::render_with_options(block, &options).map_err(describe))
}

/// Run `work`, turning a panic into an error. The panic hook is silenced meanwhile so that
/// stderr never shows a backtrace message.
fn guarded<T>(work: impl FnOnce() -> Result<T, String>) -> Result<T, String> {
    let hook = panic::take_hook();
    panic::set_hook(Box::new(|_| {}));
    let result = panic::catch_unwind(AssertUnwindSafe(work));
    panic::set_hook(hook);
    result.unwrap_or_else(|_| Err("The renderer failed on this diagram.".to_owned()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bare_text_is_one_block() {
        assert_eq!(blocks("graph LR\nA-->B\n"), ["graph LR\nA-->B\n"]);
    }

    #[test]
    fn fences_are_extracted_and_other_fences_ignored() {
        let text = "x\n```mermaid\ngraph LR\n```\n```py\nq\n```\n  ```mermaid  \nsequenceDiagram\n";
        assert_eq!(blocks(text), ["graph LR\n", "sequenceDiagram\n"]);
    }

    #[test]
    fn a_mermaid_fence_inside_another_fence_is_text() {
        let text = "```text\n```mermaid\ngraph LR\n```\n```mermaid\nsequenceDiagram\n```\n";
        assert_eq!(blocks(text), ["sequenceDiagram\n"]);
    }

    #[test]
    fn a_panic_becomes_an_error() {
        let result: Result<(), String> = guarded(|| std::panic::resume_unwind(Box::new("boom")));
        assert!(result.is_err());
    }
}
