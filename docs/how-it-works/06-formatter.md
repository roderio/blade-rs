# How it works: the formatter (Step 6)

The user guide is [../formatter.md](../formatter.md). This note covers the design: why every change is safe, how the code is split, and how that safety is checked three different ways.

## The rule everything follows

The formatter only changes **how much** layout whitespace there is, never **whether** there is any. In HTML a run of whitespace renders as one space, so changing a run of 9 spaces and a newline into 4 spaces and a newline can't change a page. Adding whitespace where there was none (say, a final newline in a component used inline) could, so the formatter never does that.

One subtlety: "whether there's whitespace" has to be judged in the output. Directives and component tags compile to PHP ending in `?>`, and PHP drops the single newline right after `?>`. So in `<b>a</b>@if ($x)` + newline + `<b>b</b>` nothing renders between the two, and indenting the second line would add a space. `Structure::whitespace_depends_on_line` finds those line starts. Layout keeps their "no whitespace" or "some whitespace" as it was. `guard.rs` models the dropped newline, so it would catch a mistake there.

Whitespace is "settled" (its amount can't matter) in two cases:

- **After a control directive** whose output position is preceded by rendered whitespace whichever branch runs (`Structure::presence_after`):
  - an opener: whitespace before it;
  - a loop opener: also before the end of the body, because iterations follow each other;
  - a middle such as `@else`: before the block's opener;
  - a closer: before every branch end.
- **At the start of a component slot.** Laravel's `ManagesComponents` trims slot content.

Anything else ending in `?>` (`@include`, `@csrf`, closing or self-closing component tags, `<?php ?>`) prints something unknown, so the strict rule applies.

Its only non-whitespace changes are two that Blade's compiler throws away (checked against Laravel's source at the pinned commit):

- echo contents are trimmed (`compileRegularEchos` matches `\s*(.+?)\s*`), so `{{$x}}` → `{{ $x }}` is free;
- `compileStatement` drops the whitespace between a directive it handles and its arguments, so `@if($x)` → `@if ($x)` is free. Unknown directives are left as written by Blade, so the formatter leaves them too.

## The pipeline (`crates/blade-fmt/src/`)

```
text ─▶ Structure ─▶ edits ─▶ layout ─▶ wrap ─▶ guard ─▶ Formatted / Unchanged / Skipped
```

- **`structure.rs`** parses once and works out:
  - **pairs**: which start and end tags belong together, per Blade body, so indentation follows real nesting. Void elements and elements with optional end tags (`<li>`, `<p>`, ...) never add depth when unpaired. `</x-slot>` closes `<x-slot:name>`, as Laravel allows. If anything can't be paired (a tag split across `@if` branches, a stray end tag), `pairable` is false and indentation is left alone for the whole file.
  - **protected ranges**:
    - `<pre>`, `<textarea>`, `<script>`, `<style>` and `<title>`;
    - elements whose tag mentions `whitespace-pre`, `whitespace-break-spaces` or `white-space` (including `@class` and `:class`);
    - HTML comments;
    - tags whose name comes from Blade (`<{{ $tag }} ...>`), from `<` to the first `>` outside quotes.
  - **depth**: Blade `BODY` ancestors plus paired elements around a position.
  - **free whitespace**: text directly in the root or a block body, or the whitespace between attributes in a tag. Only this kind is ever changed.

  It also indexes every token, so "which token is at this offset" is a binary search. rowan's own lookup scans children one by one, which made the first version 3.5× slower.
- **`edits.rs`** applies the echo and directive spacing, skipping protected content (Blade inside a `<textarea>` stays as written).
- **`layout.rs`** goes line by line. A line is re-indented only if the line break before it and its leading whitespace are both free. Lines that continue a tag's attributes go one level in from the tag, and its closing `>` goes level with it. Trailing whitespace is trimmed if it's free, runs of blank lines become one, and blank lines at the end of the file become the single line break they follow.
- **`wrap.rs`** splits a start tag onto several lines when its line is too long and the tag holds nothing but attributes (no Blade inside it). It skips the whole pass when no line is too long.
- **`guard.rs`**, `equivalent(a, b)`, compares both texts as token lists: free whitespace collapsed to one space, echo contents trimmed, the space after a control directive dropped, whitespace before a tag's `>` ignored, and everything else (including protected content) compared exactly. If the formatted text isn't equivalent to the input, `format` returns `Skipped` and the file isn't touched.

## Three independent checks

1. **The guard** runs on every file, every time. Its limit: it shares the formatter's model of what's protected and where whitespace is settled, so a mistake in that model would fool both.
2. **The render check** (`tests/render/`, CI job `render`) renders hand-written fixtures with Laravel's real Blade engine (`illuminate/view`) before and after formatting and compares the HTML.
   - **Exact:** attribute values, and pre-like or `whitespace-*` elements.
   - **Collapsed:** elsewhere, whitespace runs collapse to one space, and whitespace before a tag's `>` is ignored.
   - **Covered:** layouts and includes, every control directive, components, the swallowed-newline cases, dynamic tags, protected content and CRLF.
   - **Independent:** it doesn't depend on the formatter's own rules. Removing `pre` from the protected list, or ignoring the swallowed newline, makes it fail; the guard alone wouldn't catch either.
3. **The corpus gate** (`crates/blade-fmt/tests/corpus.rs`) formats all 879 real templates. It fails on a panic, on any file the guard had to skip (other than for syntax errors), and on any result that changes when formatted again.

   Current results:
   - 473 formatted, 403 already formatted, 3 skipped for syntax errors;
   - 871 of the 876 parseable files fully re-indented.

   The first run found one real bug: Blade inside a `<textarea>` in BookStack was being re-spaced. The guard caught it, and the fix was to skip protected content in `edits.rs`.

## Performance

All 879 templates take about 0.8 s for `blade fmt --check` and 1.9 s to format and write (each file is written to a temporary file and renamed, so an interrupted run can't leave half a template). Each file is parsed about three times: the original, the edited text when edits changed something, and the result for the guard. Parsing itself is about 50 ms for the whole corpus, so the rest is the layout and guard passes. blade-formatter (Node) takes 24 to 26 s on the same files.

## Non-HTML templates

Markdown mail (`<x-mail::`, `@component('mail::`, `@markdown`) and templates without any HTML tags get only the two token edits. Indentation there is content.

## What the final review found

A fresh review of v0.2 before release found two ways the first version could change output:

- **The swallowed newline after `?>`:** indenting the line after `<span>a</span>@if (...)` added a space.
- **Markdown mail:** Laravel's own notification email would have gained code blocks.

It also found:
- attribute values inside `<{{ $tag }}>` tags being re-indented;
- missed `whitespace-break-spaces` and `@class` styles;
- a render check too lenient to notice any of it.

All are fixed with tests. The render check now compares attribute values and `whitespace-*` elements exactly, renders components, and has fixtures for each case. Re-introducing the swallowed-newline bug makes it fail.

## The CLI and the playground

- `blade fmt` writes files, `--check` only lists them and exits 1 if any would change, and `--stdin` prints the result for editors. Skipped files are reported on stderr and keep their contents.
- `[fmt]` in `blade.toml` sets `indent-width`, `use-tabs`, `line-width` and `wrap-attributes`.
- The playground's Formatted tab calls `blade_wasm::format`, which returns the outcome as JSON.
