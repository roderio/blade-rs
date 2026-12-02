//! The rule table. Each rule is a function that walks the tree and reports findings.
//!
//! To add a rule: write its `check` function in a module here, add a `Rule` entry to
//! `RULES`, and add tests to `tests/rules.rs`.

mod echo;
mod props;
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
            id: "duplicate-props",
            default: Severity::Warning,
            summary: "@props declared more than once in a component",
        },
        check: props::duplicate,
    },
];
