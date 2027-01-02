//! `mimlys toolchain list|grant|revoke` (REQ-CONF-008; RFC 011 §7): the
//! read set the worker runs under, declared tool by declared tool, and on
//! Windows the reversible directory permissions the AppContainer needs.
//! On Linux and macOS the kernel takes the paths from the specification, so
//! `grant` and `revoke` have nothing to apply and say so.

use crate::app::{App, AppError, Component, Fault, ReadApp};
use crate::daemon::command::StoppedForRequest;
use crate::daemon::wire::{ToolchainAnswer, ToolchainRequest};
use crate::messages;
use crate::output::Output;
use crate::prompt::Interaction;
use mimlys_core::guard::Guarded;
use std::path::Path;

/// Prints the read set and each declared tool's paths; on Windows, whether
/// each path carries the container's entry, read from the directory.
pub fn list(app: &ReadApp, out: &Output) -> Result<(), AppError> {
    let read_set = app.read_set();
    let container = app.container.clone();
    if let Some(c) = &container {
        out.line(messages::container_line(&c.profile, &c.sid_text));
        if let Some(count) = crate::toolchain::task_entry_count(&app.data_dir) {
            out.line(messages::task_entries_summary(count));
        }
    }
    for p in &read_set {
        out.line(messages::read_set_line(p, app.path_applied(p)));
    }
    for d in &app.host_tools {
        let unavailable = app.host_tools_unavailable.get(&d.name).map(String::as_str);
        out.line(messages::host_tool_line(
            &d.name,
            &d.command,
            d.network,
            d.allow_paths,
            unavailable,
        ));
        for p in &d.read_paths {
            out.line(messages::declared_path_line(p, app.path_applied(p)));
        }
    }
    out.value(&serde_json::json!({
        "read_set": read_set.iter().map(|p| serde_json::json!({
            "path": p, "applied": app.path_applied(p),
        })).collect::<Vec<_>>(),
        "host_tools": app.host_tools.iter().map(|d| serde_json::json!({
            "name": d.name, "command": d.command, "read_paths": d.read_paths, "network": d.network,
            "unavailable": app.host_tools_unavailable.get(&d.name),
        })).collect::<Vec<_>>(),
        "container": container.as_ref().map(|c| serde_json::json!({
            "profile": c.profile, "sid": c.sid_text,
            "entries": c.record.entries,
            "per_task_entries": crate::toolchain::task_entry_count(&app.data_dir),
            "migration_pending": c.migration_pending,
        })),
    }));
    Ok(())
}

/// Where the commands that write permissions are done: **by the process that holds the store**.
/// With a daemon running the request goes to the daemon, which applies it (the machine's
/// permissions are written by its process, which is the user's, and the record of them by its own
/// handle); otherwise this process applies it (handoff 014d-5; external design §19.5).
fn ask(app: &App, request: ToolchainRequest) -> Result<ToolchainAnswer, AppError> {
    let id = mimlys_core::ids::RequestId::new(&mimlys_core::ids::SystemIds);
    match tokio::task::block_in_place(|| app.client.toolchain(id, &request)) {
        Some(answer) => answer,
        None => apply(app, &request),
    }
}

/// Does what a `toolchain` request asks, over this process's own container: the embedded command
/// does it, and a daemon does it for a client. Everything the request names is checked here
/// again, whoever resolved it first, and the host tools a task is offered are read again after,
/// so that a task that starts after this sees the permission.
pub fn apply(app: &App, request: &ToolchainRequest) -> Result<ToolchainAnswer, AppError> {
    let answer = {
        let mut guard = app.container.ending();
        let Some(container) = guard.as_mut() else {
            return Ok(ToolchainAnswer::NotNeeded);
        };
        match request {
            ToolchainRequest::Grant { path } => {
                let dir = existing_dir(path)?;
                check_grant(&dir, &app.data_dir)?;
                crate::toolchain::grant(container, &app.data_dir, Path::new(&dir))?;
                ToolchainAnswer::Granted
            }
            ToolchainRequest::Revoke { path } => {
                let dir = existing_path(path)?;
                check_revoke(container, &dir, path)?;
                let held = crate::toolchain::revoke(container, &app.data_dir, Path::new(&dir))?;
                ToolchainAnswer::Revoked { held }
            }
            ToolchainRequest::RevokeAll => {
                let (plan, _) = revoke_all_plan(app, container);
                ToolchainAnswer::RevokedAll {
                    outcome: Box::new(crate::toolchain::revoke_all(
                        container,
                        &app.data_dir,
                        &plan,
                    )),
                    stopped: None,
                }
            }
        }
    };
    app.refresh_host_tools();
    Ok(answer)
}

/// The container's profile, or `None` where this platform needs none.
fn profile_of(app: &App) -> Option<String> {
    app.container.ending().as_ref().map(|c| c.profile.clone())
}

/// REQ-CONF-011: the same refusal as a declaration's `read_paths`; an entry for the container
/// covers the whole directory.
fn check_grant(dir: &str, data_dir: &Path) -> Result<(), AppError> {
    match crate::toolchain::read_path_refusal(dir, Some(data_dir)) {
        Some(detail) => Err(AppError::Io {
            detail,
            fault: Fault::InvalidRequest,
        }),
        None => Ok(()),
    }
}

/// A file is accepted here only to be refused when it is one of mimlys's own (the worker binary,
/// an interpreter module: RFC 017); a user's entry is on a directory, which is what `grant`
/// makes.
fn check_revoke(
    container: &crate::toolchain::Container,
    dir: &str,
    path: &str,
) -> Result<(), AppError> {
    if container.record.entries.iter().any(|e| {
        e.source == crate::toolchain::Source::Runtime && crate::toolchain::same_path(&e.path, dir)
    }) {
        return Err(AppError::Io {
            detail: messages::toolchain_revoke_runtime_path(dir),
            fault: Fault::InvalidRequest,
        });
    }
    if !Path::new(dir).is_dir() {
        return Err(AppError::Io {
            detail: format!("{path} is not a directory"),
            fault: Fault::InvalidRequest,
        });
    }
    Ok(())
}

/// Grants the container read access to a toolchain directory (Windows).
pub fn grant(
    app: &App,
    path: &str,
    yes: bool,
    interaction: &mut dyn Interaction,
    out: &Output,
) -> Result<(), AppError> {
    let Some(profile) = profile_of(app) else {
        out.line(messages::TOOLCHAIN_NOTHING_TO_APPLY);
        out.value(&serde_json::json!({"applied": false, "reason": "not_needed"}));
        return Ok(());
    };
    let dir = existing_dir(path)?;
    check_grant(&dir, &app.data_dir)?;
    if !yes && !interaction.confirm(&messages::toolchain_grant_confirm(&dir, &profile)) {
        out.line(messages::TOOLCHAIN_NOT_CONFIRMED);
        out.value(&serde_json::json!({"applied": false, "reason": "not_confirmed"}));
        return Ok(());
    }
    ask(app, ToolchainRequest::Grant { path: dir.clone() })?;
    out.line(messages::toolchain_granted(&dir));
    out.value(&serde_json::json!({"applied": true, "path": dir}));
    Ok(())
}

/// Removes the container's entries from a directory (Windows); mimlys's own
/// directories are refused, since the worker cannot run without them.
pub fn revoke(
    app: &App,
    path: &str,
    yes: bool,
    interaction: &mut dyn Interaction,
    out: &Output,
) -> Result<(), AppError> {
    let dir = {
        let guard = app.container.ending();
        let Some(container) = guard.as_ref() else {
            out.line(messages::TOOLCHAIN_NOTHING_TO_APPLY);
            out.value(&serde_json::json!({"applied": false, "reason": "not_needed"}));
            return Ok(());
        };
        let dir = existing_path(path)?;
        check_revoke(container, &dir, path)?;
        dir
    };
    if !yes && !interaction.confirm(&messages::toolchain_revoke_confirm(&dir)) {
        out.line(messages::TOOLCHAIN_NOT_CONFIRMED);
        out.value(&serde_json::json!({"applied": false, "reason": "not_confirmed"}));
        return Ok(());
    }
    let held = match ask(app, ToolchainRequest::Revoke { path: dir.clone() })? {
        ToolchainAnswer::Revoked { held } => held,
        // A platform that needs nothing said so before it got here.
        _ => false,
    };
    let (line, value) = revoke_report(&dir, held);
    out.line(line);
    out.value(&value);
    Ok(())
}

/// What `toolchain revoke` says of a path: removed, or (handoff 011o-4, item
/// 3) that the path held no entry of the container and nothing was written to
/// it, so that the command does not look as if it had done something.
fn revoke_report(dir: &str, held: bool) -> (String, serde_json::Value) {
    if held {
        (
            messages::toolchain_revoked(dir),
            serde_json::json!({"applied": true, "path": dir}),
        )
    } else {
        (
            messages::toolchain_revoke_held_nothing(dir),
            serde_json::json!({"applied": false, "reason": "no_entry", "path": dir}),
        )
    }
}

#[cfg(test)]
mod tests;

/// `toolchain revoke --all [--yes]` (REQ-CONF-008, handoff 011e): removes every
/// permission the container holds on mimlys's own directories and the
/// declared read paths (the record's entries and the ones a bounded scan
/// finds although the record lacks them), then the container profile, then
/// the record. Elsewhere nothing was changed outside the data directory.
pub fn revoke_all(
    app: &App,
    yes: bool,
    interaction: &mut dyn Interaction,
    out: &Output,
) -> Result<(), AppError> {
    let (profile, plan, task_entries) = {
        let guard = app.container.ending();
        let Some(container) = guard.as_ref() else {
            out.line(messages::TOOLCHAIN_REVOKE_ALL_NOTHING);
            out.value(&crate::toolchain::Outcome::default().to_json());
            return Ok(());
        };
        let (plan, task_entries) = revoke_all_plan(app, container);
        (container.profile.clone(), plan, task_entries)
    };
    // The profiles of other data directories (Windows): named with the plan, deleted with the rest.
    let others = crate::toolchain::other_profiles(&profile);
    let rows: Vec<(String, &str, &str)> = plan
        .iter()
        .map(|p| {
            let (source, found) = p.words();
            (p.path.clone(), source, found)
        })
        .collect();
    for line in messages::toolchain_revoke_all_plan(&profile, &rows, task_entries, &others) {
        out.line(line);
    }
    // A daemon that holds the store stops first: it cannot go on without the permissions it runs
    // its tasks under. The user is told before the question, never after.
    if app.client.toolchain_runs_in_daemon() {
        out.line(messages::TOOLCHAIN_REVOKE_ALL_STOPS_THE_DAEMON);
    }
    let confirmed = yes
        || (interaction.interactive()
            && !out.json()
            && interaction.confirm(&messages::toolchain_revoke_all_confirm(
                plan.len() + task_entries.unwrap_or(0),
                &profile,
                others.len(),
            )));
    if !confirmed {
        if !interaction.interactive() || out.json() {
            return Err(AppError::Io {
                detail: messages::TOOLCHAIN_REVOKE_ALL_NEEDS_YES.to_owned(),
                fault: Fault::InvalidRequest,
            });
        }
        out.line(messages::TOOLCHAIN_NOT_CONFIRMED);
        out.value(&crate::toolchain::Outcome::default().to_json());
        return Ok(());
    }
    let (outcome, stopped) = match ask(app, ToolchainRequest::RevokeAll)? {
        ToolchainAnswer::RevokedAll { outcome, stopped } => (outcome, stopped),
        // A platform that needs nothing said so before it got here.
        _ => (Box::default(), None),
    };
    for p in &outcome.removed {
        out.line(messages::toolchain_revoke_all_removed(&p.path));
    }
    if outcome.tasks.removed > 0 {
        out.line(messages::toolchain_revoke_all_tasks_removed(
            outcome.tasks.removed,
        ));
    }
    for (p, reason) in &outcome.failed {
        out.line(messages::toolchain_revoke_all_failed(&p.path, reason));
    }
    for (path, reason) in &outcome.tasks.failed {
        out.line(messages::toolchain_revoke_all_failed(path, reason));
    }
    for name in &outcome.other_profiles {
        out.line(messages::toolchain_revoke_all_other_profile_removed(name));
    }
    for (name, reason) in &outcome.other_profiles_failed {
        out.line(messages::toolchain_revoke_all_failed(
            &format!("container {name}"),
            &format!(
                "{reason}; a program of the directory that made it may be using it: end it, and run this again"
            ),
        ));
    }
    out.line(messages::toolchain_revoke_all_profile(
        outcome.profile_deleted,
        outcome.record_deleted,
    ));
    // The daemon that ran it ends: waited for, and said, as `daemon stop` does it (§19.5).
    let daemon = match &stopped {
        Some(answered) => Some(crate::daemon::command::wait_for_stopped(
            &app.loaded,
            answered,
            out,
        )?),
        None => None,
    };
    let failed = (!outcome.complete()).then(|| {
        // The first reason is in the message too, so that a run whose lines were not read says why.
        let first = outcome
            .failed
            .first()
            .map(|(p, reason)| (p.path.clone(), reason.clone()))
            .or_else(|| outcome.tasks.failed.first().cloned())
            .or_else(|| {
                outcome
                    .other_profiles_failed
                    .first()
                    .map(|(name, reason)| (format!("container {name}"), reason.clone()))
            });
        format!(
            "{} permission(s) or container profile(s) could not be removed{}; run `mimlys toolchain revoke --all` again to retry exactly those",
            outcome.failed.len() + outcome.tasks.failed.len() + outcome.other_profiles_failed.len(),
            first.map_or_else(String::new, |(what, reason)| format!(" (the first: {what}: {reason})"))
        )
    });
    match revoke_all_end(&outcome, daemon, failed) {
        (report, None) => {
            out.value(&report);
            Ok(())
        }
        (report, Some((message, fault))) => Err(AppError::Partial {
            message,
            report,
            fault,
        }),
    }
}

/// What `revoke --all` reports: the documented shape, and, when a daemon stopped to do it (it ran
/// the request), `daemon` as the stop's wait left it. With it, why the command fails, when it
/// does: a store still held after that stop, as `daemon stop` fails for it, and permissions that
/// could not be removed, each said.
fn revoke_all_end(
    outcome: &crate::toolchain::Outcome,
    daemon: Option<StoppedForRequest>,
    failed: Option<String>,
) -> (serde_json::Value, Option<(String, Fault)>) {
    let mut report = outcome.to_json();
    let mut still_held = None;
    if let Some(daemon) = daemon {
        report["daemon"] = daemon.daemon;
        still_held = daemon.still_held;
    }
    let failure = match (still_held, failed) {
        (None, None) => None,
        (Some(held), None) => Some((held, Fault::Unavailable(Component::Daemon))),
        (Some(held), Some(failed)) => Some((
            format!("{held}; {failed}"),
            Fault::Unavailable(Component::Daemon),
        )),
        (None, Some(failed)) => Some((failed, Fault::Internal)),
    };
    (report, failure)
}

/// The list of `revoke --all` over this process's own view of the machine, and the per-task
/// entries it will remove: the bounded scan names mimlys's own directories and the declared read
/// paths, never a walk of the disk. Planned by the client to ask the user, and again by the
/// process that applies it.
fn revoke_all_plan(
    app: &App,
    container: &crate::toolchain::Container,
) -> (Vec<crate::toolchain::Planned>, Option<usize>) {
    let mut candidates: Vec<(String, crate::toolchain::Source)> = Vec::new();
    let mut own: Vec<std::path::PathBuf> = vec![
        app.data_dir.join("workspaces"),
        app.data_dir.join("tmp"),
        app.data_dir.join("interpreters"),
    ];
    // The worker binary and each module are entries on the files (RFC 017).
    own.extend(app.interpreters.iter().map(|i| i.module.clone()));
    own.push(crate::app::worker_binary());
    for p in own {
        candidates.push((
            crate::toolchain::normalized(&p),
            crate::toolchain::Source::Runtime,
        ));
    }
    for d in &app.host_tools {
        for p in &d.read_paths {
            candidates.push((
                crate::toolchain::normalized(Path::new(p)),
                crate::toolchain::Source::User,
            ));
        }
    }
    let plan = crate::toolchain::plan_revoke_all(&container.record, &candidates, |p| {
        crate::toolchain::entry_in_force(container, Path::new(p)) == Some(true)
    });
    (plan, crate::toolchain::task_entry_count(&app.data_dir))
}

/// The directory as the record names it: canonical, without the verbatim prefix.
fn existing_path(path: &str) -> Result<String, AppError> {
    let expanded = crate::config::expand_home(path);
    let found = std::fs::canonicalize(&expanded).map_err(|_| AppError::Io {
        detail: format!("{path} does not exist"),
        fault: Fault::InvalidRequest,
    })?;
    Ok(crate::toolchain::normalized(&found))
}

fn existing_dir(path: &str) -> Result<String, AppError> {
    let expanded = crate::config::expand_home(path);
    let dir = std::fs::canonicalize(&expanded).map_err(|_| AppError::Io {
        detail: format!("{path} is not an existing directory"),
        fault: Fault::InvalidRequest,
    })?;
    if !dir.is_dir() {
        return Err(AppError::Io {
            detail: format!("{path} is not a directory"),
            fault: Fault::InvalidRequest,
        });
    }
    Ok(crate::toolchain::normalized(&dir))
}
