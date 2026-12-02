//! `form-method` and `form-csrf`.

use blade_syntax::SyntaxKind::TAG;
use blade_syntax::SyntaxNode;

use super::{Ctx, Finding, attribute_value, tag_name};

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
/// `_token` in the file counts, since the token may come from a partial or a slot.
pub(crate) fn csrf(ctx: &Ctx, out: &mut Vec<Finding>) {
    let text = ctx.text.to_ascii_lowercase();
    if ["@csrf", "csrf_field", "csrf_token", "_token"]
        .iter()
        .any(|token| text.contains(token))
    {
        return;
    }
    for (attribute, method) in form_methods(ctx) {
        if method.eq_ignore_ascii_case("post") {
            out.push(Finding {
                message: "POST form without @csrf: Laravel rejects it with a 419 error".into(),
                range: attribute.text_range(),
            });
        }
    }
}

/// Every `<form>` start tag with a static `method`, as `(attribute, value)`.
fn form_methods(ctx: &Ctx) -> Vec<(SyntaxNode, String)> {
    ctx.nodes(TAG)
        .filter(|tag| tag_name(tag).is_some_and(|n| n.eq_ignore_ascii_case("form")))
        .filter_map(|tag| attribute_value(&tag, "method"))
        .filter_map(|(attribute, value)| Some((attribute, value?.trim().to_string())))
        .collect()
}
