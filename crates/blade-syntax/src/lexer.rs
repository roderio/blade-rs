//! Turns Blade source into a flat list of tokens. Concatenating the token texts
//! always gives back the original input exactly.

use crate::SyntaxKind;
use crate::blocks::is_known_directive;

pub(crate) fn lex(text: &str) -> Vec<(SyntaxKind, &str)> {
    let mut lexer = Lexer {
        src: text,
        pos: 0,
        text_start: 0,
        out: Vec::new(),
    };
    lexer.run();
    lexer.out
}

struct Lexer<'a> {
    src: &'a str,
    /// Byte offset of the next unread character. Always on a char boundary.
    pos: usize,
    /// Start of the pending `TEXT` run (equal to `pos` when nothing is pending).
    text_start: usize,
    out: Vec<(SyntaxKind, &'a str)>,
}

impl<'a> Lexer<'a> {
    fn run(&mut self) {
        while self.pos < self.src.len() {
            let rest = self.rest();
            if let Some(after) = rest.strip_prefix("{{--") {
                if let Some(end) = after.find("--}}") {
                    self.emit(SyntaxKind::COMMENT, 4 + end + 4);
                    continue;
                }
                // No closing `--}}`: Blade falls through to its echo pattern.
            }
            if rest.starts_with("@{{") && self.escaped(3, "}}")
                || rest.starts_with("@{!!") && self.escaped(4, "!!}")
            {
                continue;
            }
            if rest.starts_with('@') {
                self.at_sign();
            } else if rest.starts_with("<?=") || starts_with_php_open(rest) {
                self.php_tag();
            } else if rest.starts_with("{!!") {
                self.echo(
                    SyntaxKind::RAW_ECHO_OPEN,
                    3,
                    "!!}",
                    SyntaxKind::RAW_ECHO_CLOSE,
                );
            } else if rest.starts_with("{{") {
                self.echo(SyntaxKind::ECHO_OPEN, 2, "}}", SyntaxKind::ECHO_CLOSE);
            } else {
                self.bump_char();
            }
        }
        self.flush_text();
    }

    /// Handles an `@`. Mirrors Blade's `\B@(@?\w+(?:::\w+)?)([ \t]*)(\(...\))?`.
    fn at_sign(&mut self) {
        // `\B@`: an `@` right after a word character is text (e.g. an email address).
        let after_word = self.src[..self.pos]
            .chars()
            .next_back()
            .is_some_and(is_word_char);
        let rest = self.rest();
        let escaped = rest[1..].starts_with('@');
        let name_start = if escaped { 2 } else { 1 };
        let name_len = directive_name_len(&rest[name_start..]);
        if after_word || name_len == 0 {
            self.bump_char();
            return;
        }
        if escaped {
            // `@@if` prints a literal `@if`.
            self.emit(SyntaxKind::ESCAPED, name_start + name_len);
            return;
        }
        let name = &rest[1..1 + name_len];
        self.emit(SyntaxKind::DIRECTIVE_NAME, 1 + name_len);
        // Blade extracts these raw blocks with case-sensitive regexes before compiling
        // anything else, so their bodies are never treated as Blade.
        if name == "verbatim" {
            self.raw_body("@endverbatim", SyntaxKind::TEXT);
        } else if name == "php" && !self.rest().trim_start_matches([' ', '\t']).starts_with('(') {
            // `@php(...)` is the inline form. Blade's own regex would wrongly pair it
            // with a later `@endphp`; we treat it as a plain directive instead.
            self.raw_body("@endphp", SyntaxKind::PHP);
        } else {
            self.directive_args(is_known_directive(&name.to_ascii_lowercase()));
        }
    }

    /// Everything up to the first `closer` as one `kind` token, then the closer as a
    /// `DIRECTIVE_NAME`. Without a closer the body runs to the end of input.
    fn raw_body(&mut self, closer: &str, kind: SyntaxKind) {
        let found = self.rest().find(closer);
        let body_len = found.unwrap_or(self.rest().len());
        if body_len > 0 {
            self.emit(kind, body_len);
        }
        if found.is_some() {
            self.emit(SyntaxKind::DIRECTIVE_NAME, closer.len());
        }
    }

    /// Optional `[ \t]*(...)` after a directive name. Without a balanced `(...)`,
    /// nothing is consumed and the spaces stay part of the following text.
    ///
    /// Blade leaves unknown names (Twitter handles, Alpine events, custom directives we
    /// can't see) as text and still compiles echoes inside them. So for those we only
    /// take a short, same-line `(...)` with no echo in it, and never report errors.
    fn directive_args(&mut self, known: bool) {
        let rest = self.rest();
        let spaces = rest.len() - rest.trim_start_matches([' ', '\t']).len();
        if !rest[spaces..].starts_with('(') {
            return;
        }
        let args_len = if known {
            balanced_args_len(&rest[spaces..])
        } else {
            unknown_args_len(&rest[spaces..])
        };
        if let Some(args_len) = args_len {
            if spaces > 0 {
                self.emit(SyntaxKind::WHITESPACE, spaces);
            }
            self.emit(SyntaxKind::DIRECTIVE_ARGS, args_len);
        }
    }

    /// `<?php ... ?>` or `<?= ... ?>`. Blade never compiles inside these. PHP allows the
    /// closing `?>` to be omitted at the end of a file, so the body may run to the end.
    fn php_tag(&mut self) {
        let open_len = if self.rest().starts_with("<?=") { 3 } else { 5 };
        self.emit(SyntaxKind::PHP_OPEN, open_len);
        let body_len = self.rest().find("?>").unwrap_or(self.rest().len());
        if body_len > 0 {
            self.emit(SyntaxKind::PHP, body_len);
        }
        if self.rest().starts_with("?>") {
            self.emit(SyntaxKind::PHP_CLOSE, 2);
        }
    }

    fn rest(&self) -> &'a str {
        &self.src[self.pos..]
    }

    /// `@{{ ... }}` or `@{!! ... !!}`: one `ESCAPED` token if the closer exists.
    fn escaped(&mut self, open_len: usize, close: &str) -> bool {
        match self.rest()[open_len..].find(close) {
            Some(end) => {
                self.emit(SyntaxKind::ESCAPED, open_len + end + close.len());
                true
            }
            None => false,
        }
    }

    /// An echo: opener, PHP content up to the first closer, closer (if any).
    fn echo(&mut self, open: SyntaxKind, open_len: usize, close: &str, close_kind: SyntaxKind) {
        self.emit(open, open_len);
        let content_len = self.rest().find(close).unwrap_or(self.rest().len());
        if content_len > 0 {
            self.emit(SyntaxKind::PHP, content_len);
        }
        if self.rest().starts_with(close) {
            self.emit(close_kind, close.len());
        }
    }

    /// Add the next character to the pending `TEXT` run.
    fn bump_char(&mut self) {
        let len = self.rest().chars().next().map_or(0, char::len_utf8);
        self.pos += len;
    }

    fn flush_text(&mut self) {
        if self.text_start < self.pos {
            self.out
                .push((SyntaxKind::TEXT, &self.src[self.text_start..self.pos]));
        }
        self.text_start = self.pos;
    }

    fn emit(&mut self, kind: SyntaxKind, len: usize) {
        self.flush_text();
        self.out.push((kind, &self.src[self.pos..self.pos + len]));
        self.pos += len;
        self.text_start = self.pos;
    }
}

/// ASCII `\w`, as in Blade's (non-Unicode) PCRE patterns.
fn is_word_char(c: char) -> bool {
    c.is_ascii_alphanumeric() || c == '_'
}

fn word_len(s: &str) -> usize {
    s.len() - s.trim_start_matches(is_word_char).len()
}

/// Length of `\w+(?:::\w+)?` at the start of `s`, or 0.
fn directive_name_len(s: &str) -> usize {
    let first = word_len(s);
    if first == 0 {
        return 0;
    }
    match s[first..].strip_prefix("::").map(word_len) {
        Some(second) if second > 0 => first + 2 + second,
        _ => first,
    }
}

/// `s` starts with `(`. Returns the length up to and including the matching `)`,
/// ignoring parentheses inside PHP `'...'` and `"..."` strings. `None` if unbalanced.
fn balanced_args_len(s: &str) -> Option<usize> {
    let bytes = s.as_bytes();
    let mut depth = 0usize;
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            b'(' => depth += 1,
            b')' => {
                depth -= 1;
                if depth == 0 {
                    return Some(i + 1);
                }
            }
            quote @ (b'\'' | b'"') => {
                i += 1;
                while i < bytes.len() && bytes[i] != quote {
                    if bytes[i] == b'\\' {
                        i += 1;
                    }
                    i += 1;
                }
            }
            _ => {}
        }
        i += 1;
    }
    None
}

/// For unknown directive names: `s` starts with `(`. Plain parenthesis matching (as
/// Blade's own regex does, without string awareness), giving up at a newline or an
/// echo/comment opener so real Blade after a stray `@word (` is never swallowed.
fn unknown_args_len(s: &str) -> Option<usize> {
    let mut depth = 0usize;
    for (i, b) in s.bytes().enumerate() {
        match b {
            b'(' => depth += 1,
            b')' => {
                depth -= 1;
                if depth == 0 {
                    return Some(i + 1);
                }
            }
            b'\n' => return None,
            b'{' if s[i..].starts_with("{{") || s[i..].starts_with("{!!") => return None,
            _ => {}
        }
    }
    None
}

/// `<?php` must be followed by whitespace or the end of input to open a PHP tag.
fn starts_with_php_open(s: &str) -> bool {
    s.strip_prefix("<?php")
        .is_some_and(|after| after.is_empty() || after.starts_with(char::is_whitespace))
}

#[cfg(test)]
mod tests {
    use super::*;
    use SyntaxKind::*;

    fn toks(t: &str) -> Vec<(SyntaxKind, &str)> {
        let tokens = lex(t);
        assert_eq!(
            tokens.iter().map(|(_, s)| *s).collect::<String>(),
            t,
            "lexing must be lossless"
        );
        tokens
    }

    #[test]
    fn lex_plain_text() {
        assert_eq!(toks("<p>hi</p>"), [(TEXT, "<p>hi</p>")]);
    }

    #[test]
    fn lex_echo() {
        assert_eq!(
            toks("a{{ $x }}b"),
            [
                (TEXT, "a"),
                (ECHO_OPEN, "{{"),
                (PHP, " $x "),
                (ECHO_CLOSE, "}}"),
                (TEXT, "b")
            ]
        );
    }

    #[test]
    fn lex_raw_echo() {
        assert_eq!(
            toks("{!! $h !!}"),
            [
                (RAW_ECHO_OPEN, "{!!"),
                (PHP, " $h "),
                (RAW_ECHO_CLOSE, "!!}")
            ]
        );
    }

    #[test]
    fn lex_comment_hides_blade() {
        let t = "{{-- {{ $x }} @if --}}";
        assert_eq!(toks(t), [(COMMENT, t)]);
    }

    #[test]
    fn lex_escaped_echo() {
        assert_eq!(toks("@{{ $x }}"), [(ESCAPED, "@{{ $x }}")]);
    }

    #[test]
    fn lex_echo_ends_at_first_close() {
        assert_eq!(
            toks("{{ '}}' }}"),
            [
                (ECHO_OPEN, "{{"),
                (PHP, " '"),
                (ECHO_CLOSE, "}}"),
                (TEXT, "' }}")
            ]
        );
    }

    #[test]
    fn lex_unterminated_echo() {
        assert_eq!(toks("{{ $x"), [(ECHO_OPEN, "{{"), (PHP, " $x")]);
    }

    // Blade tries its comment pattern first; when that fails it falls through to the
    // echo pattern, so an unclosed comment is lexed (and later reported) as an echo.
    #[test]
    fn lex_unterminated_comment_falls_back_to_echo() {
        assert_eq!(toks("{{-- x"), [(ECHO_OPEN, "{{"), (PHP, "-- x")]);
        assert_eq!(
            toks("{{-- x }}"),
            [(ECHO_OPEN, "{{"), (PHP, "-- x "), (ECHO_CLOSE, "}}")]
        );
    }

    #[test]
    fn lex_directive_without_args() {
        assert_eq!(toks("@csrf"), [(DIRECTIVE_NAME, "@csrf")]);
    }

    #[test]
    fn lex_directive_with_args_and_space() {
        assert_eq!(
            toks("@if ($a)"),
            [
                (DIRECTIVE_NAME, "@if"),
                (WHITESPACE, " "),
                (DIRECTIVE_ARGS, "($a)")
            ]
        );
    }

    #[test]
    fn lex_args_nested_parens() {
        assert_eq!(
            toks("@if(count($a) > 1)x"),
            [
                (DIRECTIVE_NAME, "@if"),
                (DIRECTIVE_ARGS, "(count($a) > 1)"),
                (TEXT, "x")
            ]
        );
    }

    #[test]
    fn lex_args_ignore_parens_in_strings() {
        assert_eq!(
            toks(r#"@if($x === ')' && $y == "(\"(")"#),
            [
                (DIRECTIVE_NAME, "@if"),
                (DIRECTIVE_ARGS, r#"($x === ')' && $y == "(\"(")"#)
            ]
        );
    }

    #[test]
    fn lex_at_after_word_char_is_text() {
        assert_eq!(
            toks("mail support@laravel.com"),
            [(TEXT, "mail support@laravel.com")]
        );
    }

    #[test]
    fn lex_escaped_directive() {
        assert_eq!(toks("@@if"), [(ESCAPED, "@@if")]);
    }

    #[test]
    fn lex_double_colon_name() {
        assert_eq!(toks("@foo::bar"), [(DIRECTIVE_NAME, "@foo::bar")]);
    }

    #[test]
    fn lex_unbalanced_args_are_text() {
        assert_eq!(toks("@if($a"), [(DIRECTIVE_NAME, "@if"), (TEXT, "($a")]);
    }

    #[test]
    fn lex_space_without_args_is_text() {
        assert_eq!(
            toks("@else <b>"),
            [(DIRECTIVE_NAME, "@else"), (TEXT, " <b>")]
        );
    }

    #[test]
    fn lex_php_tag() {
        assert_eq!(
            toks("<?php echo 1; ?>"),
            [(PHP_OPEN, "<?php"), (PHP, " echo 1; "), (PHP_CLOSE, "?>")]
        );
    }

    #[test]
    fn lex_lone_at_is_text() {
        assert_eq!(toks("@ x @"), [(TEXT, "@ x @")]);
    }

    #[test]
    fn lex_verbatim_body_is_raw() {
        assert_eq!(
            toks("@verbatim {{ $x }} @if @endverbatim"),
            [
                (DIRECTIVE_NAME, "@verbatim"),
                (TEXT, " {{ $x }} @if "),
                (DIRECTIVE_NAME, "@endverbatim")
            ]
        );
    }

    #[test]
    fn lex_php_block_body_is_raw() {
        assert_eq!(
            toks("@php $a = '{{'; @endphp"),
            [
                (DIRECTIVE_NAME, "@php"),
                (PHP, " $a = '{{'; "),
                (DIRECTIVE_NAME, "@endphp")
            ]
        );
    }

    #[test]
    fn lex_inline_php_has_args() {
        assert_eq!(
            toks("@php($a = 1)"),
            [(DIRECTIVE_NAME, "@php"), (DIRECTIVE_ARGS, "($a = 1)")]
        );
    }

    #[test]
    fn lex_unclosed_verbatim_runs_to_end() {
        assert_eq!(
            toks("@verbatim {{ x"),
            [(DIRECTIVE_NAME, "@verbatim"), (TEXT, " {{ x")]
        );
    }

    // Blade finds these two blocks with case-sensitive regexes.
    #[test]
    fn lex_uppercase_verbatim_is_an_ordinary_directive() {
        assert_eq!(
            toks("@VERBATIM {{ x }}"),
            [
                (DIRECTIVE_NAME, "@VERBATIM"),
                (TEXT, " "),
                (ECHO_OPEN, "{{"),
                (PHP, " x "),
                (ECHO_CLOSE, "}}")
            ]
        );
    }
}
