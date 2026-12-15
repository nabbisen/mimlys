//! `mimlys promote <task> [--yes] [--summary] [--patch]` (REQ-WS-007,
//! REQ-SEC-015): the plan, the diff, the user's confirmation, the backup,
//! the writes. `--patch` prints a unified patch and writes nothing.

use crate::app::{App, AppError, ReadApp};
use crate::client::Applied;
use crate::messages;
use crate::output::Output;
use crate::prompt::Interaction;
use mimlys_core::runtime::Reader;
use mimlys_core::snapshot::ChangeKind;

/// `promote --patch`: prints the unified patch and writes nothing. It only
/// reads (REQ-PERS-013): the plan reads the base manifest, the working tree and
/// the project, and records nothing, so it runs on the reader's handle.
pub fn patch(app: &ReadApp, task: &str, out: &Output) -> Result<(), AppError> {
    let id = app.resolve_task(task)?;
    print_patch(&app.reader, id, out)?;
    Ok(())
}

/// What `promote --patch` prints for the task `id`, from the reader's handle, and the plan it
/// printed: `mimlys demo` shows the same lines, by this function, and keeps the text.
pub fn print_patch(
    reader: &Reader,
    id: mimlys_core::ids::TaskId,
    out: &Output,
) -> Result<mimlys_core::snapshot::PromotionPlan, AppError> {
    let plan = reader.promotion_plan(id)?;
    if plan.changes.is_empty() {
        out.line(messages::PROMOTE_NOTHING);
    }
    for (_, diff) in &plan.text_diffs {
        out.line(diff.trim_end_matches('\n'));
    }
    out.value(&plan);
    Ok(plan)
}

/// Plans and, when confirmed, applies a promotion.
pub fn run(
    app: &App,
    task: &str,
    yes: bool,
    summary: bool,
    interaction: &mut dyn Interaction,
    out: &Output,
) -> Result<(), AppError> {
    let id = app.resolve_task(task)?;
    let plan = app.reader.promotion_plan(id)?;
    if plan.changes.is_empty() {
        out.line(messages::PROMOTE_NOTHING);
        out.value(&serde_json::json!({ "plan": plan, "applied": false }));
        return Ok(());
    }
    out.line(messages::promote_header(
        &id.to_string(),
        plan.changes.len(),
    ));
    for c in &plan.changes {
        out.line(messages::promote_change(
            match c.kind {
                ChangeKind::Added => "added",
                ChangeKind::Modified => "modified",
                ChangeKind::Deleted => "deleted",
            },
            &c.path,
            c.bytes,
        ));
    }
    if !plan.excluded.is_empty() {
        out.line(messages::promote_excluded(&plan.excluded));
    }
    if !summary {
        for (_, diff) in &plan.text_diffs {
            out.line("");
            out.line(diff.trim_end_matches('\n'));
        }
    }
    let confirmed = yes
        || (interaction.interactive()
            && !out.json()
            && interaction.confirm(messages::PROMOTE_CONFIRM));
    if !confirmed {
        out.line(messages::PROMOTE_NOT_CONFIRMED);
        out.value(&serde_json::json!({ "plan": plan, "applied": false }));
        return Ok(());
    }
    // See `grant`: a promotion that took effect before, and whose task is gone since.
    let signals = crate::follow::listen_alone(app);
    let Applied::Done(promotion) = signals
        .requesting(crate::follow::InRequest::alone(app, out), |request| {
            app.client.under(request).promote_workspace(id, &plan)
        })?
    else {
        crate::commands::applied_earlier_gone(out, "promote_workspace", id);
        return Ok(());
    };
    out.line(messages::promoted(
        &id.to_string(),
        &promotion.promotion_id.to_string(),
        promotion.files.len(),
        &promotion.backup_snapshot.to_string(),
    ));
    out.value(&serde_json::json!({ "plan": plan, "applied": true, "promotion": promotion }));
    Ok(())
}
