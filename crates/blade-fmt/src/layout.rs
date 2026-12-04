//! Line layout: indentation, trailing whitespace and blank lines. Only layout
//! whitespace changes (see `Structure::is_free`), and a line break is never added or
//! removed where it would change whether there's whitespace at all.

use blade_syntax::SyntaxKind::{TAG, WHITESPACE};
use blade_syntax::TextSize;

use crate::Options;
use crate::structure::Structure;

pub(crate) fn apply(text: &str, structure: &Structure, options: &Options) -> String {
    let mut out = String::with_capacity(text.len());
    // Whether the last line written was a blank line we may collapse.
    let mut last_blank = false;
    let mut line_start = 0usize;
    let mut previous_ending = "";

    for (i, line) in text.split_inclusive('\n').enumerate() {
        let (content, ending) = split_ending(line);
        let start = line_start;
        line_start += line.len();
        // PHP drops the newline right after `?>`. If that newline starts this line, the
        // line's leading whitespace is all that separates it from what came before.
        let swallowed =
            i > 0 && structure.whitespace_depends_on_line(offset(start - previous_ending.len()));
        previous_ending = ending;

        // The line break before this line, and the whitespace starting it, must both be
        // layout whitespace for the line to be re-indented or dropped.
        let free_break = i > 0 && structure.is_free(offset(start - 1));
        let lead = content.len() - content.trim_start_matches([' ', '\t']).len();
        let free_lead = free_break && (lead == 0 || structure.is_free(offset(start)));

        if content.trim_matches([' ', '\t']).is_empty() && free_lead {
            // A blank line: keep at most one in a row.
            if !last_blank {
                out.push_str(ending);
            }
            last_blank = true;
            continue;
        }
        last_blank = false;

        let mut body = &content[lead..];
        let mut indent = &content[..lead];
        let new_indent;
        if free_lead && structure.pairable {
            let depth = target_depth(structure, start, lead, body);
            let candidate = options.indent(depth);
            // After a swallowed newline, keep "no whitespace" and "some whitespace" as
            // they were: only the amount may change.
            if !swallowed || (lead > 0) == !candidate.is_empty() {
                new_indent = candidate;
                indent = &new_indent;
            }
        }
        // Trailing whitespace, if it's layout whitespace. Not on a last line without a
        // line break (that would remove whitespace), and not right after `?>`, where the
        // spaces are what keeps the following line break from being swallowed.
        let trimmed = body.trim_end_matches([' ', '\t']);
        let trim_at = offset(start + lead + trimmed.len());
        if trimmed.len() < body.len()
            && !ending.is_empty()
            && structure.is_free(trim_at)
            && !structure.follows_php(trim_at)
        {
            body = trimmed;
        }
        out.push_str(indent);
        out.push_str(body);
        out.push_str(ending);
    }

    // Blank lines at the very end become the single final line break they follow,
    // unless that break comes right after `?>` (it's swallowed, so the blank lines are
    // the only whitespace left).
    let content_end = text.trim_end_matches(['\n', '\r', ' ', '\t']).len();
    if last_blank && !structure.follows_php(offset(content_end)) {
        let without = out.trim_end_matches(['\n', '\r']);
        let ending = crate::main_ending(text);
        if without.len() < out.len() && !without.is_empty() {
            out.truncate(without.len());
            out.push_str(ending);
        }
    }
    out
}

/// The depth a line's first token should sit at.
fn target_depth(structure: &Structure, start: usize, lead: usize, body: &str) -> usize {
    let first = offset(start + lead);
    // A line continuing a tag's attributes: one level in from the tag, or level with
    // it for the closing `>` / `/>`.
    let before = structure.token_at(offset(start - 1));
    if let Some(ws) = before.filter(|t| t.kind() == WHITESPACE) {
        if let Some(tag) = ws.parent().filter(|p| p.kind() == TAG) {
            let depth = structure.depth(tag.text_range().start());
            let closes = body.starts_with('>') || body.starts_with("/>");
            return if closes { depth } else { depth + 1 };
        }
    }
    structure.depth(first)
}

fn split_ending(line: &str) -> (&str, &str) {
    if let Some(content) = line.strip_suffix("\r\n") {
        (content, "\r\n")
    } else if let Some(content) = line.strip_suffix('\n') {
        (content, "\n")
    } else {
        (line, "")
    }
}

fn offset(n: usize) -> TextSize {
    TextSize::from(n as u32)
}
