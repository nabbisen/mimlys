//! `mimlys approve <task> [--note T] [--approval ID | --plan VERSION]` (REQ-APR-007,
//! REQ-TASK-015): the action runs in this process; a plan-first task's plan, approved, ends the
//! gate and the task goes on. With `--approval` or `--plan` the decision answers only that
//! request or that version, and is refused, deciding nothing, when it is no longer pending.

use crate::app::{App, AppError};
use crate::commands::finish;
use crate::follow;
use crate::output::Output;
use crate::prompt::Interaction;
use mimlys_core::api::Answering;
use mimlys_core::ids::{ApprovalId, TaskId};

/// Approves the pending action, or the plan the task waits for, with the user's optional note for
/// the model, and follows the task.
pub async fn run(
    app: &App,
    task: &str,
    note: Option<String>,
    names: (Option<String>, Option<u32>),
    interaction: &mut dyn Interaction,
    out: &Output,
) -> Result<(), AppError> {
    let id = app.resolve_task(task)?;
    let answering = answering(app, id, names)?;
    // The stop signals first: the request starts the task (handoff 014e-5).
    let signals = follow::listen(app, interaction);
    signals.requesting(follow::InRequest::other(app, out, !app.detach), |request| {
        app.client
            .under(request)
            .approve_action(id, note, answering)
    })?;
    finish(app, id, &signals, interaction, out).await
}

/// What `--approval` and `--plan` name (REQ-APR-007; external design §10.4): nothing without a flag
/// (what is pending, as before); the plan's version; or the approval request, whose id may be a
/// prefix of four characters or more, resolved against **all** the task's approval requests, as
/// `revoke` resolves a grant, so that the full id is sent and the runtime compares the full id. A
/// request that was asked again is told apart by it: an id that matches none is `not_found`, and a
/// prefix of several asks for more characters.
pub fn answering(
    app: &App,
    task_id: TaskId,
    (approval, plan): (Option<String>, Option<u32>),
) -> Result<Answering, AppError> {
    if let Some(version) = plan {
        return Ok(Answering::plan(version));
    }
    let Some(text) = approval else {
        return Ok(Answering::default());
    };
    if let Ok(uuid) = uuid::Uuid::parse_str(&text) {
        return Ok(Answering::approval(ApprovalId::from_uuid(uuid)));
    }
    if text.len() < 4 {
        return Err(too_short(&format!("`--approval {text}`"), "approval"));
    }
    let matches: Vec<ApprovalId> = app
        .reader
        .persistence()
        .load_approvals(task_id)?
        .iter()
        .map(|a| a.approval_id)
        .filter(|id| id.to_string().starts_with(&text))
        .collect();
    match matches.as_slice() {
        [one] => Ok(Answering::approval(*one)),
        [] => Err(AppError::TaskRef {
            detail: format!("no approval request of the task starts with {text}"),
            not_found: true,
        }),
        many => Err(AppError::TaskRef {
            detail: format!(
                "{} approval requests start with {text}; give more characters",
                many.len()
            ),
            not_found: false,
        }),
    }
}

/// The refusal of an id given as a prefix of fewer than four characters (`--approval`, `revoke`):
/// `invalid_request`, saying how to go on. `shown` is what was typed, in the words of its command;
/// `what` names the id (`approval`, `grant`).
pub fn too_short(shown: &str, what: &str) -> AppError {
    AppError::TaskRef {
        detail: format!("{shown} is too short: give four characters or more of the {what} id"),
        not_found: false,
    }
}
