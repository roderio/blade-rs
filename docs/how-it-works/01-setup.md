# How it works: project setup (Step 1)

This note explains everything Step 1 added, so you can answer any question about it in a review.

## Workspace layout

```
Cargo.toml              workspace: shared version, edition 2024, MSRV 1.85, license, publish = false
crates/blade-syntax/    the future parser crate (empty for now)
crates/blade-cli/       the `blade` binary (only `--version` so far)
xtask/                  developer tasks, run with `cargo xtask ...`
corpus/                 real-world Blade templates for testing (fetched, not committed)
.github/                CI, issue forms, PR template
```

- **Why a workspace?** The parser, linter, formatter, CLI and WASM build will be separate crates that share one version. Other tools (Mago, Pun) can then depend on `blade-syntax` alone.
- **Why `publish = false`?** It stops anything reaching crates.io by accident before Launch 1.
- **What is `xtask`?** The standard Rust pattern for project scripts written in Rust instead of shell. That way they work the same on Windows, macOS and Linux. `.cargo/config.toml` defines the `cargo xtask` alias.

## CI (`.github/workflows/ci.yml`)

Runs on every push to `main` and on every PR:

- `check` on Linux, macOS and Windows: `cargo fmt --check`, `clippy -D warnings` (warnings fail the build), `cargo test`.
- `msrv`: `cargo check` on Rust 1.85, the oldest version we promise to support. If a dependency raises its own minimum Rust version, this job catches it.

## The corpus

Hand-written test cases only cover what we think of. The corpus covers what Laravel developers actually write: 879 Blade files from 8 MIT-licensed projects (Laravel framework views, Breeze, Jetstream, Pulse, Filament, Livewire, BookStack, laravel.io).

**Why it isn't committed:** committing other projects' files means carrying their licenses inside our repo and bloating its history. Instead, `corpus/sources.toml` pins each repo to an exact commit, so everyone fetches identical files.

**How `cargo xtask corpus` works:**

1. `sources.rs` loads `sources.toml` and rejects bad entries before any network work: unknown license, a short SHA, duplicate names, or an empty include list.
2. `fetch.rs` clones each repo into `corpus/.cache/<name>`. It downloads only the folders listed under `include` (partial clone plus sparse checkout) and checks out the pinned commit. Re-running reuses the clone.
3. `collect.rs` clears `corpus/files/<name>/` and copies every `*.blade.php` file there, keeping its relative path. It fails if it finds zero files, which usually means upstream moved its views.

## Line endings (the one subtle part)

Later, the parser must reproduce input byte for byte, so the corpus has to contain exactly what upstream committed. Two things can silently change bytes on Windows:

1. Your global git setting `core.autocrlf=true`. The clone turns it off for corpus repos.
2. **Upstream `.gitattributes`.** BookStack's `* text=auto` made git write CRLF on Windows even with autocrlf off. That affected 561 files. The fix is `fetch.rs` writing `.git/info/attributes` with `* -text ...`, which takes priority over a repo's own attributes and disables every conversion. The test `checkout_ignores_upstream_line_ending_attributes` locks this in. It builds a tiny local repo that forces CRLF and checks the bytes stay LF.

The check used to prove it: every fetched file's `git hash-object` matched the upstream blob hash (879/879). One file is genuinely CRLF upstream, which makes it a good test case.

Our own repo uses `.gitattributes` with `* text=auto eol=lf` (so checkouts match CI everywhere) and `*.blade.php -text` (so Blade test fixtures are never converted).

## Adding a corpus source

See [corpus/README.md](../../corpus/README.md). In short: allowed license, full SHA, include dirs, then run `cargo xtask corpus`.
