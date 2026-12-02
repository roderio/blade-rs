# Step 2: `blade-syntax` Blade layer Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** A lossless parser that turns any `.blade.php` text into a rowan syntax tree of Blade constructs (echoes, comments, directives, directive blocks, raw blocks), with parse errors, so that `parse(text).syntax().to_string() == text` for every input.

**Architecture:** Two stages. `lexer.rs` turns text into `(SyntaxKind, &str)` tokens, handling raw regions (`@verbatim`, `@php` blocks, `<?php ?>`) itself so their contents are never lexed. `parser.rs` streams those tokens into a `rowan::GreenNodeBuilder`, using a stack to pair block directives from a data table (`blocks.rs`). HTML stays as `TEXT` in this step; the tag layer (elements, components, slots) is Step 3's plan.

**Tech Stack:** Rust 2024 (MSRV 1.85), `rowan` 0.17. Dev: `proptest`, `cargo-fuzz` (CI only). Tree assertions use the crate's own s-expression printer, so no snapshot library is needed.

**Spec:** `docs/superpowers/specs/2026-12-02-blade-toolchain-design.md` (Milestone 2, "Key technical decisions")

## Global Constraints

- **Lossless:** for every input, `parse(t).syntax().to_string() == t`, byte for byte (CRLF, BOM, invalid-looking Blade, non-ASCII). The lexer must never panic or slice inside a UTF-8 character.
- **Follow Blade's real behaviour** (Laravel 12 `BladeCompiler`), and record any deliberate difference as a ledger ruling and a code comment:
  - Directives match `\B@(@?\w+(?:::\w+)?)[ \t]*(\(...\))?`: an `@` right after a word character (`a-zA-Z0-9_`) is plain text (email addresses).
  - Directive argument parentheses are balanced while ignoring parentheses inside PHP `'...'`/`"..."` strings (with backslash escapes).
  - Echo content ends at the first `}}` / `!!}`; comments end at the first `--}}`. No string awareness inside echoes (Blade has none).
  - Built-in directive names match case-insensitively (PHP method names are case-insensitive).
- Embedded PHP (echo contents, directive args, `@php` bodies) is one opaque `PHP` token. No PHP parsing.
- Public API is only what the Interfaces blocks below define. Everything else is `pub(crate)`.
- `rowan` is the tree library (spec fallback; the Mago discussion hasn't happened).
- MSRV 1.85 holds for the library's normal dependencies (verified with a real 1.85 toolchain in Task 6).

## Review Focus

1. **Email addresses and `@` in text** (`support@laravel.com`, `user@{{ $domain }}`): not directives. Test: Task 2 `lex_at_after_word_char_is_text`.
2. **Alpine.js attributes** (`@click="open = !open"`, `@keyup.enter="go()"`): Blade treats these as unknown directives without args. They must never open blocks or produce errors. Test: Task 5 `alpine_shorthand_is_a_plain_directive`.
3. **Parentheses inside PHP strings in directive args** (`@if($x === ')')`): args end at the real closing paren. Test: Task 2 `lex_args_ignore_parens_in_strings`.
4. **Non-ASCII and CRLF text** (`héllo`, emoji, `\r\n` line endings, a UTF-8 BOM): round-trips exactly, no panics. Test: Task 4 `round_trips_non_ascii_crlf_and_bom`, plus the property test in Task 6.
5. **Unclosed or stray blocks** (`@if` with no `@endif`, `@endforeach` with no `@foreach`, a closer for an outer block while an inner one is open): one clear error each, the tree stays lossless, and the outer block still closes. Test: Task 5 `closer_for_outer_block_closes_inner_with_error`.

---

### Task 1: Crate setup, `SyntaxKind`, and the lexer for echoes and comments

**Files:**
- Modify: `crates/blade-syntax/Cargo.toml` (dep `rowan = "0.17"`)
- Create: `crates/blade-syntax/src/kind.rs`, `crates/blade-syntax/src/lexer.rs`
- Modify: `crates/blade-syntax/src/lib.rs`

**Interfaces:**
- Produces (`kind.rs`, re-exported from lib):
  - `#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)] #[repr(u16)] #[allow(non_camel_case_types)] pub enum SyntaxKind` with tokens `TEXT, WHITESPACE, ECHO_OPEN /* {{ */, ECHO_CLOSE /* }} */, RAW_ECHO_OPEN /* {!! */, RAW_ECHO_CLOSE /* !!} */, PHP, COMMENT /* whole {{-- --}} */, ESCAPED /* @{{ ... }}, @{!! ... !!}, @@name */, DIRECTIVE_NAME /* "@if" incl. @ */, DIRECTIVE_ARGS /* "(...)" incl. parens */, PHP_OPEN /* <?php or <?= */, PHP_CLOSE /* ?> */` and nodes `ROOT, ECHO, RAW_ECHO, DIRECTIVE, BLOCK, BODY, VERBATIM, PHP_BLOCK, PHP_TAG`, plus `ERROR`. `impl From<SyntaxKind> for rowan::SyntaxKind`.
  - `#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)] pub enum BladeLanguage {}` implementing `rowan::Language`; `pub type SyntaxNode = rowan::SyntaxNode<BladeLanguage>; pub type SyntaxToken = rowan::SyntaxToken<BladeLanguage>;`
- Produces (`lexer.rs`): `pub(crate) fn lex(text: &str) -> Vec<(SyntaxKind, &str)>`. Invariant: concatenating the slices gives `text`.

Lexing in this task: `{{-- ... --}}` → one `COMMENT` (unterminated → plain `TEXT` to end of input, as Blade leaves it). `{{` → `ECHO_OPEN`, content up to first `}}` → `PHP` (omitted if empty), `}}` → `ECHO_CLOSE`. `{!! ... !!}` likewise with `RAW_*`. An unterminated echo emits `ECHO_OPEN` + `PHP` to end (the parser reports it). `@{{ ... }}` / `@{!! ... !!}` → one `ESCAPED`. Everything else → `TEXT` (merge adjacent text).

- [ ] **Step 1: Write failing tests** in `lexer.rs` `#[cfg(test)]` with helper `fn toks(t: &str) -> Vec<(SyntaxKind, &str)>`:
  - `lex_plain_text`: `"<p>hi</p>"` → `[(TEXT, "<p>hi</p>")]`
  - `lex_echo`: `"a{{ $x }}b"` → `[(TEXT,"a"),(ECHO_OPEN,"{{"),(PHP," $x "),(ECHO_CLOSE,"}}"),(TEXT,"b")]`
  - `lex_raw_echo`: `"{!! $h !!}"` → `[(RAW_ECHO_OPEN,"{!!"),(PHP," $h "),(RAW_ECHO_CLOSE,"!!}")]`
  - `lex_comment_hides_blade`: `"{{-- {{ $x }} @if --}}"` → `[(COMMENT, <whole input>)]`
  - `lex_escaped_echo`: `"@{{ $x }}"` → `[(ESCAPED, "@{{ $x }}")]`
  - `lex_echo_ends_at_first_close`: `"{{ '}}' }}"` → `[(ECHO_OPEN,"{{"),(PHP," '"),(ECHO_CLOSE,"}}"),(TEXT,"' }}")]` (matches Blade)
  - `lex_unterminated_echo`: `"{{ $x"` → `[(ECHO_OPEN,"{{"),(PHP," $x")]`
  - `lex_unterminated_comment_is_text`: `"{{-- x"` → `[(TEXT,"{{-- x")]`
- [ ] **Step 2:** `cargo test -p blade-syntax`. Expected: FAIL (`lex` not implemented).
- [ ] **Step 3:** Implement `kind.rs`, `lex` (a byte-index cursor over `&str`, using `str::find` / `starts_with` and never splitting a char), and the lib re-exports.
- [ ] **Step 4:** `cargo test -p blade-syntax`. Expected: 8 passed.
- [ ] **Step 5:** Commit `feat(syntax): syntax kinds and lexer for echoes and comments`.

### Task 2: Lexer for directives, escapes, and PHP tags

**Files:** Modify: `crates/blade-syntax/src/lexer.rs`

At `@`: if the previous char is a word char → text. `@@name` → `ESCAPED` (`"@@name"`). `@` + `\w+(::\w+)?` → `DIRECTIVE_NAME`. Then optional spaces/tabs; if followed by `(`, scan balanced args skipping `'..'`/`"..."` strings (backslash escapes) → spaces as `WHITESPACE`, args as `DIRECTIVE_ARGS`. Unbalanced to end of input → emit no args (spaces and `(` stay `TEXT`). The parser reports it, see Task 4. If no `(` follows, the spaces stay `TEXT`. `@` not followed by a word char → text. `<?php`/`<?=` → `PHP_OPEN`, body to `?>` → `PHP`, `?>` → `PHP_CLOSE` (unterminated: `PHP` to end).

- [ ] **Step 1: Write failing tests:**
  - `lex_directive_without_args`: `"@csrf"` → `[(DIRECTIVE_NAME,"@csrf")]`
  - `lex_directive_with_args_and_space`: `"@if ($a)"` → `[(DIRECTIVE_NAME,"@if"),(WHITESPACE," "),(DIRECTIVE_ARGS,"($a)")]`
  - `lex_args_nested_parens`: `"@if(count($a) > 1)x"` → `[(DIRECTIVE_NAME,"@if"),(DIRECTIVE_ARGS,"(count($a) > 1)"),(TEXT,"x")]`
  - `lex_args_ignore_parens_in_strings`: `"@if($x === ')' && $y == \"(\")"` → name + args covering the whole remainder
  - `lex_at_after_word_char_is_text`: `"mail support@laravel.com"` → `[(TEXT, <whole>)]`
  - `lex_escaped_directive`: `"@@if"` → `[(ESCAPED,"@@if")]`
  - `lex_double_colon_name`: `"@foo::bar"` → `[(DIRECTIVE_NAME,"@foo::bar")]`
  - `lex_unbalanced_args_are_text`: `"@if($a"` → `[(DIRECTIVE_NAME,"@if"),(TEXT,"($a")]`
  - `lex_space_without_args_is_text`: `"@else <b>"` → `[(DIRECTIVE_NAME,"@else"),(TEXT," <b>")]`
  - `lex_php_tag`: `"<?php echo 1; ?>"` → `[(PHP_OPEN,"<?php"),(PHP," echo 1; "),(PHP_CLOSE,"?>")]`
  - `lex_lone_at_is_text`: `"@ x @"` → `[(TEXT,"@ x @")]`
- [ ] **Step 2:** Run. Expected: the new tests FAIL.
- [ ] **Step 3:** Implement.
- [ ] **Step 4:** Run. Expected: 19 passed.
- [ ] **Step 5:** Commit `feat(syntax): lex directives, escapes and php tags`.

### Task 3: Lexer for raw blocks (`@verbatim`, `@php`)

**Files:** Modify: `crates/blade-syntax/src/lexer.rs`

`@verbatim` (case-insensitive, not after a word char): emit `DIRECTIVE_NAME "@verbatim"`, then everything up to the first `@endverbatim` as one `TEXT`, then `DIRECTIVE_NAME "@endverbatim"`. `@php` *not* followed (after optional spaces/tabs) by `(` → block: `DIRECTIVE_NAME "@php"`, body up to first `@endphp` as one `PHP`, `DIRECTIVE_NAME "@endphp"`. `@php(...)` is an ordinary directive with args. With no closing tag, the body runs to end of input (the parser reports it).

- [ ] **Step 1: Write failing tests:**
  - `lex_verbatim_body_is_raw`: `"@verbatim {{ $x }} @if @endverbatim"` → `[(DIRECTIVE_NAME,"@verbatim"),(TEXT," {{ $x }} @if "),(DIRECTIVE_NAME,"@endverbatim")]`
  - `lex_php_block_body_is_raw`: `"@php $a = '{{'; @endphp"` → `[(DIRECTIVE_NAME,"@php"),(PHP," $a = '{{'; "),(DIRECTIVE_NAME,"@endphp")]`
  - `lex_inline_php_has_args`: `"@php($a = 1)"` → `[(DIRECTIVE_NAME,"@php"),(DIRECTIVE_ARGS,"($a = 1)")]`
  - `lex_unclosed_verbatim_runs_to_end`: `"@verbatim {{ x"` → `[(DIRECTIVE_NAME,"@verbatim"),(TEXT," {{ x")]`
- [ ] **Step 2:** Run. Expected: the new tests FAIL.
- [ ] **Step 3:** Implement.
- [ ] **Step 4:** Run. Expected: 23 passed.
- [ ] **Step 5:** Commit `feat(syntax): raw verbatim and php blocks`.

### Task 4: Parser for flat constructs, `Parse`, errors, s-expression debug view

**Files:**
- Create: `crates/blade-syntax/src/parser.rs`, `crates/blade-syntax/src/debug.rs`
- Test: `crates/blade-syntax/tests/parse.rs` (integration tests, public API only)

**Interfaces:**
- Produces (public):
  - `pub fn parse(text: &str) -> Parse`
  - `pub struct Parse { /* green: rowan::GreenNode, errors: Vec<ParseError> */ }` with `pub fn syntax(&self) -> SyntaxNode` and `pub fn errors(&self) -> &[ParseError]`
  - `#[derive(Debug, Clone, PartialEq, Eq)] pub struct ParseError { pub message: String, pub range: rowan::TextRange }`
  - `pub fn debug::sexp(node: &SyntaxNode) -> String`: a node prints as `(KIND child child)`, a token as its text in Rust `{:?}` quoting, children separated by single spaces. Example: `(ROOT (ECHO "{{" " $x " "}}"))`.

Nodes in this task: `ECHO` = `ECHO_OPEN PHP? ECHO_CLOSE?`, `RAW_ECHO` likewise, `PHP_TAG` = `PHP_OPEN PHP? PHP_CLOSE?`, `DIRECTIVE` = `DIRECTIVE_NAME (WHITESPACE? DIRECTIVE_ARGS)?`, `VERBATIM` = `DIRECTIVE(@verbatim) TEXT? DIRECTIVE(@endverbatim)?`, `PHP_BLOCK` = `DIRECTIVE(@php) PHP? DIRECTIVE(@endphp)?`. Other tokens are direct children of their parent. No block pairing yet: every directive is a flat `DIRECTIVE`.

Errors (message text exact, range = the opener token):
- `"unclosed echo: expected }}"`
- `"unclosed raw echo: expected !!}"`
- `"unclosed @verbatim: expected @endverbatim"`
- `"unclosed @php: expected @endphp"`
- `"unclosed ( in directive arguments"`. To detect it, the parser checks for a `DIRECTIVE_NAME` followed by a `TEXT` token starting with optional spaces/tabs then `(`, where the lexer found no closing paren. Range = the `(` to end of that text token.

- [ ] **Step 1: Write failing tests** in `tests/parse.rs` with helpers `fn tree(t) -> String { sexp(&parse(t).syntax()) }` and `fn errors(t) -> Vec<String>`:
  - `parses_echo`: `"a{{ $x }}"` → `(ROOT "a" (ECHO "{{" " $x " "}}"))`, no errors
  - `parses_directive_with_args`: `"@include('x')"` → `(ROOT (DIRECTIVE "@include" "('x')"))`
  - `parses_verbatim`: `"@verbatim{{ x }}@endverbatim"` → `(ROOT (VERBATIM (DIRECTIVE "@verbatim") "{{ x }}" (DIRECTIVE "@endverbatim")))`
  - `reports_unclosed_echo`: `"{{ $x"` → errors == `["unclosed echo: expected }}"]`
  - `reports_unclosed_args`: `"@if($a"` → errors == `["unclosed ( in directive arguments"]`
  - `round_trips_non_ascii_crlf_and_bom`: for `"\u{feff}héllo\r\n{{ $ü }}\r\n👋 @if(\"ü\")\r\n"`, `parse(t).syntax().to_string() == t`
- [ ] **Step 2:** `cargo test -p blade-syntax --test parse`. Expected: FAIL.
- [ ] **Step 3:** Implement `parser.rs` (a token cursor plus `GreenNodeBuilder`, recording errors with `TextRange` from accumulated offsets) and `debug.rs`.
- [ ] **Step 4:** `cargo test -p blade-syntax`. Expected: all pass (23 unit + 6 integration).
- [ ] **Step 5:** Commit `feat(syntax): parse echoes, directives and raw blocks into a lossless tree`.

### Task 5: Block pairing

**Files:**
- Create: `crates/blade-syntax/src/blocks.rs`
- Modify: `crates/blade-syntax/src/parser.rs`
- Test: `crates/blade-syntax/tests/blocks.rs`

**Interfaces:**
- `blocks.rs` (crate-private): `pub(crate) struct BlockSpec { pub open: &'static str, pub middle: &'static [&'static str], pub close: &'static [&'static str] }` and `pub(crate) fn block_for_opener(name: &str, args: Option<&str>) -> Option<&'static BlockSpec>`. Names are lowercase, without `@`, and lookups are case-insensitive.

The `BLOCKS` table (open → middle → close):

| open | middle | close |
|---|---|---|
| if | elseif, else | endif |
| unless | else | endunless |
| isset | else | endisset |
| empty *(only with args)* | else | endempty |
| auth, guest, production, env | else | endauth / endguest / endproduction / endenv |
| hassection, sectionmissing | else | endif |
| can, cannot, canany | elsecan / elsecannot / elsecanany, else | endcan / endcannot / endcanany |
| foreach, for, while | — | endforeach / endfor / endwhile |
| forelse | empty | endforelse |
| switch | case, default | endswitch |
| section *(only with exactly 1 top-level arg)* | — | endsection, show, stop, append, overwrite |
| push, prepend, pushonce, prependonce, pushif | — | endpush, endprepend, endpushonce, endprependonce, endpushif |
| once, error, fragment, session, context, component | — | end + same name |
| slot *(only with exactly 1 top-level arg)* | — | endslot |
| teleport, script, assets, persist *(Livewire)* | — | end + same name |

Top-level argument count: commas outside nested `()[]{}` and outside strings, +1. An empty `()` means 0 args.

**Custom conditionals** (`Blade::if`): before parsing, collect every directive name. For any name `endX` where `X` also appears as a directive in the file and `X` isn't in `BLOCKS`, treat `X` as an opener with middles `elseX` and `else`, and closer `endX`.

**Tree shape:** `BLOCK` = opener `DIRECTIVE`, `BODY` (everything up to the next middle or closer, possibly empty), then for each middle a `DIRECTIVE` + `BODY`, then the closer `DIRECTIVE`. Middles of a `BLOCK` only match the innermost open block. Example: `@if($a)x@else y@endif` → `(ROOT (BLOCK (DIRECTIVE "@if" "($a)") (BODY "x") (DIRECTIVE "@else") (BODY " y") (DIRECTIVE "@endif")))`.

**Recovery:**
- A closer that matches an outer open block closes every inner block with `"unclosed @<name>: expected @<first closer>"` at each inner opener's name token.
- A closer matching no open block → flat `DIRECTIVE` + `"@<name> without a matching opener"`.
- At end of input, each still-open block gets the "unclosed" error.
- A middle with no open block that accepts it → flat `DIRECTIVE`, no error (it could be a custom directive).

- [ ] **Step 1: Write failing tests** (`tree()` / `errors()` helpers as in Task 4):
  - `pairs_if_else`: the example above, no errors
  - `pairs_nested_foreach_in_if`: `"@if(1)@foreach($a as $b){{ $b }}@endforeach@endif"` → `(ROOT (BLOCK (DIRECTIVE "@if" "(1)") (BODY (BLOCK (DIRECTIVE "@foreach" "($a as $b)") (BODY (ECHO "{{" " $b " "}}")) (DIRECTIVE "@endforeach"))) (DIRECTIVE "@endif")))`
  - `forelse_empty_is_middle_but_empty_with_args_opens`: `"@forelse($a as $b)x@empty y@endforelse"` → BLOCK with middle `@empty`, no errors. `"@empty($a)x@endempty"` → BLOCK.
  - `section_with_two_args_is_inline`: `"@section('t', 'Home')"` → `(ROOT (DIRECTIVE "@section" "('t', 'Home')"))`. `"@section('c')x@show"` → BLOCK closed by `@show`.
  - `names_are_case_insensitive`: `"@pushOnce('s')x@endPushOnce"` → BLOCK, no errors
  - `alpine_shorthand_is_a_plain_directive`: `"<button @click=\"open = !open\" @keyup.enter=\"go()\">"` → no `BLOCK`, no errors
  - `custom_conditional_pairs`: `"@disk('local')a@elsedisk('s3')b@enddisk"` → BLOCK with middle `@elsedisk`, no errors
  - `closer_for_outer_block_closes_inner_with_error`: `"@foreach($a as $b)@if($b)x@endforeach"` → errors == `["unclosed @if: expected @endif"]`, the root has one BLOCK (the foreach), and round-trip holds
  - `stray_closer_is_an_error`: `"x@endif"` → errors == `["@endif without a matching opener"]`
  - `unclosed_block_at_eof`: `"@if($a) x"` → errors == `["unclosed @if: expected @endif"]`
- [ ] **Step 2:** `cargo test -p blade-syntax --test blocks`. Expected: FAIL.
- [ ] **Step 3:** Implement `blocks.rs` and the stack in `parser.rs`.
- [ ] **Step 4:** `cargo test -p blade-syntax`. Expected: all pass. Then `cargo clippy --workspace --all-targets -- -D warnings` is clean.
- [ ] **Step 5:** Commit `feat(syntax): pair block directives with error recovery`.

### Task 6: Corpus gate, property test, fuzz target, CI

**Files:**
- Create: `crates/blade-syntax/tests/corpus.rs`, `crates/blade-syntax/tests/props.rs` (dev-dep `proptest = "1"`)
- Create: `fuzz/Cargo.toml` (`cargo-fuzz` layout, `[workspace]` table so it's excluded from the main workspace; add `exclude = ["fuzz"]` to the root `Cargo.toml`), `fuzz/fuzz_targets/parse.rs`
- Create: `corpus/known-errors.txt` (format: `<source>/<path>: <error message>  # reason`, `#` comments allowed; starts empty apart from a header)
- Modify: `.github/workflows/ci.yml` (add a `corpus` job on ubuntu: cache `corpus/.cache` keyed on `hashFiles('corpus/sources.toml')`, run `cargo xtask corpus`, then `cargo test -p blade-syntax --test corpus -- --include-ignored`). Create `.github/workflows/fuzz.yml` (scheduled nightly + manual dispatch: install nightly + `cargo install cargo-fuzz --locked`, run `cargo fuzz run parse -- -max_total_time=300`).

**Behaviour:**
- `corpus.rs`: `#[test] fn corpus_round_trips_and_parses_cleanly()`. If `corpus/files` is missing, print `"corpus not fetched; run cargo xtask corpus"` and return (so a plain `cargo test` works offline). Otherwise, for every `*.blade.php` file:
  1. Assert round-trip (report the first differing byte offset and path).
  2. Collect `path: message` for each error.
  3. Fail if any error isn't listed in `known-errors.txt`, and fail if any listed entry no longer occurs (so the list can't go stale).
- `props.rs`: `proptest!` strategy over strings built from Blade fragments (`"{{", "}}", "{!!", "!!}", "{{--", "--}}", "@if", "@endif", "@foreach", "@else", "@verbatim", "@endverbatim", "@php", "@endphp", "(", ")", "'", "\"", "\\", "@", "@@", "<?php", "?>", " ", "\r\n", "é", "👋", "x"`), 0–40 fragments. Property `parse_is_lossless_and_never_panics`: `parse(&s).syntax().to_string() == s`. Plus a second property over arbitrary `String`s: `any_string_round_trips`.
- Fuzz target: `parse(s)` for any valid UTF-8 `s`, asserting round-trip.

- [ ] **Step 1: Write the property tests and the corpus test.**
- [ ] **Step 2:** `cargo test -p blade-syntax --test props`. Expected: PASS. If a property fails, the shrunk input is a real bug: add it as a regular unit test (RED), fix it, then rerun.
- [ ] **Step 3:** `cargo test -p blade-syntax --test corpus`. Expected: round-trip passes for all 879 files. Every parse error is investigated. A parser bug gets a unit test (RED → fix → GREEN). Genuinely broken upstream Blade, or a deliberate difference from Blade, goes in `known-errors.txt` with a reason and a ledger ruling. **Target: `known-errors.txt` has zero entries, or every entry has a reason.**
- [ ] **Step 4:** Add `fuzz/` and both CI changes. Check `fuzz/` builds: `cargo check --manifest-path fuzz/Cargo.toml` (it needs `libfuzzer-sys`; if this fails on Windows, ledger it, since CI runs it on Linux). Validate both workflow YAML files parse.
- [ ] **Step 5: MSRV check.** `rustup toolchain install 1.85 --profile minimal`, then `cargo +1.85 check --workspace`. Expected: success. If `rowan` or its dependencies need a newer Rust, pin an older `rowan` minor that works and ledger it.
- [ ] **Step 6:** Full suite, fmt, clippy. Commit `test(syntax): corpus gate, property tests and fuzz target`.

### Task 7: Docs

**Files:**
- Create: `docs/how-it-works/02-parser.md`: the two stages; why raw blocks are handled in the lexer; the tree shapes (with s-expression examples); the block table and how custom conditionals are detected; the error recovery rules; every deliberate difference from Blade (from ledger rulings); how to add a directive to `BLOCKS`; the corpus gate and `known-errors.txt`.
- Modify: `README.md` "Planned" → add a "Status" line saying `blade-syntax` parses Blade constructs; HTML structure is next.
- Modify: `CONTRIBUTING.md` add "Adding a block directive" (edit `BLOCKS`, add a test in `tests/blocks.rs`).

- [ ] **Step 1:** Write the docs.
- [ ] **Step 2:** Commit `docs: how the blade-syntax parser works`.
