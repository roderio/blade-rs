//! Turns Blade source into a flat list of tokens. Concatenating the token texts
//! always gives back the original input exactly.

use crate::SyntaxKind;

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
            if rest.starts_with("{!!") {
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
}
