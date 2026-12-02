# blade-lint

Lint rules for [Laravel Blade](https://laravel.com/docs/blade) templates, built on [`blade-syntax`](https://crates.io/crates/blade-syntax). This is the library behind the `blade lint` command.

```rust
use blade_lint::{Config, Level, lint};

let mut config = Config::default();
config.set("raw-echo", Level::Off).unwrap();

for d in lint(r#"<form method="PUT">"#, &config) {
    println!("{}[{}] {} at {:?}", d.severity, d.rule, d.message, d.range);
}
// error[form-method] browsers send method="PUT" as GET; use method="POST" with @method('PUT') at 6..18
```

`lint` does no I/O, so it runs anywhere, including WebAssembly. Ranges are byte offsets. Use `LineIndex` to turn them into line and column numbers.

The rules: [docs/lint-rules.md](https://github.com/roderio/blade-rs/blob/main/docs/lint-rules.md).

To use it from the command line, install [`blade-cli`](https://crates.io/crates/blade-cli).

## License

MIT or Apache-2.0, at your option.
