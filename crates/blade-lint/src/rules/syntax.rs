//! `syntax`: every error the parser reports.

use super::{Ctx, Finding};

pub(crate) fn check(ctx: &Ctx, out: &mut Vec<Finding>) {
    out.extend(ctx.parse.errors().iter().map(|e| Finding {
        message: e.message.clone(),
        range: e.range,
    }));
}
