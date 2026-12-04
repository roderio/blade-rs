# How it works: the formatter (Step 6)

The user guide is [../formatter.md](../formatter.md). This note covers the design: why every change is safe, how the code is split, and how that safety is checked three different ways.

## The rule everything follows

The formatter only changes **how much** layout whitespace there is, never **whether** there is any. In HTML a run of whitespace renders as one space, so changing a run of 9 spaces and a newline into 4 spaces and a newline can't change a page. Adding whitespace where there was none (say, a final newline in a component used inline) could, so the formatter never does that.

Its only non-whitespace changes are two that Blade's compiler throws away (checked against Laravel's source at the pinned commit):

- echo contents are trimmed (`compileRegularEchos` matches `\s*(.+?)\s*`), so `{{$x}}` → `{{ $x }}` is free;
- `compileStatement` drops the whitespace between a directive it handles and its arguments, so `@if($x)` → `@if ($x)` is free. Unknown directives are left as written by Blade, so the formatter leaves them too.

## The pipeline (`crates/blade-fmt/src/`)

```
text ─▶ Structure ─▶ edits ─▶ layout ─▶ wrap ─▶ guard ─▶ Formatted / Unchanged / Skipped
```

- **`structure.rs`** parses once and works out:
  - **pairs**: which start and end tags belong together, per Blade body, so indentation follows real nesting. Void elements and elements with optional end tags (`<li>`, `<p>`, ...) never add depth when unpaired. `</x-slot>` closes `<x-slot:name>`, as Laravel allows. If anything can't be paired (a tag split across `@if` branches, a stray end tag), `pairable` is false and indentation is left alone for the whole file.
  - **protected ranges**: `<pre>`, `<textarea>`, `<script>`, `<style>`, `<title>`, `whitespace-pre` elements and HTML comments.
  - **depth**: Blade `BODY` ancestors plus paired elements around a position.
  - **free whitespace**: text directly in the root or a block body, or the whitespace between attributes in a tag. Only this kind is ever changed.

  It also indexes every token, so "which token is at this offset" is a binary search. rowan's own lookup scans children one by one, which made the first version 3.5× slower.
- **`edits.rs`** applies the echo and directive spacing, skipping protected content (Blade inside a `<textarea>` stays as written).
- **`layout.rs`** goes line by line. A line is re-indented only if the line break before it and its leading whitespace are both free. Lines that continue a tag's attributes go one level in from the tag, and its closing `>` goes level with it. Trailing whitespace is trimmed if it's free, runs of blank lines become one, and blank lines at the end of the file become the single line break they follow.
- **`wrap.rs`** splits a start tag onto several lines when its line is too long and the tag holds nothing but attributes (no Blade inside it). It skips the whole pass when no line is too long.
- **`guard.rs`**, `equivalent(a, b)`, compares both texts as token lists: free whitespace collapsed to one space, echo contents trimmed, the space after a control directive dropped, whitespace before a tag's `>` ignored, and everything else (including protected content) compared exactly. If the formatted text isn't equivalent to the input, `format` returns `Skipped` and the file isn't touched.

## Three independent checks

1. **The guard** runs on every file, every time. Its limit: it shares the formatter's idea of what's protected, so a mistake in that list would fool both.
2. **The render check** (`tests/render/`, CI job `render`) renders hand-written fixtures with Laravel's real Blade engine (`illuminate/view`) before and after formatting and compares the HTML. Whitespace runs are collapsed except inside pre-like elements, which must match exactly. It covers layouts and includes, every control directive, protected content and CRLF. It doesn't depend on the formatter's own rules. Removing `pre` from the protected list makes it fail, which the guard alone wouldn't catch. Components (`<x-...>`) aren't in the fixtures, because rendering them needs a full application container.
3. **The corpus gate** (`crates/blade-fmt/tests/corpus.rs`) formats all 879 real templates. It fails on a panic, on any file the guard had to skip (other than for syntax errors), and on any result that changes when formatted again.

   Current results:
   - 483 formatted, 393 already formatted, 3 skipped for syntax errors;
   - 871 of the 876 parseable files fully re-indented.

   The first run found one real bug: Blade inside a `<textarea>` in BookStack was being re-spaced. The guard caught it, and the fix was to skip protected content in `edits.rs`.

## Performance

All 879 templates take about 0.5 s in the library and 0.7 s for `blade fmt --check`. Each file is parsed about three times: the original, the edited text when edits changed something, and the result for the guard. Parsing itself is about 50 ms for the whole corpus, so the rest is the layout and guard passes. blade-formatter (Node) takes 24 to 26 s on the same files.

## The CLI and the playground

- `blade fmt` writes files, `--check` only lists them and exits 1 if any would change, and `--stdin` prints the result for editors. Skipped files are reported on stderr and keep their contents.
- `[fmt]` in `blade.toml` sets `indent-width`, `use-tabs`, `line-width` and `wrap-attributes`.
- The playground's Formatted tab calls `blade_wasm::format`, which returns the outcome as JSON.
