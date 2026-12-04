//! Builds a lossless rowan tree from the lexer's tokens.

use std::collections::HashSet;

use rowan::{GreenNode, GreenNodeBuilder, TextRange, TextSize};

use crate::SyntaxKind::{self, *};
use crate::SyntaxNode;
use crate::blocks::{
    BlockSpec, block_for_opener, custom_conditionals, is_builtin_closer, is_known_directive,
};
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

/// How deep `@if`/`@foreach`/... blocks may nest before openers stop opening blocks.
const MAX_BLOCK_DEPTH: usize = 256;

/// Parses Blade source. Never fails: problems are reported in [`Parse::errors`].
pub fn parse(text: &str) -> Parse {
    let tokens = lex(text);
    let names: HashSet<String> = tokens
        .iter()
        .filter(|(kind, _)| *kind == DIRECTIVE_NAME)
        .map(|(_, text)| text[1..].to_ascii_lowercase())
        .collect();
    let mut p = Parser {
        tokens,
        pos: 0,
        offset: TextSize::from(0),
        builder: GreenNodeBuilder::new(),
        errors: Vec::new(),
        stack: Vec::new(),
        custom: custom_conditionals(&names),
        cut_off: Vec::new(),
        too_deep: false,
    };
    p.builder.start_node(ROOT.into());
    while !p.at_end() {
        p.item();
    }
    while let Some(frame) = p.stack.pop() {
        p.close_unfinished(frame);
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
    /// Blocks, tags and quoted values that are open, innermost last.
    stack: Vec<Frame>,
    /// Custom conditionals inferred for this file (see `blocks::custom_conditionals`).
    custom: HashSet<String>,
    /// Blocks closed early by an enclosing tag, value or block. Their closer, when it
    /// comes, isn't reported again: the "unclosed" error already covers the mistake.
    cut_off: Vec<BlockKind>,
    /// Set once blocks nest deeper than `MAX_BLOCK_DEPTH`.
    too_deep: bool,
}

enum Frame {
    /// An open `BLOCK` and `BODY` node.
    Block {
        kind: BlockKind,
        /// The opener as written, e.g. `@pushOnce`, and where it is.
        name: String,
        range: TextRange,
    },
    /// An open `TAG` or `END_TAG` node.
    Tag {
        /// `<div` or `</div`, as written.
        name: String,
        /// Where the `<` or `</` is.
        range: TextRange,
    },
    /// An open `ATTR_VALUE` node, inside an open `ATTRIBUTE` if `in_attribute`.
    Value {
        in_attribute: bool,
        quote: char,
        /// Where the opening quote is.
        range: TextRange,
    },
}

impl Frame {
    /// Tags and quoted values are boundaries: a block can't be continued or closed
    /// from inside one that it doesn't contain.
    fn is_boundary(&self) -> bool {
        !matches!(self, Self::Block { .. })
    }
}

#[derive(Clone)]
enum BlockKind {
    Builtin(&'static BlockSpec),
    /// A `Blade::if` conditional named `X`: `@X` / `@unlessX`, `@elseX`, `@endX`.
    Custom(String),
}

impl BlockKind {
    fn accepts_middle(&self, name: &str) -> bool {
        match self {
            Self::Builtin(spec) => spec.middle.contains(&name),
            Self::Custom(x) => name == "else" || name.strip_prefix("else") == Some(x),
        }
    }

    fn accepts_close(&self, name: &str) -> bool {
        match self {
            Self::Builtin(spec) => spec.close.contains(&name),
            Self::Custom(x) => name.strip_prefix("end") == Some(x),
        }
    }

    fn first_closer(&self) -> String {
        match self {
            Self::Builtin(spec) => spec.close[0].to_string(),
            Self::Custom(x) => format!("end{x}"),
        }
    }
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
            Some(TAG_OPEN) => self.open_tag(TAG),
            Some(END_TAG_OPEN) => self.open_tag(END_TAG),
            Some(TAG_CLOSE | TAG_SELF_CLOSE) => self.close_tag(),
            Some(ATTR_NAME) => self.attribute(),
            Some(QUOTE) => self.quote(),
            _ => self.bump(),
        }
    }

    /// `<` or `</` and the tag name. The node stays open until `>` or `/>`.
    fn open_tag(&mut self, node: SyntaxKind) {
        // A tag that starts before the previous one's `>` leaves that one unfinished.
        if matches!(self.stack.last(), Some(Frame::Tag { .. })) {
            let tag = self.stack.pop().expect("checked last");
            self.close_unfinished(tag);
        }
        let range = self.current_range();
        let mut name = self.current_text().to_string();
        self.builder.start_node(node.into());
        self.bump();
        if self.current() == Some(TAG_NAME) {
            name.push_str(self.current_text());
            self.bump();
        }
        self.stack.push(Frame::Tag { name, range });
    }

    /// `>` or `/>` ends the innermost tag. Blocks opened inside it are left unclosed.
    fn close_tag(&mut self) {
        let Some(i) = self
            .stack
            .iter()
            .rposition(|f| matches!(f, Frame::Tag { .. }))
        else {
            self.bump();
            return;
        };
        self.close_inner_frames(i);
        self.stack.pop();
        self.bump();
        self.builder.finish_node(); // TAG or END_TAG
    }

    /// `name`, or `name = value` where the value is quoted, unquoted text or an echo.
    fn attribute(&mut self) {
        self.builder.start_node(ATTRIBUTE.into());
        self.bump();
        let ws = usize::from(self.current() == Some(WHITESPACE));
        if self.nth(ws) != Some(EQ) {
            self.builder.finish_node();
            return;
        }
        self.eat(WHITESPACE);
        self.bump(); // EQ
        self.eat(WHITESPACE);
        match self.current() {
            Some(QUOTE) => {
                // ATTRIBUTE stays open until the value's closing quote.
                self.open_value(true);
                return;
            }
            Some(TEXT) => self.bump(),
            Some(ECHO_OPEN | RAW_ECHO_OPEN) => self.item(),
            _ => {}
        }
        self.builder.finish_node();
    }

    /// A quote closes the innermost open value, or opens a value with no attribute
    /// name before it (as in `{{ $name }}="x"`).
    fn quote(&mut self) {
        let open_value = self
            .stack
            .iter()
            .rposition(Frame::is_boundary)
            .and_then(|i| match self.stack[i] {
                Frame::Value { in_attribute, .. } => Some((i, in_attribute)),
                _ => None,
            });
        if let Some((i, in_attribute)) = open_value {
            self.close_inner_frames(i);
            self.stack.pop();
            self.bump();
            self.builder.finish_node(); // ATTR_VALUE
            if in_attribute {
                self.builder.finish_node(); // ATTRIBUTE
            }
        } else {
            self.open_value(false);
        }
    }

    fn open_value(&mut self, in_attribute: bool) {
        let range = self.current_range();
        let quote = self.current_text().chars().next().unwrap_or('"');
        self.builder.start_node(ATTR_VALUE.into());
        self.bump();
        self.stack.push(Frame::Value {
            in_attribute,
            quote,
            range,
        });
    }

    /// Before a middle or closer applies to the block at stack index `i`: tags opened
    /// inside it end here as partial `TAG` nodes, with no error, since the rest of the
    /// tag follows the block. Blocks opened inside it are reported as unclosed.
    fn close_split_tags(&mut self, i: usize) {
        while self.stack.len() > i + 1 {
            match self.stack.pop().expect("checked length") {
                Frame::Tag { .. } => self.builder.finish_node(), // TAG or END_TAG
                inner => self.close_unfinished(inner),
            }
        }
    }

    /// Closes, with errors, every frame above stack index `i`.
    fn close_inner_frames(&mut self, i: usize) {
        while self.stack.len() > i + 1 {
            let inner = self.stack.pop().expect("checked length");
            self.close_unfinished(inner);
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
            _ => self.block_directive(),
        }
    }

    /// A directive that may open, continue or close a block.
    fn block_directive(&mut self) {
        let name = self.current_text()[1..].to_ascii_lowercase();
        // A block can be continued or closed from inside tags it opened (Blade splits
        // tags across branches), but not from inside a quoted value: the value's node
        // would have to end in the middle of the block.
        let reachable = self
            .stack
            .iter()
            .rposition(|f| matches!(f, Frame::Value { .. }))
            .map_or(0, |i| i + 1);
        let innermost_block = self.stack[reachable..]
            .iter()
            .rposition(|f| matches!(f, Frame::Block { .. }))
            .map(|i| reachable + i);
        if let Some(kind) = self.opener(&name) {
            self.open_block(kind);
        } else if let Some(i) = innermost_block.filter(
            |&i| matches!(&self.stack[i], Frame::Block { kind, .. } if kind.accepts_middle(&name)),
        ) {
            self.close_split_tags(i);
            self.builder.finish_node(); // BODY
            self.directive();
            self.builder.start_node(BODY.into());
        } else if let Some(i) = self.stack[reachable..]
            .iter()
            .rposition(|f| matches!(f, Frame::Block { kind, .. } if kind.accepts_close(&name)))
        {
            self.close_split_tags(reachable + i);
            self.close_block(reachable + i);
        } else {
            let range = self.current_range();
            let text = self.current_text().to_string();
            self.directive();
            let custom_closer = name
                .strip_prefix("end")
                .is_some_and(|x| self.custom.contains(x));
            let cut_off = self.cut_off.iter().position(|k| k.accepts_close(&name));
            if let Some(i) = cut_off {
                self.cut_off.remove(i);
            } else if (is_builtin_closer(&name) || custom_closer) && !self.too_deep {
                self.error(&format!("{text} without a matching opener"), range);
            }
        }
    }

    fn opener(&self, name: &str) -> Option<BlockKind> {
        if let Some(spec) = block_for_opener(name, self.lookahead_args()) {
            return Some(BlockKind::Builtin(spec));
        }
        let custom = name.strip_prefix("unless").unwrap_or(name);
        self.custom
            .contains(custom)
            .then(|| BlockKind::Custom(custom.to_string()))
    }

    /// The `DIRECTIVE_ARGS` text belonging to the directive name at the cursor.
    fn lookahead_args(&self) -> Option<&str> {
        let mut i = self.pos + 1;
        if matches!(self.tokens.get(i), Some((WHITESPACE, _))) {
            i += 1;
        }
        match self.tokens.get(i) {
            Some((DIRECTIVE_ARGS, text)) => Some(text),
            _ => None,
        }
    }

    fn open_block(&mut self, kind: BlockKind) {
        // rowan frees nodes recursively, so a tree thousands of levels deep overflows the
        // stack when it's dropped. Past the limit, openers become plain directives.
        let depth = self
            .stack
            .iter()
            .filter(|f| matches!(f, Frame::Block { .. }))
            .count();
        if depth >= MAX_BLOCK_DEPTH {
            if !self.too_deep {
                self.too_deep = true;
                let range = self.current_range();
                self.error(
                    &format!(
                        "blocks nested too deeply (more than {MAX_BLOCK_DEPTH} levels); deeper ones are not paired"
                    ),
                    range,
                );
            }
            self.directive();
            return;
        }
        let frame = Frame::Block {
            kind,
            name: self.current_text().to_string(),
            range: self.current_range(),
        };
        self.builder.start_node(BLOCK.into());
        self.directive();
        self.builder.start_node(BODY.into());
        self.stack.push(frame);
    }

    /// Closes the block at stack index `i` with the closer at the cursor. Blocks opened
    /// inside it are left unclosed and reported.
    fn close_block(&mut self, i: usize) {
        self.close_inner_frames(i);
        self.stack.pop();
        self.builder.finish_node(); // BODY
        self.directive();
        self.builder.finish_node(); // BLOCK
    }

    /// Finishes the nodes of a frame that never got its closer, and reports it.
    fn close_unfinished(&mut self, frame: Frame) {
        match frame {
            Frame::Block { kind, name, range } => {
                self.builder.finish_node(); // BODY
                self.builder.finish_node(); // BLOCK
                let closer = kind.first_closer();
                self.error(&format!("unclosed {name}: expected @{closer}"), range);
                self.cut_off.push(kind);
            }
            Frame::Tag { name, range } => {
                self.builder.finish_node(); // TAG or END_TAG
                self.error(&format!("unclosed tag {name}>: expected >"), range);
            }
            Frame::Value {
                in_attribute,
                quote,
                range,
            } => {
                self.builder.finish_node(); // ATTR_VALUE
                if in_attribute {
                    self.builder.finish_node(); // ATTRIBUTE
                }
                self.error(
                    &format!("unclosed attribute value: expected {quote}"),
                    range,
                );
            }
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
        // Raw-block names never take arguments, so text after them isn't checked.
        self.directive_node();
        self.eat(body);
        if self.current() == Some(DIRECTIVE_NAME) && self.current_text() == closer {
            self.directive_node();
        } else {
            self.error(&format!("unclosed {name}: expected {closer}"), opener);
        }
        self.builder.finish_node();
    }

    /// A directive, then a check for unclosed arguments if it's a name Blade knows.
    fn directive(&mut self) {
        let known = is_known_directive(&self.current_text()[1..].to_ascii_lowercase());
        self.directive_node();
        if known {
            self.check_unclosed_args();
        }
    }

    /// `DIRECTIVE_NAME (WHITESPACE? DIRECTIVE_ARGS)?`
    fn directive_node(&mut self) {
        self.builder.start_node(DIRECTIVE.into());
        self.bump();
        if self.current() == Some(WHITESPACE) {
            self.bump();
        }
        self.eat(DIRECTIVE_ARGS);
        self.builder.finish_node();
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
        self.nth(0)
    }

    /// The kind of the token `n` places after the cursor.
    fn nth(&self, n: usize) -> Option<SyntaxKind> {
        self.tokens.get(self.pos + n).map(|(kind, _)| *kind)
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
