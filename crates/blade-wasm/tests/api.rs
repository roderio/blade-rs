//! The playground's API, tested natively.

use blade_wasm::{lint_json, tree_text};
use serde_json::Value;

fn lint(text: &str) -> Vec<Value> {
    serde_json::from_str::<Value>(&lint_json(text))
        .unwrap()
        .as_array()
        .unwrap()
        .clone()
}

#[test]
fn lint_json_has_positions() {
    let found = lint("@if($a)");
    let d = &found[0];
    assert_eq!(d["rule"], "syntax");
    assert_eq!(d["severity"], "error");
    assert_eq!(d["message"], "unclosed @if: expected @endif");
    assert_eq!(d["line"], 1);
    assert_eq!(d["column"], 1);
    assert_eq!(d["end_line"], 1);
    assert_eq!(d["end_column"], 4);
    assert_eq!(d["start"], 0);
    assert_eq!(d["end"], 3);
}

// The playground selects text in a textarea, which counts UTF-16 code units:
// `é` is one, `👋` is two.
#[test]
fn ranges_are_utf16_offsets() {
    let found = lint("é👋 @if($a)");
    assert_eq!(found[0]["start"], 4);
    assert_eq!(found[0]["end"], 7);
}

#[test]
fn tree_text_is_the_indented_tree() {
    assert!(tree_text("{{ $x }}").starts_with("ROOT@0..8\n  ECHO@0..8\n"));
}

#[test]
fn format_json_reports_the_outcome() {
    let formatted: Value =
        serde_json::from_str(&blade_wasm::format_json("<div>\n<p>{{$x}}</p>\n</div>\n")).unwrap();
    assert_eq!(formatted["status"], "formatted");
    assert_eq!(formatted["output"], "<div>\n    <p>{{ $x }}</p>\n</div>\n");

    let unchanged: Value = serde_json::from_str(&blade_wasm::format_json("<p>x</p>\n")).unwrap();
    assert_eq!(unchanged["status"], "unchanged");
    assert_eq!(unchanged["output"], "<p>x</p>\n");

    let skipped: Value = serde_json::from_str(&blade_wasm::format_json("@if($a)\n")).unwrap();
    assert_eq!(skipped["status"], "skipped");
    assert_eq!(skipped["output"], "@if($a)\n");
    assert!(
        skipped["reason"]
            .as_str()
            .unwrap()
            .contains("syntax errors")
    );
}
