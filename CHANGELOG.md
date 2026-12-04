# Changelog

All notable changes to this project are listed here. Versions follow [Semantic Versioning](https://semver.org/); until 1.0, a minor version bump may break the API.

## Unreleased

### Added

- `blade fmt`: a formatter that doesn't change what a template renders. It indents Blade blocks and HTML elements together, trims trailing whitespace and blank-line runs, normalizes echo and control-directive spacing, and wraps long tags one attribute per line. Whitespace-sensitive content is left byte for byte, and every result is checked against the original before it's written. `--check` for CI, `--stdin` for editors, `[fmt]` in `blade.toml`.
- The `blade-fmt` crate.
- The playground's Formatted tab.
- `blade fmt` leaves the layout of Markdown mail and templates without HTML tags alone, respects the newline PHP drops after a directive or component tag, and counts skipped files in its summary.

### Fixed

- Parser: templates nested thousands of blocks deep no longer crash; past 256 levels, deeper openers aren't paired and one error says so.
- Parser: `<?php ?>` and escaped echoes (`@{{ }}`) inside unquoted attribute values and names are recognised; `<!-->` is an empty HTML comment; an unquoted value like `href=/x/` keeps its slash.
- Parser: a block cut off by a tag's `>` is reported once, not again at its closer.
- `blade lint`: a file named both directly and through `.` is linted once; carets line up under CJK text and emoji; a byte-order mark doesn't shift columns or count as content; `blade lint | head` no longer exits with 2.
- `form-csrf` skips forms that post to an absolute URL (another site).
- New rule `invalid-suppression` (warning): a `blade-lint-ignore-next-line` comment naming a rule that doesn't exist.

## 0.1.1

Bug fixes for the Composer launcher, the playground and the docs. The parser and lint rules are unchanged from 0.1.0.

### Fixed

- Composer launcher: warnings no longer leak into the output (which broke `--format json` on PHP installs with `display_errors` on), a failed disk write is no longer reported as a checksum mismatch, a read-only `vendor/` now suggests `BLADE_BINARY`, and pre-release tags like `v0.2.0-rc.1` are treated as releases.
- Playground: input nested too deeply to lint now shows a message instead of silently keeping the previous results.
- README: use `npx blade-rs`, which works whether or not the package is installed. The GitHub Action docs explain that `version` (not the action tag) pins the linter, and that `args` are split on spaces.

## 0.1.0

The first release: a parser and a linter.

### `blade-syntax`

- A lossless parser for Blade: echoes (`{{ }}`, `{!! !!}`, `{{{ }}}`), comments, escapes, directives with balanced arguments, `@verbatim` and `@php` raw blocks, and `<?php ?>` tags.
- Block pairing for every built-in block directive in Laravel 12 and Livewire, including `@forelse`/`@empty`, `@switch`/`@case`, `@section`/`@show`, the argument-dependent forms of `@push`, `@section`, `@slot` and `@lang`, and custom `Blade::if` conditionals.
- An HTML tag layer: tags, attributes, quoted and unquoted values, components (`<x-alert>`, `<x-slot:title>`, `<livewire:counter>`), Alpine attributes (`@click.outside`), HTML comments, doctypes, and raw-text elements (`<script>`, `<style>`, `<textarea>`, `<title>`). Tags split across `@if` branches parse without errors.
- Parse errors for unclosed blocks, echoes, arguments, tags and attribute values, and for stray closers.

### `blade-lint` and `blade lint`

- 8 rules: `syntax`, `empty-echo`, `form-method`, `raw-echo`, `form-csrf`, `forelse`, `content-outside-section`, `duplicate-props`.
- Output as text with source snippets, JSON, or GitHub Actions annotations.
- `blade.toml` to change rule levels, and `{{-- blade-lint-ignore-next-line --}}` comments.
- Walks directories for `*.blade.php`, respecting `.gitignore`.
