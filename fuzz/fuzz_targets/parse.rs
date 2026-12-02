//! `cargo +nightly fuzz run parse`: any UTF-8 input must parse without panicking and
//! round-trip exactly.

#![no_main]

use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    if let Ok(text) = std::str::from_utf8(data) {
        let parse = blade_syntax::parse(text);
        assert_eq!(parse.syntax().to_string(), text);
    }
});
