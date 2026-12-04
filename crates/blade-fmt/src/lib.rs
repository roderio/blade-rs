//! A formatter for Laravel Blade templates, built not to change what they render.
//!
//! ```
//! use blade_fmt::{Options, Outcome, format};
//!
//! let input = "<div>\n@if($user)\n<p>{{$user->name}}</p>\n@endif\n</div>\n";
//! let Outcome::Formatted(output) = format(input, &Options::default()) else { panic!() };
//! assert_eq!(output, "<div>\n    @if ($user)\n        <p>{{ $user->name }}</p>\n    @endif\n</div>\n");
//! ```
//!
//! The formatter only changes whitespace, plus two token edits Blade itself ignores:
//! the spacing inside echoes (`{{$x}}` → `{{ $x }}`) and between a control directive
//! and its arguments (`@if($x)` → `@if ($x)`). Whitespace-sensitive content (`<pre>`,
//! `<textarea>`, `<script>`, `<style>`, `whitespace-pre` elements, `@verbatim`, `@php`,
//! comments) is left byte for byte. Every result is checked by [`equivalent`] before
//! it's returned; anything that can't be proven equivalent is left unformatted.

mod edits;
mod guard;
mod layout;
mod structure;
mod wrap;

pub use guard::equivalent;

/// How to format.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Options {
    /// Spaces per indentation level, when `use_tabs` is false.
    pub indent_width: usize,
    pub use_tabs: bool,
    /// Lines longer than this get their tag's attributes wrapped, one per line.
    pub line_width: usize,
    pub wrap_attributes: bool,
}

impl Default for Options {
    fn default() -> Self {
        Self {
            indent_width: 4,
            use_tabs: false,
            line_width: 120,
            wrap_attributes: true,
        }
    }
}

impl Options {
    pub(crate) fn indent(&self, depth: usize) -> String {
        if self.use_tabs {
            "\t".repeat(depth)
        } else {
            " ".repeat(depth * self.indent_width)
        }
    }
}

/// The result of formatting one template.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Outcome {
    /// Already formatted.
    Unchanged,
    /// The formatted text.
    Formatted(String),
    /// Left as it is, with the reason.
    Skipped(String),
}

/// Formats a template. Never fails, and doesn't change what it renders: when that can't
/// be guaranteed, the result is [`Outcome::Skipped`].
pub fn format(text: &str, options: &Options) -> Outcome {
    let original = structure::Structure::new(text);
    if original.has_errors {
        return Outcome::Skipped("the template has syntax errors (see `blade lint`)".into());
    }
    let edited = edits::apply(text, &original);
    // Markdown mail and plain-text templates: indentation is content there, so only the
    // two token edits apply.
    if original.non_html_reason(text).is_some() {
        if !guard::equivalent_to(&original, &edited) {
            return Outcome::Skipped(
                "it couldn't be formatted without risking a change in output".into(),
            );
        }
        return if edited == text {
            Outcome::Unchanged
        } else {
            Outcome::Formatted(edited)
        };
    }
    let laid_out = if edited == text {
        layout::apply(&edited, &original, options)
    } else {
        layout::apply(&edited, &structure::Structure::new(&edited), options)
    };
    let wrapped = if options.wrap_attributes {
        wrap::apply(&laid_out, options)
    } else {
        laid_out
    };
    if !guard::equivalent_to(&original, &wrapped) {
        return Outcome::Skipped(
            "it couldn't be formatted without risking a change in output".into(),
        );
    }
    if wrapped == text {
        Outcome::Unchanged
    } else {
        Outcome::Formatted(wrapped)
    }
}

/// The line ending most lines of `text` use, for line breaks the formatter adds.
pub(crate) fn main_ending(text: &str) -> &'static str {
    let crlf = text.matches("\r\n").count();
    let lf = text.matches('\n').count() - crlf;
    if crlf > lf { "\r\n" } else { "\n" }
}
