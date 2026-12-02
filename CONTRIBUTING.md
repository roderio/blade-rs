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

## Pull requests

- Every PR needs tests. Bug fixes need a test that fails without the fix.
- Keep PRs small and focused. One rule or one fix per PR is ideal.
- Use [Conventional Commits](https://www.conventionalcommits.org/) for commit messages (`feat:`, `fix:`, `docs:`, `test:`, `chore:`).

By contributing, you agree that your contributions are dual licensed under MIT OR Apache-2.0, as described in the [README](README.md#license).

## Code of conduct

This project follows the [Contributor Covenant](CODE_OF_CONDUCT.md).
