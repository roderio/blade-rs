# `blade fmt`

`blade fmt` formats Blade templates without changing what they render.

```console
blade fmt resources/views          # format in place
blade fmt --check resources/views  # list files that would change; exit 1 if any
blade fmt --stdin < view.blade.php # print the formatted template (for editors)
```

With no path it formats every `*.blade.php` under the current directory, skipping `.gitignore`d and hidden folders.

## What it changes

- **Indentation.** Blade blocks (`@if`, `@foreach`, `@section`, `@push`, ...) and HTML elements are indented together, one level per block body or element.
- **Blank lines and trailing whitespace.** At most one blank line in a row; no spaces at the end of lines. A final line break is kept, never added.
- **Echo spacing.** `{{$x}}` becomes `{{ $x }}` (also `{!! !!}` and `{{{ }}}`).
- **Control directives.** `@if($x)` becomes `@if ($x)`, for `@if`, `@elseif`, `@unless`, `@foreach`, `@forelse`, `@for`, `@while`, `@switch` and `@isset`. Other directives, such as `@include('nav')`, keep their spelling.
- **Long tags.** A start tag longer than the line width that holds only attributes gets one attribute per line:

  ```blade
  <input
      type="email"
      name="email"
      class="mt-1 block w-full rounded-md border-gray-300 shadow-sm focus:border-indigo-500"
      required
  >
  ```

## What it never touches

These keep every byte, including their indentation:

- the content of `<pre>`, `<textarea>`, `<script>`, `<style>` and `<title>`;
- elements whose `class` contains `whitespace-pre` (`whitespace-pre-line`, `whitespace-pre-wrap`) or whose `style` sets `white-space`;
- `@verbatim`, `@php` blocks, `<?php ?>`, Blade comments and HTML comments;
- echoes and directive arguments that span several lines (they're PHP);
- quoted attribute values.

It also leaves two kinds of file alone:

- **Files with syntax errors** (`blade lint` shows them) aren't formatted at all.
- **Tags split across `@if` branches**, as in `@if ($a) <a href="x" @else <span @endif class="c">`, can't be indented reliably. The file keeps its indentation; the other normalizations still apply.

## Why it can't break a page

In HTML, any run of whitespace renders as a single space, outside elements like `<pre>`. The formatter only changes how much whitespace there is where whitespace already exists, never whether it exists. Its two token edits are ones Blade's compiler ignores: echo contents are trimmed, and the space between a built-in directive and its arguments is dropped.

Before writing a file, `blade fmt` checks the result: it compares both versions token by token, with whitespace collapsed, and the protected content byte for byte. If they differ, the file is left as it was and reported as skipped.

On top of that, the project's CI renders a set of fixtures with Laravel's own Blade engine before and after formatting and compares the HTML. It also formats 879 real templates from Laravel, Breeze, Jetstream, Filament, Livewire, Pulse, BookStack and laravel.io, and fails if any result isn't stable (formatting twice must change nothing).

## Configuration

In `blade.toml`:

```toml
[fmt]
indent-width = 4        # spaces per level (1 to 16)
use-tabs = false
line-width = 120        # tags longer than this are wrapped (at least 40)
wrap-attributes = true
```

Unknown keys are reported, so a typo doesn't silently do nothing.

## In CI

```yaml
- uses: roderio/blade-rs@v0.2.0
  with:
    version: 0.2.0
    args: fmt --check resources/views
```

Or with Composer: `vendor/bin/blade fmt --check resources/views`.

## Editors

Each of these runs `blade fmt --stdin`, which reads the template from standard input and prints the formatted text (or the original, if it can't be formatted safely). It reads `blade.toml` from the directory the editor runs it in, usually the project root. Use `vendor/bin/blade` instead of `blade` if you installed it with Composer.

**VS Code.** Install the [Custom Local Formatters](https://marketplace.visualstudio.com/items?itemName=jkillian.custom-local-formatters) extension, then add to `settings.json`:

```json
"customLocalFormatters.formatters": [
    { "command": "blade fmt --stdin", "languages": ["blade"] }
],
"[blade]": { "editor.defaultFormatter": "jkillian.custom-local-formatters" }
```

**Neovim** with [conform.nvim](https://github.com/stevearc/conform.nvim):

```lua
require("conform").setup({
    formatters = {
        blade_rs = { command = "blade", args = { "fmt", "--stdin" }, stdin = true },
    },
    formatters_by_ft = { blade = { "blade_rs" } },
})
```

**Zed**, if your setup has a Blade language (from the PHP extension), in `settings.json`:

```json
"languages": {
    "Blade": {
        "formatter": { "external": { "command": "blade", "arguments": ["fmt", "--stdin"] } }
    }
}
```

**PhpStorm.** Add a File Watcher (Settings, Tools, File Watchers) for Blade files that runs `blade` with the arguments `fmt $FilePath$`.

## Speed

On the 879-template corpus (about 35,000 lines, Windows desktop, release build):

| | Time |
|---|---|
| `blade fmt --check` | 0.7 s |
| `blade fmt` (writing 483 files) | 1.3 s |
| blade-formatter 1.44.6 (Node), writing | 24 to 26 s |

The two don't make the same changes. blade-formatter also reflows inline content and changed 711 files, with errors on 4. `blade fmt` only changes the layout described above.
