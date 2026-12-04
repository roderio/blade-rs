//! `form-method` and `form-csrf`.

use blade_syntax::SyntaxKind::{ATTRIBUTE, DIRECTIVE, ECHO, RAW_ECHO, TAG};
use blade_syntax::SyntaxNode;

use super::{Ctx, Finding, attribute_value, directive_name, tag_name};

/// HTML forms only send GET and POST. Any other `method` falls back to GET, so the
/// request silently hits the wrong route. Laravel's fix is POST plus `@method`.
pub(crate) fn method(ctx: &Ctx, out: &mut Vec<Finding>) {
    for (attribute, method) in form_methods(ctx) {
        if ["put", "patch", "delete"].contains(&method.to_ascii_lowercase().as_str()) {
            let upper = method.to_ascii_uppercase();
            out.push(Finding {
                message: format!(
                    "browsers send method=\"{upper}\" as GET; use method=\"POST\" with @method('{upper}')"
                ),
                range: attribute.text_range(),
            });
        }
    }
}

/// Laravel's `VerifyCsrfToken` middleware rejects POSTs without a `_token` field
/// (status 419). The check is file-wide: any `@csrf`, `csrf_field`, `csrf_token` or
/// `_token` in the file counts, and files that include other markup are skipped.
pub(crate) fn csrf(ctx: &Ctx, out: &mut Vec<Finding>) {
    let text = ctx.text.to_ascii_lowercase();
    if ["@csrf", "csrf_field", "csrf_token", "_token"]
        .iter()
        .any(|token| text.contains(token))
    {
        return;
    }
    if content_from_elsewhere(ctx) {
        return;
    }
    for (attribute, method) in form_methods(ctx) {
        if method.eq_ignore_ascii_case("post") && !posts_off_site(&attribute) {
            out.push(Finding {
                message: "POST form without @csrf: Laravel rejects it with a 419 error".into(),
                range: attribute.text_range(),
            });
        }
    }
}

/// Whether the file pulls in markup this rule can't see, which may hold the token: a
/// partial (`@include`, `@each`, `@component`, `@livewire`), a component tag
/// (`<x-fields>`, `<livewire:fields>`) or a `$slot`.
fn content_from_elsewhere(ctx: &Ctx) -> bool {
    let partial = ctx.nodes(DIRECTIVE).any(|d| {
        directive_name(&d).is_some_and(|n| {
            n.starts_with("@include") || matches!(n.as_str(), "@each" | "@component" | "@livewire")
        })
    });
    let component = ctx.nodes(TAG).any(|t| {
        tag_name(&t).is_some_and(|n| n.to_ascii_lowercase().starts_with("x-") || n.contains(':'))
    });
    let slot = ctx
        .nodes(ECHO)
        .chain(ctx.nodes(RAW_ECHO))
        .any(|e| e.text().to_string().contains("$slot"));
    partial || component || slot
}

/// Every `<form>` start tag with a static `method`, as `(attribute, value)`. Forms
/// submitted by JavaScript (`wire:submit`, `x-on:submit`, `@submit`) are skipped: the
/// browser never sends them, so their method and token don't matter.
fn form_methods(ctx: &Ctx) -> Vec<(SyntaxNode, String)> {
    ctx.nodes(TAG)
        .filter(|tag| tag_name(tag).is_some_and(|n| n.eq_ignore_ascii_case("form")))
        .filter(|tag| !submitted_by_js(tag))
        .filter_map(|tag| attribute_value(&tag, "method"))
        .filter_map(|(attribute, value)| Some((attribute, value?.trim().to_string())))
        .collect()
}

fn submitted_by_js(tag: &SyntaxNode) -> bool {
    tag.children()
        .filter(|c| c.kind() == ATTRIBUTE)
        .filter_map(|a| a.first_token())
        .any(|name| {
            let name = name.text().to_ascii_lowercase();
            ["wire:submit", "x-on:submit", "@submit"]
                .iter()
                .any(|prefix| name.starts_with(prefix))
        })
}

/// Whether the form's static `action` is an absolute URL (`https://...`, `//...`),
/// usually another site such as a payment provider, which can't use Laravel's token.
fn posts_off_site(method_attribute: &SyntaxNode) -> bool {
    let Some(tag) = method_attribute.parent() else {
        return false;
    };
    let action = attribute_value(&tag, "action").and_then(|(_, value)| value);
    action.is_some_and(|a| {
        let a = a.trim().to_ascii_lowercase();
        a.starts_with("https://") || a.starts_with("http://") || a.starts_with("//")
    })
}
