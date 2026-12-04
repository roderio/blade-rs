//! `{{-- blade-lint-ignore-next-line [rule, ...] --}}` comments.

use blade_syntax::{SyntaxKind, SyntaxNode};

use crate::LineIndex;

const MARKER: &str = "blade-lint-ignore-next-line";

/// The lines that suppression comments apply to.
pub(crate) struct Suppressions {
    /// A target line, and the rules silenced there (empty means all of them).
    lines: Vec<(u32, Vec<String>)>,
}

impl Suppressions {
    pub(crate) fn collect(root: &SyntaxNode, text: &str, index: &LineIndex) -> Self {
        let lines = root
            .descendants_with_tokens()
            .filter_map(|element| element.into_token())
            .filter(|token| token.kind() == SyntaxKind::COMMENT)
            .filter_map(|token| {
                let rules = marker_rules(token.text())?;
                let (end_line, _) = index.line_col(text, token.text_range().end());
                Some((end_line + 1, rules))
            })
            .collect();
        Self { lines }
    }

    pub(crate) fn suppresses(&self, line: u32, rule: &str) -> bool {
        self.lines.iter().any(|(target, rules)| {
            *target == line && (rules.is_empty() || rules.iter().any(|r| r == rule))
        })
    }
}

/// The rule names in a `{{-- blade-lint-ignore-next-line [rules] --}}` comment (empty
/// for all rules), or `None` if the comment isn't a suppression comment.
pub(crate) fn marker_rules(comment: &str) -> Option<Vec<String>> {
    let inner = comment.strip_prefix("{{--")?.strip_suffix("--}}")?.trim();
    let rest = inner.strip_prefix(MARKER)?;
    if !(rest.is_empty() || rest.starts_with(char::is_whitespace)) {
        return None;
    }
    Some(
        rest.split([',', ' ', '\t', '\r', '\n'])
            .filter(|r| !r.is_empty())
            .map(str::to_string)
            .collect(),
    )
}
