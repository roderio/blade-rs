//! Printing lint results.

use std::io::{self, Write};

use blade_lint::{Diagnostic, LineIndex, Severity};

/// One linted file.
pub struct Report {
    /// As shown in output (see `files::display`).
    pub path: String,
    pub text: String,
    pub diagnostics: Vec<Diagnostic>,
}

/// For people: each finding with the source line and carets under it, then a summary.
///
/// ```text
/// views/a.blade.php:1:1: error[syntax]: unclosed @if: expected @endif
///   |
/// 1 | @if($a)
///   | ^^^
/// ```
pub fn human(reports: &[Report], out: &mut impl Write) -> io::Result<()> {
    for report in reports {
        let text = &report.text;
        let index = LineIndex::new(text);
        for d in &report.diagnostics {
            let (line, col) = index.line_col(text, d.range.start());
            let (end_line, end_col) = index.line_col(text, d.range.end());
            writeln!(
                out,
                "{}:{line}:{col}: {}[{}]: {}",
                report.path, d.severity, d.rule, d.message
            )?;
            let source = index.line_text(text, line);
            let carets = if end_line == line {
                end_col.saturating_sub(col)
            } else {
                (source.chars().count() as u32 + 1).saturating_sub(col)
            }
            .max(1);
            // Copy tabs so the carets line up however wide the terminal draws a tab.
            let indent: String = source
                .chars()
                .take(col as usize - 1)
                .map(|c| if c == '\t' { '\t' } else { ' ' })
                .collect();
            let width = line.to_string().len();
            writeln!(out, "{:width$} |", "")?;
            writeln!(out, "{line} | {source}")?;
            writeln!(
                out,
                "{:width$} | {indent}{}",
                "",
                "^".repeat(carets as usize)
            )?;
            writeln!(out)?;
        }
    }
    writeln!(out, "{}", summary(reports))
}

/// `2 errors and 1 warning in 3 files`, or `no problems in 3 files`.
fn summary(reports: &[Report]) -> String {
    let count = |severity| {
        reports
            .iter()
            .flat_map(|r| &r.diagnostics)
            .filter(|d| d.severity == severity)
            .count()
    };
    let (errors, warnings) = (count(Severity::Error), count(Severity::Warning));
    let files = plural(reports.len(), "file");
    let mut found = Vec::new();
    if errors > 0 {
        found.push(plural(errors, "error"));
    }
    if warnings > 0 {
        found.push(plural(warnings, "warning"));
    }
    if found.is_empty() {
        format!("no problems in {files}")
    } else {
        format!("{} in {files}", found.join(" and "))
    }
}

fn plural(n: usize, word: &str) -> String {
    if n == 1 {
        format!("1 {word}")
    } else {
        format!("{n} {word}s")
    }
}
