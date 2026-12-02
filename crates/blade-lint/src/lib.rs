//! Lint rules for Laravel Blade templates, built on `blade-syntax`.
//!
//! ```
//! use blade_lint::{Config, lint};
//!
//! let found = lint("@if($user) Hi", &Config::default());
//! assert_eq!(found[0].rule, "syntax");
//! assert_eq!(found[0].message, "unclosed @if: expected @endif");
//! ```

mod config;
mod diagnostic;
mod line_index;
mod rules;
mod suppress;

pub use blade_syntax::{TextRange, TextSize};
pub use config::{Config, Level};
pub use diagnostic::{Diagnostic, Severity};
pub use line_index::LineIndex;
pub use rules::{RuleInfo, rules};

/// Lints one template. Diagnostics are sorted by position, then by rule id.
pub fn lint(text: &str, config: &Config) -> Vec<Diagnostic> {
    let parse = blade_syntax::parse(text);
    let ctx = rules::Ctx {
        text,
        parse: &parse,
        root: parse.syntax(),
        index: LineIndex::new(text),
    };
    let index = &ctx.index;
    let ignores = suppress::Suppressions::collect(&ctx.root, text, index);

    let mut out = Vec::new();
    for rule in rules::RULES {
        let Some(severity) = config.severity(&rule.info) else {
            continue;
        };
        let mut findings = Vec::new();
        (rule.check)(&ctx, &mut findings);
        for finding in findings {
            let (line, _) = index.line_col(text, finding.range.start());
            if ignores.suppresses(line, rule.info.id) {
                continue;
            }
            out.push(Diagnostic {
                rule: rule.info.id,
                severity,
                message: finding.message,
                range: finding.range,
            });
        }
    }
    out.sort_by(|a, b| {
        a.range
            .start()
            .cmp(&b.range.start())
            .then(a.rule.cmp(b.rule))
    });
    out
}
