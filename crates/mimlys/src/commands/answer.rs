//! `mimlys answer <task> <text>` (REQ-APR-010).

use crate::app::{App, AppError};
use crate::commands::finish;
use crate::follow;
use crate::output::Output;
use crate::prompt::Interaction;

/// Answers the pending question and follows the task.
pub async fn run(
    app: &App,
    task: &str,
    text: &str,
    interaction: &mut dyn Interaction,
    out: &Output,
) -> Result<(), AppError> {
    let id = app.resolve_task(task)?;
    // The stop signals first: the request starts the task (handoff 014e-5).
    let signals = follow::listen(app, interaction);
    signals.requesting(follow::InRequest::other(app, out, !app.detach), |request| {
        app.client.under(request).answer_question(id, text)
    })?;
    finish(app, id, &signals, interaction, out).await
}
