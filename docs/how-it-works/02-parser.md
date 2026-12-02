# How it works: the `blade-syntax` parser (Step 2)

`blade_syntax::parse(text)` turns a Blade template into a syntax tree and a list of errors. Two guarantees matter most:

- **It's lossless.** `parse(t).syntax().to_string() == t` for *any* input, byte for byte: CRLF, a BOM, emoji, broken Blade, everything. The formatter will depend on this.
- **It never fails.** Problems become `ParseError`s with a message and a byte range. The tree is still built.

This step covers Blade's own constructs. HTML (tags, attributes, `<x-components>`, slots) is covered in [03-html-layer.md](03-html-layer.md).

## Two stages

```
text ──lexer.rs──▶ tokens ──parser.rs──▶ rowan tree + errors
                                ▲
                            blocks.rs (which directives pair up)
```

### 1. The lexer (`src/lexer.rs`)

The lexer walks the text once and cuts it into `(kind, &str)` tokens. Gluing the slices back together always gives the input. It follows Blade's real behaviour (Laravel's `BladeCompiler`), not a tidier version of it:

| Input | Tokens | Blade rule it copies |
|---|---|---|
| `{{ $x }}` | `ECHO_OPEN` `PHP` `ECHO_CLOSE` | Echo content ends at the **first** `}}`, even inside a PHP string |
| `{!! $x !!}` | `RAW_ECHO_OPEN` `PHP` `RAW_ECHO_CLOSE` | Same, with `!!}` |
| `{{-- ... --}}` | one `COMMENT` | Nothing inside is Blade. With no `--}}`, Blade falls back to echo matching, and so do we |
| `@{{ $x }}`, `@@if` | one `ESCAPED` | Printed literally |
| `@if ($a)` | `DIRECTIVE_NAME` `WHITESPACE` `DIRECTIVE_ARGS` | Args are balanced `(...)`, ignoring parens inside `'...'`/`"..."` strings |
| `support@laravel.com` | `TEXT` | `\B@`: an `@` right after a letter, digit or `_` is not a directive |
| `@verbatim ... @endverbatim` | name, raw `TEXT`, name | Body never lexed. Case-sensitive, like Blade's regex |
| `@php ... @endphp` | name, raw `PHP`, name | Same. `@php($x = 1)` (with parens) is the inline form |
| `<?php ... ?>` | `PHP_OPEN` `PHP` `PHP_CLOSE` | Blade never compiles inside PHP tags. `?>` may be missing at the end of a file |

**Why raw blocks are handled in the lexer:** their bodies must never be cut into Blade tokens (a `{{` inside `@verbatim` is just text). The lexer is the only place that can decide that before tokens exist.

**Unbalanced args** (`@if($a`) are left as `TEXT`. The parser notices a directive followed by text starting with `(` and reports `unclosed ( in directive arguments`.

**Known vs unknown names.** That error is only reported for directives Laravel or Livewire actually define (`is_known_directive` in `blocks.rs`). Blade leaves any other `@word` untouched and still compiles echoes after it, so `Follow @calebporzio (Livewire's creator)` is plain text, not a broken directive. For unknown names the lexer only attaches a `(...)` that closes on the same line with no `{{` inside, so it never swallows real Blade.

### 2. The parser (`src/parser.rs`)

The parser streams tokens into rowan's `GreenNodeBuilder`, the same tree library rust-analyzer uses. Tree shapes, shown with `blade_syntax::debug::sexp` (nodes in parentheses, tokens quoted):

```
{{ $x }}                    (ROOT (ECHO "{{" " $x " "}}"))
@include('nav')             (ROOT (DIRECTIVE "@include" "('nav')"))
@if($a) x @else y @endif    (ROOT (BLOCK (DIRECTIVE "@if" "($a)") (BODY " x ")
                                         (DIRECTIVE "@else") (BODY " y ")
                                         (DIRECTIVE "@endif")))
@verbatim {{ x }} @endverbatim
                            (ROOT (VERBATIM (DIRECTIVE "@verbatim") " {{ x }} " (DIRECTIVE "@endverbatim")))
```

A `BLOCK` is: opener, `BODY`, then for each middle (`@else`, `@elseif`, `@case`, `@empty`...) a directive and another `BODY`, then the closer.

## Pairing blocks (`src/blocks.rs`)

`BLOCKS` is a table of every block directive: its opener, middles, closers and an argument rule. Names are lowercase because PHP method names are case-insensitive, so `@endPushOnce` works.

Three argument rules exist because Blade itself behaves that way:

- `@empty($x)` opens a block, but a bare `@empty` is the middle of `@forelse` (**Required**).
- `@push('s')` opens a block, but `@push('s', 'content')` is inline. The same goes for `@prepend` (**ExactlyOne**).
- `@section('a')` and `@section('a', null)` open a block, but `@section('title', 'Home')` is inline (**Section**, from Laravel's `startSection`).
- `@slot('a')` and `@slot('a', null, [...])` open a block, but `@slot('a', null)` and `@slot('a', 'text')` are inline (**Slot**, from Laravel's `slot()`).
- `@lang` opens a block with no args or an array (`@lang(['n' => 1])`), but `@lang('key')` is inline (**NoneOrArray**).
- Everything else opens a block either way (**Any**).

For each directive the parser asks, in order:

1. **Does it open a block?** Start `BLOCK` and `BODY`, and push it on the stack.
2. **Is it a middle of the innermost open block?** End the `BODY`, add the directive, start a new `BODY`.
3. **Does it close any open block?** Close that block. Any blocks opened inside it are closed too and reported as `unclosed @if: expected @endif`.
4. **Otherwise it's a plain directive.** If it looks like a closer (`@endif` with no `@if`), report `@endif without a matching opener`. Unknown directives such as Alpine's `@click` are plain directives and never errors.

At the end of the file, still-open blocks get the "unclosed" error.

**Custom conditionals.** `Blade::if('disk', ...)` creates `@disk` / `@unlessdisk` / `@elsedisk` / `@enddisk`. We can't see that PHP, so the parser infers it. If a file uses `@endX` and also `@X` or `@unlessX`, and `X` isn't built in, `X` pairs as a conditional.

## Deliberate differences from Blade

- `@php(...)` is always inline. Blade's own regex would pair it with a later `@endphp`, which is a Blade quirk.
- `@verbatim`/`@php` use the same "not glued to a word" rule as other directives. Blade's raw-block regexes only check for a preceding `@`, so `x@verbatim` differs.
- An unclosed `{{` is reported as an error. Blade leaves it as text.
- Inside `@error`/`@session`, an `@else` is a plain directive rather than splitting the block.
- We report unclosed blocks. Blade would just produce PHP that fails at runtime.
- Projects can override built-in directives (laravel.io makes `@error` inline). We can't see that from the template, so it shows up as an error. A future `blade.toml` setting could declare such overrides.

## How it's tested

- **Unit tests** for every lexer rule (`src/lexer.rs`) and integration tests for tree shapes (`tests/parse.rs`, `tests/blocks.rs`).
- **Property tests** (`tests/props.rs`): thousands of random strings, both Blade-flavoured fragments and arbitrary Unicode, must round-trip without panicking.
- **Fuzzing** (`fuzz/`): `cargo +nightly fuzz run parse` runs the same check with libFuzzer. CI runs it nightly for 5 minutes.
- **The corpus gate** (`tests/corpus.rs`): all 879 real templates must round-trip and parse with no errors except those listed in `corpus/known-errors.txt`. Each entry there has a reason. The test also fails if a listed error disappears, so the list can't go stale. CI's `corpus` job fetches the corpus and runs it.

## Adding a block directive

1. Add a `block(...)` line to `BLOCKS` in `src/blocks.rs`.
2. Add a test in `tests/blocks.rs` showing the tree it produces.
3. Run `cargo test -p blade-syntax` and, with the corpus fetched, the corpus test.
