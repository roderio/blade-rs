//! The linter's core: severities, configuration, suppression comments, positions.

use blade_lint::{Config, Level, LineIndex, Severity, TextRange, TextSize, lint, rules};

#[test]
fn syntax_errors_become_diagnostics() {
    let found = lint("@if($a)", &Config::default());
    assert_eq!(found.len(), 1, "{found:?}");
    let d = &found[0];
    assert_eq!(d.rule, "syntax");
    assert_eq!(d.severity, Severity::Error);
    assert_eq!(d.message, "unclosed @if: expected @endif");
    assert_eq!(d.range, TextRange::new(0.into(), 3.into()));
}

#[test]
fn rules_can_be_turned_off_or_downgraded() {
    let mut config = Config::default();
    config.set("syntax", Level::Off).unwrap();
    assert!(lint("@if($a)", &config).is_empty());

    config.set("syntax", Level::Warning).unwrap();
    assert_eq!(lint("@if($a)", &config)[0].severity, Severity::Warning);

    let err = config.set("nope", Level::Off).unwrap_err();
    assert!(err.contains("nope"), "{err}");
}

#[test]
fn level_parses() {
    assert_eq!("off".parse::<Level>(), Ok(Level::Off));
    assert_eq!("error".parse::<Level>(), Ok(Level::Error));
    assert_eq!("warning".parse::<Level>(), Ok(Level::Warning));
    assert!("fatal".parse::<Level>().is_err());
}

#[test]
fn line_col_counts_chars_and_ignores_cr() {
    let text = "a\r\né{{ x\r\n";
    let index = LineIndex::new(text);
    let echo = TextSize::from(text.find("{{").unwrap() as u32);
    assert_eq!(index.line_col(text, echo), (2, 2));
    assert_eq!(index.line_text(text, 1), "a");
    assert_eq!(index.line_text(text, 2), "é{{ x");
}

#[test]
fn ignore_next_line_is_scoped() {
    let config = Config::default();
    let count = |t: &str| lint(t, &config).len();
    assert_eq!(
        count("{{-- blade-lint-ignore-next-line syntax --}}\n@if($a)"),
        0
    );
    assert_eq!(
        count("{{-- blade-lint-ignore-next-line raw-echo --}}\n@if($a)"),
        1
    );
    assert_eq!(
        count("{{-- blade-lint-ignore-next-line syntax --}}\n\n@if($a)"),
        1
    );
    assert_eq!(count("{{-- blade-lint-ignore-next-line --}}\n@if($a)"), 0);
}

#[test]
fn rules_table_lists_ids_once() {
    let ids: Vec<_> = rules().iter().map(|r| r.id).collect();
    assert_eq!(ids[0], "syntax");
    let mut unique = ids.clone();
    unique.sort_unstable();
    unique.dedup();
    assert_eq!(unique.len(), ids.len(), "{ids:?}");
}

// Editors don't count a byte-order mark as a column.
#[test]
fn bom_is_not_a_column() {
    let text = "\u{feff}{{ }}";
    let found = lint(text, &Config::default());
    let index = LineIndex::new(text);
    assert_eq!(index.line_col(text, found[0].range.start()), (1, 1));
    assert_eq!(index.line_text(text, 1), "{{ }}");
}
