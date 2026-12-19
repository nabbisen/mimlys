//! `mimlys reject <task> [--note T] [--halt] [--approval ID | --plan VERSION]` (REQ-APR-007): the
//! flags name what the rejection answers, as `approve`'s do.

use crate::app::{App, AppError};
use crate::commands::finish;
use crate::follow;
use crate::output::Output;
use crate::prompt::Interaction;

/// Rejects the pending action; the task continues (follow mode) or halts.
pub async fn run(
    app: &App,
    task: &str,
    note: Option<String>,
    halt: bool,
    names: (Option<String>, Option<u32>),
    interaction: &mut dyn Interaction,
    out: &Output,
) -> Result<(), AppError> {
    let id = app.resolve_task(task)?;
    let answering = crate::commands::approve::answering(app, id, names)?;
    // The stop signals first: the request starts the task (handoff 014e-5).
    let signals = follow::listen(app, interaction);
    signals.requesting(follow::InRequest::other(app, out, !app.detach), |request| {
        app.client.under(request).reject_action(
            id,
            note,
            if halt { Some(true) } else { None },
            answering,
        )
    })?;
    finish(app, id, &signals, interaction, out).await
}
