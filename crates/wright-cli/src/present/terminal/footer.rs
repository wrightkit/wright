//! The compact footer that closes a `check` report on the terminal renderer.

use wright_driver::result::Envelope;

use super::super::{RenderContext, ResultPresentation, diagnostic_files};
use super::{note, plural};

pub(super) fn check_footer<T: serde::Serialize + ResultPresentation>(
    ctx: &RenderContext<'_>,
    envelope: &Envelope<T>,
) {
    let files = diagnostic_files(&envelope.diagnostics);
    let mut parts = Vec::new();
    if !files.is_empty() {
        parts.push(plural(files.len(), "file affected", "files affected"));
    }
    if ctx.presentation.interactive {
        parts.push(format!("{} ms", ctx.elapsed.as_millis()));
    }
    if !parts.is_empty() {
        note(ctx, 1, &parts.join(" · "));
    }
}
