# blade-rs

A fast, Node-free parser, linter and formatter for Laravel Blade templates, written in Rust.

> **Status: early development.** Nothing is usable yet. Watch the repo or follow the devlog to see it come together.

## Planned

- `blade lint`: catch unclosed directives, mismatched sections, unsafe `{!! !!}` output and more
- `blade fmt`: format Blade templates with no Node or Prettier dependency
- `blade-syntax`: a reusable, lossless Blade parser crate that other tools can embed

## License

Licensed under either of

- Apache License, Version 2.0 ([LICENSE-APACHE](LICENSE-APACHE))
- MIT license ([LICENSE-MIT](LICENSE-MIT))

at your option.

Unless you explicitly state otherwise, any contribution intentionally submitted for inclusion in this project by you, as defined in the Apache-2.0 license, shall be dual licensed as above, without any additional terms or conditions.
