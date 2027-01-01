//! `mimlys run` and `mimlys task new` (REQ-TASK-001, REQ-CLI-003).

use crate::app::{App, AppError, Fault};
use crate::commands::{parse_duration_ms, print_view};
use crate::messages;
use crate::output::Output;
use crate::prompt::{Interaction, parse_grant};
use mimlys_core::runtime::CreateTask;
use mimlys_core::step::Budgets;
use mimlys_core::task::{CompletionCheck, ScopeSpec};
use std::path::Path;

/// What `run` and `task new` take.
#[derive(Clone, Debug, Default)]
pub struct NewTask {
    /// The goal.
    pub goal: String,
    /// The project directory.
    pub scope: std::path::PathBuf,
    /// Profile name.
    pub profile: Option<String>,
    /// Extra grants, in the `kind:scope` syntax.
    pub grants: Vec<String>,
    /// Step budget.
    pub steps: Option<u32>,
    /// Deadline as a duration.
    pub deadline: Option<String>,
    /// Completion check as JSON `{"tool": ..., "arguments": {...}}`.
    pub completion_check: Option<String>,
    /// Leave the task in `created`.
    pub hold: bool,
    /// Fork from this task (id or prefix).
    pub from_task: Option<String>,
    /// Fork from this snapshot (id or prefix).
    pub from_snapshot: Option<String>,
    /// The model must plan before it acts; you approve the plan before anything acts.
    pub plan_first: bool,
    /// `--effort`: the level the user chose (REQ-TASK-013); without it, the level is decided by
    /// the configuration (`standard`, the lower `effort_max`, or a fork's source's).
    pub effort: Option<mimlys_core::effort::EffortLevel>,
}

/// Builds the request (REQ-TASK-001) and creates the task.
pub fn create(app: &App, args: &NewTask) -> Result<mimlys_core::task::Task, AppError> {
    create_under(
        app,
        args,
        &crate::follow::Signals::deaf(),
        &Output::new(false),
    )
}

/// As [`create`], with the stop signals the command listens for: while the request that creates
/// the task is in flight (it copies the scope, which can take long) a first signal is said at
/// once and taken when the task exists, and a second ends the command (handoff 014e-6), writing
/// the `interrupted` document under `--json` (handoff 019b). A command that follows the task it
/// makes says the first signal is the task's; one that does not (`--detach`, `--hold`) does not
/// say it pauses a task.
pub fn create_under(
    app: &App,
    args: &NewTask,
    signals: &crate::follow::Signals,
    out: &Output,
) -> Result<mimlys_core::task::Task, AppError> {
    let from_task = match &args.from_task {
        Some(t) => Some(app.resolve_task(t)?),
        None => None,
    };
    let from_snapshot = match (&args.from_snapshot, from_task) {
        (Some(s), Some(source)) => {
            let view = app.reader.get_task(source)?;
            let id = crate::commands::rollback::resolve_id(
                s,
                view.snapshots.iter().map(|s| s.snapshot_id.to_string()),
            )?;
            Some(mimlys_core::ids::SnapshotId::from_uuid(
                uuid::Uuid::parse_str(&id).expect("listed id"),
            ))
        }
        (Some(_), None) => {
            return Err(AppError::Io {
                detail: "--from-snapshot needs --from-task".into(),
                fault: Fault::InvalidRequest,
            });
        }
        _ => None,
    };
    // A fork defaults to the source's scope; otherwise the current directory.
    let scope = match (from_task, args.scope.as_os_str().is_empty()) {
        (Some(source), true) => {
            std::path::PathBuf::from(app.reader.get_task(source)?.task.scope.root)
        }
        (None, true) => std::path::PathBuf::from("."),
        _ => args.scope.clone(),
    };
    let root = std::fs::canonicalize(&scope).map_err(|_| AppError::Io {
        detail: format!(
            "scope {} is not an existing directory: give --scope the project directory, or run mimlys from it",
            scope.display()
        ),
        fault: Fault::InvalidRequest,
    })?;
    let mut grants = Vec::new();
    for g in &args.grants {
        let kind = parse_grant(g).map_err(|e| AppError::Io {
            detail: e.to_owned(),
            fault: Fault::InvalidRequest,
        })?;
        app.check_host_tool_grant(&kind)?;
        grants.push(kind);
    }
    let profile_name = args
        .profile
        .clone()
        .unwrap_or_else(|| app.policy.default_profile.clone());
    let budgets = match args.steps {
        Some(steps) => {
            let base = app
                .policy
                .profile(&profile_name)
                .map(|p| p.budgets)
                .unwrap_or_default();
            Some(Budgets { steps, ..base })
        }
        None => None,
    };
    let deadline_ms = match &args.deadline {
        Some(d) => Some(parse_duration_ms(d)?),
        None => None,
    };
    let completion_check = match &args.completion_check {
        Some(text) => Some(serde_json::from_str::<CompletionCheck>(text).map_err(|e| AppError::Io {
            detail: format!("--completion-check must be JSON {{\"tool\": NAME, \"arguments\": {{...}}}}: {e}"), fault: Fault::InvalidRequest,
        })?),
        None => None,
    };
    let request = CreateTask {
        goal: args.goal.clone(),
        scope: ScopeSpec {
            root: path_text(&root),
            include: vec![],
        },
        profile: Some(profile_name),
        grants,
        budgets,
        deadline_ms,
        completion_check,
        hold: args.hold,
        from_task,
        from_snapshot,
        plan_first: args.plan_first,
        effort: args.effort,
    };
    let follows = !app.detach && !args.hold;
    let task = signals.requesting(
        crate::follow::InRequest::creation(app, out, follows),
        |id| app.client.under(id).create_task(request),
    )?;
    Ok(task)
}

/// `run`: create, start and follow.
pub async fn run(
    app: &App,
    args: &NewTask,
    interaction: &mut dyn Interaction,
    out: &Output,
) -> Result<(), AppError> {
    run_task(app, args, interaction, out).await.map(|_| ())
}

/// As [`run`], and the id of the task it made: `mimlys demo` runs the task by this function, so
/// that what it shows is what `run` prints.
pub async fn run_task(
    app: &App,
    args: &NewTask,
    interaction: &mut dyn Interaction,
    out: &Output,
) -> Result<mimlys_core::ids::TaskId, AppError> {
    run_task_from(app, args, None, interaction, out).await
}

/// As [`run_task`], printing every event of the task after the position `from`
/// ([`crate::follow::position_now`], taken before the request): a command that makes its own task
/// shows the events its creation made as well, whatever the time the request took.
pub async fn run_task_from(
    app: &App,
    args: &NewTask,
    from: Option<u64>,
    interaction: &mut dyn Interaction,
    out: &Output,
) -> Result<mimlys_core::ids::TaskId, AppError> {
    // The stop signals first: the request that creates the task starts it, and the driver runs
    // it at once (handoff 014e-5). A task that is held is not followed, and no signal is taken.
    // A task that is held, or that a `--detach` leaves to the daemon, is not followed, and its
    // signals are the request's alone (handoff 019b, item 3).
    let signals = if args.hold {
        crate::follow::listen_alone(app)
    } else {
        crate::follow::listen(app, interaction)
    };
    let task = create_under(app, args, &signals, out)?;
    // The level, who chose it and what the task runs with, first (REQ-TASK-013).
    if let Some(effort) = &task.effort {
        out.line(messages::effort_line(
            effort,
            task.versions
                .backend
                .as_ref()
                .and_then(|b| b.model.as_deref()),
            lowered_by(app, &task).as_deref(),
        ));
    }
    out.line(messages::task_created(
        &task.task_id.to_string(),
        &task.state,
    ));
    // The links of the project that point outside it, left out of the workspace (RFC 022
    // decision 19).
    if let Some((count, paths)) = app.reader.links_left_out(task.task_id) {
        out.line(messages::links_left_out(count, &paths));
    }
    if args.hold {
        print_view(&app.reader.get_task(task.task_id)?, out);
        return Ok(task.task_id);
    }
    let finished =
        crate::commands::finish_from(app, task.task_id, &signals, from, interaction, out).await;
    // The stop signals' hold on the store ends with the following (a command's process ends;
    // the demo's goes on and removes the store).
    signals.release();
    finished?;
    Ok(task.task_id)
}

/// What sets the level of a task that is below `standard` without having been asked for: the
/// `effort_max` of its profile or of the ceiling (external design §19.4).
fn lowered_by(app: &App, task: &mimlys_core::task::Task) -> Option<String> {
    use mimlys_core::effort::{Bound, ChosenBy, EffortLevel};
    let effort = task.effort.as_ref()?;
    if effort.chosen_by != ChosenBy::Default || effort.level >= EffortLevel::Standard {
        return None;
    }
    let policy = &app.policy;
    let profile = policy.profile(&task.profile)?;
    match policy.effort_bound(profile).1 {
        Bound::Profile(name) => Some(format!("[policy.profiles.{name}] effort_max")),
        Bound::Ceiling => Some("[policy.ceiling] effort_max".to_owned()),
        Bound::None => None,
    }
}

fn path_text(path: &Path) -> String {
    let text = path.to_string_lossy().into_owned();
    // Windows canonical paths carry a verbatim prefix that tools do not expect.
    text.strip_prefix(r"\\?\")
        .map(str::to_owned)
        .unwrap_or(text)
}
