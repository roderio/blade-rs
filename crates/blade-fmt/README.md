# blade-fmt

A formatter for [Laravel Blade](https://laravel.com/docs/blade) templates, built not to change what they render. It's the library behind `blade fmt` in [`blade-cli`](https://crates.io/crates/blade-cli).

```rust
use blade_fmt::{Options, Outcome, format};

let input = "<div>\n@if($user)\n<p>{{$user->name}}</p>\n@endif\n</div>\n";
if let Outcome::Formatted(output) = format(input, &Options::default()) {
    assert_eq!(output, "<div>\n    @if ($user)\n        <p>{{ $user->name }}</p>\n    @endif\n</div>\n");
}
```

It re-indents Blade blocks and HTML elements together, trims trailing whitespace, collapses blank-line runs, normalizes echo spacing (`{{$x}}` → `{{ $x }}`) and control-directive spacing (`@if($x)` → `@if ($x)`), and wraps long tags one attribute per line. Whitespace-sensitive content (`<pre>`, `<textarea>`, `<script>`, `<style>`, `whitespace-pre` elements, `@verbatim`, `@php`, comments) is left byte for byte, Markdown mail and plain-text templates keep their layout, and every result is checked by `equivalent` before it's returned. It assumes the template produces HTML and that no CSS it can't see changes whitespace handling.

How it works: [docs/how-it-works/06-formatter.md](https://github.com/roderio/blade-rs/blob/main/docs/how-it-works/06-formatter.md).

## License

MIT or Apache-2.0, at your option.
