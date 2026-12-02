//! `duplicate-props`.

use blade_syntax::SyntaxKind::DIRECTIVE;

use super::{Ctx, Finding, directive_name};

/// Each `@props` takes its own names out of `$attributes`, so two of them work, but
/// a prop listed in both only gets its value from the first, and the component's
/// interface is split across places. One `@props` with every prop is what's meant.
pub(crate) fn duplicate(ctx: &Ctx, out: &mut Vec<Finding>) {
    let mut first_line = None;
    for directive in ctx.nodes(DIRECTIVE) {
        if directive_name(&directive).as_deref() != Some("@props") {
            continue;
        }
        let range = directive.text_range();
        match first_line {
            None => first_line = Some(ctx.line(range.start())),
            Some(line) => out.push(Finding {
                message: format!("@props is already declared on line {line}; merge them into one"),
                range,
            }),
        }
    }
}
