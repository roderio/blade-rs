# Step 3: `blade-syntax` HTML tag layer Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Split the `TEXT` between Blade constructs into HTML structure: start tags, end tags, attributes (including Blade components, slots, Alpine and Livewire attributes), quoted values with Blade inside, HTML comments, doctype, and raw-text elements. Keep the tree lossless and avoid false errors on valid Blade.

**Architecture:** Tag-level, not element-level. Each `<div …>` / `</div>` / `<x-alert />` is its own `TAG` / `END_TAG` node, and elements are **not** nested. Real Blade opens a tag in one `@if` branch and closes it in another, so element nesting is left to later analysis, which can walk the flat tags. The lexer gains modes (`Text`, `Tag`, `Quoted`, `RawText`, `HtmlComment`). Blade constructs are recognised in every mode, exactly as Blade compiles them anywhere. The parser's block stack becomes a stack of frames (`Block`, `Tag`, `Value`), so tags and quoted values nest correctly with blocks.

**Tech Stack:** unchanged (`rowan`, `proptest`).

**Spec:** `docs/superpowers/specs/2026-12-02-blade-toolchain-design.md` (Architecture → "HTML handling: a tolerant tag-level parser (tags, attributes, components `<x-foo>`, `<livewire:foo>`, slots). Blade directives can split HTML tags in half…")

## Global Constraints

- Everything in Step 2's Global Constraints still holds: lossless, no panics, Blade behaviour wins, PHP stays opaque, MSRV 1.85.
- **No new false errors on the corpus.** `corpus/known-errors.txt` must not grow except with entries that are genuinely broken or invisible-to-us (with a reason and a ledger ruling).
- HTML comments are **tokens, not nodes**: Blade inside them is live (Blade compiles `<!-- @if($a) -->`), and directives in comments pair with directives outside them.
- Tags: a `<` starts a tag only when followed by an ASCII letter (`<div`) or `/` + letter (`</div`). Tag names are `[A-Za-z][A-Za-z0-9_:.-]*` (covers `x-slot:title`, `livewire:counter`). Anything else (`a < b`, `<3`, `<{{ $tag }}>`) is text.
- Raw-text elements (`script`, `style`, `textarea`, `title`, matched case-insensitively): after their start tag, no tags are lexed until `</name`. Blade is still lexed.

## Review Focus

1. **Alpine/Livewire attributes** (`@click.outside="x"`, `x-on:keyup.enter`, `:class="{ 'a': b }"`, `wire:model.live="q"`, `x-data="{ open: @js($o) }"`): `@click…` is an attribute name inside a tag, and known directives (`@js`) inside values stay directives. Test: Task 2 `alpine_and_livewire_attributes`.
2. **Blade inside tags** (`<div {{ $attributes->merge(['class' => 'a']) }}>`, `<input @checked($x) @disabled($y)>`, `<option @if($s) selected @endif>`, `<div {{-- note --}} class="x">`): Blade nodes are children of the `TAG`, and blocks pair inside it. Test: Task 3 `blade_inside_tags`.
3. **`>` inside Blade within a tag** (`<div {{ $a > 1 ? 'x' : '' }}>`, `<p @if($n > 1) class="many" @endif>`): the echo/args consume the `>`, and the tag ends at the real `>`. Test: Task 2 `gt_inside_blade_in_tag`.
4. **JS and CSS** (`<script>if (a<b && c>d) {}</script>`, `<style>@media (max-width: 600px) { a{} }</style>`): no tags lexed inside, and Blade still is. Test: Task 1 `script_and_style_are_raw_text`.
5. **Tags split across Blade blocks** (`@if($a) <a href="x"> @else <span> @endif`) produce no errors, while a block left open at a tag's `>` (`<div @if($a) class="x">`) is reported. Test: Task 3 `tags_and_blocks_interleave`.

---

### Task 1: Lexer modes for tags, attributes, comments, doctype, raw text

**Files:** Modify `crates/blade-syntax/src/kind.rs`, `crates/blade-syntax/src/lexer.rs`.

**Interfaces:**
- New token kinds (append after `PHP_CLOSE`, before nodes; update `ALL`): `TAG_OPEN /* < */, END_TAG_OPEN /* </ */, TAG_NAME, TAG_CLOSE /* > */, TAG_SELF_CLOSE /* /> */, ATTR_NAME, EQ /* = */, QUOTE /* " or ' */, HTML_COMMENT_OPEN /* <!-- */, HTML_COMMENT_CLOSE /* --> */, DOCTYPE /* whole <!DOCTYPE …> */`. New node kinds (before `ERROR`): `TAG, END_TAG, ATTRIBUTE, ATTR_VALUE`. `WHITESPACE` is also used for whitespace inside tags (any run of ASCII whitespace there).
- Lexer `Mode` (private): `Text`, `Tag { raw_after: Option<&'static str> }`, `Quoted(u8)`, `RawText(&'static str)`, `HtmlComment`.

**Rules per mode** (Blade checks always run first and are unchanged):
- **Text:**
  - `<!--` → `HTML_COMMENT_OPEN`, mode HtmlComment.
  - `<!doctype` (case-insensitive) → `DOCTYPE` through the next `>`, or to the end.
  - `</`+letter → `END_TAG_OPEN`, `TAG_NAME`, mode Tag.
  - `<`+letter → `TAG_OPEN`, `TAG_NAME`, mode Tag. Its `raw_after` is set when the name is a raw-text element.
- **Tag:**
  - ASCII whitespace run → `WHITESPACE`.
  - `/>` → `TAG_SELF_CLOSE`, mode Text.
  - `>` → `TAG_CLOSE`, mode `RawText(name)` if `raw_after`, else Text.
  - `=` → `EQ`.
  - Right after `EQ` (whitespace allowed between): a quote → `QUOTE` and mode `Quoted(q)`. Any other run up to whitespace, `>`, or a Blade opener (`{{`, `{!!`) → `TEXT` (unquoted value).
  - Otherwise → `ATTR_NAME` run up to whitespace, `=`, `>`, `/>`, `{{`, `{!!`. A quote that isn't after `EQ` is part of the name, as in HTML.
- **Quoted(q):** text up to the matching `q` → `QUOTE`, mode Tag.
- **RawText(name):** text until `</name` (case-insensitive) followed by whitespace, `>` or `/`; then mode Text, which lexes the end tag.
- **HtmlComment:** text until `-->` → `HTML_COMMENT_CLOSE`, mode Text.

- [ ] **Step 1: Write failing lexer tests** (`toks()` helper as before):
  - `lex_start_tag_with_attributes`: `r#"<a href="/x" data-id=7 disabled>"#` → `[(TAG_OPEN,"<"),(TAG_NAME,"a"),(WHITESPACE," "),(ATTR_NAME,"href"),(EQ,"="),(QUOTE,"\""),(TEXT,"/x"),(QUOTE,"\""),(WHITESPACE," "),(ATTR_NAME,"data-id"),(EQ,"="),(TEXT,"7"),(WHITESPACE," "),(ATTR_NAME,"disabled"),(TAG_CLOSE,">")]`
  - `lex_end_tag_and_self_closing`: `"<br/></p>"` → `[(TAG_OPEN,"<"),(TAG_NAME,"br"),(TAG_SELF_CLOSE,"/>"),(END_TAG_OPEN,"</"),(TAG_NAME,"p"),(TAG_CLOSE,">")]`
  - `lex_component_and_slot_names`: `"<x-slot:title><livewire:counter />"` → tag names `"x-slot:title"` and `"livewire:counter"`
  - `lex_less_than_that_is_not_a_tag`: `"a < b <3 <{{ $t }}>"` → no `TAG_OPEN`
  - `lex_html_comment_keeps_blade_live`: `"<!-- {{ $x }} <b> -->"` → `[(HTML_COMMENT_OPEN,"<!--"),(TEXT," "),(ECHO_OPEN,"{{"),(PHP," $x "),(ECHO_CLOSE,"}}"),(TEXT," <b> "),(HTML_COMMENT_CLOSE,"-->")]`
  - `lex_doctype`: `"<!DOCTYPE html>\n"` → `[(DOCTYPE,"<!DOCTYPE html>"),(TEXT,"\n")]`
  - `script_and_style_are_raw_text`: `"<script>if (a<b && c>d) {}</script>"` → `[(TAG_OPEN,"<"),(TAG_NAME,"script"),(TAG_CLOSE,">"),(TEXT,"if (a<b && c>d) {}"),(END_TAG_OPEN,"</"),(TAG_NAME,"script"),(TAG_CLOSE,">")]`. Also `"<style>@media (max-width: 600px) { a{} }</style>"` has no `TAG_OPEN` between the style tags, and the CSS round-trips.
  - `lex_quote_not_after_eq_is_part_of_name`: `"<div 'x'>"` → `ATTR_NAME "'x'"`, then `TAG_CLOSE`
- [ ] **Step 2:** Run. Expected: FAIL.
- [ ] **Step 3:** Implement the kinds and modes.
- [ ] **Step 4:** Run `cargo test -p blade-syntax`. Expected: every lexer test passes. Integration tests whose sexp strings contain HTML may now fail. List them in the ledger: Task 3 updates their expectations, since tree shapes legitimately change. Do not change the behaviour they guard.
- [ ] **Step 5:** Commit `feat(syntax): lex html tags, attributes, comments and raw text`.

### Task 2: Blade inside tags and values

**Files:** Modify `crates/blade-syntax/src/lexer.rs`.

In **Tag** mode, an `@` followed by a *known* directive name is a directive, as before. An `@` followed by an unknown name (`@click.outside`, `@keyup.enter`) is the start of an `ATTR_NAME`. In **Quoted** and **RawText** modes, `@` behaves as in Text mode.

- [ ] **Step 1: Write failing tests:**
  - `alpine_and_livewire_attributes`: in `r#"<div @click.outside="open = false" x-on:keyup.enter="go()" :class="{ 'a': b }" wire:model.live="q" x-data="{ open: @js($o) }">"#` the `ATTR_NAME`s are exactly `["@click.outside", "x-on:keyup.enter", ":class", "wire:model.live", "x-data"]`, and `(DIRECTIVE_NAME,"@js")`, `(DIRECTIVE_ARGS,"($o)")` appear.
  - `known_directives_in_tags`: `"<input @checked($x) @disabled($y)>"` → `DIRECTIVE_NAME "@checked"`, `DIRECTIVE_ARGS "($x)"`, `WHITESPACE`, `DIRECTIVE_NAME "@disabled"`, …
  - `gt_inside_blade_in_tag`: `"<div {{ $a > 1 ? 'x' : '' }} @if($n > 1) b @endif>"` → exactly one `TAG_CLOSE`, the last token.
  - `echo_as_attribute_value`: `"<input value={{ $v }}>"` → `EQ` then `ECHO_OPEN`, …, then `TAG_CLOSE`
- [ ] **Step 2:** Run. Expected: FAIL.
- [ ] **Step 3:** Implement.
- [ ] **Step 4:** Run. Expected: the lexer tests pass.
- [ ] **Step 5:** Commit `feat(syntax): blade and alpine syntax inside tags`.

### Task 3: Parser nodes for tags, attributes and values

**Files:** Modify `crates/blade-syntax/src/parser.rs`, `crates/blade-syntax/tests/parse.rs`, `crates/blade-syntax/tests/blocks.rs`. Create `crates/blade-syntax/tests/html.rs`.

**Tree shapes** (`sexp`):
- `<a href="x">` → `(TAG "<" "a" " " (ATTRIBUTE "href" "=" (ATTR_VALUE "\"" "x" "\"")) ">")`
- `</a>` → `(END_TAG "</" "a" ">")`
- `<input disabled/>` → `(TAG "<" "input" " " (ATTRIBUTE "disabled") "/>")`
- An unquoted value is a `TEXT` token inside `ATTRIBUTE`: `(ATTRIBUTE "n" "=" "7")`.
- An echo directly after `=` goes inside the `ATTRIBUTE`: `(ATTRIBUTE "value" "=" (ECHO …))`.
- Whitespace around `=` is included in the `ATTRIBUTE` only when an `=` follows the name.
- Blade nodes (echo, directive, block) inside a tag are direct children of `TAG`.
- Inside an `ATTR_VALUE`, text and Blade nodes are children.
- HTML comment tokens and `DOCTYPE` are loose tokens, with no node.

**Frames:** replace `stack: Vec<Frame>` with `enum Frame { Block { … as before }, Tag { name: String, range: TextRange }, Value { in_attribute: bool, range: TextRange } }`.
- Block middles only apply when the innermost frame is a `Block`.
- A block closer searches outward only up to the innermost `Tag`/`Value` frame. If no `Block` inside that boundary accepts it, it's a stray closer (existing message).
- `TAG_CLOSE`/`TAG_SELF_CLOSE` closes the innermost `Tag` frame. A `QUOTE`, when the innermost non-block frame is a `Value`, closes it. Frames inside them are closed with their usual "unclosed" errors first.
- At end of input, every frame closes:
  - Tag → `"unclosed tag <NAME>: expected >"` (for end tags, `"unclosed tag </NAME>: expected >"`), range = the `<`/`</` token.
  - Value → `"unclosed attribute value: expected QUOTE"` with the actual quote char, range = the opening quote.

- [ ] **Step 1: Write failing tests** in `tests/html.rs` (`tree()`/`errors()` helpers that also assert round-trip):
  - `parses_start_and_end_tags`: `r#"<a href="x">hi</a>"#` → `(ROOT (TAG "<" "a" " " (ATTRIBUTE "href" "=" (ATTR_VALUE "\"" "x" "\"")) ">") "hi" (END_TAG "</" "a" ">"))`
  - `parses_component_with_bound_attribute`: `r#"<x-alert :type="$t" />"#` → `(ROOT (TAG "<" "x-alert" " " (ATTRIBUTE ":type" "=" (ATTR_VALUE "\"" "$t" "\"")) " " "/>"))`
  - `blade_inside_tags`: `r#"<option {{ $attributes->merge(['class' => 'a']) }} @if($s) selected @endif {{-- note --}} value="{{ $v }}">"#` → no errors. The `TAG` node directly contains an `ECHO`, a `BLOCK` and a `COMMENT` token, and its `ATTR_VALUE` contains an `ECHO`.
  - `tags_and_blocks_interleave`: `r#"@if($a) <a href="x"> @else <span> @endif"#` → no errors. `"<div @if($a) class=\"x\">"` → errors == `["unclosed @if: expected @endif"]`.
  - `html_comment_directives_pair_with_outside`: `"<!-- @if($a) --> x <!-- @endif -->"` → no errors, one `BLOCK`
  - `reports_unclosed_tag_and_value`: `"<div class=\"x"` → errors == `["unclosed attribute value: expected \"", "unclosed tag <div>: expected >"]`
- [ ] **Step 2:** Run. Expected: FAIL.
- [ ] **Step 3:** Implement. Update the sexp expectations in `tests/parse.rs` / `tests/blocks.rs` that contain HTML (listed in the Task 1 ledger) to the new shapes, keeping every assertion about errors and blocks unchanged.
- [ ] **Step 4:** Run `cargo test -p blade-syntax`. Expected: all pass. Clippy is clean.
- [ ] **Step 5:** Commit `feat(syntax): parse tags, attributes and values`.

### Task 4: Corpus gate and properties

- [ ] **Step 1:** Add HTML fragments to the `props.rs` fragment list: `"<", ">", "</", "/>", "<div", "</div>", "<script>", "</script>", "<!--", "-->", "=", "class=\"", "@click", "<x-a", ":b=\""`.
- [ ] **Step 2:** `cargo test -p blade-syntax --test props`. Expected: PASS. If it fails, the shrunk input becomes a unit test, then a fix.
- [ ] **Step 3:** `cargo test -p blade-syntax --test corpus -- --nocapture`. Expected: 879 round-trip. Every new error is investigated: a bug gets a test and a fix; a genuine template problem gets a `known-errors.txt` entry with a reason. **Target: no new entries.**
- [ ] **Step 4:** `cargo +1.85 check --workspace --all-targets`, full suite, fmt, clippy. Commit `test(syntax): html fragments in property tests`.

### Task 5: Docs

- [ ] **Step 1:** Create `docs/how-it-works/03-html-layer.md`. Cover:
  - why tags rather than elements, with the `@if/@else` example;
  - the lexer modes;
  - Alpine `@click` vs known directives;
  - raw-text elements;
  - HTML comments being live Blade;
  - the frame stack and scope boundaries, and the errors;
  - tree shapes.
- [ ] **Step 2:** Update the README status line: HTML tags are parsed, and the linter is next.
- [ ] **Step 3:** Commit `docs: how the html layer works`.
