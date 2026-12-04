# Contributing to blade-rs

Thanks for helping! This project is early, so issues and small PRs are the most useful contributions right now.

## Getting started

You need a recent stable Rust toolchain (the minimum supported version is 1.85).

```sh
cargo build --workspace
cargo test --workspace
cargo fmt --all
cargo clippy --workspace --all-targets -- -D warnings
```

CI runs those last three on Linux, macOS and Windows, so run them before opening a PR.

## The real-world corpus

Parser and formatter changes are tested against real Blade templates from open-source Laravel projects. The templates aren't committed. They're fetched at pinned commits:

```sh
cargo xtask corpus          # fetch or refresh the corpus into corpus/files/
cargo xtask corpus --stats  # count what you have
```

See [corpus/README.md](corpus/README.md) for how to add a source.

## Adding a block directive

If the parser doesn't pair a block directive (say, one added in a new Laravel or Livewire release):

1. Add a line to `BLOCKS` in [crates/blade-syntax/src/blocks.rs](crates/blade-syntax/src/blocks.rs).
2. Add a test to [crates/blade-syntax/tests/blocks.rs](crates/blade-syntax/tests/blocks.rs).

[docs/how-it-works/02-parser.md](docs/how-it-works/02-parser.md) explains how pairing works.

## Proposing a lint rule

Open a **Lint rule** issue first, before writing code. Include:

- a Blade snippet the rule should flag
- the fixed version of that snippet
- why it matters (a bug, a security risk, a deprecation)

New lint rules are a great first contribution. Look for issues labelled `good first issue`.

## Adding a lint rule

1. Write the check in a module under [crates/blade-lint/src/rules/](crates/blade-lint/src/rules/): a `fn(&Ctx, &mut Vec<Finding>)`. Look at `echo.rs` for a small example.
2. Add a `Rule` entry to `RULES` in [rules/mod.rs](crates/blade-lint/src/rules/mod.rs), with an id, a default severity and a one-line summary. Use `Error` only for things that are always a bug.
3. Add a test to [crates/blade-lint/tests/rules.rs](crates/blade-lint/tests/rules.rs) showing what it flags and the look-alikes it leaves alone.
4. Document it in [docs/lint-rules.md](docs/lint-rules.md) with a bad and a good example.
5. Fetch the corpus (`cargo xtask corpus`) and run `cargo test -p blade-lint --test corpus -- --nocapture`. Read what the rule reports on real projects. A false positive there is a bug in the rule.

[docs/how-it-works/04-linter.md](docs/how-it-works/04-linter.md) explains how rules are run.

## Working on the formatter

The formatter is in [crates/blade-fmt](crates/blade-fmt); [docs/how-it-works/06-formatter.md](docs/how-it-works/06-formatter.md) explains its rules. Before sending a change:

1. `cargo test -p blade-fmt` (unit tests, including idempotency on every input).
2. With the corpus fetched: `cargo test --release -p blade-fmt --test corpus -- --nocapture`. It must report 0 unsafe skips and 0 not idempotent.
3. The render check, which needs PHP 8.2+ and Composer: `composer install --working-dir tests/render`, `cargo build -p blade-cli`, then `php tests/render/render.php target/debug/blade`. Add a fixture to `tests/render/fixtures/` for anything new the formatter changes.

## Working on the playground

The browser playground lives in [playground/](playground/) and [crates/blade-wasm](crates/blade-wasm). Build it with `cargo xtask playground` (it tells you which `wasm-bindgen-cli` version to install), then serve `playground/` with any static server, for example `python -m http.server --directory playground`. [docs/how-it-works/05-distribution.md](docs/how-it-works/05-distribution.md) explains how it fits together.

## Pull requests

- Every PR needs tests. Bug fixes need a test that fails without the fix.
- Keep PRs small and focused. One rule or one fix per PR is ideal.
- Use [Conventional Commits](https://www.conventionalcommits.org/) for commit messages (`feat:`, `fix:`, `docs:`, `test:`, `chore:`).

By contributing, you agree that your contributions are dual licensed under MIT OR Apache-2.0, as described in the [README](README.md#license).

## Code of conduct

This project follows the [Contributor Covenant](CODE_OF_CONDUCT.md).
