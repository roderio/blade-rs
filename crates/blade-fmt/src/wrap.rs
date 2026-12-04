//! Long start tags get one attribute per line.

use blade_syntax::SyntaxKind::{
    ATTRIBUTE, TAG, TAG_CLOSE, TAG_NAME, TAG_OPEN, TAG_SELF_CLOSE, WHITESPACE,
};
use blade_syntax::{SyntaxNode, TextRange};

use crate::Options;
use crate::structure::{Structure, tag_name};

pub(crate) fn apply(text: &str, options: &Options) -> String {
    if !text
        .lines()
        .any(|line| line.chars().count() > options.line_width)
    {
        return text.to_string();
    }
    let structure = Structure::new(text);
    if !structure.pairable {
        return text.to_string();
    }
    let newline = if text.contains("\r\n") { "\r\n" } else { "\n" };
    let mut edits: Vec<(TextRange, String)> = Vec::new();
    for tag in structure.root.descendants().filter(|n| n.kind() == TAG) {
        let range = tag.text_range();
        let start = usize::from(range.start());
        if structure.is_protected(range.start()) || tag.text().to_string().contains('\n') {
            continue;
        }
        let line_start = text[..start].rfind('\n').map_or(0, |i| i + 1);
        let line_end = text[start..].find('\n').map_or(text.len(), |i| start + i);
        let line = text[line_start..line_end].trim_end_matches('\r');
        if !text[line_start..start].trim().is_empty() || line.chars().count() <= options.line_width
        {
            continue;
        }
        let Some(parts) = attribute_parts(&tag) else {
            continue;
        };
        let depth = structure.depth(range.start());
        let inner = options.indent(depth + 1);
        let outer = options.indent(depth);
        let mut replacement = format!("<{}", parts.name);
        for attribute in &parts.attributes {
            replacement.push_str(newline);
            replacement.push_str(&inner);
            replacement.push_str(attribute);
        }
        replacement.push_str(newline);
        replacement.push_str(&outer);
        replacement.push_str(&parts.close);
        edits.push((range, replacement));
    }
    let mut out = text.to_string();
    for (range, replacement) in edits.into_iter().rev() {
        out.replace_range(
            usize::from(range.start())..usize::from(range.end()),
            &replacement,
        );
    }
    out
}

struct Parts {
    name: String,
    attributes: Vec<String>,
    close: String,
}

/// A tag made only of attributes (at least two), so splitting between them only
/// changes separator whitespace.
fn attribute_parts(tag: &SyntaxNode) -> Option<Parts> {
    let mut name = None;
    let mut attributes = Vec::new();
    let mut close = None;
    for child in tag.children_with_tokens() {
        match child.kind() {
            TAG_OPEN | WHITESPACE => {}
            TAG_NAME => name = child.as_token().map(|t| t.text().to_string()),
            ATTRIBUTE => attributes.push(child.as_node()?.text().to_string()),
            TAG_CLOSE | TAG_SELF_CLOSE => close = child.as_token().map(|t| t.text().to_string()),
            _ => return None,
        }
    }
    tag_name(tag)?;
    (attributes.len() >= 2).then_some(Parts {
        name: name?,
        attributes,
        close: close?,
    })
}
