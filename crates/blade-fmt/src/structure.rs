//! What the layout needs to know about a parsed template: which start and end tags
//! pair up (for indentation), which regions are whitespace-sensitive (never touched),
//! and how deep each position is.

use std::cell::RefCell;
use std::collections::HashMap;

use blade_syntax::SyntaxKind::{
    self, BLOCK, BODY, DIRECTIVE, DIRECTIVE_ARGS, DIRECTIVE_NAME, DOCTYPE, ECHO_OPEN, END_TAG,
    HTML_COMMENT_CLOSE, HTML_COMMENT_OPEN, PHP_CLOSE, RAW_ECHO_OPEN, ROOT, TAG, TAG_CLOSE,
    TAG_NAME, TAG_SELF_CLOSE, TEXT, WHITESPACE,
};
use blade_syntax::{SyntaxNode, SyntaxToken, TextSize};

/// Elements with no end tag.
const VOID: &[&str] = &[
    "area", "base", "br", "col", "embed", "hr", "img", "input", "keygen", "link", "meta", "param",
    "source", "track", "wbr",
];

/// Elements whose end tag HTML lets you leave out.
const OPTIONAL_END: &[&str] = &[
    "p", "li", "dt", "dd", "option", "optgroup", "rt", "rp", "td", "th", "tr", "thead", "tbody",
    "tfoot", "colgroup", "caption",
];

/// Control-flow directives: they compile to PHP that prints nothing itself.
const SILENT: &[&str] = &[
    "@if",
    "@elseif",
    "@else",
    "@endif",
    "@unless",
    "@endunless",
    "@isset",
    "@endisset",
    "@empty",
    "@endempty",
    "@auth",
    "@elseauth",
    "@endauth",
    "@guest",
    "@elseguest",
    "@endguest",
    "@production",
    "@endproduction",
    "@env",
    "@endenv",
    "@hassection",
    "@sectionmissing",
    "@can",
    "@elsecan",
    "@endcan",
    "@cannot",
    "@elsecannot",
    "@endcannot",
    "@canany",
    "@elsecanany",
    "@endcanany",
    "@foreach",
    "@endforeach",
    "@for",
    "@endfor",
    "@while",
    "@endwhile",
    "@forelse",
    "@endforelse",
    "@switch",
    "@case",
    "@default",
    "@endswitch",
    "@error",
    "@enderror",
];

/// Openers whose body repeats, so it also follows the end of the previous iteration.
const LOOPS: &[&str] = &["@foreach", "@for", "@while", "@forelse"];

/// Elements whose content is whitespace-sensitive or not HTML.
const PROTECTED: &[&str] = &["pre", "textarea", "script", "style", "title"];

pub(crate) struct Structure {
    pub root: SyntaxNode,
    /// `(start tag end, end tag start)` for each paired element.
    pairs: Vec<(TextSize, TextSize)>,
    /// False when some start and end tags couldn't be paired (for example a tag split
    /// across `@if` branches). Indentation is then left alone.
    pub pairable: bool,
    /// Byte ranges whose whitespace must not change.
    protected: Vec<(TextSize, TextSize)>,
    /// Every token in document order, and where each starts, for binary search
    /// (rowan's `token_at_offset` scans children linearly).
    tokens: Vec<SyntaxToken>,
    starts: Vec<TextSize>,
    /// Whether the parser reported errors.
    pub has_errors: bool,
    /// `presence_after` results by directive start, `None` while being computed.
    memo: RefCell<HashMap<TextSize, Option<bool>>>,
}

impl Structure {
    pub fn new(text: &str) -> Self {
        let parse = blade_syntax::parse(text);
        let has_errors = !parse.errors().is_empty();
        let root = parse.syntax();
        let tokens: Vec<SyntaxToken> = root
            .descendants_with_tokens()
            .filter_map(|e| e.into_token())
            .collect();
        let starts = tokens.iter().map(|t| t.text_range().start()).collect();
        let mut pairs = Vec::new();
        let mut pairable = true;
        for container in root
            .descendants()
            .filter(|n| matches!(n.kind(), ROOT | BODY))
        {
            pairable &= pair_children(&container, &mut pairs);
        }
        let mut protected = protected_ranges(&root, TextSize::of(text));
        protected.extend(dynamic_tag_ranges(&tokens, TextSize::of(text)));
        Self {
            root,
            pairs,
            pairable,
            protected,
            tokens,
            starts,
            has_errors,
            memo: RefCell::new(HashMap::new()),
        }
    }

    pub fn is_protected(&self, offset: TextSize) -> bool {
        self.protected
            .iter()
            .any(|&(start, end)| start <= offset && offset < end)
    }

    /// Where the protected ranges covering `offset` end (the furthest, if they overlap).
    pub fn protected_end(&self, offset: TextSize) -> TextSize {
        self.protected
            .iter()
            .filter(|&&(start, end)| start <= offset && offset < end)
            .map(|&(_, end)| end)
            .max()
            .unwrap_or(offset)
    }

    /// The token starting at, or containing, `offset`.
    pub fn token_at(&self, offset: TextSize) -> Option<SyntaxToken> {
        if offset >= self.root.text_range().end() {
            return None;
        }
        let i = self.starts.partition_point(|&start| start <= offset);
        i.checked_sub(1).map(|i| self.tokens[i].clone())
    }

    /// Every token in document order.
    pub fn tokens(&self) -> &[SyntaxToken] {
        &self.tokens
    }

    /// The index of the token starting exactly at `offset`.
    fn index_at(&self, offset: TextSize) -> Option<usize> {
        let i = self.starts.partition_point(|&start| start < offset);
        (self.starts.get(i) == Some(&offset)).then_some(i)
    }

    /// Whether a token starts exactly at `offset`, right after a construct that Blade
    /// compiles to PHP ending in `?>` (see [`ends_in_php`]). PHP drops one newline
    /// directly after `?>`, so whitespace there may not render the way it looks.
    pub fn follows_php(&self, offset: TextSize) -> bool {
        self.index_at(offset)
            .is_some_and(|i| i > 0 && ends_in_php(&self.tokens[i - 1]))
    }

    /// Whether the newline starting at `offset` is swallowed by PHP *and* nothing else
    /// guarantees whitespace there, so the whitespace that follows it decides whether
    /// any renders. Only then must "no indentation" stay "no indentation".
    pub fn whitespace_depends_on_line(&self, offset: TextSize) -> bool {
        self.index_at(offset).is_some_and(|i| {
            i > 0 && ends_in_php(&self.tokens[i - 1]) && !self.whitespace_settled_after(i - 1)
        })
    }

    /// For the token at `i`, which ends a construct compiling to `?>`: whether whatever
    /// follows it is already preceded by rendered whitespace, or by nothing that
    /// whitespace could touch, so the amount of leading whitespace can't matter.
    pub fn whitespace_settled_after(&self, i: usize) -> bool {
        let token = &self.tokens[i];
        match token.kind() {
            // Laravel trims slot content (`trim(ob_get_clean())`), so whitespace right
            // after a component's opening tag never renders.
            TAG_CLOSE => token
                .parent()
                .is_some_and(|t| t.kind() == TAG && is_component(&t)),
            DIRECTIVE_NAME | DIRECTIVE_ARGS => token
                .parent()
                .filter(|d| d.kind() == DIRECTIVE)
                .is_some_and(|d| self.presence_after(&d)),
            _ => false,
        }
    }

    /// Whether rendered whitespace immediately precedes the token at `i`.
    fn whitespace_before(&self, i: usize) -> bool {
        if i == 0 {
            return false;
        }
        let prev = &self.tokens[i - 1];
        if !is_free_token(prev) {
            return false;
        }
        let text = prev.text();
        let content = text.trim_end_matches(|c: char| c.is_ascii_whitespace());
        if content.len() == text.len() {
            return false;
        }
        if !content.is_empty() || i < 2 || !ends_in_php(&self.tokens[i - 2]) {
            return true;
        }
        // All whitespace, right after `?>`: PHP drops its first newline.
        let rest = text
            .strip_prefix("\r\n")
            .or_else(|| text.strip_prefix('\n'))
            .unwrap_or(text);
        !rest.is_empty() || self.whitespace_settled_after(i - 2)
    }

    fn whitespace_before_node(&self, node: &SyntaxNode) -> bool {
        self.index_at(node.text_range().start())
            .is_some_and(|i| self.whitespace_before(i))
    }

    /// After control directive `d`: is the content that follows preceded by rendered
    /// whitespace whichever branch runs?
    fn presence_after(&self, d: &SyntaxNode) -> bool {
        let key = d.text_range().start();
        if let Some(known) = self.memo.borrow().get(&key) {
            return known.unwrap_or(false); // `None`: a cycle, so be careful
        }
        self.memo.borrow_mut().insert(key, None);
        let result = self.compute_presence_after(d);
        self.memo.borrow_mut().insert(key, Some(result));
        result
    }

    fn compute_presence_after(&self, d: &SyntaxNode) -> bool {
        let Some(name) = directive_name(d) else {
            return false;
        };
        if !SILENT.contains(&name.as_str()) {
            return false;
        }
        let Some(block) = d.parent().filter(|b| b.kind() == BLOCK) else {
            return false;
        };
        let parts: Vec<SyntaxNode> = block.children().filter(|c| c.kind() == DIRECTIVE).collect();
        let Some(pos) = parts.iter().position(|p| p == d) else {
            return false;
        };
        let opener = &parts[0];
        let looped = directive_name(opener).is_some_and(|n| LOOPS.contains(&n.as_str()));
        if pos == 0 {
            // A loop body also follows the end of the previous iteration.
            self.whitespace_before_node(opener)
                && (!looped
                    || parts
                        .get(1)
                        .is_some_and(|end| self.whitespace_before_node(end)))
        } else if pos == parts.len() - 1 {
            // After the block: whichever branch ran (or none) ends here.
            parts.iter().all(|p| self.whitespace_before_node(p))
        } else {
            // Another branch: it follows whatever came before the block.
            self.whitespace_before_node(opener)
        }
    }

    /// Whether the file is something other than HTML, where indentation is content.
    pub fn non_html_reason(&self, text: &str) -> Option<&'static str> {
        let lower = text.to_ascii_lowercase();
        let mail = [
            "<x-mail::",
            "@component('mail::",
            "@component(\"mail::",
            "@markdown",
        ];
        if mail.iter().any(|m| lower.contains(m)) {
            return Some("Markdown mail templates are whitespace-sensitive");
        }
        let html = self
            .tokens
            .iter()
            .any(|t| matches!(t.kind(), TAG_NAME | HTML_COMMENT_OPEN | DOCTYPE));
        (!html).then_some("it has no HTML tags, and plain-text templates keep their layout")
    }

    /// Indentation depth at `offset`: open Blade block bodies plus open paired elements.
    pub fn depth(&self, offset: TextSize) -> usize {
        let bodies = self.token_at(offset).map_or(0, |t| {
            t.parent_ancestors().filter(|n| n.kind() == BODY).count()
        });
        let elements = self
            .pairs
            .iter()
            .filter(|&&(start, end)| start <= offset && offset < end)
            .count();
        bodies + elements
    }

    /// Whether whitespace at `offset` is layout whitespace the formatter may change:
    /// text between elements and directives, or the space between attributes in a tag.
    pub fn is_free(&self, offset: TextSize) -> bool {
        if self.is_protected(offset) {
            return false;
        }
        self.token_at(offset).is_some_and(|t| is_free_token(&t))
    }
}

fn is_component(tag: &SyntaxNode) -> bool {
    tag_name(tag).is_some_and(|n| n.starts_with("x-") || n.starts_with("x:") || n.contains(':'))
}

fn directive_name(directive: &SyntaxNode) -> Option<String> {
    directive
        .first_token()
        .filter(|t| t.kind() == DIRECTIVE_NAME)
        .map(|t| t.text().to_ascii_lowercase())
}

/// Whether `token` is the last token of something Blade compiles to PHP ending in
/// `?>`: a directive (built-in or custom; an unknown one is treated the same, which is
/// only more careful), a `<?php ?>` tag, or a component tag (`<x-...>`, `<livewire:...>`).
pub(crate) fn ends_in_php(token: &SyntaxToken) -> bool {
    match token.kind() {
        DIRECTIVE_NAME | DIRECTIVE_ARGS => token.parent().is_some_and(|p| p.kind() == DIRECTIVE),
        PHP_CLOSE => true,
        TAG_CLOSE | TAG_SELF_CLOSE => token.parent().is_some_and(|t| is_component(&t)),
        _ => false,
    }
}

pub(crate) fn is_free_token(token: &SyntaxToken) -> bool {
    let parent = token.parent().map(|p| p.kind());
    match token.kind() {
        TEXT => matches!(parent, Some(ROOT | BODY)),
        WHITESPACE => parent == Some(TAG),
        _ => false,
    }
}

pub(crate) fn tag_name(tag: &SyntaxNode) -> Option<String> {
    tag.children_with_tokens()
        .find(|c| c.kind() == TAG_NAME)
        .and_then(|c| c.into_token())
        .map(|t| t.text().to_ascii_lowercase())
}

/// A tag ends with `>` or `/>`; one cut off by a Blade block is partial.
fn closing_token(tag: &SyntaxNode) -> Option<SyntaxKind> {
    tag.last_token()
        .map(|t| t.kind())
        .filter(|k| matches!(k, TAG_CLOSE | TAG_SELF_CLOSE))
}

/// `</x-slot>` closes `<x-slot:title>`, as Laravel allows.
fn closes(start: &str, end: &str) -> bool {
    start == end || (end == "x-slot" && start.starts_with("x-slot:"))
}

/// Pairs the start and end tags directly inside `container`. Returns false if any
/// couldn't be paired.
fn pair_children(container: &SyntaxNode, pairs: &mut Vec<(TextSize, TextSize)>) -> bool {
    let mut open: Vec<(String, TextSize)> = Vec::new();
    for child in container.children() {
        match child.kind() {
            TAG => {
                let Some(close) = closing_token(&child) else {
                    return false;
                };
                let Some(name) = tag_name(&child) else {
                    return false;
                };
                if close == TAG_SELF_CLOSE || VOID.contains(&name.as_str()) {
                    continue;
                }
                open.push((name, child.text_range().end()));
            }
            END_TAG => {
                if closing_token(&child).is_none() {
                    return false;
                }
                let Some(name) = tag_name(&child) else {
                    return false;
                };
                let Some(i) = open.iter().rposition(|(start, _)| closes(start, &name)) else {
                    return false;
                };
                // Elements left open inside it must be ones HTML lets you leave open.
                if open[i + 1..]
                    .iter()
                    .any(|(n, _)| !OPTIONAL_END.contains(&n.as_str()))
                {
                    return false;
                }
                let (_, start) = open[i].clone();
                open.truncate(i);
                pairs.push((start, child.text_range().start()));
            }
            _ => {}
        }
    }
    open.iter().all(|(n, _)| OPTIONAL_END.contains(&n.as_str()))
}

/// Content of `<pre>`, `<textarea>`, `<script>`, `<style>`, `<title>` and of elements
/// styled `whitespace-pre*` / `white-space`, plus HTML comments.
fn protected_ranges(root: &SyntaxNode, len: TextSize) -> Vec<(TextSize, TextSize)> {
    let mut ranges = Vec::new();
    let tags: Vec<SyntaxNode> = root
        .descendants()
        .filter(|n| matches!(n.kind(), TAG | END_TAG))
        .collect();
    let names: Vec<Option<String>> = tags.iter().map(tag_name).collect();
    for (i, tag) in tags.iter().enumerate() {
        if tag.kind() != TAG || closing_token(tag) == Some(TAG_SELF_CLOSE) {
            continue;
        }
        let Some(name) = names[i].clone() else {
            continue;
        };
        // The whole tag, so `@class([...])`, `:class` and `style` count too.
        let tag_text = tag.text().to_string().to_ascii_lowercase();
        let styled = ["whitespace-pre", "whitespace-break-spaces", "white-space"]
            .iter()
            .any(|s| tag_text.contains(s));
        if !(PROTECTED.contains(&name.as_str()) || styled) || VOID.contains(&name.as_str()) {
            continue;
        }
        // Find the matching end tag, counting nested elements with the same name.
        let mut level = 0usize;
        let mut end = len;
        for (later, later_name) in tags[i + 1..].iter().zip(&names[i + 1..]) {
            if later_name.as_deref() != Some(name.as_str()) {
                continue;
            }
            if later.kind() == TAG && closing_token(later) != Some(TAG_SELF_CLOSE) {
                level += 1;
            } else if later.kind() == END_TAG {
                if level == 0 {
                    end = later.text_range().start();
                    break;
                }
                level -= 1;
            }
        }
        ranges.push((tag.text_range().end(), end));
    }
    // HTML comments are loose tokens: from `<!--` to the next `-->`.
    let mut comment_start = None;
    for token in root
        .descendants_with_tokens()
        .filter_map(|e| e.into_token())
    {
        match token.kind() {
            HTML_COMMENT_OPEN if comment_start.is_none() => {
                comment_start = Some(token.text_range().start());
            }
            HTML_COMMENT_CLOSE => {
                if let Some(start) = comment_start.take() {
                    ranges.push((start, token.text_range().end()));
                }
            }
            _ => {}
        }
    }
    if let Some(start) = comment_start {
        ranges.push((start, len));
    }
    ranges
}

/// A tag whose name comes from Blade (`<{{ $tag }} title="...">`) isn't parsed as a
/// tag, so its attribute values would look like free text. Protect it from `<` to the
/// first `>` outside quotes.
fn dynamic_tag_ranges(tokens: &[SyntaxToken], len: TextSize) -> Vec<(TextSize, TextSize)> {
    let mut ranges = Vec::new();
    let mut i = 0;
    while i + 1 < tokens.len() {
        let token = &tokens[i];
        let next = tokens[i + 1].kind();
        let text = token.text();
        let opener = if text.ends_with("</") {
            2
        } else if text.ends_with('<') {
            1
        } else {
            0
        };
        if token.kind() != TEXT
            || opener == 0
            || !matches!(next, ECHO_OPEN | RAW_ECHO_OPEN | DIRECTIVE_NAME)
        {
            i += 1;
            continue;
        }
        let start = token.text_range().end() - TextSize::from(opener as u32);
        let mut end = len;
        let mut quote = None;
        'scan: for later in &tokens[i + 1..] {
            if later.kind() != TEXT {
                continue;
            }
            for (at, c) in later.text().char_indices() {
                match (quote, c) {
                    (None, '"' | '\'') => quote = Some(c),
                    (Some(q), c) if c == q => quote = None,
                    (None, '>') => {
                        end = later.text_range().start() + TextSize::from(at as u32 + 1);
                        break 'scan;
                    }
                    _ => {}
                }
            }
        }
        ranges.push((start, end));
        i += 1;
    }
    ranges
}
