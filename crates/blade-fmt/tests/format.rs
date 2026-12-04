//! What the formatter changes, what it never touches, and that it's idempotent.

use blade_fmt::{Options, Outcome, equivalent, format};

/// Formats with the default options and returns the text, checking idempotency.
fn fmt(text: &str) -> String {
    fmt_with(text, &Options::default())
}

fn fmt_with(text: &str, options: &Options) -> String {
    let once = match format(text, options) {
        Outcome::Unchanged => text.to_string(),
        Outcome::Formatted(s) => s,
        Outcome::Skipped(why) => panic!("skipped: {why}\n{text}"),
    };
    let twice = match format(&once, options) {
        Outcome::Unchanged => once.clone(),
        Outcome::Formatted(s) => s,
        Outcome::Skipped(why) => panic!("second pass skipped: {why}"),
    };
    assert_eq!(twice, once, "not idempotent");
    assert!(equivalent(text, &once), "not equivalent:\n{once}");
    once
}

#[test]
fn echo_spacing() {
    assert_eq!(fmt("{{$x}}"), "{{ $x }}");
    assert_eq!(fmt("{!!$y!!}"), "{!! $y !!}");
    assert_eq!(fmt("{{   $x  }}"), "{{ $x }}");
    assert_eq!(fmt("{{{$z}}}"), "{{{ $z }}}");
    // Multi-line echoes are PHP the formatter doesn't touch.
    assert_eq!(fmt("{{\n  $x\n}}"), "{{\n  $x\n}}");
}

#[test]
fn control_directive_spacing() {
    assert_eq!(fmt("@if($a) x @endif"), "@if ($a) x @endif");
    assert_eq!(
        fmt("@foreach  ($a as $b) x @endforeach"),
        "@foreach ($a as $b) x @endforeach"
    );
    assert_eq!(fmt("@include('nav')"), "@include('nav')");
    // Blade leaves unknown directives as written, so the formatter does too.
    assert_eq!(fmt("@foo($x)"), "@foo($x)");
}

#[test]
fn indents_blocks_and_elements() {
    let input = "<div>\n@if ($a)\n<p>\n{{ $a }}\n</p>\n@else\n<span>no</span>\n@endif\n</div>\n";
    let expected = "<div>\n    @if ($a)\n        <p>\n            {{ $a }}\n        </p>\n    @else\n        <span>no</span>\n    @endif\n</div>\n";
    assert_eq!(fmt(input), expected);
}

#[test]
fn trims_trailing_whitespace_and_blank_runs() {
    assert_eq!(
        fmt("<div>  \n\n\n\n<p>x</p>   \n</div>\n"),
        "<div>\n\n    <p>x</p>\n</div>\n"
    );
}

#[test]
fn protected_regions_are_untouched() {
    for (input, expected) in [
        (
            "<div>\n<pre>\n  a  \n    b\n</pre>\n</div>\n",
            "<div>\n    <pre>\n  a  \n    b\n</pre>\n</div>\n",
        ),
        (
            "<div>\n<textarea>\n  a\n</textarea>\n</div>\n",
            "<div>\n    <textarea>\n  a\n</textarea>\n</div>\n",
        ),
        (
            "<div>\n<script>\n  const s = `a\n      b`;\n</script>\n</div>\n",
            "<div>\n    <script>\n  const s = `a\n      b`;\n</script>\n</div>\n",
        ),
        (
            "<div>\n<p class=\"whitespace-pre-line\">\n  a\n</p>\n</div>\n",
            "<div>\n    <p class=\"whitespace-pre-line\">\n  a\n</p>\n</div>\n",
        ),
        (
            "<div>\n@verbatim\n  {{ x }}  \n@endverbatim\n</div>\n",
            "<div>\n    @verbatim\n  {{ x }}  \n@endverbatim\n</div>\n",
        ),
        (
            "<div>\n<!--\n   keep   \n-->\n</div>\n",
            "<div>\n    <!--\n   keep   \n-->\n</div>\n",
        ),
    ] {
        assert_eq!(fmt(input), expected, "input: {input:?}");
    }
}

// From BookStack: Blade inside a <textarea> is protected content too.
#[test]
fn blade_inside_protected_regions_is_untouched() {
    let input = "<textarea name=\"a\">@if($x){{$x}}@endif</textarea>\n";
    assert!(matches!(
        format(input, &Options::default()),
        Outcome::Unchanged
    ));
}

#[test]
fn php_blocks_are_untouched() {
    let input = "<div>\n@php\n  $a = \"x\n   y\";\n@endphp\n</div>\n";
    assert_eq!(
        fmt(input),
        "<div>\n    @php\n  $a = \"x\n   y\";\n@endphp\n</div>\n"
    );
}

// Tags split across @if branches can't be indented reliably, so indentation stays.
#[test]
fn split_tags_leave_indentation_alone() {
    let input = "<div>\n@if ($u)\n<a href=\"x\"\n@else\n<span\n@endif\nclass=\"c\">\n</div>\n";
    assert!(matches!(
        format(input, &Options::default()),
        Outcome::Unchanged
    ));
}

#[test]
fn parse_errors_are_skipped() {
    assert!(matches!(
        format("@if($a)\n", &Options::default()),
        Outcome::Skipped(_)
    ));
}

#[test]
fn wraps_long_tags() {
    let options = Options {
        line_width: 40,
        ..Options::default()
    };
    assert_eq!(
        fmt_with(
            "<div>\n<input type=\"text\" name=\"email\" class=\"form-control\">\n</div>\n",
            &options
        ),
        "<div>\n    <input\n        type=\"text\"\n        name=\"email\"\n        class=\"form-control\"\n    >\n</div>\n"
    );
    // Short tags and tags with Blade inside them aren't wrapped.
    assert_eq!(
        fmt_with("<a href=\"/\" class=\"x\">a</a>", &options),
        "<a href=\"/\" class=\"x\">a</a>"
    );
    let with_blade = "<input type=\"text\" @if ($a) name=\"email\" @endif class=\"form-control\">";
    assert_eq!(fmt_with(with_blade, &options), with_blade);
}

#[test]
fn attribute_continuation_lines() {
    assert_eq!(
        fmt("<div>\n<input\ntype=\"text\"\n  name=\"a\"\n/>\n</div>\n"),
        "<div>\n    <input\n        type=\"text\"\n        name=\"a\"\n    />\n</div>\n"
    );
}

#[test]
fn crlf_is_kept() {
    assert_eq!(
        fmt("<div>\r\n<p>x</p>  \r\n</div>\r\n"),
        "<div>\r\n    <p>x</p>\r\n</div>\r\n"
    );
}

// A component template used inline would gain a visible space.
#[test]
fn no_newline_is_added_at_the_end() {
    assert_eq!(fmt("<span>x</span>"), "<span>x</span>");
    assert_eq!(fmt("<span>x</span>\n\n\n"), "<span>x</span>\n");
}

#[test]
fn x_slot_closes_with_plain_end_tag() {
    assert_eq!(
        fmt("<x-card>\n<x-slot:title>\nHi\n</x-slot>\n</x-card>\n"),
        "<x-card>\n    <x-slot:title>\n        Hi\n    </x-slot>\n</x-card>\n"
    );
}

#[test]
fn optional_end_tags_and_void_elements() {
    assert_eq!(
        fmt("<ul>\n<li>a\n<li>b\n</ul>\n<div>\n<br>\n<img src=\"x\">\n</div>\n"),
        "<ul>\n    <li>a\n    <li>b\n</ul>\n<div>\n    <br>\n    <img src=\"x\">\n</div>\n"
    );
}

#[test]
fn tabs_option() {
    let options = Options {
        use_tabs: true,
        ..Options::default()
    };
    assert_eq!(
        fmt_with("<div>\n<p>x</p>\n</div>\n", &options),
        "<div>\n\t<p>x</p>\n</div>\n"
    );
}

#[test]
fn already_formatted_is_unchanged() {
    let input = "<div>\n    @if ($a)\n        {{ $a }}\n    @endif\n</div>\n";
    assert!(matches!(
        format(input, &Options::default()),
        Outcome::Unchanged
    ));
}

#[test]
fn guard_compares_what_renders() {
    assert!(equivalent("{{$x}}", "{{ $x }}"));
    assert!(equivalent("@if($a) x @endif", "@if ($a) x @endif"));
    assert!(equivalent("<p>a\n   b</p>", "<p>a\n b</p>"));
    assert!(!equivalent("<p>a b</p>", "<p>ab</p>"));
    assert!(!equivalent("<pre> a</pre>", "<pre>a</pre>"));
    assert!(!equivalent("@foo($a)", "@foo ($a)"));
    assert!(!equivalent("{{ 'a  b' }}", "{{ 'a b' }}"));
}
