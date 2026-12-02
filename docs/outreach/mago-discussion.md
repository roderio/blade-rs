# Draft: GitHub Discussion on carthage-software/mago

> Not posted. Edit it into your own words before posting it from your account.
> Suggested category: Ideas (or General if there's no Ideas category).

---

**Title:** Blade templates: would a shared Rust parser be useful to Mago?

Hi! I'm starting [blade-rs](https://github.com/roderio/blade-rs), a Rust parser, linter and formatter for Laravel Blade templates. Right now, formatting Blade means pulling in Node and Prettier, and Mago is exactly the kind of tool I'd love to stop needing that for.

The syntax tree design isn't settled yet, so this is the cheapest moment for me to ask:

1. **Would Mago ever want to lint or format `.blade.php` files?** If so, I'd much rather build the parser so you could embed it than end up with two incompatible ones. Are there conventions in Mago's syntax trees (arenas, spans, how trivia is stored) that a Blade parser should follow to be easy to plug in?
2. **Embedded PHP.** Blade is full of PHP fragments (`{{ $x }}`, `@if (...)`, `@php` blocks). Could Mago's parser and formatter crates be used to handle those fragments, or are they not meant to be used as libraries?
3. **Laravel-specific rules.** If there's interest in Blade lint rules (unclosed directives, unescaped `{!! !!}` output and so on), where would you want that line drawn between the two projects?

No expectations. Even a "not interested" helps me design this properly. Thanks for building Mago!
