# How it works: the HTML layer (Step 3)

Step 2 parsed Blade's own syntax and left all HTML as plain `TEXT`. Step 3 adds HTML structure: tags, attributes, attribute values, components (`<x-alert>`, `<x-slot:title>`, `<livewire:counter>`), HTML comments and doctypes. The two guarantees from Step 2 still hold: the tree reproduces the input byte for byte, and parsing never fails.

## Tags, not elements

The parser builds a node per **tag** (`<div class="a">`, `</div>`), not per **element** (a `<div>` with its children and its `</div>`). Blade templates open and close elements in different branches all the time:

```blade
@if ($link)
    <a href="{{ $link }}">
@else
    <span>
@endif
    {{ $label }}
@if ($link) </a> @else </span> @endif
```

There's no element tree for this file. Which `<a>` or `<span>` is open depends on data. A tree of elements would have to pick one branch or report an error on valid Blade. A tree of tags just records what's written, and the linter or formatter can reason about pairing later where it's safe.

## The lexer modes (`src/lexer.rs`)

The lexer now remembers where it is in the HTML. Blade constructs (`{{ }}`, `{!! !!}`, `{{-- --}}`, `@directives`, `<?php ?>`) are checked first in **every** mode, because Blade compiles them wherever they appear, even inside attribute values and `<script>`.

| Mode | Starts at | What it produces | Ends at |
|---|---|---|---|
| Text | | `TEXT`, plus the openers below | |
| Tag | `<` or `</` followed by a letter | `TAG_NAME`, `WHITESPACE`, `ATTR_NAME`, `EQ`, `QUOTE`, unquoted values as `TEXT` | `>` (`TAG_CLOSE`) or `/>` (`TAG_SELF_CLOSE`) |
| Quoted | a `"` or `'` right after `=` | `TEXT` | the same quote |
| RawText | the `>` of `<script>`, `<style>`, `<textarea>`, `<title>` | `TEXT` | `</script` (or the same name, any case) |
| HtmlComment | `<!--` | `TEXT` | `-->` |

A few details that matter on real templates:

- `<` only starts a tag before an ASCII letter (or `/` + letter). `a < b`, `<3` and `<{{ $tag }}>` stay text.
- Tag names are `[A-Za-z][A-Za-z0-9_:.-]*`, which covers `x-slot:title`, `livewire:counter` and `x-dynamic-component`.
- A quote only opens a value right after `=`. Elsewhere it's part of an attribute name, as browsers treat it.
- `<!DOCTYPE html>` is one `DOCTYPE` token.

### `@click` versus `@checked`

Inside a tag, an `@` can be Alpine or Blade:

```blade
<button @click="open = !open" @disabled($busy)>
```

The lexer uses the same known-directive list as Step 2 (`is_known_directive` in `blocks.rs`). A name Laravel or Livewire defines (`@disabled`, `@class`, `@if`) is a directive. Anything else (`@click`, `@keyup.enter`, `@submit.prevent`) is the start of an `ATTR_NAME`. Outside tags nothing changes: an unknown `@word` is still a plain directive token, as in Step 2.

Attribute names and unquoted values also stop where Blade would start something: at `{{`, `{!!`, and at an `@` that isn't glued to a word character. So `<div x-{{ $a }}>` still contains a real echo.

### Raw-text elements

Inside `<script>`, `<style>`, `<textarea>` and `<title>`, a `<` never starts a tag. Without this, `if (a<b && c>d)` in a script would be read as a tag. Blade is still live there, so `{{ $config }}` inside `<script>` is an echo.

### HTML comments are live Blade

Blade doesn't know about `<!-- -->`. It compiles everything inside, so this is a real `@if` that renders conditionally:

```blade
<!-- @if ($debug) --> debug build <!-- @endif -->
```

That's why `HTML_COMMENT_OPEN` and `HTML_COMMENT_CLOSE` are loose tokens rather than a node: a node would have to contain the `@if` and end before its `@endif`. Directives inside comments pair with directives outside them, exactly as Blade does.

## The parser (`src/parser.rs`)

### Tree shapes

```
<a href="x">hi</a>     (ROOT (TAG "<" "a" " " (ATTRIBUTE "href" "=" (ATTR_VALUE "\"" "x" "\"")) ">")
                             "hi"
                             (END_TAG "</" "a" ">"))
<input n=7 disabled/>  (ROOT (TAG "<" "input" " " (ATTRIBUTE "n" "=" "7") " " (ATTRIBUTE "disabled") "/>"))
<input value={{ $v }}> (ROOT (TAG "<" "input" " " (ATTRIBUTE "value" "=" (ECHO "{{" " $v " "}}")) ">"))
```

- Blade inside a tag (`{{ $attributes }}`, `@if(...) selected @endif`, `{{-- note --}}`) sits directly in the `TAG` node, between the attributes.
- Blade inside a quoted value sits inside the `ATTR_VALUE`.
- Whitespace around `=` belongs to the `ATTRIBUTE`.
- HTML comment tokens and `DOCTYPE` are loose tokens.

### One stack for blocks, tags and values

Step 2 kept a stack of open blocks. That stack now holds three kinds of frame:

- **Block**: an open `@if`, `@foreach`, ..., as before.
- **Tag**: from `<` or `</` until `>` or `/>`.
- **Value**: a quoted attribute value, until its closing quote.

Blade can split a tag across branches. Each branch writes a different start, and the shared rest comes after `@endif`:

```blade
@if ($url)
    <a href="{{ $url }}"
@else
    <div
@endif
    class="card">
```

So a block may be continued or closed from inside a tag it opened. The tag ends there as a partial `TAG` node, and the rest (` class="card">`) is left as loose attribute tokens after the block. The other direction doesn't work: a block opened inside a tag must close inside it, because the tag's node can't end in the middle of the block.

```blade
<div @if ($a) class="x" @endif>               fine: the block is inside the tag
@if ($a) <a href="x"> @else <span> @endif     fine: each tag opens and closes inside a branch
@if ($a) <div @endif>                         fine: the tag is split across the block
<div @if ($a) class="x">                      error: unclosed @if: expected @endif
```

The rules:

1. `>` or `/>` closes the innermost tag. Blocks still open inside it are reported as unclosed.
2. A closing quote closes the innermost value, the same way.
3. `@else`, `@elseif` and other middles apply to the innermost block, even past tags opened inside it. Those tags end as partial nodes, with no error.
4. A closer like `@endif` looks for its block back to the innermost quoted value, past any tags. Tags in between end as partial nodes. Blocks in between are reported as unclosed. If no block is found, it's reported as `@endif without a matching opener`.
5. A `<` followed by a letter inside an unfinished tag starts a new tag. If the old tag wasn't ended by a block, it's reported as unclosed.

At the end of the file every frame still open is reported:

| Frame | Message |
|---|---|
| Block | `unclosed @if: expected @endif` |
| Tag | `unclosed tag <div>: expected >` (or `</div>` for an end tag) |
| Value | `unclosed attribute value: expected "` (with the quote actually used) |

## How it's tested

- **Lexer unit tests** for every mode, Alpine and Livewire attributes, and Blade inside tags (`src/lexer.rs`).
- **Tree tests** in `tests/html.rs`: tag shapes, components, Blade inside tags, blocks and tags interleaving, comments pairing directives, and unclosed tags and values.
- **Property tests** (`tests/props.rs`) now mix HTML fragments (`<div`, `</`, `class="`, `<!--`, `@click`, ...) with the Blade ones.
- **The corpus gate**: all 879 templates still round-trip and parse with no new errors. They now contain about 9,400 start tags and 13,000 attributes.

## Not covered yet

- Pairing start and end tags (`<div>` with `</div>`) isn't checked. That belongs to the linter, which can look at both sides of each `@if` branch.
- The contents of `<script>` and `<style>` aren't parsed. The formatter will leave them as written.
- `x-data="{ ... }"` and other Alpine expressions are opaque text in an `ATTR_VALUE`.
- A block opened inside a tag or quoted value and closed after it is reported, even though Blade accepts it. Examples: `<div @if($a) class="x">...</div> @endif`, and `class="@if($a) x" data-y="y @endif"`, which spans two values. Representing these would need the tag's node to end in the middle of the block.
- A raw-text start tag repeated in sibling branches (`@if($a) <script src="a"> @else <script src="b"> @endif`) makes the second one script text inside the first.
