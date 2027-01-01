//! `mimlys task show|list|resume|pause|cancel` (REQ-TASK-005, REQ-TASK-006).

use crate::app::{App, AppError, Fault, ReadApp};
use crate::client::Deleted;
use crate::commands::{finish, parse_duration_ms, print_view};
use crate::follow;
use crate::messages;
use crate::output::Output;
use crate::prompt::Interaction;
use mimlys_core::clock::Clock;
use mimlys_core::runtime::TaskShown;
use mimlys_core::task::Extension;

/// `task show`.
///
/// With `arguments`, the action waiting for approval is followed by every one
/// of its arguments in full, sanitized (REQ-APR-002); the JSON always carries
/// them, in `pending_approval.arguments`.
pub fn show(app: &ReadApp, task: &str, arguments: bool, out: &Output) -> Result<(), AppError> {
    let id = app.resolve_task(task)?;
    // A record that a newer release wrote is shown as written and marked, never a failure
    // (REQ-MAIN-006): the view of every record that reads is what it always was.
    let (mut view, newer) = match app.reader.show_task(id)? {
        TaskShown::Whole { view, newer } => (*view, newer),
        TaskShown::Newer {
            task_id,
            record,
            others,
        } => {
            for line in messages::show_newer_task_lines(&task_id.to_string(), &record, &others) {
                out.line(line);
            }
            let mut value = serde_json::json!({ "task": record.to_json() });
            if !others.is_empty() {
                value["unknown_records"] = unknown_records_json(&others);
            }
            out.value(&value);
            return Ok(());
        }
    };
    // A `running` task whose execution waits for a slot among the user's runtimes says why
    // (external design §19.3); the registry knows, the store does not.
    if view.task.state == mimlys_core::task::TaskState::Running {
        view.waiting = crate::machine::waiting_of(
            crate::registry::default_dir(),
            &app.data_dir.to_string_lossy(),
            &id.to_string(),
        );
        // A daemon that has no step to run the task says so; the store says `running` all the
        // same, and nothing is written for it (handoff 018b-8).
        let id_text = id.to_string();
        view.stalled = crate::daemon::command::stalled_in(&app.loaded)
            .into_iter()
            .find(|s| s.task_id == id_text)
            .map(|s| mimlys_core::runtime::Stall { error: s.error });
    }
    // The backend's `context_chars` as the configuration has it now: the task's budget follows it
    // (external design §19.4).
    let backend_context = app
        .loaded
        .config
        .backends
        .get(&view.effort.envelope.backend)
        .map(|b| b.context_chars);
    // The same budget, for a script (`cost.context_chars`, `cost.context_source`).
    view.cost
        .set_context(view.effort.envelope.context_chars, backend_context);
    for line in messages::show_lines(&view, backend_context) {
        out.line(line);
    }
    if let Some((count, paths)) = app.reader.links_left_out(id) {
        out.line(messages::links_left_out(count, &paths));
    }
    for record in &newer {
        out.line(messages::newer_record_line(
            record.kind.name(),
            &record.key,
            &record.newer.words,
        ));
    }
    if let Some(approval) = &view.pending_approval {
        out.line("");
        let on_reject = app.on_reject_of(&view.task.profile);
        out.line(crate::prompt::approval_text(approval, None, on_reject).trim_end_matches('\n'));
        if arguments {
            out.line("");
            out.line(crate::prompt::arguments_in_full(approval));
        }
    } else if arguments {
        out.line("");
        out.line(messages::NO_ARGUMENTS_TO_SHOW);
    }
    if let Some(question) = &view.pending_question {
        out.line("");
        out.line(crate::prompt::question_text(question).trim_end_matches('\n'));
    }
    if newer.is_empty() {
        out.value(&view);
    } else {
        let mut value = serde_json::to_value(&view).unwrap_or_default();
        value["unknown_records"] = unknown_records_json(&newer);
        out.value(&value);
    }
    Ok(())
}

/// The records of a task that hold a word this release does not know, for `--json`: each as it
/// was written, with the words listed in it (REQ-MAIN-006).
fn unknown_records_json(records: &[mimlys_core::newer::NewerRecord]) -> serde_json::Value {
    serde_json::Value::Array(
        records
            .iter()
            .map(|r| {
                serde_json::json!({
                    "kind": r.kind.name(),
                    "key": r.key,
                    "record": r.newer.to_json(),
                })
            })
            .collect(),
    )
}

/// `task list`.
pub fn list(app: &ReadApp, out: &Output) -> Result<(), AppError> {
    let tasks = app.reader.list_tasks()?;
    if !tasks.is_empty() {
        out.line(messages::LIST_HEADER);
    }
    let mut rows = Vec::new();
    // What a daemon says no step runs, asked once, and only when a task is `running` (handoff
    // 018b-8): the store says `running` of it all the same.
    let stalled = if tasks.iter().any(|t| t.state == "running") {
        crate::daemon::command::stalled_in(&app.loaded)
    } else {
        Vec::new()
    };
    for t in &tasks {
        // A snapshot or a promotion of a newer release is left out of the footprint, not a
        // failure of the listing (REQ-MAIN-006).
        let (snapshots, promotions, _) =
            mimlys_core::runtime::readable_footprint_records(app.reader.persistence(), t.task_id)?;
        let footprint = app.reader.footprint(t.task_id, &snapshots, &promotions)?;
        let mut row = serde_json::json!({
            "task_id": t.task_id, "goal": t.goal, "state": t.state, "created_at": t.created_at, "updated_at": t.updated_at,
            "footprint": footprint,
        });
        let task_text = t.task_id.to_string();
        let stall = stalled.iter().find(|s| s.task_id == task_text);
        if let Some(stall) = stall {
            row["stalled"] = serde_json::json!({ "error": stall.error });
        }
        mimlys_core::newer::mark(&mut row, &t.unknown);
        rows.push(row);
        // The state, marked when it is the word that is not known; any other word of the record
        // that is not known follows the state.
        let state_unknown = t.unknown.iter().any(|w| w.field == "state");
        let mut others: Vec<String> = t
            .unknown
            .iter()
            .filter(|w| w.field != "state")
            .map(|w| format!("{} `{}` {}", w.field, w.word, messages::UNKNOWN_MARKER))
            .collect();
        if let Some(stall) = stall {
            others.push(messages::stalled_in_list(&stall.error));
        }
        let state = messages::marked(&t.state, state_unknown);
        out.line(format!(
            "{}  {:<20}  {}  {:>10} B  {}{}",
            t.task_id,
            state,
            t.updated_at.to_rfc3339(),
            footprint.workspace_bytes + footprint.object_bytes_exclusive + footprint.blob_bytes,
            serde_json::to_string(&t.goal).unwrap_or_default(),
            if others.is_empty() {
                String::new()
            } else {
                format!("  [{}]", others.join(", "))
            }
        ));
    }
    if tasks.is_empty() {
        out.line(messages::LIST_EMPTY);
    }
    out.value(&rows);
    Ok(())
}

/// The line that says a task began under another configuration, when it did (REQ-CAP-010): the
/// policy it recorded when it was created is not the one in force now. A task follows its profile
/// as configured; the line says so, once, where the task starts again.
pub fn another_configuration(
    task: &mimlys_core::task::Task,
    current: &mimlys_core::hash::Hash,
) -> Option<String> {
    (task.versions.policy_hash != *current).then(|| {
        messages::began_under_another_configuration(&task.task_id.to_string(), &task.profile)
    })
}

/// `task resume`, with optional extensions from `halted`.
pub async fn resume(
    app: &App,
    task: &str,
    extend_steps: Option<u32>,
    extend_deadline: Option<&str>,
    interaction: &mut dyn Interaction,
    out: &Output,
) -> Result<(), AppError> {
    let id = app.resolve_task(task)?;
    let extend = if extend_steps.is_some() || extend_deadline.is_some() {
        let deadline = match extend_deadline {
            Some(d) => Some(
                mimlys_core::clock::SystemClock
                    .now()
                    .plus_millis(parse_duration_ms(d)?)
                    .map_err(|e| AppError::Io {
                        detail: e.to_string(),
                        fault: Fault::InvalidRequest,
                    })?,
            ),
            None => None,
        };
        Some(Extension {
            steps: extend_steps,
            deadline,
        })
    } else {
        None
    };
    if let Some(line) = another_configuration(&app.reader.get_task(id)?.task, &app.policy.hash()) {
        out.line(line);
    }
    // The stop signals first: the request starts the task (handoff 014e-5).
    let signals = follow::listen(app, interaction);
    signals.requesting(follow::InRequest::other(app, out, !app.detach), |request| {
        app.client.under(request).resume_task(id, extend)
    })?;
    finish(app, id, &signals, interaction, out).await
}

/// `task pause`: only meaningful for a task this process runs; from
/// another process the task is never `running` (the data directory is locked).
pub fn pause(app: &App, task: &str, out: &Output) -> Result<(), AppError> {
    let id = app.resolve_task(task)?;
    let signals = follow::listen_alone(app);
    signals.requesting(follow::InRequest::alone(app, out), |request| {
        app.client.under(request).pause_task(id)
    })?;
    print_view(&app.reader.get_task(id)?, out);
    Ok(())
}

/// `task delete` (RFC 006 §6): the plan is shown, the user confirms, rows first then files.
pub fn delete(
    app: &App,
    task: &str,
    audit: bool,
    yes: bool,
    interaction: &mut dyn Interaction,
    out: &Output,
) -> Result<(), AppError> {
    let id = app.resolve_task(task)?;
    let view = app.reader.get_task(id)?;
    if !view.task.state.is_terminal() {
        return Err(AppError::Runtime(
            mimlys_core::runtime::RuntimeError::State(mimlys_core::task::StateError::Illegal {
                from: view.task.state.name().into(),
                input: "delete_task".into(),
            }),
        ));
    }
    for line in messages::delete_plan(&id.to_string(), &view.footprint, audit) {
        out.line(line);
    }
    let confirmed = yes
        || (interaction.interactive()
            && !out.json()
            && interaction.confirm(messages::DELETE_CONFIRM));
    if !confirmed {
        out.line(messages::DELETE_NOT_CONFIRMED);
        out.value(&serde_json::json!({ "footprint": view.footprint, "deleted": false }));
        return Ok(());
    }
    // A deletion sent once more that took effect before: the task is gone, and what it held is
    // what was shown above (the first answer is not kept).
    let signals = follow::listen_alone(app);
    let deleted = signals.requesting(follow::InRequest::alone(app, out), |request| {
        app.client.under(request).delete_task(id, audit)
    })?;
    let footprint = match deleted {
        Deleted::Footprint(footprint) => footprint,
        Deleted::Gone => view.footprint.clone(),
    };
    out.line(messages::deleted(&id.to_string()));
    out.value(&serde_json::json!({ "footprint": footprint, "deleted": true, "audit": audit }));
    Ok(())
}

/// `task cancel`.
pub fn cancel(app: &App, task: &str, out: &Output) -> Result<(), AppError> {
    let id = app.resolve_task(task)?;
    // A cancel waits for the step in flight, at most LIM-O19: a stop signal is heard meanwhile.
    let signals = follow::listen_alone(app);
    signals.requesting(follow::InRequest::alone(app, out), |request| {
        app.client.under(request).cancel_task(id)
    })?;
    print_view(&app.reader.get_task(id)?, out);
    Ok(())
}
