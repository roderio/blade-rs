# GitHub Discussion on carthage-software/mago

Not posted yet. Post it in Mago's Discussions (Ideas, or General if there's no Ideas category). It's a question for the maintainers, not an announcement, so keep it short and don't link it from the launch posts.

---

**Title:** Blade templates: would a Rust Blade parser be useful to Mago?

Hi! I've released blade-rs, a parser and linter for Laravel Blade templates written in Rust (https://github.com/roderio/blade-rs). The parser is a separate crate, `blade-syntax`. It produces a lossless rowan tree of Blade's directives, echoes and the HTML tags around them, and is tested against 879 real templates.

As far as I can tell Mago doesn't handle Blade yet, so I wanted to ask before going further:

1. Would Mago ever want to lint or format `.blade.php` files? If so, I'd rather adapt `blade-syntax` to be easy for you to embed than have two parsers. Is there anything about its API or tree shape that would get in the way?
2. Blade is full of PHP fragments (`{{ $x }}`, directive arguments, `@php` blocks). Right now my parser keeps them as opaque text. Are Mago's parser and formatter crates meant to be used as libraries for fragments like these, so the formatter I'm starting next could format the PHP inside Blade?

No expectations at all. A "not for us" is useful to know too. Thanks for building Mago!
