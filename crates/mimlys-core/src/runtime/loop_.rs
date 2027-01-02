//! The step loop (external design §6.1, §16.2; REQ-DEC-001, REQ-DEC-009,
//! REQ-DEC-010, REQ-TASK-005, REQ-TASK-009, REQ-TASK-010, REQ-CAP-010,
//! REQ-TOOL-009, REQ-MDL-003, REQ-MDL-008, REQ-PERS-004).
//!
//! One step is: boundary checks → assemble → decide → validate → (control
//! decision | action lines 1–8). The executor is reached only through an
//! `AuthorizedAction`; the backend is called only for the decision.

use super::contain::{Panicked, contained, contained_call};
use super::context::{ContextInputs, assemble};
use super::{MODEL_BACKEND, Runtime, RuntimeError};
use crate::action::{
    Action, ActionInput, DispositionKind, Execution, FailureCause, Proposal, Termination,
    disposition, outcome_is_unknown,
};
use crate::approval::{
    ApprovalError, ApprovalRequest, ApprovalStatus, ArgumentView, ArgumentsDoNotFit,
    InvalidationReason, Rendered, argument_views, render,
};
use crate::clock::Instant;
use crate::decision::DECISION_SCHEMA_VERSION;
use crate::event::{Actor, Event};
use crate::grant::GrantSet;
use crate::guard::Guarded;
use crate::hooks::{PolicyHooks, TaskView};
use crate::ids::{
    ActionId, ApprovalId, BlobId, ExecutionId, ObservationId, QuestionId, StepId, TaskId,
};
use crate::limits::{LIM_A1_EXPIRY_MS, LIM_D1_DECISION_BYTES, LIM_M3_BACKEND_RETRIES};
use crate::native::{self, DecisionTransport};
use crate::observation::{
    Observation, ObservationStatus, Verdict, WholeStreams, prefix_within_bytes,
};
use crate::panic_text::bounded_message;
use crate::path::CaseMode;
use crate::policy::Profile;
use crate::question::Question;
use crate::rejection::{Denial, DeniedReason, Rejection, RejectionCode};
use crate::snapshot::{SnapshotReason, SnapshotRecord};
use crate::spi::{BackendError, Cancellation, ExecutionContext, GenerateRequest, ToolProvider};
use crate::step::StepMeasures;
use crate::step::{ActionOutcome, Step, StepOutcome, StepPhase, StepResult};
use crate::task::{
    CompletionStep, FailureReason, HaltDetail, HaltReason, PendingItem, PlanVersion, StateError,
    Task, TaskInput, TaskState,
};
use crate::tool::{ToolDefinition, render_definitions};
use crate::validate::{AuthorizedAction, ControlDecision, Outcome, ValidationContext, validate};
use std::sync::Arc;

/// The component name of a contained panic in a tool provider.
pub(super) const PROVIDER: &str = super::TOOL_PROVIDER;

/// The `tracing` target of the lines that carry a prompt or a reply
/// (`logging.debug_prompts`, REQ-PRIV-004). They are written at `debug`; the
/// log setup of the binary enables this target only when the option is on.
pub const PROMPT_LOG_TARGET: &str = "mimlys_prompt";

/// How the wait for an execution's slot ended (RFC 013 decision 5).
enum Admit {
    /// Go on: with the slot to hold, or with none when the runtime has no admission or the
    /// registry could not be used.
    Go(Option<crate::spi::Held>),
    /// The first stop request ended the wait.
    Stopped,
    /// The task's deadline passed during the wait.
    DeadlinePassed,
}

/// How the wait for the engine's gate ended (RFC 013 decision 7).
enum EngineGate {
    /// Go on: with the gate to hold until the answer is read, or with none when the runtime has
    /// no gate or the registry could not be used.
    Entered {
        held: Option<crate::spi::Held>,
        waited_ms: u64,
    },
    /// The first stop request ended the wait: nothing was sent.
    Stopped,
    /// The task's deadline passed during the wait.
    DeadlinePassed,
}

/// What a step did, for callers of the loop.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StepResultView {
    /// How the step ended.
    pub outcome: StepOutcome,
    /// The task's state afterwards.
    pub state: TaskState,
}

/// What was kept of one stream's whole text ([`Runtime::keep_whole_streams`], REQ-PERS-005).
#[derive(Debug, Default)]
pub(super) struct KeptCopy {
    /// The blob that holds it, `None` when the stream fits its excerpt or the blob could not
    /// be written.
    pub blob: Option<BlobId>,
    /// Whether the stored text was itself cut at its bound: a redaction made it longer than
    /// the bound allows (handoff 004d-5).
    pub cut: bool,
}

/// What one decision request produced: the backend's answer, the measures,
/// and how the decision arrived (REQ-MDL-009).
struct Decided {
    result: Result<Vec<u8>, BackendError>,
    /// None when no request was assembled (the transport could not be settled).
    measures: Option<StepMeasures>,
    transport: DecisionTransport,
    text_chars: Option<u64>,
    /// The task's deadline passed while the request waited for the engine's gate: nothing was
    /// sent, so the engine did not fail and the task halts `budget_deadline` (013d-4).
    deadline_in_gate: bool,
    /// The backend the decision was asked of: its name and the model it named when the request
    /// was made, which the step records (REQ-PERS-015).
    backend: (String, Option<String>),
}

/// What the user is shown of an action that needs approval (REQ-APR-002).
struct Card {
    rendered: Rendered,
    arguments: Vec<ArgumentView>,
    /// The model's reason, which the rendering left room for.
    reason: Option<String>,
}

/// What one step runs under: the grants, the visible tools and the policy
/// hooks are fixed at the step boundary (REQ-CAP-010).
struct StepEnv {
    grants: GrantSet,
    profile: Profile,
    case: CaseMode,
    tools: Arc<dyn ToolProvider>,
    visible: Vec<ToolDefinition>,
    definitions: String,
    workspace_root: String,
    workspace_remaining_bytes: Option<u64>,
    /// External tools unpinned for this task, with the reason, named to the model (RFC 009 §7).
    unavailable: Vec<(String, String)>,
    /// The links left out of the workspace when it was made, read from its record at every step:
    /// their whole number, and the paths the record names (RFC 022 decision 19).
    links_left_out: (u64, Vec<String>),
}

impl StepEnv {
    fn hooks<'a>(&'a self, runtime: &'a Runtime, task: &Task, now: Instant) -> PolicyHooks<'a> {
        PolicyHooks {
            grants: &self.grants,
            profile: &self.profile,
            exclusions: &runtime.exclusions,
            case: self.case,
            host_tools: &runtime.deps.policy.host_tools,
            task: TaskView {
                now,
                remaining_ms: task.remaining_ms(now),
                workspace_remaining_bytes: self.workspace_remaining_bytes,
            },
        }
    }

    fn validate(
        &self,
        runtime: &Runtime,
        task: &Task,
        pending_user_item: bool,
        raw: &[u8],
        now: Instant,
    ) -> Outcome {
        let hooks = self.hooks(runtime, task, now);
        let ctx = ValidationContext {
            task_running: task.state == TaskState::Running,
            pending_user_item,
            plan_required: task.plan_required(),
            tools: &self.visible,
            rules: runtime.deps.rules,
            grants: &hooks,
            effects: &hooks,
            budgets: &hooks,
        };
        validate(&ctx, raw)
    }
}

impl Runtime {
    /// Runs steps until the task leaves `running` (REQ-SCHED-002).
    pub async fn run_until_wait(&self, task_id: TaskId) -> Result<TaskState, RuntimeError> {
        loop {
            let result = self.run_step(task_id).await?;
            if result.state != TaskState::Running {
                return Ok(result.state);
            }
        }
    }

    /// Runs one step of a `running` task (external design §6.1), inside the
    /// `step` span: every log line written meanwhile carries the span's
    /// `task_id`, `step_id` and, once there is an action, `action_id`
    /// (REQ-OBS-004). The span is `error` level so that no log filter drops it
    /// and with it the ids of an `error` line; `step_id` and `action_id` are
    /// recorded when they exist.
    ///
    /// **Steps of one task never overlap** (REQ-DEC-001; external design §4). The task is
    /// claimed before anything is read or written, and held to the end of this function: a
    /// second `run_step` of a task whose step is in flight, or whose cancel is in progress, is
    /// refused at once as `conflict` naming the task, and never reaches the store. The claim is
    /// the runtime's, so that no caller can bypass it, and it is per task: a step of another
    /// task is not delayed by it.
    pub async fn run_step(&self, task_id: TaskId) -> Result<StepResultView, RuntimeError> {
        use tracing::Instrument;
        let step = self.steps.begin_step(task_id)?;
        let span = tracing::error_span!(
            "step",
            task_id = %task_id,
            step_id = tracing::field::Empty,
            action_id = tracing::field::Empty
        );
        let result = self.run_step_in_span(task_id).instrument(span).await;
        // A step that ended `cancelled` has taken the request: it is consumed
        // with the step, so that the caller's next move (pausing the task, or
        // running on) is not met by the same request again (handoff 010d).
        // A task that became terminal has no token left (`forget_task`).
        if let Ok(view) = &result
            && view.outcome == StepOutcome::Cancelled
            && !view.state.is_terminal()
        {
            self.clear_interruption(task_id);
        }
        // What requests noted while the step was in flight is taken now, in the step's own turn,
        // while it still holds the task: no other write is made to a task whose step holds it
        // (external design §4). A request noted as the step ends is not lost: the claim is
        // released only when none is left.
        let mut running = matches!(&result, Ok(view) if view.state == TaskState::Running);
        step.finish(|pause, stop| self.apply_noted(task_id, &mut running, pause, stop));
        result
    }

    async fn run_step_in_span(&self, task_id: TaskId) -> Result<StepResultView, RuntimeError> {
        let task = self.load(task_id)?;
        if task.state != TaskState::Running {
            return Err(RuntimeError::State(StateError::Illegal {
                from: task.state.name().into(),
                input: "run_step".into(),
            }));
        }
        // From here the step holds the tokens a request reaches (an entry made by a request
        // before the step is kept).
        self.begin_interruption(task_id);
        crate::debug_seam::panic_at("runtime_step");
        let now = self.deps.clock.now();
        // A task found `running` whose backend is no longer configured (recovery resumed it
        // before the file changed), or is configured and cannot be made (a key by reference that
        // the environment does not hold), is halted `backend_unavailable`, with the detail that
        // says which: nothing is sent, nothing moves it to another backend, and it is never left
        // `running` (external design §19.4). `resume` after the file is fixed goes on.
        if let Some(detail) = self.backend_halt_for(&task) {
            tracing::warn!(
                target: "mimlys_core",
                task = %task_id,
                "the task's backend is not configured or cannot be made: the task is halted before anything is sent"
            );
            let halted = task.transition(TaskInput::HaltBackendUnavailable(detail), now)?;
            self.persist_task(&task, &halted)?;
            return Ok(StepResultView {
                outcome: StepOutcome::Halted,
                state: halted.state,
            });
        }
        // A task found `running` whose profile the configuration does not have is halted
        // `policy`, naming the profile: every decision that sets a task running is refused first
        // (`ensure_startable`), so this is a task a revocation set running, or one recovery
        // resumed after the file changed. The step reads the profile below, and a step that fails
        // there leaves the task `running` with nothing to run it, and whoever follows it waiting.
        // Nothing is sent. `resume` after the file is fixed goes on.
        if let Some(detail) = self.profile_halt_for(&task) {
            tracing::warn!(
                target: "mimlys_core",
                task = %task_id,
                profile = %task.profile,
                "the task's profile is not in the policy: the task is halted before anything is sent"
            );
            let halted = task.transition(TaskInput::HaltPolicy(detail), now)?;
            self.persist_task(&task, &halted)?;
            return Ok(StepResultView {
                outcome: StepOutcome::Halted,
                state: halted.state,
            });
        }
        // REQ-SEC-010 at every start, before anything is sent. Every start of a task (a creation
        // that runs, `resume_task`, an approval, a rejection or an answer that sets it running
        // again, a recovered task under `recovery.auto_resume`) ends in this function for its
        // first step, and a model request is sent from nowhere else: so one check here covers
        // them all, and a configuration edited since the task was created cannot send its content
        // where its profile forbids.
        if let Some(refusal) = self.start_refusal(&task)? {
            tracing::warn!(
                target: "mimlys_core",
                task = %task_id,
                profile = %refusal.profile,
                "the backend is remote and the profile forbids external communication: the task is halted before anything is sent"
            );
            let halted = task.transition(
                TaskInput::HaltPolicy(HaltDetail::RemoteBackendForbidden {
                    backend: refusal.backend,
                    profile: refusal.profile,
                }),
                now,
            )?;
            self.persist_task(&task, &halted)?;
            return Ok(StepResultView {
                outcome: StepOutcome::Halted,
                state: halted.state,
            });
        }
        // The boundary: a stop request, a requested pause, then the deadline (REQ-TASK-005, REQ-TASK-006, REQ-TASK-009).
        // The stop request read here is the weakest one (start no new action,
        // which the two stronger requests imply): no new step begins after a
        // stop signal, so the step ends `cancelled` at once, with no model
        // request, and the caller pauses (REQ-CLI-005).
        if self.no_new_action_requested(task_id) {
            return Ok(StepResultView {
                outcome: StepOutcome::Cancelled,
                state: task.state,
            });
        }
        if task.pause_requested {
            let paused = task.transition(TaskInput::Pause, now)?;
            self.persist_task(&task, &paused)?;
            return Ok(StepResultView {
                outcome: StepOutcome::Paused,
                state: paused.state,
            });
        }
        if task.deadline_passed(now) {
            let halted = task.transition(TaskInput::Halt(HaltReason::BudgetDeadline), now)?;
            self.persist_task(&task, &halted)?;
            return Ok(StepResultView {
                outcome: StepOutcome::Halted,
                state: halted.state,
            });
        }
        // A panic in the provider's `definitions`, `refresh_pins` or
        // `drain_events` (REQ-SEC-011) halts the task like a failed `execute`:
        // every task ends in one stated outcome, with its state change
        // recorded (CLR-4). `guard` is the only source of this component.
        let env = match self.step_env(&task, now) {
            Ok(Ok(env)) => env,
            // The last guard (handoff 009i, audit A-32): the tools this task may
            // use do not fit LIM-I1. A grant that would make them exceed it is
            // refused, so this is a task made before that, or whose tools
            // changed under it. It halts once, with the reason that says so;
            // it never fails every step with the task left `running`.
            Ok(Err(too_large)) => {
                tracing::warn!(
                    target: "mimlys_core",
                    task = %task_id,
                    "{too_large}: the task is halted; revoke a tool grant and resume"
                );
                let halted =
                    task.transition(TaskInput::Halt(HaltReason::DefinitionsTooLarge), now)?;
                self.persist_task(&task, &halted)?;
                return Ok(StepResultView {
                    outcome: StepOutcome::Halted,
                    state: halted.state,
                });
            }
            Err(RuntimeError::Unavailable { component }) if component == PROVIDER => {
                let halted = task.transition(TaskInput::Halt(HaltReason::ToolUnavailable), now)?;
                self.persist_task(&task, &halted)?;
                return Ok(StepResultView {
                    outcome: StepOutcome::Halted,
                    state: halted.state,
                });
            }
            // Part of the tree cannot be read (the quota is measured by walking it): the task
            // halts with the path named, it does not stay `running` (REQ-WS-008).
            Err(e) => match unreadable_path(&e) {
                Some(path) => return self.halt_step_unreadable(&task, None, None, path, now),
                None => return Err(e),
            },
        };
        // An approved action continues its own step from line 4.
        if let Some(approval) = self.deps.persistence.load_pending_approval(task_id)?
            && approval.status == ApprovalStatus::Approved
        {
            return self.continue_approved(task, &env, approval, now).await;
        }
        self.new_step(task, &env, now).await
    }

    /// The environment of one step; the inner error is the visible definitions
    /// not fitting LIM-I1, which the caller turns into a halt.
    fn step_env(
        &self,
        task: &Task,
        now: Instant,
    ) -> Result<Result<StepEnv, crate::tool::DefinitionsTooLarge>, RuntimeError> {
        let persistence = &self.deps.persistence;
        let mut grants = GrantSet::new();
        for g in persistence.load_grants(task.task_id)? {
            grants.add(g);
        }
        grants.expire(now);
        // Reconcile against the ceiling: a grant the policy no longer permits is revoked (REQ-CAP-010).
        for grant_id in grants.reconcile(&self.deps.policy.ceiling, now) {
            if grants.revoke(grant_id).is_ok()
                && let Some(grant) = grants.all().iter().find(|g| g.grant_id == grant_id)
            {
                persistence.record_grant_status(
                    grant,
                    &self.event(
                        Actor::Runtime,
                        Some(task.task_id),
                        None,
                        None,
                        Event::GrantRevoked { grant_id },
                    ),
                )?;
            }
        }
        let tools = self.deps.workspaces.tools(task.task_id)?;
        // RFC 009 §7: a dirty server list is refreshed here; a changed
        // definition is unpinned once, named to the model, and hidden.
        let unavailable = self.refresh_pins(task, tools.as_ref())?;
        let names = grants.visible_tools(now);
        let visible: Vec<ToolDefinition> = self
            .guard(PROVIDER, || tools.definitions())?
            .into_iter()
            .filter(|d| names.contains(&d.name))
            // A tool unpinned for the task stays hidden whatever the provider of this process
            // finds: it was unpinned in this process or in an earlier one (handoff 020c-3).
            .filter(|d| !unavailable.iter().any(|(name, _)| name == &d.name))
            .collect();
        let definitions = match render_definitions(&visible) {
            Ok(definitions) => definitions,
            Err(too_large) => return Ok(Err(too_large)),
        };
        let info = self.deps.workspaces.open(task.task_id)?;
        Ok(Ok(StepEnv {
            grants,
            profile: self.profile_of(task)?,
            case: info.case_mode,
            tools,
            visible,
            definitions,
            workspace_root: info.root,
            workspace_remaining_bytes: self.deps.workspaces.remaining_bytes(task.task_id)?,
            unavailable,
            links_left_out: (info.symlinks_omitted, info.links_omitted),
        }))
    }

    /// Records `tool.unpinned` once per changed tool and the provider's
    /// server events; returns every tool unpinned so far for the task.
    fn refresh_pins(
        &self,
        task: &Task,
        tools: &dyn ToolProvider,
    ) -> Result<Vec<(String, String)>, RuntimeError> {
        // At a step boundary no action is in flight: the weakest request, which
        // every stronger one implies, ends the wait for a listing.
        let interruption = self.boundary_interruption(task.task_id);
        // The first step of the task in this process: what was unpinned in an earlier one is
        // read from the events, once, so that `tool.unpinned` stays one per tool and task and
        // the model is named every tool unpinned for the task (handoff 020c-3). A task with no
        // pins has none to read.
        let recorded = if task.versions.tool_imports.is_empty()
            || self.unpinned.ending().contains_key(&task.task_id)
        {
            None
        } else {
            Some(self.recorded_unpinned(task.task_id)?)
        };
        let changed = self.guard(PROVIDER, || {
            tools.refresh_pins(&task.versions.tool_imports, &interruption)
        })?;
        self.record_provider_events(tools)?;
        let mut unpinned = self.unpinned.ending();
        let set = unpinned
            .entry(task.task_id)
            .or_insert_with(|| recorded.unwrap_or_default());
        for tool in changed {
            if set.insert(tool.clone()) {
                self.deps.persistence.append_event(&self.event(
                    Actor::Runtime,
                    Some(task.task_id),
                    None,
                    None,
                    Event::ToolUnpinned { tool },
                ))?;
            }
        }
        Ok(set
            .iter()
            .map(|t| (t.clone(), "definition_changed".to_owned()))
            .collect())
    }

    /// The tools whose `tool.unpinned` the task has recorded, in this process or in an earlier
    /// one (handoff 020c-3).
    fn recorded_unpinned(
        &self,
        task_id: TaskId,
    ) -> Result<std::collections::BTreeSet<String>, RuntimeError> {
        let mut found = std::collections::BTreeSet::new();
        let mut position = 0;
        loop {
            let page = self
                .deps
                .persistence
                .read_events_since(position, Some(task_id), 1_000)?;
            let Some(last) = page.last() else {
                return Ok(found);
            };
            position = last.position;
            for read in &page {
                // An event a newer release wrote is none of these.
                if let crate::newer::Read::Known(record) = &read.record
                    && let Event::ToolUnpinned { tool } = &record.event
                {
                    found.insert(tool.clone());
                }
            }
        }
    }

    /// What happened to the task since the model last acted, as the runtime says it in plain
    /// sentences (REQ-TASK-005): a pause or a halt that the user ended, a restart that the task was
    /// recovered from, and a rollback of the workspace that the user made. It is given in the one
    /// context after it, and not again: the window is what the task's events hold after the last
    /// step that finished, and the next step that finishes closes it. A task whose model has not
    /// acted yet has none, and a task never stopped has none.
    pub(crate) fn resumption_notes(
        &self,
        task: &Task,
        steps: &[Step],
    ) -> Result<Vec<String>, RuntimeError> {
        use crate::event::RecoveryDisposition;
        use crate::task::TaskStateWord;
        // The model has acted when a step of the task finished (the step in hand has not).
        if !steps.iter().any(|s| s.outcome.is_some()) {
            return Ok(Vec::new());
        }
        enum Cause {
            Paused,
            Halted(Option<HaltReason>),
            Recovered(RecoveryDisposition),
            RolledBack(crate::ids::SnapshotId),
        }
        let mut window: Vec<Cause> = Vec::new();
        let mut halted_for: Option<HaltReason> = None;
        let mut position = 0;
        loop {
            let page =
                self.deps
                    .persistence
                    .read_events_since(position, Some(task.task_id), 1_000)?;
            let Some(last) = page.last() else {
                break;
            };
            position = last.position;
            for read in &page {
                // An event a newer release wrote is none of these.
                let crate::newer::Read::Known(record) = &read.record else {
                    continue;
                };
                match &record.event {
                    Event::StepFinished { .. } => window.clear(),
                    Event::TaskStateChanged {
                        from, to, reason, ..
                    } => {
                        if *to == TaskStateWord::Halted {
                            halted_for = *reason;
                        }
                        if *to == TaskStateWord::Running {
                            match from {
                                TaskStateWord::Paused => window.push(Cause::Paused),
                                TaskStateWord::Halted => window.push(Cause::Halted(halted_for)),
                                _ => {}
                            }
                        }
                    }
                    Event::TaskRecovered { disposition } => {
                        window.push(Cause::Recovered(*disposition));
                    }
                    // The user's own rollback of the workspace, not the runtime's in a step.
                    Event::WorkspaceRollback { snapshot_id }
                        if matches!(record.actor, Actor::User { .. }) =>
                    {
                        window.push(Cause::RolledBack(*snapshot_id));
                    }
                    _ => {}
                }
            }
        }
        if window.is_empty() {
            return Ok(Vec::new());
        }
        let snapshots = self.deps.persistence.load_snapshots(task.task_id)?;
        let recovered_in_window = window.iter().any(|c| matches!(c, Cause::Recovered(_)));
        let word = |reason: HaltReason| {
            serde_json::to_value(reason)
                .ok()
                .and_then(|v| v.as_str().map(str::to_owned))
                .unwrap_or_default()
        };
        let mut notes = Vec::new();
        for cause in &window {
            match cause {
                Cause::Paused => {
                    notes.push("The task was paused and has been resumed.".to_owned())
                }
                // A halt after a restart is said with the recovery.
                Cause::Halted(Some(HaltReason::Recovered | HaltReason::UnknownOutcome))
                    if recovered_in_window => {}
                Cause::Halted(reason) => notes.push(match reason {
                    Some(reason) => format!(
                        "The task was halted (reason: {}) and has been resumed.",
                        word(*reason)
                    ),
                    None => "The task was halted and has been resumed.".to_owned(),
                }),
                Cause::Recovered(disposition) => notes.push(match disposition {
                    RecoveryDisposition::Clean => "The runtime stopped while this task was running and has recovered it. No action was in flight.".to_owned(),
                    RecoveryDisposition::RolledBack => "The runtime stopped while this task was running and has recovered it. The action that was in flight was rolled back.".to_owned(),
                    RecoveryDisposition::UnknownOutcome => "The runtime stopped while this task was running and has recovered it. The action that was in flight has an unknown outcome: it may or may not have taken effect.".to_owned(),
                }),
                Cause::RolledBack(id) => {
                    // The rollback of a promotion restores the project, not the workspace.
                    let backup = snapshots.iter().find(|s| s.snapshot_id == *id).is_none_or(
                        |s| s.reason == crate::snapshot::SnapshotReason::Backup,
                    );
                    if !backup {
                        notes.push(format!(
                            "The workspace was rolled back by the user to snapshot {id}."
                        ));
                    }
                }
            }
        }
        Ok(notes)
    }

    /// The body of the segment that says which links were left out of the workspace: the runtime's
    /// sentence, the whole count, and the paths the record names, each cleaned as text from the
    /// workspace is (the tag characters only) and redacted as an observation's text is. The paths
    /// are data, never the runtime's words; a link's target is never said. None when no link was
    /// left out (RFC 022 decision 19).
    fn links_left_out_body(&self, left_out: &(u64, Vec<String>)) -> Option<serde_json::Value> {
        let (count, paths) = left_out;
        if *count == 0 {
            return None;
        }
        let mut paths = serde_json::json!(paths);
        crate::observation::remove_tag_characters(&mut paths);
        self.redactor.redact_value(&mut paths);
        Some(serde_json::json!({
            "message": "these links in the project point outside it, so they were not copied into your workspace; reading them finds nothing",
            "count": count,
            "paths": paths,
        }))
    }

    /// Appends the server events a provider produced (RFC 009 §1). The
    /// events are audit records (REQ-OBS-001): losing them is not a log
    /// matter, so a panic in `drain_events` is an error like the other calls.
    pub(crate) fn record_provider_events(
        &self,
        tools: &dyn ToolProvider,
    ) -> Result<(), RuntimeError> {
        let events = self.guard(PROVIDER, || tools.drain_events())?;
        self.append_provider_events(events)
    }

    /// Appends events a provider produced and the caller already drained.
    pub(crate) fn append_provider_events(&self, events: Vec<Event>) -> Result<(), RuntimeError> {
        for event in events {
            self.deps.persistence.append_event(&self.event(
                Actor::Runtime,
                None,
                None,
                None,
                event,
            ))?;
        }
        Ok(())
    }

    /// The decision transport in force (REQ-MDL-009), asked of the backend
    /// before every decision, with the same containment and LIM-M3 retries as
    /// the request itself. A configured `tool_calls` that the engine refuses
    /// comes back as `Unavailable`; the step then halts `backend_unavailable`.
    async fn resolve_transport(
        &self,
        backend: &super::TaskBackend,
        cancel: &Cancellation,
    ) -> Result<DecisionTransport, BackendError> {
        let mut attempt = 0;
        loop {
            let call = contained(
                || backend.backend.decision_transport(cancel.clone()),
                |panicked| self.log_contained_panic(MODEL_BACKEND, panicked),
            );
            match call.await {
                Err(panicked) => {
                    self.log_contained_panic(MODEL_BACKEND, &panicked);
                    return Err(BackendError::Unavailable {
                        detail: "adapter_panic".into(),
                    });
                }
                Ok(Err(BackendError::Unavailable { .. })) if attempt < LIM_M3_BACKEND_RETRIES => {
                    attempt += 1
                }
                Ok(other) => return other,
            }
        }
    }

    /// The model request with LIM-M3 retries of an identical request
    /// (REQ-MDL-003), with the context's and the model's measures (REQ-CTX-010).
    async fn decide(
        &self,
        task: &Task,
        env: &StepEnv,
        now: Instant,
    ) -> Result<Decided, RuntimeError> {
        let persistence = &self.deps.persistence;
        let cancel = self.step_interruption(task.task_id);
        // The task's own backend, found by its name at every step (RFC 015, Amendment 1,
        // item 4); the one place a name is resolved is `Runtime::backend_named`.
        let backend = self.backend_of(task)?;
        let asked = (
            backend.name.clone(),
            self.guard(MODEL_BACKEND, || backend.backend.describe())?
                .model,
        );
        let transport = match self.resolve_transport(&backend, &cancel).await {
            Ok(transport) => transport,
            Err(error) => {
                return Ok(Decided {
                    result: Err(error),
                    measures: None,
                    transport: DecisionTransport::Envelope,
                    text_chars: None,
                    deadline_in_gate: false,
                    backend: asked,
                });
            }
        };
        // The functions are a view of the pinned list (REQ-MDL-009): a tool
        // whose function name is invalid or collides is left out here, with
        // the reason, and named to the model like any unavailable tool.
        let offer = match transport {
            DecisionTransport::ToolCalls => native::offer(&env.visible),
            DecisionTransport::Envelope => native::Offer::default(),
        };
        let (offered, definitions, unavailable) = match transport {
            DecisionTransport::ToolCalls => {
                let offered: Vec<ToolDefinition> = env
                    .visible
                    .iter()
                    .filter(|t| !offer.unavailable.iter().any(|(name, _)| name == &t.name))
                    .cloned()
                    .collect();
                // The definitions travel as `tools`, not as a segment.
                let definitions = String::from("[]");
                let mut unavailable = env.unavailable.clone();
                unavailable.extend(offer.unavailable.iter().cloned());
                (offered, definitions, unavailable)
            }
            DecisionTransport::Envelope => (
                env.visible.clone(),
                env.definitions.clone(),
                env.unavailable.clone(),
            ),
        };
        // The plan in force: a plan-first task has none before the user approves one, so a plan
        // that waits or was rejected is not shown as the model's plan (REQ-TASK-015); a rejected
        // plan is in the history of its step.
        let plans = persistence.load_plans(task.task_id)?;
        let plan = plans.last().filter(|_| !task.plan_required());
        let steps = persistence.load_steps(task.task_id)?;
        let actions = persistence.load_actions(task.task_id)?;
        let observations = persistence.load_observations(task.task_id)?;
        let questions = persistence.load_questions(task.task_id)?;
        let approvals = persistence.load_approvals(task.task_id)?;
        let history = match task.forked_from {
            Some(source) => Some(self.history_of(source)?),
            None => None,
        };
        let resumed = self.resumption_notes(task, &steps)?;
        // Said to the model until it has finished a step, and not again (RFC 022 decision 19).
        let links_left_out = if steps.iter().any(|s| s.finished_at.is_some()) {
            None
        } else {
            self.links_left_out_body(&env.links_left_out)
        };
        let assembled = assemble(&ContextInputs {
            task,
            tools: &offered,
            tool_definitions: &definitions,
            grants: &env.grants,
            plan,
            plans: &plans,
            steps: &steps,
            actions: &actions,
            observations: &observations,
            questions: &questions,
            approvals: &approvals,
            history: history.as_ref(),
            unavailable: &unavailable,
            resumed: &resumed,
            links_left_out: links_left_out.as_ref(),
            // The level's value bounded by the backend's as it is now, or the backend's alone
            // when the level sets none: read at every step, never recorded (LIM-C1; external
            // design §19.4).
            budget: crate::effort::context_budget(
                task.effort.as_ref().and_then(|e| e.envelope.context_chars),
                backend.context_chars,
            )
            .chars,
            now,
            transport,
            functions: &offer.functions,
        });
        let mut measures = StepMeasures {
            context: assembled.measures,
            model_ms: None,
            usage: None,
            engine_wait_ms: None,
        };
        {
            // The prefix is measured over the request as sent: the `tools`
            // array included in the `tool_calls` transport (REQ-CTX-010).
            let sent = crate::context::prefix_view(&assembled.messages, &offer.functions);
            let mut last = self.last_requests.recovered();
            if let Some(previous) = last.get(&task.task_id) {
                measures.context.prefix_chars =
                    crate::context::common_prefix_chars(previous, &sent) as u64;
            }
            last.insert(task.task_id, sent);
        }
        let messages = assembled.messages;
        let mut request = GenerateRequest {
            messages,
            schema_version: DECISION_SCHEMA_VERSION,
            max_bytes: LIM_D1_DECISION_BYTES,
            // The task's remaining time: the backend bounds it by its own `timeout_ms`, which is
            // LIM-M1 when the key is not set (REQ-MDL-006; CLR-3). LIM-M1 is not a second cap: a
            // `timeout_ms` above it is honoured to its range.
            deadline_ms: task.remaining_ms(now).max(1),
            transport,
            functions: offer.functions,
        };
        let started = self.deps.clock.now();
        let mut attempt = 0;
        let mut engine_wait_ms: i64 = 0;
        let mut deadline_in_gate = false;
        let result = loop {
            // The engine's gate, before the request is sent (RFC 013 decision 7): a wait before
            // the send, ended by the first stop request (the request is then not sent, and the
            // step ends cancelled as an interrupted request does) and by the task's deadline.
            // The request's own deadline starts when it is sent, so it is worked out after the
            // wait. The gate is returned when the answer has been read, whatever it was.
            let gate = match self.enter_engine_gate(task, backend.gate.as_ref()).await? {
                EngineGate::Entered { held, waited_ms } => {
                    engine_wait_ms += waited_ms as i64;
                    held
                }
                EngineGate::Stopped => break Err(BackendError::Cancelled),
                // Nothing was sent: the engine did not fail, the task's time ran out
                // (`Decided::deadline_in_gate`).
                EngineGate::DeadlinePassed => {
                    deadline_in_gate = true;
                    break Err(BackendError::Timeout);
                }
            };
            request.deadline_ms = task.remaining_ms(self.deps.clock.now()).max(1);
            // A panic in the adapter is contained here (REQ-SEC-011): that
            // request is `backend_unavailable`, and it is not repeated, since
            // the adapter's state after a panic is unknown.
            for message in &request.messages {
                tracing::debug!(
                    target: PROMPT_LOG_TARGET,
                    role = ?message.role,
                    content = %message.content,
                    "model request message"
                );
            }
            let call = contained(
                || backend.backend.generate(request.clone(), cancel.clone()),
                |panicked| self.log_contained_panic(MODEL_BACKEND, panicked),
            );
            let answered = call.await;
            drop(gate);
            match answered {
                Err(panicked) => {
                    self.log_contained_panic(MODEL_BACKEND, &panicked);
                    break Err(BackendError::Unavailable {
                        detail: "adapter_panic".into(),
                    });
                }
                Ok(Err(BackendError::Unavailable { .. })) if attempt < LIM_M3_BACKEND_RETRIES => {
                    attempt += 1
                }
                Ok(other) => break other,
            }
        };
        if engine_wait_ms > 0 {
            measures.engine_wait_ms = Some(engine_wait_ms);
        }
        if let Ok(reply) = &result {
            tracing::debug!(
                target: PROMPT_LOG_TARGET,
                reply = %String::from_utf8_lossy(reply),
                "model reply"
            );
        }
        if result.is_ok() {
            // The model's time: what the request took, not what it waited for the gate.
            measures.model_ms =
                Some((started.millis_until(self.deps.clock.now()) - engine_wait_ms).max(0));
            measures.usage = match contained_call(|| backend.backend.last_usage()) {
                Ok(usage) => usage,
                Err(panicked) => {
                    self.log_contained_panic(MODEL_BACKEND, &panicked);
                    None
                }
            };
        }
        let text_chars = match result {
            Ok(_) => match contained_call(|| backend.backend.last_text_chars()) {
                Ok(chars) => chars,
                Err(panicked) => {
                    self.log_contained_panic(MODEL_BACKEND, &panicked);
                    None
                }
            },
            Err(_) => None,
        };
        Ok(Decided {
            result,
            measures: Some(measures),
            transport,
            text_chars,
            deadline_in_gate,
            backend: asked,
        })
    }

    /// Logs that a panic in an adapter was contained (REQ-SEC-011). The
    /// message is the adapter's own text: secrets are redacted, invisible and
    /// control characters removed, whitespace collapsed and the length cut at
    /// LIM-I5. It goes to the log only, never into an observation, an event
    /// or a prompt, and no stack trace is part of it.
    pub(super) fn log_contained_panic(&self, adapter: &'static str, panicked: &Panicked) {
        let message = bounded_message(&panicked.message, Some(&self.redactor));
        tracing::error!(
            target: "mimlys_core",
            adapter,
            panic_message = %message,
            "a panic in an adapter was contained"
        );
    }

    /// Calls a synchronous method of an adapter under containment
    /// (REQ-SEC-011). A panic is logged as above and is `unavailable` for
    /// the component, which the caller turns into its own fail-closed
    /// outcome.
    pub(super) fn guard<R>(
        &self,
        adapter: &'static str,
        call: impl FnOnce() -> R,
    ) -> Result<R, RuntimeError> {
        contained_call(call).map_err(|panicked| {
            self.log_contained_panic(adapter, &panicked);
            RuntimeError::Unavailable {
                component: adapter.to_owned(),
            }
        })
    }

    /// The change of model that `step` makes, as its decision recorded the model (`step.backend`
    /// and `step.model`): against the model the last step of the task that recorded one named, or
    /// against the task's creation when no step did (the comparison [`Runtime::model_change`]
    /// makes of the model the backend names now). `None` when the model is the same, or either is
    /// not known.
    fn model_changed_by(
        &self,
        task: &Task,
        step: &Step,
    ) -> Result<Option<super::ModelChange>, RuntimeError> {
        let (Some(backend), Some(now)) = (&step.backend, &step.model) else {
            return Ok(None);
        };
        Ok(match self.model_last_ran_with(task)? {
            Some(was) if &was != now => Some(super::ModelChange {
                backend: backend.clone(),
                was,
                now: now.clone(),
            }),
            _ => None,
        })
    }

    async fn new_step(
        &self,
        task: Task,
        env: &StepEnv,
        now: Instant,
    ) -> Result<StepResultView, RuntimeError> {
        let persistence = &self.deps.persistence;
        let index = persistence.load_steps(task.task_id)?.len() as u32;
        let mut step = Step::start(
            StepId::new(self.deps.ids.as_ref()),
            task.task_id,
            index,
            now,
        );
        tracing::Span::current().record("step_id", tracing::field::display(step.step_id));
        persistence.record_step_started(
            &step,
            &self.event(
                Actor::Runtime,
                Some(task.task_id),
                Some(step.step_id),
                None,
                Event::StepStarted,
            ),
        )?;

        step.phase = StepPhase::Decide;
        let Decided {
            result: decided,
            measures,
            transport,
            text_chars,
            deadline_in_gate,
            backend: (backend_name, backend_model),
        } = self.decide(&task, env, now).await?;
        // The backend, model and transport the decision was asked with (REQ-PERS-015): the
        // transport only when it was settled, which a request that was assembled shows.
        step.backend = Some(backend_name);
        step.model = backend_model;
        step.transport = measures.as_ref().map(|_| transport);
        step.measures = measures;
        // A model that is not the one the task last ran with is told to whoever follows
        // (REQ-MDL-010; RFC 019 decision 4): `task.model_changed` is written in the write that
        // records this step's model, so that the model and the event are there together, or
        // neither is. A step whose model is the same, or either of whose models is not known,
        // writes none and records its model with the writes it always made.
        if let Some(change) = self.model_changed_by(&task, &step)? {
            persistence.record_step_model(
                &step,
                &self.event(
                    Actor::Runtime,
                    Some(task.task_id),
                    Some(step.step_id),
                    None,
                    Event::TaskModelChanged {
                        backend: change.backend,
                        was: change.was,
                        now: change.now,
                    },
                ),
            )?;
        }
        let raw = match decided {
            Ok(bytes) => bytes,
            Err(BackendError::Cancelled) => {
                return self.finish_step_into(
                    task.clone(),
                    task,
                    step,
                    StepOutcome::Cancelled,
                    now,
                );
            }
            Err(_) => {
                // A deadline that ended the wait for the engine's gate is the task's, not the
                // engine's: the request was never sent (as in the wait for a slot).
                let reason = if deadline_in_gate {
                    HaltReason::BudgetDeadline
                } else {
                    HaltReason::BackendUnavailable
                };
                let halted = task.transition(TaskInput::Halt(reason), now)?;
                return self.finish_step_into(task, halted, step, StepOutcome::Halted, now);
            }
        };

        step.phase = StepPhase::Validate;
        let outcome = env.validate(self, &task, task.pending.is_some(), &raw, now);
        // An action that needs the user's approval is put to the user only when
        // the request can name every argument (REQ-APR-002): else it is refused
        // here, like any decision that fails validation, before it is recorded.
        let (outcome, card) = match outcome {
            Outcome::Authorized(authorized) if authorized.approval_required() => {
                match self.card(&authorized, env, now) {
                    Ok(card) => (Outcome::Authorized(authorized), Some(card)),
                    Err(_) => (
                        Outcome::Rejected {
                            rejection: Rejection::denied(Denial::new(
                                DeniedReason::ArgumentsDoNotFit,
                            )),
                            decision_hash: Some(authorized.decision_hash().clone()),
                        },
                        None,
                    ),
                }
            }
            other => (other, None),
        };
        step.decision_hash = outcome.decision_hash().cloned();
        let received = step.decision_hash.clone().map(|hash| {
            self.event(
                Actor::Model,
                Some(task.task_id),
                Some(step.step_id),
                None,
                Event::DecisionReceived {
                    hash,
                    transport,
                    text_chars,
                },
            )
        });
        match outcome {
            Outcome::Rejected { rejection, .. } => {
                if let Some(received) = received {
                    persistence.append_event(&received)?;
                }
                step.rejection = Some(rejection.code);
                step.rejection_detail = Some(rejection.detail.clone());
                persistence.record_validation(
                    &step,
                    None,
                    &self.event(
                        Actor::Runtime,
                        Some(task.task_id),
                        Some(step.step_id),
                        None,
                        Event::DecisionRejected {
                            code: rejection.code,
                            reason: rejection.detail.reason_word(),
                            grant_kind: rejection.detail.grant_kind(),
                        },
                    ),
                )?;
                self.finish_step(task, step, StepOutcome::Rejected, None, now)
            }
            Outcome::Control { decision, .. } => {
                let received = received.expect("a parsed decision has a hash");
                self.control(task, step, decision, received, env, now).await
            }
            Outcome::Authorized(authorized) => {
                drop(received);
                let action = self.propose(
                    &task,
                    &step,
                    &authorized,
                    env,
                    authorized.approval_required(),
                    now,
                );
                step.action_id = Some(action.action_id);
                tracing::Span::current()
                    .record("action_id", tracing::field::display(action.action_id));
                persistence.record_proposed(
                    &step,
                    &action,
                    &self.event(
                        Actor::Model,
                        Some(task.task_id),
                        Some(step.step_id),
                        Some(action.action_id),
                        Event::ActionProposed,
                    ),
                )?; // 1
                persistence.record_validation(
                    &step,
                    Some(&action),
                    &self.event(
                        Actor::Model,
                        Some(task.task_id),
                        Some(step.step_id),
                        Some(action.action_id),
                        Event::DecisionReceived {
                            hash: authorized.decision_hash().clone(),
                            transport,
                            text_chars,
                        },
                    ),
                )?; // 2
                if let Some(card) = card {
                    return self.request_approval(task, step, action, card, env, now);
                }
                let action = action
                    .transition(ActionInput::Authorize, now)
                    .map_err(ordering)?;
                let mut action = action;
                if let Err(error) = self.snapshot_before(&task, &mut action, &authorized, now) {
                    return self.end_unreadable(task, step, action, error, now);
                }
                persistence.record_authorized(
                    &action,
                    None,
                    &self.event(
                        Actor::Runtime,
                        Some(task.task_id),
                        Some(step.step_id),
                        Some(action.action_id),
                        Event::ActionAuthorized,
                    ),
                )?; // 4
                // The step's end is given the task as it was before `execute`,
                // so that a halt decided inside it is written as a state change.
                let before = task.clone();
                let (step, action_outcome, after) = self
                    .execute(task, step, action, &authorized, env, now)
                    .await?;
                self.finish_step_after(
                    before,
                    after,
                    step,
                    continued_or_cancelled(action_outcome),
                    action_outcome,
                    now,
                )
            }
        }
    }

    fn propose(
        &self,
        task: &Task,
        step: &Step,
        authorized: &AuthorizedAction,
        env: &StepEnv,
        approval_required: bool,
        now: Instant,
    ) -> Action {
        Action::propose(
            Proposal {
                action_id: ActionId::new(self.deps.ids.as_ref()),
                task_id: task.task_id,
                step_id: step.step_id,
                tool: authorized.tool().to_owned(),
                arguments: serde_json::Value::Object(authorized.arguments().clone()),
                grant_set_hash: env.grants.hash(now),
                effect: authorized.effect(),
                approval_required,
                deadline_ms: authorized.deadline_ms(),
            },
            now,
        )
    }

    /// What the user is shown of an action that needs approval: the rendering
    /// and every argument in full (REQ-APR-002). Fails when the arguments
    /// cannot all be named within LIM-I6.
    fn card(
        &self,
        authorized: &AuthorizedAction,
        env: &StepEnv,
        now: Instant,
    ) -> Result<Card, ArgumentsDoNotFit> {
        let tool = env
            .visible
            .iter()
            .find(|t| t.name == authorized.tool())
            .cloned()
            .expect("the validator saw the tool");
        let host_tool = (authorized.tool() == crate::host_tool::RUN_HOST_TOOL)
            .then(|| authorized.arguments().get("tool").and_then(|v| v.as_str()))
            .flatten();
        let used: Vec<String> = env
            .grants
            .active(now)
            .filter_map(|g| match g.kind() {
                crate::grant::GrantKind::Tool { name } if name == authorized.tool() => {
                    Some(format!("tool:{name}"))
                }
                crate::grant::GrantKind::HostTool { name } if Some(name.as_str()) == host_tool => {
                    Some(format!("host_tool:{name}"))
                }
                _ => None,
            })
            .collect();
        // Every host-tool approval shows the tier in force (REQ-CONF-004, ED §13.4).
        let tier = host_tool.map(|_| {
            self.deps
                .probe
                .tier_with(&self.deps.policy.accept_best_effort)
                .describe()
        });
        // The dependency step is the host tool declared with the network (REQ-SEC-006):
        // its card says that it reaches the network (THR-35).
        let dependency_step = host_tool
            .and_then(|name| self.deps.policy.host_tools.get(name))
            .is_some_and(|declaration| declaration.network);
        let rendered = render(
            authorized,
            &tool,
            &env.workspace_root,
            &used,
            None,
            tier.as_deref(),
            dependency_step,
            authorized.reason(),
        )?;
        let arguments = argument_views(
            authorized.arguments(),
            &tool.destination_arguments,
            &tool.input.path_params().collect::<Vec<_>>(),
            Some(&env.workspace_root),
        );
        Ok(Card {
            rendered,
            arguments,
            reason: authorized.reason().map(str::to_owned),
        })
    }

    /// Line 3: the approval request; the task waits (REQ-APR-001..006).
    fn request_approval(
        &self,
        task: Task,
        mut step: Step,
        action: Action,
        card: Card,
        env: &StepEnv,
        now: Instant,
    ) -> Result<StepResultView, RuntimeError> {
        let persistence = &self.deps.persistence;
        let waiting_action = action
            .transition(ActionInput::RequireApproval, now)
            .map_err(ordering)?;
        let approval = ApprovalRequest::new(
            ApprovalId::new(self.deps.ids.as_ref()),
            task.task_id,
            action.action_id,
            action.content().action_hash().clone(),
            env.grants.hash(now),
            card.rendered,
            card.reason.as_deref(),
            now,
            LIM_A1_EXPIRY_MS.and_then(|ms| now.plus_millis(ms).ok()),
        )
        .with_arguments(card.arguments);
        let waiting = task.transition(
            TaskInput::NeedsUser(PendingItem::Approval {
                action_id: action.action_id,
            }),
            now,
        )?;
        step.phase = StepPhase::Wait;
        // The request, the task's wait and the events that record them are one write
        // (REQ-PERS-003; RFC 019 decision 1).
        persistence.record_approval_request(
            &waiting,
            &waiting_action,
            std::slice::from_ref(&approval),
            &[
                self.event(
                    Actor::Runtime,
                    Some(task.task_id),
                    Some(step.step_id),
                    Some(action.action_id),
                    Event::ApprovalRequested {
                        approval_id: approval.approval_id,
                    },
                ),
                self.event(
                    Actor::Runtime,
                    Some(task.task_id),
                    None,
                    None,
                    state_changed(&task, &waiting),
                ),
            ],
        )?; // 3
        Ok(StepResultView {
            outcome: StepOutcome::Waited,
            state: waiting.state,
        })
    }

    /// The plan of a plan-first task is put to the user (REQ-TASK-015): the version is recorded,
    /// the task waits as `waiting_user{wait_kind: plan}` with `pending: plan{version}`, and the
    /// step stays open in the `wait` phase holding the wait, as an action's step does. The plan,
    /// the step, the task and the three events are one write: a crash leaves the task running
    /// with nothing recorded, or waiting with everything.
    fn request_plan_approval(
        &self,
        task: Task,
        mut step: Step,
        plan: PlanVersion,
        received: crate::event::EventRecord,
        now: Instant,
    ) -> Result<StepResultView, RuntimeError> {
        let waiting = task.transition(
            TaskInput::NeedsUser(PendingItem::Plan {
                version: plan.version,
            }),
            now,
        )?;
        step.phase = StepPhase::Wait;
        step.plan_wait = Some(crate::plan_wait::PlanWait::request(
            plan.version,
            now,
            LIM_A1_EXPIRY_MS.and_then(|ms| now.plus_millis(ms).ok()),
        ));
        let events = [
            received,
            self.event(
                Actor::Runtime,
                Some(task.task_id),
                Some(step.step_id),
                None,
                Event::PlanApprovalRequested {
                    version: plan.version,
                },
            ),
            self.event(
                Actor::Runtime,
                Some(task.task_id),
                None,
                None,
                state_changed(&task, &waiting),
            ),
        ];
        self.deps
            .persistence
            .record_plan_step(&step, &waiting, Some(&plan), &events)?;
        Ok(StepResultView {
            outcome: StepOutcome::Waited,
            state: waiting.state,
        })
    }

    /// Continues the step of an approved action: the approval is checked
    /// against the action and the grant set again, consumed with the
    /// authorization (one transition), then lines 5–8 run (REQ-APR-008, REQ-APR-009).
    async fn continue_approved(
        &self,
        task: Task,
        env: &StepEnv,
        mut approval: ApprovalRequest,
        now: Instant,
    ) -> Result<StepResultView, RuntimeError> {
        let persistence = &self.deps.persistence;
        let action = persistence
            .load_actions(task.task_id)?
            .into_iter()
            .find(|a| a.action_id == approval.action_id)
            .ok_or(RuntimeError::NotFound {
                what: "action".into(),
            })?;
        let mut step = persistence
            .load_steps(task.task_id)?
            .into_iter()
            .find(|s| s.step_id == action.step_id)
            .ok_or(RuntimeError::NotFound {
                what: "step".into(),
            })?;
        let span = tracing::Span::current();
        span.record("step_id", tracing::field::display(step.step_id));
        span.record("action_id", tracing::field::display(action.action_id));
        let raw = serde_json::to_vec(&serde_json::json!({
            "decision": "act", "tool": action.content().tool(), "arguments": action.content().arguments(),
        }))
        .expect("serializes");
        let authorized = match env.validate(self, &task, false, &raw, now) {
            Outcome::Authorized(a)
                if a.tool() == action.content().tool()
                    && serde_json::Value::Object(a.arguments().clone())
                        == *action.content().arguments() =>
            {
                a
            }
            _ => return self.invalidate_pending(task, step, action, approval, now),
        };
        if let Err(
            ApprovalError::Invalidated(_)
            | ApprovalError::WrongStatus { .. }
            | ApprovalError::NoteTooLong,
        ) = approval.consume(action.content().action_hash(), &env.grants.hash(now))
        {
            return self.invalidate_pending(task, step, action, approval, now);
        }
        let action = action
            .transition(ActionInput::Authorize, now)
            .map_err(ordering)?;
        let mut action = action;
        if let Err(error) = self.snapshot_before(&task, &mut action, &authorized, now) {
            // The action stays approved and its step open: the resume continues it, as it
            // continues any approved action, once the path can be read.
            return match unreadable_path(&error) {
                Some(path) => self.halt_step_unreadable(
                    &task,
                    Some(step.step_id),
                    Some(action.action_id),
                    path,
                    now,
                ),
                None => Err(error),
            };
        }
        step.phase = StepPhase::Execute;
        persistence.record_authorized(
            &action,
            Some(&approval),
            &self.event(
                Actor::Runtime,
                Some(task.task_id),
                Some(step.step_id),
                Some(action.action_id),
                Event::ActionAuthorized,
            ),
        )?; // 4
        let before = task.clone();
        let (step, action_outcome, after) = self
            .execute(task, step, action, &authorized, env, now)
            .await?;
        self.finish_step_after(
            before,
            after,
            step,
            continued_or_cancelled(action_outcome),
            action_outcome,
            now,
        )
    }

    /// The approval no longer matches the action or the grant set: it is
    /// invalidated, the action rejected and the step ends (REQ-APR-009).
    fn invalidate_pending(
        &self,
        task: Task,
        mut step: Step,
        action: Action,
        mut approval: ApprovalRequest,
        now: Instant,
    ) -> Result<StepResultView, RuntimeError> {
        let persistence = &self.deps.persistence;
        approval.invalidate(InvalidationReason::GrantsChanged);
        persistence.record_approval_decision(
            &task,
            &approval,
            &[self.event(
                Actor::Runtime,
                Some(task.task_id),
                Some(step.step_id),
                Some(action.action_id),
                Event::ApprovalInvalidated {
                    approval_id: approval.approval_id,
                },
            )],
        )?;
        let rejected = action
            .transition(ActionInput::Reject(RejectionCode::Denied), now)
            .map_err(ordering)?;
        persistence.record_action_terminal(
            &rejected,
            &self.event(
                Actor::Runtime,
                Some(task.task_id),
                Some(step.step_id),
                Some(action.action_id),
                Event::ActionFinished {
                    status: rejected.status.word(),
                    cause: None,
                },
            ),
        )?;
        // The grants changed under the approval: a denial with no grant kind to name.
        let denial = Rejection::denied(Denial::new(DeniedReason::GrantMissing));
        step.rejection = Some(denial.code);
        step.rejection_detail = Some(denial.detail);
        self.finish_step(task, step, StepOutcome::Rejected, None, now)
    }

    async fn control(
        &self,
        task: Task,
        mut step: Step,
        decision: ControlDecision,
        received: crate::event::EventRecord,
        env: &StepEnv,
        now: Instant,
    ) -> Result<StepResultView, RuntimeError> {
        let persistence = &self.deps.persistence;
        match decision {
            ControlDecision::Plan { steps } => {
                let version = persistence
                    .load_plan(task.task_id)?
                    .map_or(1, |p| p.version + 1);
                let plan = PlanVersion {
                    task_id: task.task_id,
                    version,
                    steps,
                    created_at: now,
                };
                // The first plan of a plan-first task is put to the user, and nothing acts until
                // they approve it (REQ-TASK-015). The gate is read from the task's own record,
                // never from the configuration, so a restart, a recovery and a resume keep it.
                if task.plan_required() {
                    return self.request_plan_approval(task, step, plan, received, now);
                }
                persistence.record_plan(&plan, &received)?;
                self.finish_step(task, step, StepOutcome::Continued, None, now)
            }
            ControlDecision::AskUser { question } => {
                persistence.append_event(&received)?;
                let question = Question::ask(
                    QuestionId::new(self.deps.ids.as_ref()),
                    task.task_id,
                    step.step_id,
                    &question,
                    now,
                    LIM_A1_EXPIRY_MS.and_then(|ms| now.plus_millis(ms).ok()),
                );
                let waiting = task.transition(
                    TaskInput::NeedsUser(PendingItem::Question {
                        question_id: question.question_id,
                    }),
                    now,
                )?;
                step.phase = StepPhase::Wait;
                // The question, the step that asked it (ended `waited`), the task's wait and the
                // events that record them are one write (REQ-PERS-003), in the order they were
                // always written: `question.asked`, `step.finished`, `task.state_changed`.
                step.finish(StepOutcome::Waited, now);
                let events = [
                    self.event(
                        Actor::Model,
                        Some(task.task_id),
                        Some(step.step_id),
                        None,
                        Event::QuestionAsked {
                            question_id: question.question_id,
                        },
                    ),
                    self.step_finished_event(&step),
                    self.state_changed_event(&task, &waiting, step.rollback_failed),
                ];
                persistence.record_question(&step, &waiting, &question, &events)?;
                self.after_step_outcome(&task, &waiting);
                Ok(StepResultView {
                    outcome: StepOutcome::Waited,
                    state: waiting.state,
                })
            }
            ControlDecision::Complete { .. } => {
                persistence.append_event(&received)?;
                match task.completion_step(None) {
                    CompletionStep::Finish(completion) => {
                        let completed = task.transition(TaskInput::Complete(completion), now)?;
                        self.finish_step_into(task, completed, step, StepOutcome::Completed, now)
                    }
                    CompletionStep::RunCheck => {
                        self.run_completion_check(task, step, env, now).await
                    }
                    CompletionStep::CheckFailed => unreachable!("no check result yet"),
                }
            }
            ControlDecision::GiveUp { reason } => {
                persistence.append_event(&received)?;
                let failed =
                    task.transition(TaskInput::Fail(FailureReason::ModelGaveUp { reason }), now)?;
                self.finish_step_into(task, failed, step, StepOutcome::Failed, now)
            }
        }
    }

    /// The completion check runs as a runtime-proposed action under the
    /// same validator; it never needs approval (REQ-TASK-007, external design §5.3).
    async fn run_completion_check(
        &self,
        task: Task,
        mut step: Step,
        env: &StepEnv,
        now: Instant,
    ) -> Result<StepResultView, RuntimeError> {
        let check = task
            .completion_check
            .clone()
            .expect("a check is configured");
        let raw = serde_json::to_vec(&serde_json::json!({"decision": "act", "tool": check.tool, "arguments": check.arguments})).expect("serializes");
        let authorized = match env.validate(self, &task, false, &raw, now) {
            Outcome::Authorized(a) if !a.approval_required() => a,
            _ => {
                let halted = task.transition(
                    TaskInput::HaltPolicy(HaltDetail::CompletionCheckRefused),
                    now,
                )?;
                return self.finish_step_into(task, halted, step, StepOutcome::Halted, now);
            }
        };
        let persistence = &self.deps.persistence;
        let action = self.propose(&task, &step, &authorized, env, false, now);
        step.action_id = Some(action.action_id);
        tracing::Span::current().record("action_id", tracing::field::display(action.action_id));
        persistence.record_proposed(
            &step,
            &action,
            &self.event(
                Actor::Runtime,
                Some(task.task_id),
                Some(step.step_id),
                Some(action.action_id),
                Event::ActionProposed,
            ),
        )?;
        persistence.record_validation(
            &step,
            Some(&action),
            &self.event(
                Actor::Runtime,
                Some(task.task_id),
                Some(step.step_id),
                Some(action.action_id),
                Event::DecisionReceived {
                    hash: authorized.decision_hash().clone(),
                    // The runtime's own check, not a model's decision: the envelope's form.
                    transport: DecisionTransport::Envelope,
                    text_chars: None,
                },
            ),
        )?;
        let action = action
            .transition(ActionInput::Authorize, now)
            .map_err(ordering)?;
        let mut action = action;
        if let Err(error) = self.snapshot_before(&task, &mut action, &authorized, now) {
            return self.end_unreadable(task, step, action, error, now);
        }
        persistence.record_authorized(
            &action,
            None,
            &self.event(
                Actor::Runtime,
                Some(task.task_id),
                Some(step.step_id),
                Some(action.action_id),
                Event::ActionAuthorized,
            ),
        )?;
        let before = task.clone();
        let (step, action_outcome, task) = self
            .execute(task, step, action, &authorized, env, now)
            .await?;
        match (
            action_outcome,
            task.completion_step(Some(action_outcome == Some(ActionOutcome::Succeeded))),
        ) {
            (Some(ActionOutcome::Succeeded), CompletionStep::Finish(completion)) => {
                let completed = task.transition(TaskInput::Complete(completion), now)?;
                self.finish_step_into(task, completed, step, StepOutcome::Completed, now)
            }
            _ => self.finish_step_after(
                before,
                task,
                step,
                continued_or_cancelled(action_outcome),
                action_outcome,
                now,
            ),
        }
    }

    /// Closes an action that was not begun, or was recorded begun and stopped
    /// before anything was sent, `cancelled`: the terminal status, the
    /// observation that says the stop signal came before it began
    /// (`stopped_before_start`) and the event, in one write, and no execution:
    /// nothing ran, so nothing is unknown and nothing failed (REQ-CLI-005,
    /// external design §19.2). The step ends `cancelled` and the caller pauses.
    fn close_not_started(
        &self,
        task: &Task,
        step: &mut Step,
        action: &Action,
        authorized: &AuthorizedAction,
        now: Instant,
    ) -> Result<(), RuntimeError> {
        let cancelled = action
            .transition(ActionInput::Cancel, now)
            .map_err(ordering)?;
        let mut observation = Observation::stopped_before_start(
            ObservationId::new(self.deps.ids.as_ref()),
            action.action_id,
            authorized.tool(),
            now,
        );
        observation.redact(&self.redactor);
        step.observation_id = Some(observation.observation_id);
        self.deps.persistence.record_not_started(
            &cancelled,
            &observation,
            &self.event(
                Actor::Runtime,
                Some(task.task_id),
                Some(step.step_id),
                Some(action.action_id),
                Event::ActionFinished {
                    status: cancelled.status.word(),
                    cause: None,
                },
            ),
        )?;
        step.phase = StepPhase::Evaluate;
        Ok(())
    }

    /// Takes the execution's slot among the user's runtimes (RFC 013 decision 5; external design
    /// §19.3). The wait is one more wait before the send: it observes the weakest stop request,
    /// and a slot is never held for an action that is then not begun. Each change of the wait is
    /// recorded as `task.admission_changed` (the task stays `running`), and a registry that cannot
    /// be used is said once at `warn` and once in the task's events while it lasts (the
    /// fail-open: the user's work is never stopped by a liveness defect of the registry).
    async fn admit_execution(
        &self,
        task: &Task,
        step: &Step,
        action: &Action,
    ) -> Result<Admit, RuntimeError> {
        let Some(admission) = &self.admission else {
            return Ok(Admit::Go(None));
        };
        let task_id = task.task_id;
        let record = |change: crate::spi::WaitChange| -> Result<(), crate::spi::PersistenceError> {
            use crate::event::AdmissionState;
            use crate::spi::WaitChange;
            let event = match change {
                WaitChange::Waiting {
                    slots_taken,
                    holders,
                } => {
                    tracing::info!(
                        target: "mimlys_core",
                        %task_id,
                        slots_taken,
                        holders = ?holders,
                        "the execution waits for a slot: every slot of the user is taken"
                    );
                    Event::TaskAdmissionChanged {
                        state: AdmissionState::Waiting,
                        slots_taken: Some(slots_taken),
                        reason: None,
                        waited_ms: None,
                    }
                }
                WaitChange::Admitted {
                    slots_taken,
                    waited_ms,
                } => {
                    tracing::info!(
                        target: "mimlys_core",
                        %task_id,
                        slots_taken,
                        waited_ms,
                        "the execution has its slot"
                    );
                    Event::TaskAdmissionChanged {
                        state: AdmissionState::Admitted,
                        slots_taken: Some(slots_taken),
                        reason: None,
                        waited_ms: Some(waited_ms),
                    }
                }
                WaitChange::Unadmitted { reason } => {
                    // Once while it lasts: a task of fifty executions says it once.
                    if !self.unadmitted.recovered().insert(task_id) {
                        return Ok(());
                    }
                    let reason = bounded_message(&reason, Some(&self.redactor));
                    tracing::warn!(
                        target: "mimlys_core",
                        %task_id,
                        %reason,
                        "the registry of the user's runtimes cannot be used: the execution goes on unadmitted"
                    );
                    Event::TaskAdmissionChanged {
                        state: AdmissionState::Unadmitted,
                        slots_taken: None,
                        reason: Some(reason),
                        waited_ms: None,
                    }
                }
            };
            self.deps.persistence.append_event(&self.event(
                Actor::Runtime,
                Some(task_id),
                Some(step.step_id),
                Some(action.action_id),
                event,
            ))
        };
        let request = crate::spi::AdmissionRequest {
            task_id,
            remaining_ms: task.remaining_ms(self.deps.clock.now()),
        };
        let outcome = admission
            .admit(request, self.boundary_interruption(task_id), &record)
            .await?;
        Ok(match outcome {
            crate::spi::AdmissionOutcome::Admitted { held, .. } => {
                if held.is_some() {
                    self.unadmitted.recovered().remove(&task_id);
                }
                Admit::Go(held)
            }
            crate::spi::AdmissionOutcome::Stopped { .. } => Admit::Stopped,
            crate::spi::AdmissionOutcome::DeadlinePassed { .. } => Admit::DeadlinePassed,
        })
    }

    /// Enters the gate of the backend's endpoint among the user's runtimes (RFC 013 decision 7;
    /// external design §19.3): at most `max_in_flight` requests of the user at once. The wait is
    /// a log line and the step's `engine_wait_ms`; it observes the weakest stop request and
    /// the task's deadline. A registry that cannot be used is said once, as for the slots, and
    /// the request goes on.
    async fn enter_engine_gate(
        &self,
        task: &Task,
        gate: Option<&Arc<dyn crate::spi::Admission>>,
    ) -> Result<EngineGate, RuntimeError> {
        let Some(gate) = gate else {
            return Ok(EngineGate::Entered {
                held: None,
                waited_ms: 0,
            });
        };
        let task_id = task.task_id;
        let record = |change: crate::spi::WaitChange| -> Result<(), crate::spi::PersistenceError> {
            use crate::event::AdmissionState;
            use crate::spi::WaitChange;
            match change {
                WaitChange::Waiting {
                    slots_taken,
                    holders,
                } => tracing::info!(
                    target: "mimlys_core",
                    %task_id,
                    in_flight = slots_taken,
                    holders = ?holders,
                    "the model request waits for the engine: the requests of the user's other runtimes are in flight"
                ),
                WaitChange::Admitted { waited_ms, .. } => tracing::info!(
                    target: "mimlys_core",
                    %task_id,
                    waited_ms,
                    "the model request has the engine's gate"
                ),
                WaitChange::Unadmitted { reason } => {
                    if self.unadmitted.recovered().insert(task_id) {
                        let reason = bounded_message(
                            &format!("engine gate: {reason}"),
                            Some(&self.redactor),
                        );
                        tracing::warn!(
                            target: "mimlys_core",
                            %task_id,
                            %reason,
                            "the registry of the user's runtimes cannot be used: the model request goes on without the engine's gate"
                        );
                        return self.deps.persistence.append_event(&self.event(
                            Actor::Runtime,
                            Some(task_id),
                            None,
                            None,
                            Event::TaskAdmissionChanged {
                                state: AdmissionState::Unadmitted,
                                slots_taken: None,
                                reason: Some(reason),
                                waited_ms: None,
                            },
                        ));
                    }
                }
            }
            Ok(())
        };
        let request = crate::spi::AdmissionRequest {
            task_id,
            remaining_ms: task.remaining_ms(self.deps.clock.now()),
        };
        Ok(
            match gate
                .admit(request, self.boundary_interruption(task_id), &record)
                .await?
            {
                crate::spi::AdmissionOutcome::Admitted { held, waited_ms } => {
                    if held.is_some() {
                        self.unadmitted.recovered().remove(&task_id);
                    }
                    EngineGate::Entered { held, waited_ms }
                }
                crate::spi::AdmissionOutcome::Stopped { .. } => EngineGate::Stopped,
                crate::spi::AdmissionOutcome::DeadlinePassed { .. } => EngineGate::DeadlinePassed,
            },
        )
    }

    /// Lines 5–7 with runtime retries (REQ-TOOL-009). Returns the step, the
    /// action's outcome (`None` only when the execution was cancelled) and
    /// the task, halted when the disposition says so.
    async fn execute(
        &self,
        task: Task,
        mut step: Step,
        mut action: Action,
        authorized: &AuthorizedAction,
        env: &StepEnv,
        now: Instant,
    ) -> Result<(Step, Option<ActionOutcome>, Task), RuntimeError> {
        let persistence = &self.deps.persistence;
        let tool_actor = Actor::Tool {
            name: authorized.tool().to_owned(),
        };
        let mut unknown_after_restore = false;
        loop {
            // Part of the tree could not be read when the action's workspace was restored or
            // snapshotted after it: the task halts naming the path.
            let mut unreadable_after: Option<(String, Option<String>)> = None;
            step.phase = StepPhase::Execute;
            // The step in flight starts no new action once a stop signal has
            // come (REQ-CLI-005, external design §19.2): check, record running,
            // check again (handoff 010f-4; audit A-33). The first look keeps the
            // common case, a request already set, from writing `running` at
            // all; the action is closed `cancelled` without starting: nothing
            // ran, so the record is exact. The stronger requests imply the
            // weakest, so a request of either kind is met here too.
            if self.no_new_action_requested(task.task_id) {
                self.close_not_started(&task, &mut step, &action, authorized, now)?;
                return Ok((step, None, task));
            }
            // The slot, before the action is recorded `running` (RFC 013 decision 5): an
            // execution that waits for one is not begun, so a first stop request ends the
            // wait with the action closed as one that never began, and nothing `running` is
            // ever written for it. The slot is returned when the call below ends, however it
            // ends: a guard dropped on every path out of this iteration.
            let slot = match self.admit_execution(&task, &step, &action).await? {
                Admit::Go(slot) => slot,
                Admit::Stopped => {
                    self.close_not_started(&task, &mut step, &action, authorized, now)?;
                    return Ok((step, None, task));
                }
                // The task's deadline passed while the execution waited: the action is closed
                // as one that never began, and the task halts as it would at the next step
                // boundary.
                Admit::DeadlinePassed => {
                    self.close_not_started(&task, &mut step, &action, authorized, now)?;
                    let halted =
                        task.transition(TaskInput::Halt(HaltReason::BudgetDeadline), now)?;
                    return Ok((step, Some(ActionOutcome::Failed), halted));
                }
            };
            // A request that came while the slot was being taken: the slot is returned
            // (dropped with `slot`) and the action never begins, with nothing `running` written.
            if self.no_new_action_requested(task.task_id) {
                drop(slot);
                self.close_not_started(&task, &mut step, &action, authorized, now)?;
                return Ok((step, None, task));
            }
            action = action
                .transition(ActionInput::Start, now)
                .map_err(ordering)?;
            persistence.record_running(
                &action,
                &self.event(
                    Actor::Runtime,
                    Some(task.task_id),
                    Some(step.step_id),
                    Some(action.action_id),
                    Event::ActionStarted,
                ),
            )?; // 5
            // The second look, after the record and before the call. The signal's
            // handler makes its request and then looks at the store for the
            // action in flight. If its look found no action running, the request
            // came before `record_running`, so this look sees it; otherwise its
            // look found the action `running` and the handler waits for it or
            // interrupts it by its kind. No call is made after a request the
            // handler's look did not account for. The action was recorded begun
            // (`action.started` stands) and is closed as one that never began,
            // from `running`, with no execution recorded.
            if self.no_new_action_requested(task.task_id) {
                self.close_not_started(&task, &mut step, &action, authorized, now)?;
                return Ok((step, None, task));
            }
            let started = self.deps.clock.now();
            // A panic in the provider is contained here (REQ-SEC-011): that
            // execution is `host_fault{unavailable}`, like a worker that
            // could not be set up; the observation carries no panic text.
            let call = contained(
                || {
                    env.tools.execute(
                        authorized,
                        ExecutionContext {
                            deadline_ms: authorized.deadline_ms(),
                            // An action that cannot be undone is interrupted
                            // only by the second request (REQ-CLI-005).
                            cancel: self.execution_interruption(task.task_id, authorized.effect()),
                            // The weakest request, for a wait made before
                            // anything is sent: a first signal ends it, and the
                            // action is then not begun (handoff 010f).
                            start_gate: self.boundary_interruption(task.task_id),
                            redactor: self.redactor.clone(),
                        },
                    )
                },
                |panicked| self.log_contained_panic(PROVIDER, panicked),
            );
            let outcome = match call.await {
                Ok(outcome) => outcome,
                Err(panicked) => {
                    self.log_contained_panic(PROVIDER, &panicked);
                    let wall_ms = started.millis_until(self.deps.clock.now()).max(0);
                    crate::spi::ExecutionOutcome::host_fault(
                        crate::action::HostFaultDetail::Unavailable,
                        wall_ms,
                    )
                }
            };
            // The execution has ended: its slot goes back, before the record of the outcome.
            drop(slot);
            // A provider that stopped at the start gate's token in a wait made
            // before anything was sent has made no call: the action is closed
            // as one that never began, not as a cancellation of a call (which
            // would leave an action that cannot be undone `unknown` and halt the
            // task) and not as a failure of the tool (`tool_unavailable` halts a
            // task whose action is not idempotent). The first signal pauses.
            if outcome.is_not_started() {
                self.close_not_started(&task, &mut step, &action, authorized, now)?;
                return Ok((step, None, task));
            }
            let ended = self.deps.clock.now();
            step.phase = StepPhase::Observe;
            let (status, cause) = match (&outcome.failure, &outcome.termination) {
                (Some(cause), _) => {
                    // What the tool said of its failure is text of the tool's:
                    // the action keeps it, and the model reads it, redacted.
                    let mut cause = cause.clone();
                    self.redactor.redact_cause(&mut cause);
                    (ObservationStatus::Failed, Some(cause))
                }
                (None, Termination::Cancelled) => (ObservationStatus::Cancelled, None),
                (None, termination) => match FailureCause::from_termination(termination) {
                    Some(cause) => (ObservationStatus::Failed, Some(cause)),
                    None => (ObservationStatus::Succeeded, None),
                },
            };
            // An action that cannot be undone and whose execution the runtime, not
            // the tool, ended (a deadline, a limit, a lost worker or connection, an
            // interruption: the second stop signal included) has an unknown outcome
            // (external design §7.5, REQ-PERS-008). It is recorded as the recovery of
            // a crash records it (`unknown`, nothing restored), and the task halts
            // `unknown_outcome` with the action listed (§16.3), with no retry and no
            // feedback: never `failed` or `cancelled`, which would say that nothing
            // happened.
            let unknown_outcome = outcome_is_unknown(authorized.effect(), &outcome.termination);
            // Transaction equals action (REQ-TOOL-010, REQ-WS-010): a write that failed is
            // restored to its pre-execution snapshot before its observation; one that was
            // cancelled is restored unless the profile keeps; one that succeeded is snapshotted.
            let mut rolled_back = false;
            let mut snapshot_after = None;
            let mut notices = outcome.notices.clone();
            if let Some(before) = action.snapshot_before
                && !unknown_outcome
            {
                let restore = match status {
                    ObservationStatus::Failed => true,
                    ObservationStatus::Cancelled => {
                        env.profile.on_cancel == crate::policy::OnCancel::Rollback
                    }
                    _ => false,
                };
                if restore {
                    match self.restore(&task, &step, &action, before) {
                        Ok(()) => {
                            rolled_back = true;
                            notices.push(crate::observation::Notice::RolledBack);
                        }
                        // A failed restore leaves the outcome unknown: the task halts
                        // (REQ-PERS-008), whether the execution failed or was cancelled
                        // (REQ-WS-010). The observation keeps `rolled_back: false`.
                        Err(error) => {
                            tracing::warn!(
                                target: "mimlys_core",
                                task_id = %task.task_id,
                                action_id = %action.action_id,
                                snapshot_id = %before,
                                %error,
                                "the workspace could not be restored; the action was not rolled back"
                            );
                            unknown_after_restore = true;
                            unreadable_after = unreadable_path(&error)
                                .map(|u| (u.path.to_owned(), u.kind.map(str::to_owned)));
                        }
                    }
                } else if status == ObservationStatus::Succeeded {
                    match self.take_snapshot(
                        &task,
                        SnapshotReason::After,
                        Some(action.action_id),
                        now,
                    ) {
                        Ok(after) => snapshot_after = Some(after.snapshot_id),
                        // The action ran and is recorded as it ended; there is no snapshot
                        // of what it left, and the task halts naming the path.
                        Err(error) => match unreadable_path(&error) {
                            Some(u) => {
                                unreadable_after =
                                    Some((u.path.to_owned(), u.kind.map(str::to_owned)))
                            }
                            None => return Err(error),
                        },
                    }
                }
            }
            let execution_id = ExecutionId::new(self.deps.ids.as_ref());
            let outcome_with_notices = crate::spi::ExecutionOutcome {
                notices,
                ..outcome.clone()
            };
            let (mut observation, whole) = Observation::from_outcome_with_streams(
                ObservationId::new(self.deps.ids.as_ref()),
                action.action_id,
                authorized.tool(),
                &outcome_with_notices,
                Verdict {
                    status: if unknown_outcome {
                        ObservationStatus::Unknown
                    } else {
                        status
                    },
                    cause: cause.clone(),
                    rolled_back,
                },
                ended,
                &self.redactor,
            );
            observation.redact(&self.redactor);
            // The last bound, whatever the provider (LIM-I19, handoff 013c).
            observation.bound_payload();
            // The user's copy of a stream whose excerpt is a cut (REQ-PERS-005): its blob is
            // written, file and row, before the execution's record that names it, so that a
            // record never names a blob that is not there.
            let (stdout_copy, stderr_copy) =
                self.keep_whole_streams(task.task_id, authorized.tool(), whole);
            // A copy cut at its bound is said so in the observation, which is written after it,
            // on the notice of the excerpt's cut (handoff 004d-5): nothing is shown as whole
            // that is not.
            for (stream, copy) in [
                (crate::observation::Stream::Stdout, &stdout_copy),
                (crate::observation::Stream::Stderr, &stderr_copy),
            ] {
                if copy.cut {
                    observation.mark_copy_cut(stream);
                }
            }
            let (stdout_blob, stderr_blob) = (stdout_copy.blob, stderr_copy.blob);
            let execution = Execution {
                execution_id,
                action_id: action.action_id,
                attempt: action.executions,
                started_at: started,
                ended_at: ended,
                termination: outcome.termination.clone(),
                snapshot_before: action.snapshot_before,
                snapshot_after,
                stdout_blob,
                stderr_blob,
                metrics: outcome.metrics.clone(),
            };
            step.observation_id = Some(observation.observation_id);
            let cause_name = cause.as_ref().map(FailureCause::word);
            persistence.record_execution(
                &execution,
                &observation,
                &self.event(
                    tool_actor.clone(),
                    Some(task.task_id),
                    Some(step.step_id),
                    Some(action.action_id),
                    Event::ExecutionFinished {
                        attempt: execution.attempt,
                        termination: execution.termination.word(),
                    },
                ),
            )?; // 6
            let input = match (status, &cause) {
                (_, _) if unknown_outcome => ActionInput::MarkUnknown,
                (ObservationStatus::Succeeded, _) => ActionInput::Succeed,
                (ObservationStatus::Cancelled, _) => ActionInput::Cancel,
                (_, Some(cause)) => ActionInput::Fail(cause.clone()),
                (_, None) => ActionInput::Fail(FailureCause::ToolError {
                    detail: "unknown".into(),
                }),
            };
            let terminal = action.transition(input, ended).map_err(ordering)?;
            persistence.record_action_terminal(
                &terminal,
                &self.event(
                    Actor::Runtime,
                    Some(task.task_id),
                    Some(step.step_id),
                    Some(action.action_id),
                    Event::ActionFinished {
                        status: terminal.status.word(),
                        cause: cause_name,
                    },
                ),
            )?; // 7
            step.phase = StepPhase::Evaluate;
            if unknown_outcome {
                let halted = task.transition(TaskInput::Halt(HaltReason::UnknownOutcome), ended)?;
                return Ok((step, Some(ActionOutcome::Failed), halted));
            }
            // Read before the early return for an execution without a cause (a
            // cancelled one): a restore that failed halts the task for either. When the
            // restore, or the snapshot after a success, could not read part of the tree, the
            // reason is the one that names the path.
            if unknown_after_restore || unreadable_after.is_some() {
                // The halt is recorded with the step's end, which says that nothing was rolled
                // back when the restore is what failed.
                step.rollback_failed = unknown_after_restore;
                return self.halt_after_restore(
                    task,
                    step,
                    action.action_id,
                    status == ObservationStatus::Succeeded,
                    unreadable_after.as_ref().map(|(path, kind)| Unread {
                        path,
                        kind: kind.as_deref(),
                    }),
                    ended,
                );
            }
            let Some(cause) = cause else {
                return Ok((
                    step,
                    (status == ObservationStatus::Succeeded).then_some(ActionOutcome::Succeeded),
                    task,
                ));
            };
            let d = disposition(
                &cause,
                authorized.effect(),
                terminal.executions,
                &task.budgets,
            );
            match d.kind {
                DispositionKind::Retry => match terminal.rearm_for_retry(&task.budgets) {
                    Ok(rearmed) => {
                        persistence.record_authorized(
                            &rearmed,
                            None,
                            &self.event(
                                Actor::Runtime,
                                Some(task.task_id),
                                Some(step.step_id),
                                Some(action.action_id),
                                Event::ActionAuthorized,
                            ),
                        )?;
                        action = rearmed;
                    }
                    Err(_) => return Ok((step, Some(ActionOutcome::Failed), task)),
                },
                DispositionKind::Halt { reason } => {
                    let halted = task.transition(TaskInput::Halt(reason), ended)?;
                    return Ok((step, Some(ActionOutcome::Failed), halted));
                }
                DispositionKind::Feedback => return Ok((step, Some(ActionOutcome::Failed), task)),
            }
        }
    }

    /// Stores the whole text of each stream whose excerpt is a cut, as a blob, and returns
    /// what was stored for each (REQ-PERS-005): the text the excerpt was cut from, cleaned and
    /// redacted, within three times the capture's bound: LIM-S4 as configured for a script's
    /// streams, LIM-H4 for a host tool's (a byte that is no UTF-8 becomes at most three bytes, so
    /// what a capture holds is never cut again). Text beyond that bound (only a redaction
    /// can make it longer) is cut at it on a character boundary and never refused: the copy is
    /// then said cut ([`KeptCopy::cut`]), which the caller records with the observation
    /// (handoff 004d-5), and logged.
    ///
    /// A blob that cannot be written does not lose the execution: the action ran and its
    /// record is what recovery and the audit stand on, so the failure is logged and the
    /// excerpt, whose cut `output_truncated` already says, is the only copy.
    pub(super) fn keep_whole_streams(
        &self,
        task_id: TaskId,
        tool: &str,
        whole: WholeStreams,
    ) -> (KeptCopy, KeptCopy) {
        let bound = WholeStreams::bound_bytes(tool, self.deps.output_bytes);
        let keep = |stream: &'static str, text: Option<String>| -> KeptCopy {
            let Some(text) = text else {
                return KeptCopy::default();
            };
            let kept = prefix_within_bytes(&text, bound);
            let cut = kept.len() < text.len();
            if cut {
                // Not a capture's cut (the bound is three times what the capture holds): a
                // redaction made the text longer than that.
                tracing::warn!(
                    target: "mimlys_core",
                    %task_id,
                    stream,
                    text_bytes = text.len(),
                    bound,
                    "the whole text of a stream is longer than its bound and was cut at it"
                );
            }
            match self
                .deps
                .persistence
                .put_blob(task_id, kept.as_bytes(), bound)
            {
                Ok(id) => KeptCopy {
                    blob: Some(id),
                    cut,
                },
                // A copy that is not there is not a cut copy: the index says it was not kept.
                Err(error) => {
                    tracing::warn!(
                        target: "mimlys_core",
                        %task_id,
                        stream,
                        %error,
                        "the whole text of a stream could not be stored; the excerpt is the only copy"
                    );
                    KeptCopy::default()
                }
            }
        };
        (keep("stdout", whole.stdout), keep("stderr", whole.stderr))
    }

    /// The source task's history for a fork, bounded by LIM-C5 (REQ-TASK-004).
    fn history_of(&self, source: TaskId) -> Result<super::context::History, RuntimeError> {
        let persistence = &self.deps.persistence;
        let task = self.load(source)?;
        let plan = persistence
            .load_plan(source)?
            .map(|p| p.steps)
            .unwrap_or_default();
        let actions = persistence.load_actions(source)?;
        let steps = persistence.load_steps(source)?;
        let skip = steps
            .len()
            .saturating_sub(crate::limits::LIM_C5_FORK_HISTORY_STEPS);
        let steps = steps
            .into_iter()
            .skip(skip)
            .map(|s| {
                let action = s
                    .action_id
                    .and_then(|id| actions.iter().find(|a| a.action_id == id));
                super::context::HistoryStep {
                    decision: match (&action, s.rejection, s.outcome) {
                        (Some(_), _, _) => "act".into(),
                        (None, Some(_), _) => "rejected".into(),
                        (None, None, Some(StepOutcome::Completed)) => "complete".into(),
                        (None, None, Some(StepOutcome::Failed)) => "give_up".into(),
                        (None, None, Some(StepOutcome::Waited)) => "ask_user".into(),
                        _ => "plan".into(),
                    },
                    tool: action.map(|a| a.content().tool().to_owned()),
                    outcome: s
                        .outcome
                        .map(|o| format!("{o:?}").to_ascii_lowercase())
                        .unwrap_or_else(|| "open".into()),
                    status: action.map(|a| a.status.name().to_owned()),
                }
            })
            .collect();
        Ok(super::context::History {
            task_id: source.to_string(),
            goal: task.goal,
            plan,
            steps,
        })
    }

    /// The pre-execution snapshot of a write-effect action, recorded with the
    /// authorization (line 4, REQ-WS-004).
    fn snapshot_before(
        &self,
        task: &Task,
        action: &mut Action,
        authorized: &AuthorizedAction,
        now: Instant,
    ) -> Result<(), RuntimeError> {
        if authorized.effect().kind.is_write() && action.snapshot_before.is_none() {
            let record =
                self.take_snapshot(task, SnapshotReason::Before, Some(action.action_id), now)?;
            action.snapshot_before = Some(record.snapshot_id);
        }
        Ok(())
    }

    /// Logs that part of the tree could not be read, records `workspace.unreadable` with the
    /// path, and returns the task halted `workspace_unreadable`; the caller records the
    /// halt. The path is cleaned and bounded, with the configured secrets redacted.
    fn halt_unreadable(
        &self,
        task: &Task,
        step_id: Option<StepId>,
        action_id: Option<ActionId>,
        unread: Unread<'_>,
        now: Instant,
    ) -> Result<Task, RuntimeError> {
        let path = bounded_message(unread.path, Some(&self.redactor));
        let kind = unread
            .kind
            .map(|kind| bounded_message(kind, Some(&self.redactor)));
        tracing::warn!(
            target: "mimlys_core",
            task_id = %task.task_id,
            path = %path,
            kind = kind.as_deref().unwrap_or("permission"),
            "part of the workspace could not be read; the task is halted"
        );
        self.deps.persistence.append_event(&self.event(
            Actor::Runtime,
            Some(task.task_id),
            step_id,
            action_id,
            Event::WorkspaceUnreadable { path, kind },
        ))?;
        Ok(task.transition(TaskInput::Halt(HaltReason::WorkspaceUnreadable), now)?)
    }

    /// As `halt_unreadable`, for a step that goes no further: the halt is recorded and the
    /// step's result is `halted`. (A function of its own, so that the frame of the async
    /// functions that call it stays small.)
    fn halt_step_unreadable(
        &self,
        task: &Task,
        step_id: Option<StepId>,
        action_id: Option<ActionId>,
        unread: Unread<'_>,
        now: Instant,
    ) -> Result<StepResultView, RuntimeError> {
        let halted = self.halt_unreadable(task, step_id, action_id, unread, now)?;
        self.persist_task(task, &halted)?;
        Ok(StepResultView {
            outcome: StepOutcome::Halted,
            state: halted.state,
        })
    }

    /// The end of an execution after which the task halts: a restore that failed (the
    /// outcome is unknown) or a tree that could not be read when the action was restored or
    /// snapshotted (the path is named).
    fn halt_after_restore(
        &self,
        task: Task,
        step: Step,
        action_id: ActionId,
        succeeded: bool,
        unreadable: Option<Unread<'_>>,
        ended: Instant,
    ) -> Result<(Step, Option<ActionOutcome>, Task), RuntimeError> {
        let outcome = if succeeded {
            ActionOutcome::Succeeded
        } else {
            ActionOutcome::Failed
        };
        let halted = match unreadable {
            Some(unread) => {
                self.halt_unreadable(&task, Some(step.step_id), Some(action_id), unread, ended)?
            }
            None => task.transition(TaskInput::Halt(HaltReason::UnknownOutcome), ended)?,
        };
        Ok((step, Some(outcome), halted))
    }

    /// An action whose snapshot before it could not be taken has not begun: it is closed
    /// `cancelled` (nothing ran), the task halts naming the path, and the step ends
    /// `halted`.
    fn end_unreadable(
        &self,
        task: Task,
        mut step: Step,
        action: Action,
        error: RuntimeError,
        now: Instant,
    ) -> Result<StepResultView, RuntimeError> {
        let Some(unread) = unreadable_path(&error) else {
            return Err(error);
        };
        let cancelled = action
            .transition(ActionInput::Cancel, now)
            .map_err(ordering)?;
        self.deps.persistence.record_action_terminal(
            &cancelled,
            &self.event(
                Actor::Runtime,
                Some(task.task_id),
                Some(step.step_id),
                Some(action.action_id),
                Event::ActionFinished {
                    status: cancelled.status.word(),
                    cause: None,
                },
            ),
        )?;
        let halted = self.halt_unreadable(
            &task,
            Some(step.step_id),
            Some(action.action_id),
            unread,
            now,
        )?;
        step.phase = StepPhase::Evaluate;
        self.finish_step_after(task, halted, step, StepOutcome::Halted, None, now)
    }

    /// Takes a snapshot and records it: files first, the row, then the seal
    /// (REQ-PERS-009). A manifest equal to the task's latest snapshot reuses it.
    pub(crate) fn take_snapshot(
        &self,
        task: &Task,
        reason: SnapshotReason,
        action_id: Option<ActionId>,
        now: Instant,
    ) -> Result<SnapshotRecord, RuntimeError> {
        let persistence = &self.deps.persistence;
        let previous = persistence.load_snapshots(task.task_id)?.into_iter().last();
        let prepared = self.deps.workspaces.snapshot(
            task.task_id,
            crate::ids::SnapshotId::new(self.deps.ids.as_ref()),
            reason,
            action_id,
            previous.as_ref(),
            now,
        )?;
        if prepared.reused {
            return Ok(prepared.record);
        }
        persistence.record_snapshot(
            &prepared.record,
            &prepared.objects,
            &self.event(
                Actor::Runtime,
                Some(task.task_id),
                None,
                action_id,
                Event::WorkspaceSnapshot {
                    snapshot_id: prepared.record.snapshot_id,
                    reason,
                },
            ),
        )?;
        self.deps.workspaces.seal(prepared.record.snapshot_id)?;
        Ok(prepared.record)
    }

    /// Restores a snapshot and records `workspace.rollback` (REQ-WS-006).
    fn restore(
        &self,
        task: &Task,
        step: &Step,
        action: &Action,
        snapshot_id: crate::ids::SnapshotId,
    ) -> Result<(), RuntimeError> {
        let record =
            self.deps
                .persistence
                .load_snapshot(snapshot_id)?
                .ok_or(RuntimeError::NotFound {
                    what: "snapshot".into(),
                })?;
        self.deps.workspaces.restore(task.task_id, &record)?;
        self.deps.persistence.append_event(&self.event(
            Actor::Runtime,
            Some(task.task_id),
            Some(step.step_id),
            Some(action.action_id),
            Event::WorkspaceRollback { snapshot_id },
        ))?;
        Ok(())
    }

    /// The workspace's content identity in force when the step's decision was
    /// made (REQ-DEC-010): the manifest hash of the task's latest workspace
    /// snapshot, leaving out the snapshots of the step's own action (`own`:
    /// its `before` and `after`, taken after the decision) and the backups of
    /// a promotion (they hold the project, not the workspace). A manifest
    /// equal to the latest reuses its snapshot, so the same tree is the same
    /// identity.
    pub(crate) fn tree_identity(
        &self,
        task_id: TaskId,
        own: Option<ActionId>,
    ) -> Result<Option<crate::hash::Hash>, RuntimeError> {
        Ok(self
            .deps
            .persistence
            .load_snapshots(task_id)?
            .into_iter()
            .rfind(|s| s.reason != SnapshotReason::Backup && (own.is_none() || s.action_id != own))
            .map(|s| s.manifest_hash))
    }

    /// Line 8: the step outcome, the counters and the task's state; a budget
    /// reached at this boundary halts the task (REQ-TASK-010).
    fn finish_step(
        &self,
        task: Task,
        step: Step,
        outcome: StepOutcome,
        action: Option<ActionOutcome>,
        now: Instant,
    ) -> Result<StepResultView, RuntimeError> {
        self.finish_step_after(task.clone(), task, step, outcome, action, now)
    }

    /// As [`Runtime::finish_step`] for a step whose `execute` may have halted
    /// the task: `before` is the task as it was before `execute`, `task` as it
    /// came out, so that a halt decided inside `execute` (a disposition that
    /// halts, a failed restore, an unknown outcome) is written as the state
    /// change it is, with its reason (REQ-OBS-001).
    fn finish_step_after(
        &self,
        before: Task,
        task: Task,
        step: Step,
        outcome: StepOutcome,
        action: Option<ActionOutcome>,
        now: Instant,
    ) -> Result<StepResultView, RuntimeError> {
        let mut after = task;
        let budget = after.counters.apply(
            &StepResult {
                outcome,
                action,
                decision_hash: step.decision_hash.clone(),
                snapshot: self.tree_identity(before.task_id, step.action_id)?,
            },
            &after.budgets,
        );
        if let (Some(reason), TaskState::Running) = (budget, &after.state) {
            after = after.transition(TaskInput::Halt(reason), now)?;
        }
        // REQ-WS-008: the quota is measured at the boundary. A tree that cannot be read
        // halts the task naming the path; it does not leave the step open.
        if after.state == TaskState::Running {
            // One walk measures the three limits (LIM-W1 to LIM-W3); a breach of any halts the
            // task with the one reason.
            match self.deps.workspaces.quota_breach(after.task_id) {
                Ok(Some(_)) => {
                    after = after.transition(TaskInput::Halt(HaltReason::WorkspaceQuota), now)?;
                }
                Ok(None) => {}
                Err(
                    error @ (crate::spi::WorkspaceError::Unreadable { .. }
                    | crate::spi::WorkspaceError::ReadFailed { .. }),
                ) => {
                    let unread = unread_of(&error).expect("an unreadable tree");
                    after = self.halt_unreadable(
                        &after,
                        Some(step.step_id),
                        step.action_id,
                        unread,
                        now,
                    )?;
                }
                Err(error) => return Err(error.into()),
            }
        }
        let outcome = if matches!(after.state, TaskState::Halted { .. }) {
            StepOutcome::Halted
        } else {
            outcome
        };
        self.finish_step_into(before, after, step, outcome, now)
    }

    fn finish_step_into(
        &self,
        before: Task,
        after: Task,
        mut step: Step,
        outcome: StepOutcome,
        now: Instant,
    ) -> Result<StepResultView, RuntimeError> {
        let persistence = &self.deps.persistence;
        step.finish(outcome, now);
        // The step's outcome, the task's state and the events that record them (`step.finished`,
        // then `task.state_changed` when the state changed) are one write (REQ-PERS-003;
        // RFC 019 decision 1): no state is durable without its event.
        let mut events = vec![self.step_finished_event(&step)];
        if before.state != after.state {
            events.push(self.state_changed_event(&before, &after, step.rollback_failed));
        }
        persistence.record_step_outcome(&step, &after, &events)?; // 8
        self.after_step_outcome(&before, &after);
        Ok(StepResultView {
            outcome,
            state: after.state,
        })
    }

    /// The `step.finished` event of a step that has finished (its outcome is set).
    fn step_finished_event(&self, step: &Step) -> crate::event::EventRecord {
        self.event(
            Actor::Runtime,
            Some(step.task_id),
            Some(step.step_id),
            step.action_id,
            Event::StepFinished {
                outcome: step.outcome.expect("a finished step has an outcome"),
            },
        )
    }

    /// The `task.state_changed` event between two task values.
    fn state_changed_event(
        &self,
        before: &Task,
        after: &Task,
        rollback_failed: bool,
    ) -> crate::event::EventRecord {
        self.event(
            Actor::Runtime,
            Some(after.task_id),
            None,
            None,
            state_changed_after(before, after, rollback_failed),
        )
    }

    /// What follows a step's outcome once it is durable: a request does not outlive a transition
    /// (handoff 010e), and a task that ended is forgotten (REQ-SCHED-005).
    fn after_step_outcome(&self, before: &Task, after: &Task) {
        self.transitioned(before, after);
        if after.state.is_terminal() {
            // completed, failed or (a step ended after a cancel) cancelled: REQ-SCHED-005.
            self.forget_task(after.task_id);
        }
    }

    pub(crate) fn persist_task(&self, before: &Task, after: &Task) -> Result<(), RuntimeError> {
        self.deps.persistence.record_task_transition(
            after,
            &[self.event(
                Actor::Runtime,
                Some(after.task_id),
                None,
                None,
                state_changed(before, after),
            )],
        )?;
        // A request does not outlive a transition: the pause (or the halt) at
        // the boundary clears it (handoff 010e).
        self.transitioned(before, after);
        Ok(())
    }

    pub(crate) fn load(&self, task_id: TaskId) -> Result<Task, RuntimeError> {
        super::read::load_task(self.deps.persistence.as_ref(), task_id)
    }

    /// The task, for a command that would change or run it: and none of its records holds a word
    /// that a newer release wrote and this release does not know (REQ-MAIN-006; external design
    /// §22). The refusal names the word and says that the release that wrote it is needed; the
    /// store is not touched. Every verb of the control API that acts on a task begins here, and a
    /// step does not: the check reads every record of the task, which is a command's cost, not a
    /// step's.
    pub(crate) fn writable(&self, task_id: TaskId) -> Result<Task, RuntimeError> {
        let task = self.load(task_id)?;
        crate::newer::refuse_if_newer(self.deps.persistence.as_ref(), task_id)?;
        Ok(task)
    }

    /// What another task holds of the scopes, read from its record as it is written, so that a
    /// word of a newer release in it neither fails the creation of a task nor lets it go by: a
    /// task whose state this release cannot classify holds its scope.
    pub(crate) fn scope_holder(
        &self,
        task_id: TaskId,
    ) -> Result<Option<ScopeHolder>, RuntimeError> {
        use crate::newer::{Read, RecordKind};
        let Some(raw) = self
            .deps
            .persistence
            .raw_records(RecordKind::Task, task_id)?
            .into_iter()
            .next()
        else {
            return Ok(None);
        };
        Ok(match Read::<Task>::parse(&raw.text)? {
            Read::Known(task) => Some(ScopeHolder {
                task_id,
                active: !task.state.is_terminal(),
                state: HolderState::of(&task.state),
                scope: task.scope,
            }),
            Read::Newer(newer) => {
                let scope = newer
                    .raw
                    .get("scope")
                    .and_then(|v| serde_json::from_value::<crate::task::ScopeSpec>(v.clone()).ok());
                // Only a state this release knows to be terminal lets go of the scope.
                let terminal = !newer.is_unknown("state")
                    && matches!(
                        newer.text("state"),
                        Some("completed" | "failed" | "cancelled")
                    );
                scope.map(|scope| ScopeHolder {
                    task_id,
                    active: !terminal,
                    state: if newer.is_unknown("state") {
                        HolderState::Unknown
                    } else {
                        HolderState::of_name(newer.text("state"))
                    },
                    scope,
                })
            }
        })
    }

    pub(crate) fn profile_of(&self, task: &Task) -> Result<Profile, RuntimeError> {
        self.deps
            .policy
            .profile(&task.profile)
            .cloned()
            .ok_or_else(|| RuntimeError::InvalidRequest {
                detail: format!("profile {} is not in the policy", task.profile),
            })
    }
}

/// A part of the tree that could not be read: its path and, unless it was a refused permission,
/// the kind of the failure.
#[derive(Clone, Copy, Debug)]
struct Unread<'a> {
    path: &'a str,
    kind: Option<&'a str>,
}

/// What the workspace error says of a tree that could not be read.
fn unread_of(error: &crate::spi::WorkspaceError) -> Option<Unread<'_>> {
    match error {
        crate::spi::WorkspaceError::Unreadable { path } => Some(Unread { path, kind: None }),
        crate::spi::WorkspaceError::ReadFailed { path, kind } => Some(Unread {
            path,
            kind: Some(kind),
        }),
        _ => None,
    }
}

/// The tree that could not be read, when `error` says so.
fn unreadable_path(error: &RuntimeError) -> Option<Unread<'_>> {
    match error {
        RuntimeError::Workspace(error) => unread_of(error),
        _ => None,
    }
}

/// An execution that was cancelled (no action outcome) ends its step
/// `cancelled`; any other ends it `continued`.
fn continued_or_cancelled(outcome: Option<ActionOutcome>) -> StepOutcome {
    if outcome.is_none() {
        StepOutcome::Cancelled
    } else {
        StepOutcome::Continued
    }
}

/// The `task.state_changed` event between two task values.
pub(crate) fn state_changed(before: &Task, after: &Task) -> Event {
    state_changed_after(before, after, false)
}

/// As `state_changed`, for a halt that followed a rollback of the workspace that failed
/// (`rollback_failed`): the event says that nothing was rolled back.
pub(crate) fn state_changed_after(before: &Task, after: &Task, rollback_failed: bool) -> Event {
    let (reason, halt_detail) = match &after.state {
        TaskState::Halted {
            halt_reason,
            halt_detail,
        } => (Some(*halt_reason), halt_detail.clone()),
        _ => (None, None),
    };
    Event::TaskStateChanged {
        from: before.state.word(),
        to: after.state.word(),
        reason,
        rollback_failed: rollback_failed && reason.is_some(),
        halt_detail,
    }
}

/// An illegal action transition can only come from a record the runtime did
/// not write in order; it is reported as a persistence ordering error.
fn ordering(e: crate::action::ActionStateError) -> RuntimeError {
    RuntimeError::Persistence(crate::spi::PersistenceError::Ordering {
        detail: e.to_string(),
    })
}

/// What a task holds of the project scopes (REQ-TASK-012), as [`Runtime::scope_holder`] reads it.
pub(crate) struct ScopeHolder {
    pub(crate) task_id: TaskId,
    pub(crate) scope: crate::task::ScopeSpec,
    /// The task is not terminal.
    pub(crate) active: bool,
    /// The task's state, for the words of a refusal that names it.
    pub(crate) state: HolderState,
}

/// The state of the task that holds a scope, as far as the refusal of an overlapping scope says
/// it (external design §5.4): one word for the person, and the ways on for it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum HolderState {
    Created,
    Running,
    Paused,
    /// Waits for the person: an approval, an answer or a plan's approval.
    Waiting,
    Halted,
    Recovering,
    /// A state of a newer release, or one that this release cannot read.
    Unknown,
}

impl HolderState {
    fn of(state: &TaskState) -> Self {
        match state {
            TaskState::Created => Self::Created,
            TaskState::Running => Self::Running,
            TaskState::WaitingUser { .. } => Self::Waiting,
            TaskState::Paused => Self::Paused,
            TaskState::Halted { .. } => Self::Halted,
            TaskState::Recovering => Self::Recovering,
            // A terminal task does not hold a scope; the word is never asked of one.
            TaskState::Completed { .. } | TaskState::Failed { .. } | TaskState::Cancelled => {
                Self::Unknown
            }
        }
    }

    /// The state a newer release's record names, when this release knows the name.
    pub(crate) fn of_name(name: Option<&str>) -> Self {
        match name {
            Some("created") => Self::Created,
            Some("running") => Self::Running,
            Some("waiting_user") => Self::Waiting,
            Some("paused") => Self::Paused,
            Some("halted") => Self::Halted,
            Some("recovering") => Self::Recovering,
            _ => Self::Unknown,
        }
    }
}
