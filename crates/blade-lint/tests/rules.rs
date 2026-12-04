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

#[test]
fn form_method() {
    for t in [r#"<form method="PUT">"#, "<form method=delete>"] {
        assert_eq!(ids(t), ["form-method"], "{t}");
    }
    let message = &run(r#"<form method="put">"#)[0].message;
    assert!(message.contains("@method('PUT')"), "{message}");
}

#[test]
fn form_csrf() {
    assert_eq!(ids(r#"<form method="post"></form>"#), ["form-csrf"]);
    for token in [
        "@csrf",
        "{{ csrf_field() }}",
        r#"<input name="_token" value="{{ csrf_token() }}">"#,
    ] {
        let t = format!("<form method=\"POST\">\n{token}\n</form>");
        assert!(ids(&t).is_empty(), "{t}");
    }
}

#[test]
fn form_rules_ignore_dynamic_and_get() {
    for t in [
        r#"<form method="{{ $m }}">"#,
        "<form>",
        r#"<form method="get">"#,
        r#"<x-form method="put">"#,
    ] {
        assert!(ids(t).is_empty(), "{t}: {:?}", ids(t));
    }
}

#[test]
fn forelse() {
    let t =
        "@if(count($users))\n  @foreach($users as $u) {{ $u }} @endforeach\n@else\n  none\n@endif";
    assert_eq!(ids(t), ["forelse"]);
    let t = "@if($users->isNotEmpty()) @foreach($users as $u) x @endforeach @else none @endif";
    assert_eq!(ids(t), ["forelse"]);
    for t in [
        "@if($users) @foreach($users as $u) x @endforeach @endif",
        "@if($users) <p> @foreach($users as $u) x @endforeach @else none @endif",
        "@if($a) @foreach($b as $x) y @endforeach @else none @endif",
    ] {
        assert!(ids(t).is_empty(), "{t}: {:?}", ids(t));
    }
}

#[test]
fn content_outside_section() {
    let t = "@extends('app')\n<p>hi</p>\n@section('a') x @endsection\n<b>";
    assert_eq!(ids(t), ["content-outside-section"]);
    assert_eq!(lines(t), [2]);
    for t in [
        "@extends('app')\n\n{{-- c --}}\n@section('a') <p>x</p> @endsection\n@push('js') <script></script> @endpush\n@php $a = 1; @endphp\n",
        "<p>no layout</p>",
    ] {
        assert!(ids(t).is_empty(), "{t}: {:?}", ids(t));
    }
}

// From BookStack: the token is in an included partial the rule can't see.
#[test]
fn form_csrf_trusts_content_from_elsewhere() {
    for inner in [
        "@include('books.parts.form')",
        "<x-form-fields />",
        "{{ $slot }}",
    ] {
        let t = format!("<form method=\"POST\">{inner}</form>");
        assert!(ids(&t).is_empty(), "{t}: {:?}", ids(&t));
    }
}

// From Filament: a type check isn't an emptiness check, so @forelse doesn't fit.
#[test]
fn forelse_needs_an_emptiness_check() {
    for cond in [
        "count($x) > 0",
        "$x->isNotEmpty()",
        "! $x->isEmpty()",
        "$x->count()",
    ] {
        let t = format!("@if({cond}) @foreach($x as $a) y @endforeach @else none @endif");
        assert_eq!(ids(&t), ["forelse"], "{t}");
    }
    let t = "@if (is_array($x)) @foreach ($x as $a) y @endforeach @else {{ $x }} @endif";
    assert!(ids(t).is_empty(), "{t}: {:?}", ids(t));
}

// From the corpus: these values never carry user input.
#[test]
fn raw_echo_skips_values_that_are_always_safe() {
    for t in [
        "{!! csrf_field() !!}",
        "{!! method_field('PUT') !!}",
        r#"{!! '<div x-data="modal">' !!}"#,
        r#"{!! "</template>" !!}"#,
        "{!! $slot !!}",
    ] {
        assert!(ids(t).is_empty(), "{t}: {:?}", ids(t));
    }
    for t in [
        r#"{!! "<b>$name</b>" !!}"#,
        "{!! trans('a.b', ['x' => $x]) !!}",
        "{!! $article->excerpt() !!}",
    ] {
        assert_eq!(ids(t), ["raw-echo"], "{t}");
    }
}

// @forelse runs foreach on the value, which throws on null. These conditions are
// null-safe, so the @if version is safer than the suggested rewrite.
#[test]
fn forelse_skips_null_safe_conditions() {
    for cond in ["$x", "!empty($x)", "filled($x)"] {
        let t = format!("@if({cond}) @foreach($x as $a) y @endforeach @else none @endif");
        assert!(ids(&t).is_empty(), "{t}: {:?}", ids(&t));
    }
}

// From Jetstream's stubs: $attributes is Htmlable, so {{ }} wouldn't escape it either.
#[test]
fn raw_echo_skips_attributes() {
    for t in [
        "{!! $attributes !!}",
        "{!! $attributes->merge(['class' => 'input']) !!}",
    ] {
        assert!(ids(t).is_empty(), "{t}: {:?}", ids(t));
    }
}

// Livewire and Alpine handle the submit in JS, so method and token don't apply.
#[test]
fn form_rules_skip_js_handled_forms() {
    for t in [
        r#"<form method="PUT" wire:submit="save">"#,
        r#"<form method="post" wire:submit.prevent="save">"#,
        r#"<form method="delete" x-on:submit.prevent="go()">"#,
        r#"<form method="put" @submit.prevent="go()">"#,
    ] {
        assert!(ids(t).is_empty(), "{t}: {:?}", ids(t));
    }
}

// A form posting to another site (a payment provider, say) can't carry Laravel's token.
#[test]
fn form_csrf_skips_off_site_actions() {
    for action in [
        "https://www.example-pay.com/checkout",
        "http://x.test/a",
        "//cdn.example.com/f",
    ] {
        let t = format!("<form method=\"post\" action=\"{action}\"></form>");
        assert!(ids(&t).is_empty(), "{t}: {:?}", ids(&t));
    }
    assert_eq!(
        ids(r#"<form method="post" action="/login"></form>"#),
        ["form-csrf"]
    );
}

#[test]
fn content_outside_section_range_stays_on_its_line() {
    let t = "@extends('app')\nhello\n@section('a') x @endsection";
    let d = &run(t)[0];
    let index = LineIndex::new(t);
    assert_eq!(index.line_col(t, d.range.start()).0, 2);
    assert_eq!(index.line_col(t, d.range.end()), (2, 6));
}

#[test]
fn content_outside_section_ignores_bom() {
    let t = "\u{feff}@extends('app')\n@section('a') x @endsection\n";
    assert!(ids(t).is_empty(), "{:?}", ids(t));
}

// A typo in a suppression comment would otherwise silently suppress nothing.
#[test]
fn unknown_rule_in_suppression_is_reported() {
    let found = run("{{-- blade-lint-ignore-next-line raw-ech --}}\n{!! $x !!}");
    let rules: Vec<_> = found.iter().map(|d| d.rule).collect();
    assert_eq!(rules, ["invalid-suppression", "raw-echo"]);
    assert!(found[0].message.contains("raw-ech"), "{}", found[0].message);
    assert!(ids("{{-- blade-lint-ignore-next-line raw-echo --}}\n{!! $x !!}").is_empty());
}
