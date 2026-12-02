//! Builds a lossless rowan tree from the lexer's tokens.

use rowan::{GreenNode, GreenNodeBuilder, TextRange, TextSize};

use crate::SyntaxKind::{self, *};
use crate::SyntaxNode;
use crate::lexer::lex;

/// The result of parsing: a syntax tree that always reproduces the input exactly,
/// plus any problems found along the way.
#[derive(Debug, Clone)]
pub struct Parse {
    green: GreenNode,
    errors: Vec<ParseError>,
}

impl Parse {
    pub fn syntax(&self) -> SyntaxNode {
        SyntaxNode::new_root(self.green.clone())
    }

    pub fn errors(&self) -> &[ParseError] {
        &self.errors
    }
}

/// A problem in the template, such as an unclosed echo or block.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParseError {
    pub message: String,
    pub range: TextRange,
}

/// Parses Blade source. Never fails: problems are reported in [`Parse::errors`].
pub fn parse(text: &str) -> Parse {
    let mut p = Parser {
        tokens: lex(text),
        pos: 0,
        offset: TextSize::from(0),
        builder: GreenNodeBuilder::new(),
        errors: Vec::new(),
    };
    p.builder.start_node(ROOT.into());
    while !p.at_end() {
        p.item();
    }
    p.builder.finish_node();
    Parse {
        green: p.builder.finish(),
        errors: p.errors,
    }
}

struct Parser<'a> {
    tokens: Vec<(SyntaxKind, &'a str)>,
    pos: usize,
    /// Byte offset of the current token in the input.
    offset: TextSize,
    builder: GreenNodeBuilder<'static>,
    errors: Vec<ParseError>,
}

impl Parser<'_> {
    fn item(&mut self) {
        match self.current() {
            Some(ECHO_OPEN) => self.delimited(ECHO, ECHO_CLOSE, "unclosed echo: expected }}"),
            Some(RAW_ECHO_OPEN) => {
                self.delimited(RAW_ECHO, RAW_ECHO_CLOSE, "unclosed raw echo: expected !!}")
            }
            Some(PHP_OPEN) => {
                // PHP allows omitting `?>` at the end of a file, so no error here.
                self.builder.start_node(PHP_TAG.into());
                self.bump();
                self.eat(PHP);
                self.eat(PHP_CLOSE);
                self.builder.finish_node();
            }
            Some(DIRECTIVE_NAME) => self.directive_item(),
            _ => self.bump(),
        }
    }

    /// An opener, optional PHP content, and the closer (or an error at the opener).
    fn delimited(&mut self, node: SyntaxKind, close: SyntaxKind, message: &str) {
        self.builder.start_node(node.into());
        let open = self.current_range();
        self.bump();
        self.eat(PHP);
        if !self.eat(close) {
            self.error(message, open);
        }
        self.builder.finish_node();
    }

    fn directive_item(&mut self) {
        match self.current_text() {
            // The lexer only gives these names a raw body when spelled exactly like this.
            "@verbatim" => self.raw_block(VERBATIM, TEXT, "@endverbatim"),
            "@php" if self.is_php_block() => self.raw_block(PHP_BLOCK, PHP, "@endphp"),
            _ => self.directive(),
        }
    }

    /// `@php` without arguments is the block form. The lexer then follows it with the
    /// raw body, the `@endphp`, or nothing at all.
    fn is_php_block(&self) -> bool {
        match self.tokens.get(self.pos + 1) {
            None | Some((PHP, _)) => true,
            Some((DIRECTIVE_NAME, text)) => *text == "@endphp",
            Some(_) => false,
        }
    }

    fn raw_block(&mut self, node: SyntaxKind, body: SyntaxKind, closer: &str) {
        self.builder.start_node(node.into());
        let opener = self.current_range();
        let name = self.current_text().to_string();
        self.directive();
        self.eat(body);
        if self.current() == Some(DIRECTIVE_NAME) && self.current_text() == closer {
            self.directive();
        } else {
            self.error(&format!("unclosed {name}: expected {closer}"), opener);
        }
        self.builder.finish_node();
    }

    /// `DIRECTIVE_NAME (WHITESPACE? DIRECTIVE_ARGS)?`
    pub(crate) fn directive(&mut self) {
        self.builder.start_node(DIRECTIVE.into());
        self.bump();
        if self.current() == Some(WHITESPACE) {
            self.bump();
        }
        self.eat(DIRECTIVE_ARGS);
        self.builder.finish_node();
        self.check_unclosed_args();
    }

    /// The lexer leaves unbalanced arguments as text, e.g. `@if($a` gives `TEXT "($a"`.
    fn check_unclosed_args(&mut self) {
        if self.current() != Some(TEXT) {
            return;
        }
        let text = self.current_text();
        let spaces = text.len() - text.trim_start_matches([' ', '\t']).len();
        if text[spaces..].starts_with('(') {
            let start = self.offset + TextSize::from(spaces as u32);
            let end = self.offset + TextSize::of(text);
            self.error(
                "unclosed ( in directive arguments",
                TextRange::new(start, end),
            );
        }
    }

    fn current(&self) -> Option<SyntaxKind> {
        self.tokens.get(self.pos).map(|(kind, _)| *kind)
    }

    fn current_text(&self) -> &str {
        self.tokens.get(self.pos).map_or("", |(_, text)| text)
    }

    fn current_range(&self) -> TextRange {
        TextRange::at(self.offset, TextSize::of(self.current_text()))
    }

    fn at_end(&self) -> bool {
        self.pos >= self.tokens.len()
    }

    fn bump(&mut self) {
        let (kind, text) = self.tokens[self.pos];
        self.builder.token(kind.into(), text);
        self.offset += TextSize::of(text);
        self.pos += 1;
    }

    fn eat(&mut self, kind: SyntaxKind) -> bool {
        if self.current() == Some(kind) {
            self.bump();
            true
        } else {
            false
        }
    }

    fn error(&mut self, message: &str, range: TextRange) {
        self.errors.push(ParseError {
            message: message.to_string(),
            range,
        });
    }
}
