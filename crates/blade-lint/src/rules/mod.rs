//! The rule table. Each rule is a function that walks the tree and reports findings.
//!
//! To add a rule: write its `check` function in a module here, add a `Rule` entry to
//! `RULES`, and add tests to `tests/rules.rs`.

mod syntax;

use blade_syntax::{Parse, SyntaxNode, TextRange};

use crate::Severity;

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
    pub parse: &'a Parse,
    pub root: SyntaxNode,
}

/// One problem a rule found. The rule's id and severity are added by `lint`.
pub(crate) struct Finding {
    pub message: String,
    pub range: TextRange,
}

pub(crate) static RULES: &[Rule] = &[Rule {
    info: RuleInfo {
        id: "syntax",
        default: Severity::Error,
        summary: "Template structure Blade can't compile correctly: unclosed or stray directives, echoes and tags",
    },
    check: syntax::check,
}];
