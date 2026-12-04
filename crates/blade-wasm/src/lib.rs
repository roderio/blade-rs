//! WebAssembly bindings for the blade-rs playground.
//!
//! The logic lives in plain functions (`lint_json`, `tree_text`) so it can be tested
//! natively. The `#[wasm_bindgen]` wrappers only expose them to JavaScript.

use blade_lint::{Config, LineIndex, TextSize, lint as run_lint};
use serde_json::json;
use wasm_bindgen::prelude::wasm_bindgen;

/// Lints `text` with the default rules. Returns a JSON array of
/// `{rule, severity, message, line, column, end_line, end_column, start, end}`.
/// Lines and columns are 1-based and count characters. `start` and `end` are
/// UTF-16 offsets, which is how JavaScript strings (and textarea selections) count.
pub fn lint_json(text: &str) -> String {
    let index = LineIndex::new(text);
    let found: Vec<_> = run_lint(text, &Config::default())
        .into_iter()
        .map(|d| {
            let (line, column) = index.line_col(text, d.range.start());
            let (end_line, end_column) = index.line_col(text, d.range.end());
            json!({
                "rule": d.rule,
                "severity": d.severity.to_string(),
                "message": d.message,
                "line": line,
                "column": column,
                "end_line": end_line,
                "end_column": end_column,
                "start": utf16_offset(text, d.range.start()),
                "end": utf16_offset(text, d.range.end()),
            })
        })
        .collect();
    serde_json::Value::Array(found).to_string()
}

/// Formats `text` with the default options. Returns JSON
/// `{status: "formatted" | "unchanged" | "skipped", output, reason}`, where `output` is
/// always the text to show (the input itself when nothing changed or it was skipped).
pub fn format_json(text: &str) -> String {
    let (status, output, reason) = match blade_fmt::format(text, &blade_fmt::Options::default()) {
        blade_fmt::Outcome::Formatted(output) => ("formatted", output, String::new()),
        blade_fmt::Outcome::Unchanged => ("unchanged", text.to_string(), String::new()),
        blade_fmt::Outcome::Skipped(reason) => ("skipped", text.to_string(), reason),
    };
    json!({ "status": status, "output": output, "reason": reason }).to_string()
}

/// The syntax tree of `text`, one element per line (see `blade_syntax::debug::tree`).
pub fn tree_text(text: &str) -> String {
    blade_syntax::debug::tree(&blade_syntax::parse(text).syntax())
}

/// Converts a byte offset into the number of UTF-16 code units before it.
fn utf16_offset(text: &str, offset: TextSize) -> usize {
    let offset = usize::from(offset).min(text.len());
    text[..offset].encode_utf16().count()
}

#[wasm_bindgen]
pub fn lint(text: &str) -> String {
    lint_json(text)
}

#[wasm_bindgen]
pub fn tree(text: &str) -> String {
    tree_text(text)
}

#[wasm_bindgen]
pub fn format(text: &str) -> String {
    format_json(text)
}

#[wasm_bindgen]
pub fn version() -> String {
    env!("CARGO_PKG_VERSION").to_string()
}
