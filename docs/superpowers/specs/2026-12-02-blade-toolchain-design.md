# Plan: A Rust-native Blade toolchain (parser + linter + formatter)

## Context

The user wants an open-source GitHub project that earns them **standing in a community**, along with stars and a repeatable way to keep growing their reputation. They can maintain **PHP/Laravel and Rust** and can give it **10–20 hours a week**. They have no specific pain point of their own, so we researched gaps (Dec 2026):

- Laravel now ships a first-party language server (Laravel LSP, Laracon US 2026), so editor tooling is taken.
- Claude/AI skill packs for Laravel are crowded (Boost, laravel/mcp and many low-star community packs).
- The Rust PHP toolchains **Mago** and **Pun** are gaining traction but handle `.php` files, not Blade.
- Every Blade formatter today needs Node (shufo/blade-formatter, prettier-plugin-blade). No Rust crate parses real Laravel Blade.

**Chosen direction:** a fast, single-binary, Node-free Blade **parser + linter + formatter** written in Rust. The parser is published as a reusable crate that Mago and Pun could embed. This sits where few people work (Laravel + Rust), and it builds standing through hard, visible work and collaboration with known maintainers.

Working name: `blade-rs` (binary `blade`). The final name will be checked for availability on crates.io, Packagist, npm and GitHub (see Step 1).

## Approaches considered

| Approach | Trade-off | Decision |
|---|---|---|
| **Rust Blade toolchain** | Hard to build (Blade mixes HTML, PHP and directives), but nobody has filled the gap, it uses both of the user's skills, and it opens a path to Mago/Pun collaboration. Stars grow steadily. | **Picked** |
| Laravel TUI dashboard (logs, jobs, routes) | Fastest stars (GIF-friendly), but earns less deep respect, and Laravel Pail already covers part of it | Rejected |
| ext-php-rs extension (e.g. vector search for laravel/ai) | Impressive, but installing PHP extensions is a hassle for users, so adoption is slow | Rejected |

## Goals / non-goals / anti-goals

- **Goals:** correct on real-world Blade; formatting that is idempotent (formatting twice gives the same result); much faster than the Node formatters; installs in one command from Composer, npm, Cargo or Homebrew; a parser crate clean enough for other tools to embed.
- **Non-goals (v1):** static type analysis of PHP inside Blade, language-server features (Laravel LSP owns those), Alpine/JS formatting inside `x-data` beyond leaving it untouched.
- **Anti-goals:** a formatter that ever changes rendered output (it must never change meaning); fake growth (buying stars, star-for-star exchanges, spam), which destroys reputation; shipping code the user can't explain in a PR review.

## Architecture

Cargo workspace:

```
crates/
  blade-syntax/   lossless lexer + parser -> concrete syntax tree (keeps whitespace and comments)
  blade-fmt/      formatter built on blade-syntax
  blade-lint/     rule engine + rules built on blade-syntax
  blade-cli/      `blade fmt [--check]`, `blade lint`, `blade.toml` config
  blade-wasm/     wasm build for the browser playground
packages/
  composer/       Packagist wrapper that downloads the right prebuilt binary (Pun/Mago-style)
  npm/            npm wrapper + prettier-plugin shim (lets existing Prettier users switch)
```

Key technical decisions:
- **Lossless syntax tree.** The tree keeps all whitespace and comments (rowan-style), so the formatter, linter and future upstream users share one tree.
- **Embedded PHP** (`{{ }}`, `{!! !!}`, `@php`, directive arguments) is captured as opaque spans in v0.1. In v0.2, try formatting it through Mago's published formatter crates. This is the planned collaboration point with Mago.
- **HTML handling:** a tolerant tag-level parser (tags, attributes, components `<x-foo>`, `<livewire:foo>`, slots). Blade directives can split HTML tags in half, so the tree must represent partial tags rather than reject them.
- **Formatter safety:** test that the HTML Blade renders is the same before and after formatting, or fall back to leaving that region as written.

### Calls made after review (Claude's, open to correction)
- **Formatter safety is rule-based, not rendering-based.** The binary can't render Blade. It never touches whitespace-sensitive regions (`<pre>`, `<textarea>`, `<script>`, `<style>`, `@verbatim`, inline text runs) and only changes whitespace between block-level elements and directives. CI also renders a small hand-written fixture Laravel app before and after formatting and compares the HTML after normalizing whitespace. That check runs on the fixture app only, not the whole corpus.
- **Own style, not byte-compatible with blade-formatter.** The style stays close to blade-formatter's defaults where that's cheap, but output is not identical, and the README says so. The npm package is a plain binary wrapper. A Prettier plugin shim is deferred until users ask for one.
- **Mago/Pun embedding is a hope, not a hard rule.** Open a discussion with the Mago maintainers in **week 1**, before the tree design is fixed. If they want to embed it, match their conventions. If not, use a rowan-style tree with a stable public API.

## Milestones (about 15 h/week)

1. **Step 1 (week 1): Setup.** Open the Mago discussion. Pick a name and confirm it's free on crates.io, Packagist, npm and GitHub. Create the repo (MIT/Apache-2.0 dual license, the Rust norm), CI (fmt, clippy, tests, Windows/macOS/Linux), a CONTRIBUTING guide and issue templates. Build a **real-world corpus** by collecting Blade files from permissively licensed projects (Laravel starter kits, Filament, Livewire examples, Jetstream/Breeze), with licenses recorded.
2. **Steps 2–3 (weeks 2–6): `blade-syntax` v0.1.** Lexer and parser for all built-in directives, custom directives, echoes, comments, `@verbatim`, components and slots. Tests: snapshot tests (insta), round-trip (parse → print is byte-identical) over the whole corpus, and fuzzing (cargo-fuzz) for panics.
3. **Step 4 (weeks 6–8): `blade lint` v0.1.** 8–10 high-value rules: unclosed or mismatched directives, `@endsection` without `@section`, raw `{!! !!}` output (XSS warning), duplicate `@props`, deprecated directives, empty `@foreach` without `@forelse`. Output is human-readable plus JSON and GitHub annotations.
4. **Week 8: Distribution + Launch 1 (v0.1: parser + linter).** Prebuilt binaries via cargo-dist, plus Composer, npm and Homebrew wrappers, a GitHub Action (`blade lint`), and a **WASM playground** on GitHub Pages that shows the syntax tree and lint results. Launch through the playbook below, framed as "formatter coming next" so the audience follows along.
5. **Weeks 9–13: `blade fmt` (v0.2).** Indent directives and HTML together, normalize echo spacing, wrap attributes, following the safety rules above. Launch feedback from v0.1 decides what to fix first. Must be idempotent on 100% of the corpus and pass the fixture-app output check. Benchmark against blade-formatter on the corpus. Add `blade fmt --check` to the GitHub Action and the playground.
6. **Weeks 13–14: Launch 2 (v0.2: formatter).** Second round through the playbook, led by the benchmark ("Format Blade without Node, Nx faster"). **The formatter ships only once it's safe. If it isn't ready, the date moves, not the quality bar.**
7. **After launch:** editor format-on-save docs (VS Code, Zed, Neovim via conform.nvim), and formatting embedded PHP with Mago's crates if the week-1 discussion went well.

## Reputation playbook (the "ways to get more")

**Before launch**
- README that sells in 10 seconds: a one-line pitch, a GIF, a benchmark table ("formats 1,000 templates in X ms vs Y s"), install commands for every package manager, and a playground link.
- Seed 10–15 `good first issue` items (new lint rules are ideal) so contributors can start on day one.
- Start a devlog on dev.to, a personal blog or Bluesky/X: "Writing a Blade parser in Rust", part 1 of N. Building in public grows an audience before launch.

**Each launch week (Launch 1 and Launch 2)** (stagger these, one channel a day. Save Show HN for Launch 2, which has the stronger benchmark story)
- Submit to **Laravel News** (submission form) and **Laravel Daily**, and post on r/laravel and Laracasts forum.
- Post on r/rust and submit to **This Week in Rust**.
- Post a Show HN with the benchmark and the playground.
- Post on X/Bluesky, tagging the Laravel and Rust communities. Ask Mago/Pun maintainers for feedback, not promotion.

**Ongoing**
- Releases on a steady schedule (every 2–4 weeks) with good changelogs. Each release is a reason to post again.
- Answer issues within 48 hours. Responsiveness is the reputation.
- Contribute upstream to Mago/Pun (Blade support), which gets your name in front of their users.
- Submit talks: Laravel meetups, then Laravel Live / Laracon CFPs ("What I learned parsing Blade in Rust"), plus Rust meetups.
- Put the project on your GitHub profile README. Open GitHub Sponsors once you have users.
- Write follow-up posts: a fuzzing story, a formatter-design deep dive, benchmarks.

**What not to do:** buy stars, run star-exchange groups, mass-tag people, or open issues/PRs on other repos just to advertise. Each of these gets noticed and costs exactly the standing the user wants.

## Working agreement

The user maintains this long-term, so they need to own the code. Claude builds in small, reviewed PR-sized steps, and the user reviews and merges each one. Each milestone ends with a short "how this works" note in `docs/` so the user can defend any line in review.

## Execution note

Implementation starts in this empty folder (`C:\Users\RoderioPC\Desktop\Projects\lovabye`, or a new folder named after the project). The design is saved to `docs/superpowers/specs/2026-12-02-blade-toolchain-design.md`, and a step-by-step implementation plan is written for Step 1 before any code. Creating the GitHub repo and anything public (posting, publishing packages) waits for the user's explicit OK each time.

## Left to the builder

Exact lint rule list and severities, `blade.toml` option names, formatter line width default (suggest 120 to match Pint), crate internals, and the choice of parser technique (hand-written recursive descent is suggested).

## Verification

- `cargo test --workspace` (snapshots + unit), round-trip test over the full corpus (byte-identical), idempotency test (`fmt(fmt(x)) == fmt(x)`) over the corpus, and output-equivalence check on rendered HTML for a sample using a small Laravel app in CI.
- `cargo fuzz` runs with no panics for a set duration in CI (nightly job).
- Benchmark script (hyperfine) against blade-formatter, with results committed to the README.
- Manual: run `blade fmt` and `blade lint` on a fresh Laravel starter kit, then open the playground in the browser pane and format a sample.
