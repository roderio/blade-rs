//! Token edits that Blade's compiler ignores: spacing inside echoes, and between a
//! control directive and its arguments.

use blade_syntax::SyntaxKind::{
    DIRECTIVE, DIRECTIVE_ARGS, DIRECTIVE_NAME, ECHO, PHP, RAW_ECHO, WHITESPACE,
};
use blade_syntax::{SyntaxNode, SyntaxToken};

use crate::structure::Structure;

/// Built-in control directives written with a space before their arguments, as in the
/// Laravel docs. Blade's `compileStatement` drops that whitespace for directives it
/// handles, so it never reaches the output.
pub(crate) const CONTROL: &[&str] = &[
    "@if", "@elseif", "@unless", "@foreach", "@forelse", "@for", "@while", "@switch", "@isset",
];

pub(crate) fn is_control_directive(directive: &SyntaxNode) -> bool {
    directive.kind() == DIRECTIVE
        && directive
            .children_with_tokens()
            .any(|c| c.kind() == DIRECTIVE_ARGS)
        && directive
            .first_token()
            .filter(|t| t.kind() == DIRECTIVE_NAME)
            .is_some_and(|t| CONTROL.contains(&t.text().to_ascii_lowercase().as_str()))
}

/// An echo written on one line. Multi-line echoes are left alone.
pub(crate) fn is_single_line_echo(token: &SyntaxToken) -> bool {
    token.kind() == PHP
        && token.parent().is_some_and(|p| {
            matches!(p.kind(), ECHO | RAW_ECHO) && !p.text().to_string().contains('\n')
        })
}

pub(crate) fn apply(text: &str) -> String {
    let structure = Structure::new(text);
    let mut out = String::with_capacity(text.len() + 16);
    for token in structure
        .root
        .descendants_with_tokens()
        .filter_map(|e| e.into_token())
    {
        // Protected content (inside <textarea>, <pre>, ...) is never touched.
        if structure.is_protected(token.text_range().start()) {
            out.push_str(token.text());
            continue;
        }
        let in_control = token.parent().is_some_and(|p| is_control_directive(&p));
        match token.kind() {
            // Blade trims echo content (`\s*(.+?)\s*`).
            PHP if is_single_line_echo(&token) && !token.text().trim().is_empty() => {
                out.push(' ');
                out.push_str(token.text().trim());
                out.push(' ');
            }
            WHITESPACE if in_control => out.push(' '),
            DIRECTIVE_ARGS if in_control => {
                let after_name = token
                    .prev_token()
                    .is_some_and(|t| t.kind() == DIRECTIVE_NAME);
                if after_name {
                    out.push(' ');
                }
                out.push_str(token.text());
            }
            _ => out.push_str(token.text()),
        }
    }
    out
}
