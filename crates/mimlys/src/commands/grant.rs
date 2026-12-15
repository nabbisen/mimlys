//! `mimlys grant <task> <kind> <scope>` (REQ-CAP-004).

use crate::app::{App, AppError, Fault};
use crate::client::Applied;
use crate::commands::finish;
use crate::follow;
use crate::messages;
use crate::output::Output;
use crate::prompt::{Interaction, parse_grant};

/// Issues a grant within the ceiling; a pending approval is asked again
/// under the new grant set.
pub async fn run(
    app: &App,
    task: &str,
    words: &[String],
    interaction: &mut dyn Interaction,
    out: &Output,
) -> Result<(), AppError> {
    let id = app.resolve_task(task)?;
    let kind = parse_grant(&words.join(" ")).map_err(|e| AppError::Io {
        detail: e.to_owned(),
        fault: Fault::InvalidRequest,
    })?;
    app.check_host_tool_grant(&kind)?;
    // The stop signals are heard while the request is in flight, whatever the task's state
    // (handoff 019b, item 3): the request of a task that is running waits for the step in flight,
    // and a second signal leaves it. Without `--json` the command follows the task whatever its
    // state (`finish`), so that the first signal is the task's own and it pauses: the line says
    // so, and says the wait for the step in flight when the task is running (handoff 019b-2,
    // item 2).
    let running = app.reader.get_task(id)?.task.state == mimlys_core::task::TaskState::Running;
    let signals = if out.json() {
        follow::listen_alone(app)
    } else {
        follow::listen(app, interaction)
    };
    // Sent once, but a repeat after a broken connection may find it recorded and its task deleted
    // since: it took effect, and the task is gone.
    let granted = signals.requesting(follow::InRequest::grant(app, out, running), |request| {
        app.client.under(request).grant_capability(id, kind)
    });
    follow::hold_before_follow().await;
    let Applied::Done(grant) = granted? else {
        crate::commands::applied_earlier_gone(out, "grant_capability", id);
        return Ok(());
    };
    out.line(messages::grant_issued(
        &grant.grant_id.to_string(),
        &serde_json::to_string(grant.kind()).unwrap_or_default(),
    ));
    out.value(&grant);
    if out.json() {
        return Ok(());
    }
    finish(app, id, &signals, interaction, out).await
}
