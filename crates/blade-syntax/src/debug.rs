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
