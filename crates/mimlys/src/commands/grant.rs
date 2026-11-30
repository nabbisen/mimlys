//! `mimlys grant <task> <kind> <scope>` (REQ-CAP-004).

use crate::app::{App, AppError, Fault};
use crate::client::Applied;
use crate::commands::{finish, listen_unless_running};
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
    // The stop signals before the request, when it cannot wait for a step (handoff 014e-5).
    let early = listen_unless_running(app, id, interaction)?;
    // Sent once, but a repeat after a broken connection may find it recorded and its task deleted
    // since: it took effect, and the task is gone.
    let granted = match &early {
        Some(signals) => signals.requesting(follow::InRequest::other(app), || {
            app.client.grant_capability(id, kind)
        }),
        None => app.client.grant_capability(id, kind),
    };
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
    let signals = early.unwrap_or_else(|| follow::listen(app, interaction));
    finish(app, id, &signals, interaction, out).await
}
