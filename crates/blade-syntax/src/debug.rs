//! Human-readable views of a syntax tree, for tests and debugging.

use rowan::NodeOrToken;

use crate::SyntaxNode;

/// Prints a tree as an s-expression: nodes as `(KIND children...)`, tokens as their
/// quoted text. For example `{{ $x }}` gives `(ROOT (ECHO "{{" " $x " "}}"))`.
pub fn sexp(node: &SyntaxNode) -> String {
    let mut out = String::new();
    write_node(node, &mut out);
    out
}

/// Prints a tree one element per line, indented two spaces per level, with byte
/// ranges. Tokens also show their quoted text:
///
/// ```text
/// ROOT@0..8
///   ECHO@0..8
///     ECHO_OPEN@0..2 "{{"
/// ```
pub fn tree(node: &SyntaxNode) -> String {
    let mut out = String::new();
    let mut depth = 0;
    for event in node.preorder_with_tokens() {
        let element = match event {
            rowan::WalkEvent::Enter(element) => element,
            rowan::WalkEvent::Leave(element) => {
                if element.as_node().is_some() {
                    depth -= 1;
                }
                continue;
            }
        };
        let range = element.text_range();
        let indent = "  ".repeat(depth);
        let line = match &element {
            NodeOrToken::Node(n) => format!(
                "{indent}{:?}@{}..{}",
                n.kind(),
                u32::from(range.start()),
                u32::from(range.end())
            ),
            NodeOrToken::Token(t) => format!(
                "{indent}{:?}@{}..{} {:?}",
                t.kind(),
                u32::from(range.start()),
                u32::from(range.end()),
                t.text()
            ),
        };
        out.push_str(&line);
        out.push('\n');
        if element.as_node().is_some() {
            depth += 1;
        }
    }
    out
}

fn write_node(node: &SyntaxNode, out: &mut String) {
    out.push('(');
    out.push_str(&format!("{:?}", node.kind()));
    for child in node.children_with_tokens() {
        out.push(' ');
        match child {
            NodeOrToken::Node(n) => write_node(&n, out),
            NodeOrToken::Token(t) => out.push_str(&format!("{:?}", t.text())),
        }
    }
    out.push(')');
}
