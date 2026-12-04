//! The rule table. Each rule is a function that walks the tree and reports findings.
//!
//! To add a rule: write its `check` function in a module here, add a `Rule` entry to
//! `RULES`, and add tests to `tests/rules.rs`.

mod echo;
mod forms;
mod props;
mod structure;
mod suppression;
mod syntax;

use blade_syntax::{Parse, SyntaxKind, SyntaxNode, TextRange, TextSize};

use crate::{LineIndex, Severity};

/// A rule's public description.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RuleInfo {
    /// The name used in output, `blade.toml` and suppression comments.
    pub id: &'static str,
    pub default: Severity,
    /// One line describing what the rule finds.
    pub summary: &'static str,
}

/// Every rule, in the order they're documented.
pub fn rules() -> Vec<RuleInfo> {
    RULES.iter().map(|r| r.info).collect()
}

pub(crate) struct Rule {
    pub info: RuleInfo,
    pub check: fn(&Ctx, &mut Vec<Finding>),
}

/// What a rule can look at.
pub(crate) struct Ctx<'a> {
    pub text: &'a str,
    pub parse: &'a Parse,
    pub root: SyntaxNode,
    pub index: LineIndex,
}

impl Ctx<'_> {
    /// The 1-based line `offset` is on.
    pub fn line(&self, offset: TextSize) -> u32 {
        self.index.line_col(self.text, offset).0
    }

    /// Every node of `kind` in the file, in order.
    pub fn nodes(&self, kind: SyntaxKind) -> impl Iterator<Item = SyntaxNode> {
        self.root.descendants().filter(move |n| n.kind() == kind)
    }
}

/// The name of a `TAG` or `END_TAG` node as written, e.g. `form`.
pub(crate) fn tag_name(tag: &SyntaxNode) -> Option<String> {
    tag.children_with_tokens()
        .find(|c| c.kind() == SyntaxKind::TAG_NAME)
        .and_then(|c| c.into_token())
        .map(|t| t.text().to_string())
}

/// The `ATTRIBUTE` named `name` (any case) directly in `tag`, and its value: `None`
/// when the value is missing or contains Blade, so it isn't known until runtime;
/// otherwise the static text, without quotes.
pub(crate) fn attribute_value(
    tag: &SyntaxNode,
    name: &str,
) -> Option<(SyntaxNode, Option<String>)> {
    let attribute = tag.children().find(|a| {
        a.kind() == SyntaxKind::ATTRIBUTE
            && a.first_token().is_some_and(|t| {
                t.kind() == SyntaxKind::ATTR_NAME && t.text().eq_ignore_ascii_case(name)
            })
    })?;
    let mut value = None;
    for child in attribute.children_with_tokens() {
        match child.kind() {
            // Unquoted.
            SyntaxKind::TEXT => value = child.as_token().map(|t| t.text().to_string()),
            SyntaxKind::ATTR_VALUE => {
                let node = child.as_node()?;
                let mut text = String::new();
                for part in node.children_with_tokens() {
                    match part.kind() {
                        SyntaxKind::QUOTE => {}
                        SyntaxKind::TEXT => text.push_str(part.as_token()?.text()),
                        _ => return Some((attribute, None)),
                    }
                }
                value = Some(text);
            }
            _ => {}
        }
    }
    Some((attribute, value))
}

/// The lowercase name of a `DIRECTIVE` node, with its `@`, e.g. `@props`.
pub(crate) fn directive_name(directive: &SyntaxNode) -> Option<String> {
    directive
        .first_token()
        .filter(|t| t.kind() == SyntaxKind::DIRECTIVE_NAME)
        .map(|t| t.text().to_ascii_lowercase())
}

/// One problem a rule found. The rule's id and severity are added by `lint`.
pub(crate) struct Finding {
    pub message: String,
    pub range: TextRange,
}

pub(crate) static RULES: &[Rule] = &[
    Rule {
        info: RuleInfo {
            id: "syntax",
            default: Severity::Error,
            summary: "Template structure Blade can't compile correctly: unclosed or stray directives, echoes and tags",
        },
        check: syntax::check,
    },
    Rule {
        info: RuleInfo {
            id: "empty-echo",
            default: Severity::Error,
            summary: "An echo with nothing inside, like {{ }}",
        },
        check: echo::empty,
    },
    Rule {
        info: RuleInfo {
            id: "raw-echo",
            default: Severity::Warning,
            summary: "{!! !!} prints unescaped HTML, an XSS risk",
        },
        check: echo::raw,
    },
    Rule {
        info: RuleInfo {
            id: "form-method",
            default: Severity::Error,
            summary: "<form method=\"put|patch|delete\">, which browsers send as GET",
        },
        check: forms::method,
    },
    Rule {
        info: RuleInfo {
            id: "form-csrf",
            default: Severity::Warning,
            summary: "A POST form in a file with no CSRF token",
        },
        check: forms::csrf,
    },
    Rule {
        info: RuleInfo {
            id: "forelse",
            default: Severity::Warning,
            summary: "@if, @foreach and @else that @forelse does in one block",
        },
        check: structure::forelse,
    },
    Rule {
        info: RuleInfo {
            id: "content-outside-section",
            default: Severity::Warning,
            summary: "Output outside @section in a view that @extends a layout",
        },
        check: structure::content_outside_section,
    },
    Rule {
        info: RuleInfo {
            id: "invalid-suppression",
            default: Severity::Warning,
            summary: "A blade-lint-ignore-next-line comment naming a rule that doesn't exist",
        },
        check: suppression::check,
    },
    Rule {
        info: RuleInfo {
            id: "duplicate-props",
            default: Severity::Warning,
            summary: "@props declared more than once in a component",
        },
        check: props::duplicate,
    },
];
