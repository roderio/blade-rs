# `blade lint` rules

| Rule | Default | Finds |
|---|---|---|
| [`syntax`](#syntax) | error | Unclosed or stray directives, echoes, tags and attribute values |
| [`empty-echo`](#empty-echo) | error | `{{ }}` with nothing inside |
| [`form-method`](#form-method) | error | `<form method="PUT">`, which browsers send as GET |
| [`raw-echo`](#raw-echo) | warning | `{!! !!}` output, which isn't escaped |
| [`form-csrf`](#form-csrf) | warning | A POST form with no CSRF token |
| [`forelse`](#forelse) | warning | `@if` + `@foreach` + `@else` that `@forelse` does in one block |
| [`content-outside-section`](#content-outside-section) | warning | Output outside `@section` in a view that `@extends` a layout |
| [`duplicate-props`](#duplicate-props) | warning | More than one `@props` in a component |
| [`invalid-suppression`](#invalid-suppression) | warning | A `blade-lint-ignore-next-line` comment naming a rule that doesn't exist |

Errors make `blade lint` exit with status 1. Warnings are printed but don't fail the run.

## Configuring rules

Put a `blade.toml` next to where you run `blade lint` (or pass `--config path/to/blade.toml`):

```toml
[lint.rules]
raw-echo = "off"          # "error", "warning" or "off"
form-csrf = "error"
```

Unknown rule names and unknown keys are reported, so a typo doesn't silently do nothing.

To silence one line, put a Blade comment on the line above it:

```blade
{{-- blade-lint-ignore-next-line raw-echo --}}
{!! $trustedHtml !!}
```

List several rules with commas. With no rules listed, every rule is silenced for that line.

---

## `syntax`

**Error.** Anything the parser can't match up:

- `@if` without `@endif`, `@endsection` without `@section`, `@endforeach` closing an `@if`
- `{{` without `}}`, `@include('a'` without `)`
- a tag without `>`, an attribute value without its closing quote

Blade itself doesn't check most of these. It compiles them into PHP that fails at runtime, or prints the raw template text.

```blade
{{-- bad --}}
@if ($user)
    Hi {{ $user->name }}

{{-- good --}}
@if ($user)
    Hi {{ $user->name }}
@endif
```

Turning this rule off is possible but rarely what you want. If your project redefines a built-in directive (say, `Blade::directive('error', ...)` to make `@error` inline), silence the affected lines instead.

## `empty-echo`

**Error.** An echo with nothing in it. Blade compiles `{{ }}` to `e()`, which throws at runtime, and prints `{{}}` as literal text.

```blade
{{-- bad --}}
<p>{{ }}</p>

{{-- good --}}
<p>{{ $message }}</p>
```

## `form-method`

**Error.** HTML forms can only send GET and POST. A browser sends `method="PUT"`, `"PATCH"` or `"DELETE"` as GET, so the request goes to the wrong route. Laravel's fix is a POST form with a spoofed method:

```blade
{{-- bad --}}
<form method="PUT" action="/posts/1">

{{-- good --}}
<form method="POST" action="/posts/1">
    @method('PUT')
```

Only static values are checked. `method="{{ $method }}"` is left alone, and so are forms submitted by JavaScript (`wire:submit`, `x-on:submit`, `@submit`), since the browser never sends them.

## `raw-echo`

**Warning.** `{!! !!}` prints its value without escaping. If any part of it comes from a user, that's a cross-site scripting hole.

```blade
{{-- bad: $comment->body is user input --}}
{!! $comment->body !!}

{{-- good --}}
{{ $comment->body }}
```

Values that can't carry user input, or that `{{ }}` wouldn't escape anyway, are skipped: `csrf_field()`, `method_field(...)`, `$slot`, `$attributes` (and `$attributes->merge(...)` etc.), and plain string literals like `{!! '<div x-data>' !!}`. Translations (`{!! __('...') !!}`) are still reported, since their replacements can carry input.

If you've checked a value is safe, silence the line with `{{-- blade-lint-ignore-next-line raw-echo --}}`.

## `form-csrf`

**Warning.** Laravel rejects a POST without a CSRF token with a "419 Page Expired" error.

```blade
{{-- bad --}}
<form method="POST" action="/login">
    <input name="email">
</form>

{{-- good --}}
<form method="POST" action="/login">
    @csrf
    <input name="email">
</form>
```

Forms submitted by JavaScript (`wire:submit`, `x-on:submit`, `@submit`) are skipped. Otherwise the check is per file. Any `@csrf`, `csrf_field`, `csrf_token` or `_token` in the file counts. Files that pull in other markup (`@include`, `@each`, `@component`, `@livewire`, a component tag like `<x-fields>`, or `$slot`) are skipped, since the token may be in there.

## `forelse`

**Warning.** `@forelse` exists for exactly this pattern:

```blade
{{-- bad --}}
@if (count($users))
    @foreach ($users as $user)
        <li>{{ $user->name }}</li>
    @endforeach
@else
    <p>No users.</p>
@endif

{{-- good --}}
@forelse ($users as $user)
    <li>{{ $user->name }}</li>
@empty
    <p>No users.</p>
@endforelse
```

It only fires when the `@if` checks that the same collection isn't empty in a way that already fails on `null` (`count($users)`, `count($users) > 0`, `$users->count()`, `$users->isNotEmpty()`, `! $users->isEmpty()`, ...), the first branch holds nothing but the `@foreach`, and there's one `@else`. Null-safe checks like `@if ($users)`, `! empty($users)` or `filled($users)` aren't reported: `@forelse` runs `foreach` on the value, which throws on `null`, so the rewrite would add a crash.

## `content-outside-section`

**Warning.** In a view that `@extends` a layout, Blade renders the layout *after* everything else in the file. So anything printed outside `@section` blocks ends up before the layout's `<html>`.

```blade
{{-- bad --}}
@extends('layouts.app')

<h1>Dashboard</h1>

@section('content')
    ...
@endsection

{{-- good --}}
@extends('layouts.app')

@section('content')
    <h1>Dashboard</h1>
    ...
@endsection
```

Only output at the top level of the file is checked: text, echoes, tags and HTML comments. Whitespace, Blade comments, `@push` and `@php` blocks are fine there. Directives such as a top-level `@include`, or output inside a top-level `@if`, also end up before the layout but aren't checked. Only the first stray output in each file is reported.

## `duplicate-props`

**Warning.** Two `@props` both work: each one takes its own names out of `$attributes`. But the component's interface is then split across places, and a prop listed in both only gets its value from the first, since the first already removed it from `$attributes`. Declare them all in one place.

```blade
{{-- bad --}}
@props(['type' => 'info'])
@props(['dismissible' => false])

{{-- good --}}
@props(['type' => 'info', 'dismissible' => false])
```

## `invalid-suppression`

**Warning.** A suppression comment that names a rule that doesn't exist, usually a typo. Without this, the comment would silently suppress nothing.

```blade
{{-- bad: "raw-ech" isn't a rule, so the warning below still shows --}}
{{-- blade-lint-ignore-next-line raw-ech --}}
{!! $trustedHtml !!}

{{-- good --}}
{{-- blade-lint-ignore-next-line raw-echo --}}
{!! $trustedHtml !!}
```

## Output formats

`--format human` (the default) prints each problem with the source line and carets, then a summary. `--format github` prints [workflow commands](https://docs.github.com/actions/reference/workflow-commands-for-github-actions) that show as annotations on a pull request.

`--format json` prints one object:

```json
{
  "diagnostics": [
    {
      "path": "resources/views/a.blade.php",
      "rule": "syntax",
      "severity": "error",
      "message": "unclosed @if: expected @endif",
      "line": 1,
      "column": 1,
      "end_line": 1,
      "end_column": 4
    }
  ],
  "summary": { "files": 1, "errors": 1, "warnings": 0 }
}
```

Lines and columns start at 1 and count characters. `end_column` is exclusive: the problem covers columns 1 to 3 above.
