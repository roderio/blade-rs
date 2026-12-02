//! `empty-echo` and `raw-echo`.

use blade_syntax::SyntaxKind::{ECHO, PHP, RAW_ECHO};
use blade_syntax::SyntaxNode;

use super::{Ctx, Finding};

/// `{{ }}`: Blade compiles it to `e( )`, which fails at runtime, and leaves `{{}}`
/// as literal text.
pub(crate) fn empty(ctx: &Ctx, out: &mut Vec<Finding>) {
    for echo in ctx.nodes(ECHO).chain(ctx.nodes(RAW_ECHO)) {
        if !has_content(&echo) {
            out.push(Finding {
                message: "empty echo: Blade either prints it literally or fails at runtime".into(),
                range: echo.text_range(),
            });
        }
    }
}

/// `{!! !!}` skips `htmlspecialchars`, so user input in it is an XSS hole. Empty ones
/// are left to `empty-echo`.
pub(crate) fn raw(ctx: &Ctx, out: &mut Vec<Finding>) {
    for echo in ctx.nodes(RAW_ECHO).filter(has_content) {
        out.push(Finding {
            message: "{!! !!} prints unescaped HTML; use {{ }} unless the value is trusted".into(),
            range: echo.text_range(),
        });
    }
}

fn has_content(echo: &SyntaxNode) -> bool {
    echo.children_with_tokens()
        .any(|c| c.kind() == PHP && c.as_token().is_some_and(|t| !t.text().trim().is_empty()))
}
