//! Lossless parser for Laravel Blade templates. Work in progress.

mod kind;
// TODO(step2 task 4): remove once the parser calls `lex`.
#[allow(dead_code)]
mod lexer;

pub use kind::{BladeLanguage, SyntaxKind, SyntaxNode, SyntaxToken};
