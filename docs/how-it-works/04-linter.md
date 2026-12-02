# How it works: the linter (Step 4)

`blade lint` checks templates for problems Blade won't tell you about until a page breaks. The rules themselves are documented for users in [../lint-rules.md](../lint-rules.md). This note covers how the code is put together.

## Two crates

```
blade-cli  ──▶  blade-lint  ──▶  blade-syntax
(files, config,   (rules,          (the tree)
 output, exit      severities,
 codes)            suppression)
```

- **`blade-lint`** takes one template's text and a `Config` and returns `Vec<Diagnostic>`. It does no I/O, so the WASM playground (Step 5) can use it as is.
- **`blade-cli`** finds files, reads `blade.toml`, calls `blade_lint::lint` per file, and prints the results.

A `Diagnostic` is a rule id, a severity, a message and a byte range. Line and column numbers are worked out only when printing.

## Rules (`crates/blade-lint/src/rules/`)

Each rule is a plain function that looks at the tree and pushes `Finding`s (a message and a range). They're listed in one table, `RULES` in `rules/mod.rs`:

```rust
Rule {
    info: RuleInfo { id: "raw-echo", default: Severity::Warning, summary: "..." },
    check: echo::raw,
},
```

A rule gets a `Ctx` with the source text, the parse result, the root node and a `LineIndex`. It also has helpers for what most rules need: `ctx.nodes(KIND)` (every node of a kind), `directive_name`, `tag_name`, and `attribute_value`. The last one tells a static value (`method="post"`) apart from one with Blade in it (`method="{{ $m }}"`), which rules leave alone because it isn't known until runtime.

| File | Rules | Looks at |
|---|---|---|
| `syntax.rs` | `syntax` | the parser's errors |
| `echo.rs` | `empty-echo`, `raw-echo` | `ECHO` / `RAW_ECHO` nodes and their `PHP` token |
| `forms.rs` | `form-method`, `form-csrf` | `<form>` `TAG` nodes and their `method` attribute |
| `structure.rs` | `forelse`, `content-outside-section` | `BLOCK` shapes; top-level children of `ROOT` |
| `props.rs` | `duplicate-props` | `@props` `DIRECTIVE` nodes |

## From findings to diagnostics (`lib.rs`)

`lint()` runs every rule in table order, then:

1. **Severity.** `Config::severity` returns the rule's default, the level set in `blade.toml`, or `None` for `"off"`. An off rule isn't run at all.
2. **Suppression.** `suppress.rs` collects `{{-- blade-lint-ignore-next-line [rules] --}}` comments. A finding is dropped if it starts on the line after such a comment, and the comment names its rule or names none.
3. **Sorting** by position, then rule id, so output is stable.

## Positions (`line_index.rs`)

`LineIndex` stores where each line starts. `line_col` turns a byte offset into a 1-based line and column, where the column counts characters (`é` is one column, not two bytes). `line_text` returns a line without its `\n` or `\r\n`, so Windows line endings never leak into output.

## The CLI (`crates/blade-cli/src/`)

- **`files.rs`** walks directories with the `ignore` crate (the one ripgrep uses). It honours `.gitignore` even outside a git repo and skips hidden directories. It keeps `*.blade.php`. A file named on the command line is always linted. Paths are printed with `/` on every OS.
- **`config.rs`** reads `blade.toml` with `serde` and `deny_unknown_fields`, so `[lint] colour = 1` or an unknown rule name is an error rather than silently ignored.
- **`output.rs`** has the three formats:
  - `human`: `path:line:col: severity[rule]: message`, the source line, and carets. The caret indent copies tabs from the source line, so it lines up whatever width the terminal draws a tab.
  - `json`: one object, `{"diagnostics": [...], "summary": {...}}`.
  - `github`: [workflow commands](https://docs.github.com/actions/reference/workflow-commands-for-github-actions) such as `::error file=...,line=...::message`, which GitHub shows as annotations on the pull request diff. Property values escape `:` and `,`, and messages escape `%` and newlines.
- **Exit codes:** `0` means no errors (warnings are fine), `1` means at least one error, `2` means it couldn't run (bad config, missing path, unreadable or non-UTF-8 file).

## Tested against real templates

`crates/blade-lint/tests/corpus.rs` lints all 879 corpus files. Any error-severity finding (besides `syntax`, which `known-errors.txt` already covers) must be listed in `corpus/lint-known.txt` with a reason. That list is empty today. Warnings are counted, and every rule's warnings were read by hand when it was written. That review changed three rules:

- **`form-csrf`** flagged 6 BookStack forms whose token comes from an `@include`d partial. It now skips files that pull in markup from elsewhere.
- **`forelse`** flagged Filament's `@if (is_array($x))`, a type check where `@forelse` would be wrong. It now needs an emptiness check on the same collection.
- **`raw-echo`** now skips values that can't carry user input (`csrf_field()`, `$slot`, string literals). That took it from 181 to 132 findings.

The final review changed three more:

- **`forelse`** no longer fires on null-safe checks (`@if($x)`, `!empty($x)`, `filled($x)`): `@forelse` throws on `null`, so following the advice would add a crash.
- **`form-method`** and **`form-csrf`** skip forms submitted by JavaScript (`wire:submit`, `x-on:submit`, `@submit`).
- **`raw-echo`** skips `$attributes`: it's `Htmlable`, so `{{ }}` wouldn't escape it either.

Current counts: `raw-echo` 130, `forelse` 3, everything else 0.

## A parser fix found on the way

Planning a "deprecated syntax" rule for `{{{ $x }}}` turned up that Laravel 12 still compiles it, as an escaped echo, before regular `{{ }}`. The lexer was reading it as `{{` + `{ $x ` + `}}` + `}`. It now produces `(ECHO "{{{" " $x " "}}}")`, and `@{{{ ... }}}` is escaped text, as in Blade.

## Adding a rule

See "Adding a lint rule" in [CONTRIBUTING.md](../../CONTRIBUTING.md).
