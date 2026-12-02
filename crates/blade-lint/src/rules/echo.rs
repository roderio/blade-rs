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
/// are left to `empty-echo`, and values that never carry user input are skipped.
pub(crate) fn raw(ctx: &Ctx, out: &mut Vec<Finding>) {
    for echo in ctx
        .nodes(RAW_ECHO)
        .filter(|e| has_content(e) && !always_safe(e))
    {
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

/// Raw echoes that can't carry user input, or that `{{ }}` wouldn't escape either:
/// Laravel's form-field helpers, `$slot` and `$attributes` (both `Htmlable`, and the
/// attribute bag escapes its own values), and a plain string literal (no `$`).
fn always_safe(echo: &SyntaxNode) -> bool {
    let Some(php) = echo
        .children_with_tokens()
        .find(|c| c.kind() == PHP)
        .and_then(|c| c.into_token())
    else {
        return false;
    };
    let value = php.text().trim();
    if value == "csrf_field()"
        || value == "$slot"
        || value.starts_with("method_field(")
        || value == "$attributes"
        || value.starts_with("$attributes->")
    {
        return true;
    }
    let literal = |q: char| {
        value.len() >= 2
            && value.starts_with(q)
            && value.ends_with(q)
            && !value[1..value.len() - 1].contains(q)
            && !value.contains('\\')
    };
    literal('\'') || (literal('"') && !value.contains('$'))
}
