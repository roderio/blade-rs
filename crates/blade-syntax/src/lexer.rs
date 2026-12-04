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
        mode: Mode::Text,
        raw_after: None,
    };
    lexer.run();
    lexer.out
}

/// Where the lexer is in the HTML. Blade constructs are recognised in every mode.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Mode {
    /// Between tags.
    Text,
    /// Inside `<name ...` or `</name ...`, before its `>`.
    Tag,
    /// Inside a quoted attribute value; the byte is the quote that ends it.
    Quoted(u8),
    /// Inside `<script>`, `<style>`, `<textarea>` or `<title>`: no tags until the
    /// matching end tag.
    RawText(&'static str),
    /// Inside `<!-- ... -->`. Blade still compiles here, so this isn't one token.
    HtmlComment,
}

/// Elements whose content is raw text: a `<` inside them never starts a tag.
const RAW_TEXT_ELEMENTS: [&str; 4] = ["script", "style", "textarea", "title"];

struct Lexer<'a> {
    src: &'a str,
    /// Byte offset of the next unread character. Always on a char boundary.
    pos: usize,
    /// Start of the pending `TEXT` run (equal to `pos` when nothing is pending).
    text_start: usize,
    out: Vec<(SyntaxKind, &'a str)>,
    mode: Mode,
    /// For the start tag being lexed: the raw-text element it opens, if any.
    raw_after: Option<&'static str>,
}

impl<'a> Lexer<'a> {
    fn run(&mut self) {
        while self.pos < self.src.len() {
            if self.blade() {
                continue;
            }
            match self.mode {
                Mode::Text => self.text(),
                Mode::Tag => self.tag(),
                Mode::Quoted(quote) => {
                    if self.rest().as_bytes()[0] == quote {
                        self.emit(SyntaxKind::QUOTE, 1);
                        self.mode = Mode::Tag;
                    } else {
                        self.bump_char();
                    }
                }
                Mode::RawText(name) => {
                    if ends_raw_text(self.rest(), name) {
                        self.mode = Mode::Text;
                    } else {
                        self.bump_char();
                    }
                }
                Mode::HtmlComment => {
                    if self.rest().starts_with("-->") {
                        self.emit(SyntaxKind::HTML_COMMENT_CLOSE, 3);
                        self.mode = Mode::Text;
                    } else {
                        self.bump_char();
                    }
                }
            }
        }
        self.flush_text();
    }

    /// Lexes a Blade construct at the cursor, if there is one. Returns whether it did.
    fn blade(&mut self) -> bool {
        let rest = self.rest();
        if let Some(after) = rest.strip_prefix("{{--") {
            if let Some(end) = after.find("--}}") {
                self.emit(SyntaxKind::COMMENT, 4 + end + 4);
                return true;
            }
            // No closing `--}}`: Blade falls through to its echo pattern.
        }
        // Blade compiles `{{{ }}}` (an escaped echo) before `{{ }}`.
        if let Some(len) = rest.strip_prefix('@').and_then(triple_echo_len) {
            self.emit(SyntaxKind::ESCAPED, 1 + 3 + len + 3);
            return true;
        }
        if rest.starts_with("@{{") && self.escaped(3, "}}")
            || rest.starts_with("@{!!") && self.escaped(4, "!!}")
        {
            return true;
        }
        if rest.starts_with('@') {
            return self.at_sign();
        }
        if rest.starts_with("<?=") || starts_with_php_open(rest) {
            self.php_tag();
        } else if let Some(len) = triple_echo_len(rest) {
            self.emit(SyntaxKind::ECHO_OPEN, 3);
            self.emit(SyntaxKind::PHP, len);
            self.emit(SyntaxKind::ECHO_CLOSE, 3);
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
            return false;
        }
        true
    }

    /// Between tags: HTML comments, doctypes and tag openers. Anything else is text.
    fn text(&mut self) {
        let rest = self.rest();
        let bytes = rest.as_bytes();
        if rest.starts_with("<!--") {
            self.emit(SyntaxKind::HTML_COMMENT_OPEN, 4);
            // `<!-->` and `<!--->` are complete, empty comments in HTML.
            let abrupt = [">", "->"]
                .into_iter()
                .find(|end| self.rest().starts_with(end));
            match abrupt {
                Some(end) => self.emit(SyntaxKind::HTML_COMMENT_CLOSE, end.len()),
                None => self.mode = Mode::HtmlComment,
            }
        } else if bytes
            .get(..9)
            .is_some_and(|b| b.eq_ignore_ascii_case(b"<!doctype"))
        {
            let len = rest.find('>').map_or(rest.len(), |i| i + 1);
            self.emit(SyntaxKind::DOCTYPE, len);
        } else if rest.starts_with("</") && bytes.get(2).is_some_and(u8::is_ascii_alphabetic) {
            self.emit(SyntaxKind::END_TAG_OPEN, 2);
            self.tag_name();
            self.raw_after = None;
            self.mode = Mode::Tag;
        } else if rest.starts_with('<') && bytes.get(1).is_some_and(u8::is_ascii_alphabetic) {
            self.emit(SyntaxKind::TAG_OPEN, 1);
            let name = self.tag_name();
            self.raw_after = RAW_TEXT_ELEMENTS
                .into_iter()
                .find(|raw| name.eq_ignore_ascii_case(raw));
            self.mode = Mode::Tag;
        } else {
            self.bump_char();
        }
    }

    /// `[A-Za-z][A-Za-z0-9_:.-]*` as a `TAG_NAME`; the cursor is on the letter.
    fn tag_name(&mut self) -> &'a str {
        let rest = self.rest();
        let len = rest
            .bytes()
            .position(|b| !(b.is_ascii_alphanumeric() || matches!(b, b'_' | b':' | b'.' | b'-')))
            .unwrap_or(rest.len());
        self.emit(SyntaxKind::TAG_NAME, len);
        &rest[..len]
    }

    /// Inside a tag: whitespace, the tag's end, `=`, attribute names and values.
    fn tag(&mut self) {
        let rest = self.rest();
        let first = rest.as_bytes()[0];
        let space = rest.len()
            - rest
                .trim_start_matches(|c: char| c.is_ascii_whitespace())
                .len();
        if space > 0 {
            self.emit(SyntaxKind::WHITESPACE, space);
        } else if rest.starts_with("/>") {
            self.emit(SyntaxKind::TAG_SELF_CLOSE, 2);
            self.mode = Mode::Text;
        } else if first == b'>' {
            self.emit(SyntaxKind::TAG_CLOSE, 1);
            self.mode = self.raw_after.take().map_or(Mode::Text, Mode::RawText);
        } else if first == b'=' {
            self.emit(SyntaxKind::EQ, 1);
        } else if self.after_eq() && matches!(first, b'"' | b'\'') {
            self.emit(SyntaxKind::QUOTE, 1);
            self.mode = Mode::Quoted(first);
        } else if self.after_eq() {
            // Unquoted value: in HTML a `/` belongs to it, so only `>` ends it.
            let len = self.run_len(|rest| rest[0].is_ascii_whitespace() || rest[0] == b'>');
            self.emit(SyntaxKind::TEXT, len);
        } else if starts_tag(rest.as_bytes()) {
            // A new tag before this one's `>`. In Blade this is usually a tag split
            // across branches: `@if($a) <a href="x" @else <span @endif class="c">`.
            self.text();
        } else {
            let len = self.run_len(|rest| {
                rest[0].is_ascii_whitespace()
                    || matches!(rest[0], b'=' | b'>')
                    || rest.starts_with(b"/>")
            });
            self.emit(SyntaxKind::ATTR_NAME, len);
        }
    }

    /// Whether the last token, ignoring whitespace, is an `EQ`: the cursor is where an
    /// attribute value starts.
    fn after_eq(&self) -> bool {
        self.out
            .iter()
            .rev()
            .find(|(kind, _)| *kind != SyntaxKind::WHITESPACE)
            .is_some_and(|(kind, _)| *kind == SyntaxKind::EQ)
    }

    /// Length of the run at the cursor that ends where `stop` matches (it gets the bytes
    /// from that position on), or where Blade would lex something: an echo opener, an
    /// escaped echo, a PHP tag, or a directive `@` (one not after a word character). At
    /// least one character long.
    fn run_len(&self, stop: impl Fn(&[u8]) -> bool) -> usize {
        let rest = self.rest();
        let bytes = rest.as_bytes();
        let first = rest.chars().next().map_or(0, char::len_utf8);
        (first..rest.len())
            .find(|&i| {
                let here = &bytes[i..];
                stop(here)
                    || here.starts_with(b"{{")
                    || here.starts_with(b"{!!")
                    || here.starts_with(b"@{{")
                    || here.starts_with(b"@{!!")
                    || here.starts_with(b"<?=")
                    // `<` is ASCII, so `i` is a char boundary there.
                    || here[0] == b'<' && starts_with_php_open(&rest[i..])
                    || here[0] == b'@' && !is_word_char(char::from(bytes[i - 1]))
            })
            .unwrap_or(rest.len())
    }

    /// Handles an `@`. Mirrors Blade's `\B@(@?\w+(?:::\w+)?)([ \t]*)(\(...\))?`.
    /// Returns `false`, consuming nothing, when the `@` isn't Blade.
    fn at_sign(&mut self) -> bool {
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
            return false;
        }
        if escaped {
            // `@@if` prints a literal `@if`.
            self.emit(SyntaxKind::ESCAPED, name_start + name_len);
            return true;
        }
        let name = &rest[1..1 + name_len];
        let known = is_known_directive(&name.to_ascii_lowercase());
        if self.mode == Mode::Tag && !known {
            // Inside a tag, an unknown `@word` is an Alpine attribute like `@click.outside`.
            return false;
        }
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
            self.directive_args(known);
        }
        true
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

/// For `s` starting with `{{{`: the length of the content before the first `}}}`.
/// Like Blade's `(.+?)`, the content is at least one character.
fn triple_echo_len(s: &str) -> Option<usize> {
    let after = s.strip_prefix("{{{")?;
    let first = after.chars().next()?.len_utf8();
    after[first..].find("}}}").map(|i| first + i)
}

/// Whether `bytes` starts with `<` or `</` followed by an ASCII letter.
fn starts_tag(bytes: &[u8]) -> bool {
    let name = bytes
        .strip_prefix(b"</")
        .or_else(|| bytes.strip_prefix(b"<"));
    name.and_then(|n| n.first())
        .is_some_and(u8::is_ascii_alphabetic)
}

/// Whether `rest` starts with the end tag of raw-text element `name`: `</name`
/// (any case) followed by whitespace, `>` or `/`.
fn ends_raw_text(rest: &str, name: &str) -> bool {
    let Some(after) = rest.as_bytes().strip_prefix(b"</") else {
        return false;
    };
    after
        .get(..name.len())
        .is_some_and(|n| n.eq_ignore_ascii_case(name.as_bytes()))
        && after
            .get(name.len())
            .is_some_and(|&b| b.is_ascii_whitespace() || matches!(b, b'>' | b'/'))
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
        assert_eq!(toks("hi there"), [(TEXT, "hi there")]);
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
        assert_eq!(toks("@else x"), [(DIRECTIVE_NAME, "@else"), (TEXT, " x")]);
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

    #[test]
    fn lex_start_tag_with_attributes() {
        assert_eq!(
            toks(r#"<a href="/x" data-id=7 disabled>"#),
            [
                (TAG_OPEN, "<"),
                (TAG_NAME, "a"),
                (WHITESPACE, " "),
                (ATTR_NAME, "href"),
                (EQ, "="),
                (QUOTE, "\""),
                (TEXT, "/x"),
                (QUOTE, "\""),
                (WHITESPACE, " "),
                (ATTR_NAME, "data-id"),
                (EQ, "="),
                (TEXT, "7"),
                (WHITESPACE, " "),
                (ATTR_NAME, "disabled"),
                (TAG_CLOSE, ">")
            ]
        );
    }

    #[test]
    fn lex_end_tag_and_self_closing() {
        assert_eq!(
            toks("<br/></p>"),
            [
                (TAG_OPEN, "<"),
                (TAG_NAME, "br"),
                (TAG_SELF_CLOSE, "/>"),
                (END_TAG_OPEN, "</"),
                (TAG_NAME, "p"),
                (TAG_CLOSE, ">")
            ]
        );
    }

    #[test]
    fn lex_component_and_slot_names() {
        let names: Vec<_> = toks("<x-slot:title><livewire:counter />")
            .into_iter()
            .filter(|(k, _)| *k == TAG_NAME)
            .map(|(_, s)| s)
            .collect();
        assert_eq!(names, ["x-slot:title", "livewire:counter"]);
    }

    #[test]
    fn lex_less_than_that_is_not_a_tag() {
        let tokens = toks("a < b <3 <{{ $t }}>");
        assert!(tokens.iter().all(|(k, _)| *k != TAG_OPEN), "{tokens:?}");
    }

    #[test]
    fn lex_html_comment_keeps_blade_live() {
        assert_eq!(
            toks("<!-- {{ $x }} <b> -->"),
            [
                (HTML_COMMENT_OPEN, "<!--"),
                (TEXT, " "),
                (ECHO_OPEN, "{{"),
                (PHP, " $x "),
                (ECHO_CLOSE, "}}"),
                (TEXT, " <b> "),
                (HTML_COMMENT_CLOSE, "-->")
            ]
        );
    }

    #[test]
    fn lex_doctype() {
        assert_eq!(
            toks("<!DOCTYPE html>\n"),
            [(DOCTYPE, "<!DOCTYPE html>"), (TEXT, "\n")]
        );
    }

    #[test]
    fn script_and_style_are_raw_text() {
        assert_eq!(
            toks("<script>if (a<b && c>d) {}</script>"),
            [
                (TAG_OPEN, "<"),
                (TAG_NAME, "script"),
                (TAG_CLOSE, ">"),
                (TEXT, "if (a<b && c>d) {}"),
                (END_TAG_OPEN, "</"),
                (TAG_NAME, "script"),
                (TAG_CLOSE, ">")
            ]
        );
        let tokens = toks("<style>@media (max-width: 600px) { a{} }</style>");
        let opens = tokens.iter().filter(|(k, _)| *k == TAG_OPEN).count();
        assert_eq!(opens, 1, "{tokens:?}");
        assert_eq!(tokens.last(), Some(&(TAG_CLOSE, ">")));
    }

    #[test]
    fn lex_quote_not_after_eq_is_part_of_name() {
        assert_eq!(
            toks("<div 'x'>"),
            [
                (TAG_OPEN, "<"),
                (TAG_NAME, "div"),
                (WHITESPACE, " "),
                (ATTR_NAME, "'x'"),
                (TAG_CLOSE, ">")
            ]
        );
    }

    fn kinds_of(tokens: &[(SyntaxKind, &'static str)], kind: SyntaxKind) -> Vec<&'static str> {
        tokens
            .iter()
            .filter(|(k, _)| *k == kind)
            .map(|(_, s)| *s)
            .collect()
    }

    #[test]
    fn alpine_and_livewire_attributes() {
        let tokens = toks(
            r#"<div @click.outside="open = false" x-on:keyup.enter="go()" :class="{ 'a': b }" wire:model.live="q" x-data="{ open: @js($o) }">"#,
        );
        assert_eq!(
            kinds_of(&tokens, ATTR_NAME),
            [
                "@click.outside",
                "x-on:keyup.enter",
                ":class",
                "wire:model.live",
                "x-data"
            ]
        );
        assert!(tokens.contains(&(DIRECTIVE_NAME, "@js")), "{tokens:?}");
        assert!(tokens.contains(&(DIRECTIVE_ARGS, "($o)")), "{tokens:?}");
    }

    #[test]
    fn known_directives_in_tags() {
        assert_eq!(
            toks("<input @checked($x) @disabled($y)>"),
            [
                (TAG_OPEN, "<"),
                (TAG_NAME, "input"),
                (WHITESPACE, " "),
                (DIRECTIVE_NAME, "@checked"),
                (DIRECTIVE_ARGS, "($x)"),
                (WHITESPACE, " "),
                (DIRECTIVE_NAME, "@disabled"),
                (DIRECTIVE_ARGS, "($y)"),
                (TAG_CLOSE, ">")
            ]
        );
    }

    #[test]
    fn gt_inside_blade_in_tag() {
        let tokens = toks("<div {{ $a > 1 ? 'x' : '' }} @if($n > 1) b @endif>");
        assert_eq!(kinds_of(&tokens, TAG_CLOSE), [">"]);
        assert_eq!(tokens.last(), Some(&(TAG_CLOSE, ">")));
    }

    #[test]
    fn echo_as_attribute_value() {
        assert_eq!(
            toks("<input value={{ $v }}>"),
            [
                (TAG_OPEN, "<"),
                (TAG_NAME, "input"),
                (WHITESPACE, " "),
                (ATTR_NAME, "value"),
                (EQ, "="),
                (ECHO_OPEN, "{{"),
                (PHP, " $v "),
                (ECHO_CLOSE, "}}"),
                (TAG_CLOSE, ">")
            ]
        );
    }

    // Blade compiles `<?php ... ?>` everywhere, including inside an attribute value.
    #[test]
    fn php_tag_inside_unquoted_value() {
        let tokens = toks("<div id=item-<?php echo $a->b ?>>");
        assert!(tokens.contains(&(PHP_OPEN, "<?php")), "{tokens:?}");
        assert_eq!(tokens.last(), Some(&(TAG_CLOSE, ">")), "{tokens:?}");
    }

    // HTML treats `<!-->` and `<!--->` as complete (empty) comments.
    #[test]
    fn abrupt_html_comments_end_immediately() {
        for t in ["<!-->x<div>", "<!--->x<div>"] {
            let tokens = toks(t);
            assert!(tokens.contains(&(TAG_OPEN, "<")), "{t}: {tokens:?}");
        }
    }

    #[test]
    fn raw_text_end_tag_edge_cases() {
        let closes = |t: &str| toks(t).contains(&(END_TAG_OPEN, "</"));
        assert!(
            !closes("<script>a</scripts>b"),
            "</scripts> is not </script>"
        );
        assert!(
            closes("<script>a</SCRIPT>"),
            "end tags are case-insensitive"
        );
        assert!(
            !closes("<script>a</script"),
            "</script at EOF has nothing after it"
        );
    }

    #[test]
    fn multibyte_text_in_tags_does_not_panic() {
        for t in ["<div é-a=é€ 𝄞b>", "<p title=née>x</p>", "<a href=/é/€/>"] {
            toks(t);
        }
    }

    // In an unquoted value `/` is part of the value, as in browsers.
    #[test]
    fn unquoted_value_keeps_slash() {
        let tokens = toks("<a href=/x/>");
        assert!(tokens.contains(&(TEXT, "/x/")), "{tokens:?}");
        assert_eq!(tokens.last(), Some(&(TAG_CLOSE, ">")), "{tokens:?}");
    }

    // Blade escapes `@{{` wherever it appears, even right after a word character.
    #[test]
    fn escaped_echo_glued_to_attribute_name() {
        let tokens = toks("<div a@{{ x }}>");
        assert!(tokens.contains(&(ESCAPED, "@{{ x }}")), "{tokens:?}");
    }

    #[test]
    fn lex_triple_echo() {
        assert_eq!(
            toks("{{{ $x }}}"),
            [(ECHO_OPEN, "{{{"), (PHP, " $x "), (ECHO_CLOSE, "}}}")]
        );
    }

    #[test]
    fn lex_escaped_triple_echo() {
        assert_eq!(toks("@{{{ $x }}}"), [(ESCAPED, "@{{{ $x }}}")]);
    }

    #[test]
    fn lex_triple_open_without_triple_close() {
        assert_eq!(
            toks("{{{ $x }}"),
            [(ECHO_OPEN, "{{"), (PHP, "{ $x "), (ECHO_CLOSE, "}}")]
        );
    }
}
