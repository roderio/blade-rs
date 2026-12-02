//! Which Blade directives open blocks, and what continues or closes them.
//!
//! Names here are lowercase and without the `@`. Blade compiles directives through
//! PHP methods, which are case-insensitive, so `@endPushOnce` and `@endpushonce`
//! are the same directive.

use std::collections::HashSet;

pub(crate) struct BlockSpec {
    pub open: &'static str,
    /// Directives that split the block into another body, like `@else`.
    pub middle: &'static [&'static str],
    /// Directives that end the block. The first one is used in error messages.
    pub close: &'static [&'static str],
    pub args: ArgRule,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum ArgRule {
    /// Opens a block with or without arguments.
    Any,
    /// Opens a block only when it has arguments (`@empty($x)`; a bare `@empty` is the
    /// middle of `@forelse`).
    Required,
    /// Opens a block only with exactly one argument (`@section('a')`); with two it's
    /// inline (`@section('title', 'Home')`). Also `@push`, `@prepend` and `@slot`.
    ExactlyOne,
}

use ArgRule::*;

const fn block(
    open: &'static str,
    middle: &'static [&'static str],
    close: &'static [&'static str],
    args: ArgRule,
) -> BlockSpec {
    BlockSpec {
        open,
        middle,
        close,
        args,
    }
}

static BLOCKS: &[BlockSpec] = &[
    block("if", &["elseif", "else"], &["endif"], Any),
    block("unless", &["else"], &["endunless"], Any),
    block("isset", &["else"], &["endisset"], Any),
    block("empty", &["else"], &["endempty"], Required),
    block("auth", &["elseauth", "else"], &["endauth"], Any),
    block("guest", &["elseguest", "else"], &["endguest"], Any),
    block("production", &["else"], &["endproduction"], Any),
    block("env", &["else"], &["endenv"], Any),
    block("hassection", &["else"], &["endif"], Any),
    block("sectionmissing", &["else"], &["endif"], Any),
    block("can", &["elsecan", "else"], &["endcan"], Any),
    block("cannot", &["elsecannot", "else"], &["endcannot"], Any),
    block("canany", &["elsecanany", "else"], &["endcanany"], Any),
    block("foreach", &[], &["endforeach"], Any),
    block("for", &[], &["endfor"], Any),
    block("while", &[], &["endwhile"], Any),
    block("forelse", &["empty"], &["endforelse"], Any),
    block("switch", &["case", "default"], &["endswitch"], Any),
    block(
        "section",
        &[],
        &["endsection", "show", "stop", "append", "overwrite"],
        ExactlyOne,
    ),
    // `@push('name', 'content')` appends immediately (Laravel's startPush), no closer.
    block("push", &[], &["endpush"], ExactlyOne),
    block("prepend", &[], &["endprepend"], ExactlyOne),
    block("pushonce", &[], &["endpushonce"], Any),
    block("prependonce", &[], &["endprependonce"], Any),
    block("pushif", &[], &["endpushif"], Any),
    block("once", &[], &["endonce"], Any),
    block("error", &[], &["enderror"], Any),
    block("fragment", &[], &["endfragment"], Any),
    block("session", &[], &["endsession"], Any),
    block("context", &[], &["endcontext"], Any),
    block("component", &[], &["endcomponent"], Any),
    block("slot", &[], &["endslot"], ExactlyOne),
    // Livewire
    block("teleport", &[], &["endteleport"], Any),
    block("script", &[], &["endscript"], Any),
    block("assets", &[], &["endassets"], Any),
    block("persist", &[], &["endpersist"], Any),
];

/// The built-in block that `name` opens, given its argument text (with parentheses).
pub(crate) fn block_for_opener(name: &str, args: Option<&str>) -> Option<&'static BlockSpec> {
    let spec = BLOCKS.iter().find(|b| b.open == name)?;
    let count = args.map_or(0, top_level_arg_count);
    let opens = match spec.args {
        Any => true,
        Required => count > 0,
        ExactlyOne => count == 1,
    };
    opens.then_some(spec)
}

/// Whether `name` closes some built-in block (used to report stray closers).
pub(crate) fn is_builtin_closer(name: &str) -> bool {
    BLOCKS.iter().any(|b| b.close.contains(&name))
}

/// Custom conditionals registered with `Blade::if('disk', ...)` give `@disk`,
/// `@unlessdisk`, `@elsedisk` and `@enddisk`. We can't see the PHP that registers
/// them, so we infer them: `X` is custom if the file uses `@endX` and also `@X` or
/// `@unlessX`, and `X` isn't already a built-in.
pub(crate) fn custom_conditionals(names: &HashSet<String>) -> HashSet<String> {
    names
        .iter()
        .filter_map(|n| n.strip_prefix("end"))
        .filter(|x| !x.is_empty())
        .filter(|x| names.contains(*x) || names.contains(&format!("unless{x}")))
        .filter(|x| !matches!(*x, "php" | "verbatim") && !BLOCKS.iter().any(|b| b.open == *x))
        .map(str::to_string)
        .collect()
}

/// Number of comma-separated arguments in `(...)`, ignoring commas nested in
/// brackets or inside PHP strings. `()` has zero.
fn top_level_arg_count(args: &str) -> usize {
    let inner = args
        .strip_prefix('(')
        .and_then(|s| s.strip_suffix(')'))
        .unwrap_or(args);
    if inner.trim().is_empty() {
        return 0;
    }
    let bytes = inner.as_bytes();
    let (mut depth, mut commas, mut i) = (0usize, 0usize, 0usize);
    while i < bytes.len() {
        match bytes[i] {
            b'(' | b'[' | b'{' => depth += 1,
            b')' | b']' | b'}' => depth = depth.saturating_sub(1),
            b',' if depth == 0 => commas += 1,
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
    commas + 1
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn counts_top_level_args() {
        assert_eq!(top_level_arg_count("()"), 0);
        assert_eq!(top_level_arg_count("('a')"), 1);
        assert_eq!(top_level_arg_count("('a', 'b')"), 2);
        assert_eq!(top_level_arg_count("('a, b', [1, 2], f(3, 4))"), 3);
    }
}
