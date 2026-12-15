//! `mimlys reject <task> [--note T] [--halt]` (REQ-APR-007).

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
    interaction: &mut dyn Interaction,
    out: &Output,
) -> Result<(), AppError> {
    let id = app.resolve_task(task)?;
    // The stop signals first: the request starts the task (handoff 014e-5).
    let signals = follow::listen(app, interaction);
    signals.requesting(follow::InRequest::other(app, out, !app.detach), |request| {
        app.client
            .under(request)
            .reject_action(id, note, if halt { Some(true) } else { None })
    })?;
    finish(app, id, &signals, interaction, out).await
}
