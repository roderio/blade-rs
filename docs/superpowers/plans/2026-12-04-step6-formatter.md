# Step 6: `blade fmt` (v0.2.0) Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** A Blade formatter that never changes what a page renders, plus the deferred fixes from earlier reviews, released as v0.2.0.

**Architecture:** A new crate, `blade-fmt`, turns source text into formatted text. It only ever changes whitespace, plus two token edits Blade itself ignores (spacing inside echoes, spacing between a handled directive and its arguments). Every result is checked by an equivalence guard before it's returned. If the guard can't prove the output is equivalent, the file is returned unchanged and reported as skipped. `blade fmt` in the CLI, the playground and the GitHub Action all use the crate.

**Tech Stack:** Rust 2024 (MSRV 1.85), `blade-syntax`; PHP with `illuminate/view` for the render check; `blade-formatter` (npm) only for the benchmark.

**Spec:** `docs/superpowers/specs/2026-12-02-blade-toolchain-design.md`, milestone 5:
- Indent directives and HTML together, normalize echo spacing, wrap attributes.
- Never touch whitespace-sensitive regions: `<pre>`, `<textarea>`, `<script>`, `<style>`, `@verbatim`, and inline text runs. Only change whitespace between block-level elements and directives.
- Idempotent on 100% of the corpus.
- Pass the fixture-app output check.
- Benchmark against blade-formatter.
- Add `fmt --check` to the Action and the playground.

## Why each change is safe (checked against Laravel's compiler, pinned commit)

- **Line indentation, trailing whitespace, blank-line runs.** In normal HTML flow, any run of whitespace renders as one space. A line break is always whitespace, so changing how much whitespace surrounds it never adds or removes the space itself. This is not true in pre-like contexts, which are protected (below).
- **`{{$x}}` → `{{ $x }}`.** `compileRegularEchos`, `compileRawEchos` and `compileEscapedEchos` match `\s*(.+?)\s*`, so the content is trimmed.
- **`@if($x)` → `@if ($x)`.** `compileStatement` drops the whitespace between a handled directive and its arguments (`return isset($match[3]) ? $match[0] : ...`). This applies only to built-in control directives; an unknown `@word (...)` is left as written by Blade, so the formatter leaves it too.
- **Attribute wrapping.** Whitespace between attributes inside a tag is only a separator.

## What is never touched (protected regions)

These are left byte for byte, including their leading whitespace:

- Content of `<pre>`, `<textarea>`, `<script>`, `<style>` and `<title>`.
- Content of any element whose `class` contains `whitespace-pre` (Tailwind's `whitespace-pre`, `-pre-line`, `-pre-wrap`) or whose `style` contains `white-space`.
- `@verbatim`, `@php` blocks, `<?php ?>`, Blade comments.
- HTML comments.
- Multi-line echoes and directive arguments (PHP strings may span lines).
- Quoted attribute values.

## Decisions (builder's calls)

- **Conservative structure.**
  - A file with parse errors isn't formatted (reported "skipped: parse errors").
  - If HTML start and end tags don't pair up inside a Blade body (for example a tag split across `@if` branches), indentation is left as it is for the whole file. The other whitespace normalizations still apply.
  - Elements whose end tag is optional (`p`, `li`, `td`, `tr`, `th`, `option`, `dt`, `dd`, `thead`, `tbody`, `tfoot`, `colgroup`, `optgroup`, `rt`, `rp`) and void elements never change depth when they're unpaired.
- **Style.**
  - 4-space indent and a 120-column line width (Pint uses 120).
  - At most one blank line in a row; one newline at end of file; CRLF files stay CRLF.
  - Control directives get one space before their arguments: `if`, `elseif`, `unless`, `foreach`, `forelse`, `for`, `while`, `switch`, `isset`. Others (`@include('x')`) are left as written.
- **Attribute wrapping.** A single-line start tag that starts its line, is longer than the line width, has 2+ attributes and holds only attributes (no Blade inside the tag) gets one attribute per line, indented one level. Its `>` or `/>` goes on its own line at the tag's depth.
- **The guard.**
  - Both texts are parsed and compared as canonical token lists.
  - Outside protected regions, every whitespace run becomes one space.
  - Echo contents are compared trimmed.
  - The whitespace between a handled control directive and its arguments is dropped from the comparison.
  - Protected regions are compared exactly.
  - Any difference means the original is returned and the file is reported "skipped: could not format safely".
- **Config:** `[fmt]` in `blade.toml` with `indent-width` (default 4), `use-tabs` (false), `line-width` (120) and `wrap-attributes` (true). Unknown keys are errors, as in `[lint]`.
- **CLI:** `blade fmt [PATHS]` writes files and prints a summary. `--check` writes nothing, lists the files that would change and exits 1 if any would. `--stdin` reads stdin and writes stdout, for editor integration. Exit 2 when the tool can't run.

## Tasks

1. **Deferred fixes**, each with a failing test first:
   - The parser recurses on deep nesting (crash at ~5,000 nested blocks on Windows' 1 MB main stack): cap the depth and report `nesting too deep`.
   - A file given both via `.` and by name is linted twice (dedupe by the path as shown).
   - A leading BOM is not content and doesn't shift columns.
   - Carets use display width (CJK, emoji).
   - `form-csrf` skips absolute off-site `action` URLs.
   - `content-outside-section` ranges don't run onto the next line.
   - Unknown rule names in suppression comments are reported (warning `unknown-rule`).
   - A broken pipe on stdout is not an error.
   - `run_len` stops at `<?php`/`<?=`.
   - `<!-->` and `<!--->` are complete comments.
   - An unquoted attribute value doesn't stop at `/>` unless it's at the end (`href=/x/>`).
   - The double report (unclosed block plus stray closer) is reduced to one.
   - Docs inaccuracies (`e()` not `e( )`, "not checked" instead of "fine").
2. **`blade-fmt` core.** `pub struct Options { indent_width, use_tabs, line_width, wrap_attributes }`, `pub enum Outcome { Unchanged, Formatted(String), Skipped(String) }`, `pub fn format(text, &Options) -> Outcome`. Unit tests cover each rule, each protected region, idempotency, the guard, CRLF and the BOM.
3. **Safety proof.**
   - Corpus test: every file formats with no panics, formatting the output again changes nothing (100%), the guard never needs to skip (any skip is investigated), and the counts are printed.
   - Render check: hand-written fixtures in `tests/render/fixtures/`, rendered before and after formatting with `illuminate/view`. The HTML must match after collapsing whitespace runs outside `<pre>`/`<textarea>`/`<script>`/`<style>`. This runs as a CI job.
4. **CLI, config, wasm and playground.** `blade fmt` with `--check` and `--stdin`, plus the `[fmt]` config. `blade-wasm` gains `format(text)`. The playground gets a "Formatted" tab. The Action docs show `fmt --check`.
5. **Benchmark and docs.** Time `blade fmt` and `blade-formatter` on a copy of the corpus. Write docs/formatter.md (users), `docs/how-it-works/06-formatter.md`, README, CHANGELOG, and editor setup (VS Code via an extension that runs a command, Neovim via conform.nvim, Zed). Update the Launch 2 drafts.
6. **Final review** by a fresh reviewer, then fixes.
7. **Release v0.2.0** following `RELEASING.md`.

## Review Focus

1. Pre-like content: `<pre>`, `<textarea>`, Tailwind `whitespace-pre-line`, `<script>` with template literals. Nothing inside changes.
2. Tags split across `@if` branches and other unpairable structure: indentation is left alone, never "fixed".
3. Idempotency: `fmt(fmt(x)) == fmt(x)` on every corpus file and every unit-test input.
4. CRLF, BOM, tabs and files without a final newline round-trip without mixed line endings.
5. `--check` never writes; `--stdin` output is the exact formatted text with no summary line.
