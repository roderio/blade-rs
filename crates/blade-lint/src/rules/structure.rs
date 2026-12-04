//! `forelse` and `content-outside-section`.

use blade_syntax::SyntaxKind::{
    BLOCK, BODY, COMMENT, DIRECTIVE, DIRECTIVE_ARGS, DOCTYPE, ECHO, END_TAG, HTML_COMMENT_OPEN,
    RAW_ECHO, TAG, TEXT, WHITESPACE,
};
use blade_syntax::{SyntaxNode, TextRange, TextSize};

use super::{Ctx, Finding, directive_name};

/// `@if($items) @foreach($items as $i) ... @endforeach @else none @endif` is what
/// `@forelse($items as $i) ... @empty none @endforelse` exists for.
pub(crate) fn forelse(ctx: &Ctx, out: &mut Vec<Finding>) {
    for block in ctx.nodes(BLOCK) {
        let directives: Vec<_> = block.children().filter(|c| c.kind() == DIRECTIVE).collect();
        let names: Vec<_> = directives.iter().filter_map(directive_name).collect();
        if names != ["@if", "@else", "@endif"] {
            continue;
        }
        let Some(first_body) = block.children().find(|c| c.kind() == BODY) else {
            continue;
        };
        let Some(expr) = only_foreach(&first_body).as_ref().and_then(iterated) else {
            continue;
        };
        if args(&directives[0]).is_some_and(|a| checks_not_empty(&a, &expr)) {
            out.push(Finding {
                message:
                    "use @forelse ... @empty ... @endforelse instead of @if, @foreach and @else"
                        .into(),
                range: directives[0].text_range(),
            });
        }
    }
}

/// The body's only content (ignoring whitespace and comments), if it's a `@foreach`
/// block.
fn only_foreach(body: &SyntaxNode) -> Option<SyntaxNode> {
    let mut content = body.children_with_tokens().filter(|c| match c.kind() {
        WHITESPACE | COMMENT => false,
        TEXT => c.as_token().is_some_and(|t| !t.text().trim().is_empty()),
        _ => true,
    });
    let block = content.next()?.into_node()?;
    if content.next().is_some() || block.kind() != BLOCK {
        return None;
    }
    let opener = block.children().find(|c| c.kind() == DIRECTIVE)?;
    (directive_name(&opener)? == "@foreach").then_some(opener)
}

/// Conditions that mean "`{}` has items", compared with all whitespace removed. Only
/// these make `@forelse` a drop-in replacement: `@if(is_array($x))` is a type check,
/// and null-safe checks (`$x`, `!empty($x)`, `filled($x)`) would turn a null into a
/// crash, since `@forelse` runs `foreach` on the value. These all fail on null already.
const NOT_EMPTY: &[&str] = &[
    "count({})",
    "count({})>0",
    "count({})>=1",
    "count({})!=0",
    "count({})!==0",
    "sizeof({})",
    "sizeof({})>0",
    "{}->count()",
    "{}->count()>0",
    "{}->isNotEmpty()",
    "!{}->isEmpty()",
];

/// Whether the `@if` args `(...)` check that `expr` is not empty.
fn checks_not_empty(if_args: &str, expr: &str) -> bool {
    let squash = |s: &str| s.chars().filter(|c| !c.is_whitespace()).collect::<String>();
    let Some(condition) = if_args.strip_prefix('(').and_then(|a| a.strip_suffix(')')) else {
        return false;
    };
    let (condition, expr) = (squash(condition), squash(expr));
    NOT_EMPTY
        .iter()
        .any(|shape| shape.replace("{}", &expr) == condition)
}

/// `$users` from `@foreach($users as $u)`.
fn iterated(foreach: &SyntaxNode) -> Option<String> {
    let args = args(foreach)?;
    let inner = args.strip_prefix('(')?.strip_suffix(')')?;
    let at = inner.to_ascii_lowercase().find(" as ")?;
    let expr = inner[..at].trim();
    (!expr.is_empty()).then(|| expr.to_string())
}

fn args(directive: &SyntaxNode) -> Option<String> {
    directive
        .children_with_tokens()
        .find(|c| c.kind() == DIRECTIVE_ARGS)
        .and_then(|c| c.into_token())
        .map(|t| t.text().to_string())
}

/// Blade compiles `@extends` into a footer that renders the layout after everything
/// else, so output outside `@section` comes out before the layout's `<html>`.
pub(crate) fn content_outside_section(ctx: &Ctx, out: &mut Vec<Finding>) {
    let extends = ctx.root.children().any(|c| {
        c.kind() == DIRECTIVE
            && directive_name(&c).is_some_and(|n| n == "@extends" || n == "@extendsfirst")
    });
    if !extends {
        return;
    }
    let first = ctx
        .root
        .children_with_tokens()
        .find_map(|c| match c.kind() {
            ECHO | RAW_ECHO | TAG | END_TAG | DOCTYPE | HTML_COMMENT_OPEN => Some(c.text_range()),
            TEXT => {
                let token = c.as_token()?;
                let text = token.text();
                // A byte-order mark is invisible and Blade passes it through harmlessly.
                let blank = |c: char| c.is_whitespace() || c == '\u{feff}';
                let trimmed = text.trim_start_matches(blank);
                (!trimmed.is_empty()).then(|| {
                    let start = token.text_range().start()
                        + TextSize::of(&text[..text.len() - trimmed.len()]);
                    // Stop at the end of the text, not the line break after it.
                    let len = TextSize::of(trimmed.trim_end_matches(blank));
                    TextRange::at(start, len)
                })
            }
            _ => None,
        });
    if let Some(range) = first {
        out.push(Finding {
            message: "content outside @section is printed before the layout this view @extends"
                .into(),
            range,
        });
    }
}
