# blade-rs

A fast, Node-free parser, linter and formatter for Laravel Blade templates, written in Rust.

> **Status: early development.** `blade lint` works and is tested against 879 real-world templates. Prebuilt binaries (Composer, npm, Homebrew) and a browser playground are next, then `blade fmt`. Until then, build from source with `cargo install --path crates/blade-cli`.

## `blade lint`

```console
$ blade lint resources/views
resources/views/posts/edit.blade.php:4:11: error[form-method]: browsers send method="PUT" as GET; use method="POST" with @method('PUT')
  |
4 |     <form method="PUT" action="{{ route('posts.update', $post) }}">
  |           ^^^^^^^^^^^^

1 error in 23 files
```

It finds problems Blade only reveals when a page breaks: unclosed `@if`/`@foreach`/`@section`, `{{ }}` with nothing in it, forms that browsers send with the wrong method or without a CSRF token, unescaped `{!! !!}` output, and more. See [all rules](docs/lint-rules.md).

- Lints every `*.blade.php` under the given paths (default: `.`), skipping `.gitignore`d and hidden directories.
- `--format human` (default), `json`, or `github` (annotations on pull requests in GitHub Actions).
- Exits with `1` if there are errors, `0` if there are only warnings.
- Configure rules in `blade.toml`:

  ```toml
  [lint.rules]
  raw-echo = "off"   # "error", "warning" or "off"
  ```

- Silence one line with `{{-- blade-lint-ignore-next-line raw-echo --}}` above it.

## Planned

- `blade fmt`: format Blade templates with no Node or Prettier dependency
- Prebuilt binaries via Composer, npm, Homebrew and a GitHub Action
- `blade-syntax`: a reusable, lossless Blade parser crate that other tools can embed

## License

Licensed under either of

- Apache License, Version 2.0 ([LICENSE-APACHE](LICENSE-APACHE))
- MIT license ([LICENSE-MIT](LICENSE-MIT))

at your option.

Unless you explicitly state otherwise, any contribution intentionally submitted for inclusion in this project by you, as defined in the Apache-2.0 license, shall be dual licensed as above, without any additional terms or conditions.
