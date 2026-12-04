//! The safety check: two templates are equivalent when they compile to the same
//! output, as far as whitespace and the formatter's token edits go.

use blade_syntax::SyntaxKind::{self, DIRECTIVE, PHP, TAG_CLOSE, TAG_SELF_CLOSE, WHITESPACE};

use crate::edits::{is_control_directive, is_single_line_echo};
use crate::structure::{Structure, is_free_token};

/// Whether `a` and `b` render the same: equal after collapsing layout whitespace runs
/// to one space, trimming echo contents, and dropping the space between a control
/// directive and its arguments. Protected content (`<pre>`, `<script>`, comments,
/// `@verbatim` and so on) must match exactly. Templates with syntax errors are never
/// equivalent.
pub fn equivalent(a: &str, b: &str) -> bool {
    equivalent_to(&Structure::new(a), b)
}

/// [`equivalent`], reusing an already-built structure for the first text.
pub(crate) fn equivalent_to(a: &Structure, b: &str) -> bool {
    match (canonical(a), canonical(&Structure::new(b))) {
        (Some(a), Some(b)) => a == b,
        _ => false,
    }
}

fn canonical(structure: &Structure) -> Option<Vec<(SyntaxKind, String)>> {
    if structure.has_errors {
        return None;
    }
    let mut out = Vec::new();
    for token in structure.tokens() {
        let kind = token.kind();
        let raw = token.text();
        if structure.is_protected(token.text_range().start()) {
            out.push((kind, raw.to_string()));
            continue;
        }
        let parent_is_control = token
            .parent()
            .is_some_and(|p| p.kind() == DIRECTIVE && is_control_directive(&p));
        let canonical = match kind {
            WHITESPACE if parent_is_control => continue,
            // Whitespace just before a tag's `>` or `/>` means nothing; the lexer has
            // already decided which token the `/` belongs to.
            WHITESPACE
                if token
                    .next_token()
                    .is_some_and(|t| matches!(t.kind(), TAG_CLOSE | TAG_SELF_CLOSE)) =>
            {
                continue;
            }
            PHP if token
                .parent()
                .is_some_and(|p| p.text().to_string().contains('\n')) =>
            {
                raw.to_string()
            }
            PHP if is_single_line_echo(&token) => raw.trim().to_string(),
            _ if is_free_token(&token) => collapse(raw),
            _ => raw.to_string(),
        };
        out.push((kind, canonical));
    }
    Some(out)
}

/// Every run of HTML whitespace becomes one space.
fn collapse(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut in_space = false;
    for c in text.chars() {
        if c.is_ascii_whitespace() {
            if !in_space {
                out.push(' ');
            }
            in_space = true;
        } else {
            out.push(c);
            in_space = false;
        }
    }
    out
}
