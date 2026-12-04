//! `invalid-suppression`: a suppression comment naming a rule that doesn't exist.

use blade_syntax::SyntaxKind::COMMENT;

use super::{Ctx, Finding, RULES};
use crate::suppress::marker_rules;

/// A typo like `raw-ech` would otherwise suppress nothing, silently.
pub(crate) fn check(ctx: &Ctx, out: &mut Vec<Finding>) {
    let comments = ctx
        .root
        .descendants_with_tokens()
        .filter_map(|e| e.into_token())
        .filter(|t| t.kind() == COMMENT);
    for comment in comments {
        let Some(rules) = marker_rules(comment.text()) else {
            continue;
        };
        for rule in rules {
            if !RULES.iter().any(|r| r.info.id == rule) {
                out.push(Finding {
                    message: format!("unknown rule `{rule}` in blade-lint-ignore-next-line"),
                    range: comment.text_range(),
                });
            }
        }
    }
}
