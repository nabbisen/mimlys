//! `mimlys metrics [--task T]` (REQ-OBS-003).

use crate::app::{AppError, ReadApp};
use crate::messages;
use crate::output::Output;

/// Prints the derived metrics.
pub fn run(app: &ReadApp, task: Option<&str>, out: &Output) -> Result<(), AppError> {
    let task_id = match task {
        Some(t) => Some(app.resolve_task(t)?),
        None => None,
    };
    let metrics = app.reader.get_metrics(task_id)?;
    for (group, map) in [
        ("tasks_by_state", &metrics.tasks_by_state),
        ("events_by_name", &metrics.events_by_name),
        ("rejections_by_code", &metrics.rejections_by_code),
        ("denials_by_reason", &metrics.denials_by_reason),
        ("denials_by_grant_kind", &metrics.denials_by_grant_kind),
        ("halts_by_reason", &metrics.halts_by_reason),
        ("approvals_by_decision", &metrics.approvals_by_decision),
        (
            "plan_approvals_by_decision",
            &metrics.plan_approvals_by_decision,
        ),
        ("actions_by_status", &metrics.actions_by_status),
    ] {
        for (k, v) in map {
            let line = messages::metric_line(&format!("{group}.{k}"), *v);
            // A name a newer release wrote is counted like any other, and marked (REQ-MAIN-006).
            let unknown = metrics
                .unknown_to_this_release
                .iter()
                .any(|w| w.field == group && &w.word == k);
            out.line(messages::marked(&line, unknown));
        }
    }
    // REQ-OBS-010: what the tasks at each effort level cost.
    for (level, at) in &metrics.by_effort {
        for (state, count) in &at.tasks_by_state {
            out.line(messages::metric_line(
                &format!("by_effort.{level}.tasks_by_state.{state}"),
                *count,
            ));
        }
        for (name, value) in [
            ("steps", at.steps),
            ("model_ms", at.model_ms),
            ("prompt_tokens", at.prompt_tokens),
            ("cached_tokens", at.cached_tokens),
            ("completion_tokens", at.completion_tokens),
        ] {
            out.line(messages::metric_line(
                &format!("by_effort.{level}.{name}"),
                value,
            ));
        }
    }
    // REQ-OBS-009: what the executions waited for a slot and the requests for the engine's gate.
    for (name, value) in [
        ("admission_wait_ms", metrics.admission_wait_ms),
        ("admission_waits", metrics.admission_waits),
        ("line_wait_ms", metrics.line_wait_ms),
        ("line_waits", metrics.line_waits),
        ("engine_wait_ms", metrics.engine_wait_ms),
        ("engine_waits", metrics.engine_waits),
    ] {
        out.line(messages::metric_line(name, value));
    }
    let c = &metrics.context;
    out.line(messages::metric_line(
        "context.measured_steps",
        c.measured_steps,
    ));
    if let Some(v) = c.context_chars_avg {
        out.line(messages::metric_line("context.context_chars_avg", v));
    }
    if let Some(v) = c.prefix_ratio {
        out.line(messages::metric_ratio("context.prefix_ratio", v));
    }
    if let Some(v) = c.compression_ratio {
        out.line(messages::metric_ratio("context.compression_ratio", v));
    }
    out.line(messages::metric_line(
        "context.compressed_steps",
        c.compressed_steps,
    ));
    out.line(messages::metric_line(
        "context.dropped_steps",
        c.dropped_steps,
    ));
    out.line(messages::metric_line(
        "context.over_budget_steps",
        c.over_budget_steps,
    ));
    if let Some(v) = c.model_ms_avg {
        out.line(messages::metric_line("model.ms_avg", v.max(0) as u64));
    }
    out.line(messages::metric_line(
        "model.prompt_tokens",
        c.prompt_tokens,
    ));
    out.line(messages::metric_line(
        "model.completion_tokens",
        c.completion_tokens,
    ));
    out.line(messages::metric_line(
        "model.cached_tokens",
        c.cached_tokens,
    ));
    if let Some(v) = c.chars_per_prompt_token {
        out.line(messages::metric_ratio("model.chars_per_prompt_token", v));
    }
    out.value(&metrics);
    Ok(())
}
