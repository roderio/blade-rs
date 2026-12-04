//! What the layout needs to know about a parsed template: which start and end tags
//! pair up (for indentation), which regions are whitespace-sensitive (never touched),
//! and how deep each position is.

use blade_syntax::SyntaxKind::{
    self, ATTRIBUTE, BODY, END_TAG, HTML_COMMENT_CLOSE, HTML_COMMENT_OPEN, ROOT, TAG, TAG_CLOSE,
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
}

impl Structure {
    pub fn new(text: &str) -> Self {
        let root = blade_syntax::parse(text).syntax();
        let mut pairs = Vec::new();
        let mut pairable = true;
        for container in root
            .descendants()
            .filter(|n| matches!(n.kind(), ROOT | BODY))
        {
            pairable &= pair_children(&container, &mut pairs);
        }
        let protected = protected_ranges(&root, TextSize::of(text));
        Self {
            root,
            pairs,
            pairable,
            protected,
        }
    }

    pub fn is_protected(&self, offset: TextSize) -> bool {
        self.protected
            .iter()
            .any(|&(start, end)| start <= offset && offset < end)
    }

    /// The token starting at, or containing, `offset`.
    pub fn token_at(&self, offset: TextSize) -> Option<SyntaxToken> {
        if offset >= self.root.text_range().end() {
            return None;
        }
        self.root.token_at_offset(offset).right_biased()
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
    for (i, tag) in tags.iter().enumerate() {
        if tag.kind() != TAG || closing_token(tag) == Some(TAG_SELF_CLOSE) {
            continue;
        }
        let Some(name) = tag_name(tag) else { continue };
        let styled = tag.children().filter(|c| c.kind() == ATTRIBUTE).any(|a| {
            let text = a.text().to_string().to_ascii_lowercase();
            text.contains("whitespace-pre") || text.contains("white-space")
        });
        if !(PROTECTED.contains(&name.as_str()) || styled) || VOID.contains(&name.as_str()) {
            continue;
        }
        // Find the matching end tag, counting nested elements with the same name.
        let mut level = 0usize;
        let mut end = len;
        for later in &tags[i + 1..] {
            if tag_name(later).as_deref() != Some(name.as_str()) {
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

