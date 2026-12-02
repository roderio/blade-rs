//! One test per rule: what it finds, and the look-alikes it leaves alone.

use blade_lint::{Config, Diagnostic, LineIndex, lint};

fn run(text: &str) -> Vec<Diagnostic> {
    lint(text, &Config::default())
}

fn ids(text: &str) -> Vec<&'static str> {
    run(text).iter().map(|d| d.rule).collect()
}

fn lines(text: &str) -> Vec<u32> {
    let index = LineIndex::new(text);
    run(text)
        .iter()
        .map(|d| index.line_col(text, d.range.start()).0)
        .collect()
}

#[test]
fn empty_echo() {
    for t in ["{{ }}", "{!!  !!}", "{{{ }}}"] {
        assert_eq!(ids(t), ["empty-echo"], "{t}");
    }
    assert!(ids("{{ $x }}").is_empty());
}

#[test]
fn raw_echo() {
    let found = run("{!! $html !!}");
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!(found[0].rule, "raw-echo");
    assert!(
        found[0].message.contains("unescaped"),
        "{}",
        found[0].message
    );
    assert!(ids("@{!! $x !!}").is_empty());
}

#[test]
fn duplicate_props() {
    let t = "@props(['a'])\n@props(['b'])\n@PROPS(['c'])";
    assert_eq!(ids(t), ["duplicate-props", "duplicate-props"]);
    assert_eq!(lines(t), [2, 3]);
    assert!(
        run(t)[0].message.contains("line 1"),
        "{}",
        run(t)[0].message
    );
    assert!(ids("@props(['a'])").is_empty());
}
