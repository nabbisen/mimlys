//! One transition, one write; a creation whole or absent (REQ-PERS-003; RFC 019 decisions 1 and
//! 2; handoff 019a). Each row of the handoff's table is run by a runtime over a real store, and the
//! process is killed (`MIMLYS_CRASH_AT`, REQ-TEST-007) at each write of the transition, before and
//! after its commit. After the kill the store is reopened, and **the task's state and its events
//! tell the same story**: the state the task row holds is the state the last `task.state_changed`
//! names. A transition is there whole (its state and its events) or not at all.
//!
//! The transition runs in a child process (this test binary, run again for one test); the setup
//! that brings the task to the state it starts from runs here, without a crash point set.
#![cfg_attr(not(feature = "crash-injection"), allow(dead_code, unused_imports))]

use super::*;
use crate::recovery::{RecoveryContext, recover_all};
use mimlys_core::action::{EffectKind, EffectView};
use mimlys_core::api::Request;
use mimlys_core::api::testing::send;
use mimlys_core::clock::{Clock, FakeClock};
use mimlys_core::event::Event;
use mimlys_core::grant::GrantKind;
use mimlys_core::ids::{ScriptedIds, TaskId};
use mimlys_core::path::PlatformRules;
use mimlys_core::policy::{Policy, Recovery};
use mimlys_core::runtime::{CreateTask, Runtime, RuntimeDeps, Session};
use mimlys_core::snapshot::{SnapshotReason, WorkspaceState};
use mimlys_core::spi::fake::{FakeToolProvider, FakeWorkspaces, ScriptedBackend};
use mimlys_core::spi::{ExecutionOutcome, PersistenceRead};
use mimlys_core::task::ScopeSpec;
use mimlys_core::tool::{Param, ParamSchema, ParamType, Provider, ResourceProfile, ToolDefinition};
use serde_json::{Value, json};
use std::path::Path;
use std::sync::Arc;

fn block_on<F: std::future::Future>(future: F) -> F::Output {
    use std::task::{Context, Poll, Waker};
    let mut cx = Context::from_waker(Waker::noop());
    let mut future = std::pin::pin!(future);
    loop {
        if let Poll::Ready(value) = future.as_mut().poll(&mut cx) {
            return value;
        }
    }
}

fn read_file() -> ToolDefinition {
    ToolDefinition {
        name: "read_file".into(),
        description: "read_file.".into(),
        input: ParamSchema {
            params: vec![Param {
                name: "path".into(),
                ty: ParamType::WorkspacePath,
                optional: false,
                description: "file".into(),
            }],
        },
        output: None,
        effect: EffectView {
            kind: EffectKind::WorkspaceRead,
            reversible: true,
            idempotent: true,
        },
        deadline_ms: 30_000,
        profile: ResourceProfile::Builtin,
        destination_arguments: vec![],
        provider: Provider::Builtin,
    }
}

fn session() -> Session {
    Session {
        id: "s1".into(),
        os_user: "tester".into(),
    }
}

/// One process: a store opened on `data`, and a runtime whose model says `decisions`. `read_file`
/// needs the user's approval in the profile `workspace`.
struct Proc {
    runtime: Runtime,
    store: Arc<Store>,
    tools: Arc<FakeToolProvider>,
}

impl Proc {
    fn start(data: &Path, decisions: Vec<Value>, ids_from: u64) -> Self {
        Self::start_on(data, decisions, ids_from, None)
    }

    /// As [`Proc::start`], on a backend that names `model`.
    fn start_on(data: &Path, decisions: Vec<Value>, ids_from: u64, model: Option<&str>) -> Self {
        let backend = ScriptedBackend::with_decisions(decisions);
        backend.set_model(model);
        let store = Arc::new(crate::sqlite::open(data).unwrap());
        let tools = Arc::new(FakeToolProvider::new(vec![read_file()]));
        tools.script("read_file", ExecutionOutcome::succeeded(json!({}), 1));
        let mut policy = Policy::shipped();
        policy
            .profiles
            .get_mut("workspace")
            .unwrap()
            .approval_tools
            .push("read_file".into());
        let runtime = Runtime::new(RuntimeDeps {
            persistence: store.clone(),
            backend: Arc::new(backend),
            backend_name: "default".to_owned(),
            workspaces: Arc::new(FakeWorkspaces::new(tools.clone())),
            policy,
            ids: Arc::new(ScriptedIds::starting_at(ids_from)),
            clock: Arc::new(FakeClock::default()),
            runtime_version: "0.1.0-test".into(),
            rules: PlatformRules::Posix,
            probe: mimlys_core::confine::Probe::unavailable("no backend in tests"),
            secrets: vec![],
            context_chars: mimlys_core::limits::LIM_C1_CONTEXT_CHARS,
            output_bytes: mimlys_core::limits::LIM_S4_OUTPUT_BYTES as usize,
        })
        .unwrap();
        Self {
            runtime,
            store,
            tools,
        }
    }

    fn step(&self, id: TaskId) {
        block_on(self.runtime.run_step(id)).unwrap();
    }

    fn recover(&self, ids_from: u64) {
        let ids = ScriptedIds::starting_at(ids_from);
        recover_all(
            &self.store,
            &RecoveryContext {
                ids: &ids,
                now: FakeClock::default().now(),
                policy_hash: mimlys_core::hash::hash_bytes(b"policy"),
                recovery: Recovery { auto_resume: false },
            },
            &FakeWorkspaces::new(self.tools.clone()),
        )
        .unwrap();
    }

    fn create(&self, edit: impl FnOnce(&mut CreateTask)) -> Result<TaskId, String> {
        let mut request = CreateTask {
            goal: "g".into(),
            scope: ScopeSpec {
                root: "/home/u/project".into(),
                include: vec![],
            },
            profile: Some("workspace".into()),
            grants: vec![],
            budgets: None,
            deadline_ms: None,
            completion_check: None,
            hold: false,
            from_task: None,
            from_snapshot: None,
            plan_first: false,
            effort: None,
        };
        edit(&mut request);
        mimlys_core::api::testing::create_task(&self.runtime, &session(), request)
            .map(|t| t.task_id)
            .map_err(|e| e.to_string())
    }
}

/// A grant the pending `read_file` does not use.
fn another_grant() -> GrantKind {
    GrantKind::Tool {
        name: "list_dir".into(),
    }
}

fn act() -> Value {
    json!({"decision": "act", "tool": "read_file", "arguments": {"path": "a"}})
}

fn ask() -> Value {
    json!({"decision": "ask_user", "question": "which one?"})
}

fn complete() -> Value {
    json!({"decision": "complete", "summary": "done"})
}

/// The rows of the handoff's table, and the question's asking (a row the table did not list).
#[derive(Clone, Copy, Debug)]
enum Row {
    /// The step's end: `step.finished`, then `task.state_changed` (`finish_step_into`).
    StepEnd,
    /// The model asks the user: the question, the step's end and the task's wait.
    Ask,
    /// The approval request, and the task's wait (`request_approval`).
    ApprovalRequest,
    /// `approve`.
    Approve,
    /// `reject`: the decision, the action's end, the step's end with the task's state.
    Reject,
    /// `answer`.
    Answer,
    /// The revoke of a grant that a pending approval used.
    Revoke,
    /// `task cancel` of a task that waits for an approval (handoff 019a-2).
    Cancel,
    /// `task cancel` of a task whose action was recorded `running` and whose step has ended
    /// with the process (handoff 019a-2): the action, its step and the task, in one write.
    CancelRunning,
    /// A grant issued while an approval waits: the request is asked again under the new grant set,
    /// the old one `invalidated` and the new one `pending` in one write (handoff 019a-3).
    Grant,
    /// The revoke of a grant the pending action did not use: the same, asked again (handoff
    /// 019a-3).
    RevokeUnused,
    /// `task cancel` of a task that waits for a question: the question `withdrawn` with the task
    /// `cancelled`, in one write (handoff 019a-3).
    CancelAsk,
}

const ROWS: [Row; 12] = [
    Row::StepEnd,
    Row::Ask,
    Row::ApprovalRequest,
    Row::Approve,
    Row::Reject,
    Row::Answer,
    Row::Revoke,
    Row::Cancel,
    Row::CancelRunning,
    Row::Grant,
    Row::RevokeUnused,
    Row::CancelAsk,
];

impl Row {
    fn decisions(self) -> Vec<Value> {
        match self {
            Row::StepEnd => vec![complete()],
            Row::Ask | Row::Answer | Row::CancelAsk => vec![ask()],
            Row::ApprovalRequest
            | Row::Approve
            | Row::Reject
            | Row::Revoke
            | Row::Cancel
            | Row::CancelRunning
            | Row::Grant
            | Row::RevokeUnused => vec![act()],
        }
    }

    /// Whether the setup runs the first step (the transition under test is then what follows).
    fn setup_runs_a_step(self) -> bool {
        matches!(
            self,
            Row::Approve
                | Row::Reject
                | Row::Answer
                | Row::Revoke
                | Row::Cancel
                | Row::CancelRunning
                | Row::Grant
                | Row::RevokeUnused
                | Row::CancelAsk
        )
    }

    /// Whether the task waits for an approval before the verb (all of the verbs but a cancel of an
    /// action recorded `running`, and of a question).
    fn has_approval(self) -> bool {
        !matches!(self, Row::CancelRunning | Row::CancelAsk)
    }

    /// Whether the verb asks the pending request again (handoff 019a-3): the work stays pending,
    /// and exactly one request is `pending` at every point, the old one or the new one.
    fn asks_again(self) -> bool {
        matches!(self, Row::Grant | Row::RevokeUnused)
    }

    /// Whether the verb ends pending work (handoff 019a-2): its approval or action is pending
    /// before it, and ended after it, in the same write as the task's new state.
    fn ends_pending_work(self) -> bool {
        matches!(
            self,
            Row::Reject | Row::Revoke | Row::Cancel | Row::CancelRunning
        )
    }

    /// The writes of the transition under test, in order; the last one carries the task's new
    /// state with its events.
    fn points(self) -> &'static [&'static str] {
        match self {
            Row::StepEnd => &["step_outcome"],
            Row::Ask => &["event", "question"],
            Row::ApprovalRequest => &["approval_request"],
            Row::Approve => &["approval_decision"],
            Row::Reject | Row::Cancel | Row::CancelRunning => &["work_ended"],
            Row::Answer => &["question_update"],
            // The grant's own write, then the one write that ends what it withdrew.
            Row::Revoke => &["task_transition", "work_ended"],
            // The grant's own write, then the one write of the request asked again.
            Row::Grant | Row::RevokeUnused => &["task_transition", "approval_request"],
            Row::CancelAsk => &["question_update"],
        }
    }

    /// The state the task is in before the transition, and the one it is in after.
    fn states(self) -> (&'static str, &'static str) {
        match self {
            Row::StepEnd => ("running", "completed"),
            Row::Ask | Row::ApprovalRequest => ("running", "waiting_user"),
            Row::Approve | Row::Reject | Row::Answer | Row::Revoke => ("waiting_user", "running"),
            Row::Grant | Row::RevokeUnused => ("waiting_user", "waiting_user"),
            Row::Cancel | Row::CancelAsk => ("waiting_user", "cancelled"),
            Row::CancelRunning => ("running", "cancelled"),
        }
    }

    /// The transition under test.
    fn act(self, p: &Proc, id: TaskId) {
        match self {
            Row::StepEnd | Row::Ask | Row::ApprovalRequest => p.step(id),
            Row::Approve => {
                send(
                    &p.runtime,
                    &session(),
                    Request::ApproveAction {
                        task_id: id,
                        note: None,
                        approval_id: None,
                        plan_version: None,
                    },
                )
                .unwrap();
            }
            Row::Reject => {
                send(
                    &p.runtime,
                    &session(),
                    Request::RejectAction {
                        task_id: id,
                        note: None,
                        halt: Some(false),
                        approval_id: None,
                        plan_version: None,
                    },
                )
                .unwrap();
            }
            Row::Answer => {
                send(
                    &p.runtime,
                    &session(),
                    Request::AnswerQuestion {
                        task_id: id,
                        answer: "this one".into(),
                    },
                )
                .unwrap();
            }
            Row::Cancel | Row::CancelRunning | Row::CancelAsk => {
                send(&p.runtime, &session(), Request::CancelTask { task_id: id }).unwrap();
            }
            Row::Grant => {
                send(
                    &p.runtime,
                    &session(),
                    Request::GrantCapability {
                        task_id: id,
                        kind: another_grant(),
                    },
                )
                .unwrap();
            }
            Row::RevokeUnused => {
                let grant = p
                    .store
                    .load_grants(id)
                    .unwrap()
                    .into_iter()
                    .find(|g| *g.kind() == another_grant() && g.is_active(p.runtime.now()))
                    .expect("the setup issued it");
                send(
                    &p.runtime,
                    &session(),
                    Request::RevokeCapability {
                        task_id: id,
                        grant_id: grant.grant_id,
                    },
                )
                .unwrap();
            }
            Row::Revoke => {
                let grant = p
                    .store
                    .load_grants(id)
                    .unwrap()
                    .into_iter()
                    .find(|g| matches!(g.kind(), GrantKind::Tool { name } if name == "read_file"))
                    .expect("the profile grants read_file");
                send(
                    &p.runtime,
                    &session(),
                    Request::RevokeCapability {
                        task_id: id,
                        grant_id: grant.grant_id,
                    },
                )
                .unwrap();
            }
        }
    }

    /// The names of the events that end the transition, in order, as they were written before
    /// 0.16 (the order is unchanged: handoff 019a, item 1).
    fn tail(self) -> &'static [&'static str] {
        match self {
            Row::StepEnd => &["step.finished", "task.state_changed"],
            Row::Ask => &["question.asked", "step.finished", "task.state_changed"],
            Row::ApprovalRequest => &["approval.requested", "task.state_changed"],
            Row::Approve => &["approval.decided", "task.state_changed"],
            Row::Reject => &[
                "approval.decided",
                "action.finished",
                "step.finished",
                "task.state_changed",
            ],
            Row::Answer => &["question.answered", "task.state_changed"],
            Row::Revoke => &[
                "grant.revoked",
                "approval.invalidated",
                "action.finished",
                "step.finished",
                "task.state_changed",
            ],
            Row::Cancel => &[
                "approval.invalidated",
                "action.finished",
                "step.finished",
                "task.state_changed",
            ],
            Row::CancelRunning => &["action.finished", "step.finished", "task.state_changed"],
            Row::Grant => &["grant.issued", "approval.invalidated", "approval.requested"],
            Row::RevokeUnused => &[
                "grant.revoked",
                "approval.invalidated",
                "approval.requested",
            ],
            Row::CancelAsk => &["question.withdrawn", "task.state_changed"],
        }
    }
}

/// The task as the store holds it, and as its events tell it.
#[derive(Debug, PartialEq)]
struct Story {
    /// The state the task row holds.
    row: String,
    /// The state the last `task.state_changed` of the task names (`created` when none does).
    told: String,
    /// The names of the task's events, in order, with their positions.
    events: Vec<(u64, String)>,
}

fn story(store: &Store, id: TaskId) -> Story {
    let events = store.events_since(0, Some(id), 10_000).unwrap();
    let told = events
        .iter()
        .filter_map(|e| match &e.record.event {
            Event::TaskStateChanged { to, .. } => Some(to.as_str().to_owned()),
            _ => None,
        })
        .next_back()
        .unwrap_or_else(|| "created".to_owned());
    Story {
        row: store
            .load_task(id)
            .unwrap()
            .unwrap()
            .state
            .name()
            .to_owned(),
        told,
        events: events
            .iter()
            .map(|e| (e.position, e.record.event.name().to_owned()))
            .collect(),
    }
}

/// Whether the task has work pending that a person's verb ends: an action not ended and a step
/// not finished, and (for a task that waits for an approval) the approval pending. All of it is
/// pending together, or none is: a verb that was half done is what this refuses.
fn pending_work(store: &Store, id: TaskId, with_approval: bool) -> bool {
    let approval = store.load_pending_approval(id).unwrap().is_some();
    let actions = store
        .load_actions(id)
        .unwrap()
        .iter()
        .any(|a| !a.status.is_terminal());
    let steps = store
        .load_steps(id)
        .unwrap()
        .iter()
        .any(|s| s.outcome.is_none());
    assert!(
        actions == steps && approval == (actions && with_approval),
        "approval pending {approval}, action not ended {actions}, step not finished {steps}: the verb left half"
    );
    actions
}

const CHILD_ROW: &str = "MIMLYS_ONE_WRITE_ROW";
const CHILD_DIR: &str = "MIMLYS_ONE_WRITE_DIR";
const CHILD_TASK: &str = "MIMLYS_ONE_WRITE_TASK";

/// Runs the child (this binary, one test) with the crash point set, and returns when it aborted.
fn kill_child(test: &str, env: &[(&str, String)], target: &str) {
    let out = std::process::Command::new(std::env::current_exe().unwrap())
        .args([test, "--exact", "--nocapture", "--test-threads=1"])
        .envs(env.iter().map(|(k, v)| (*k, v.as_str())))
        .env("MIMLYS_CRASH_AT", target)
        .output()
        .unwrap();
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(
        stdout.contains("running 1 test") && !stdout.contains("running 0 tests"),
        "the child ran its test at {target}:\n{stdout}"
    );
    assert!(
        !out.status.success() && !stdout.contains("test result"),
        "the child was killed at {target}: {:?}\n{stdout}\n{}",
        out.status,
        String::from_utf8_lossy(&out.stderr)
    );
}

/// REQ-PERS-003 (RFC 019 decision 1; handoff 019a, item 1), the table's rows: the process is killed
/// at each write of the transition, before and after its commit. After the kill the store is
/// reopened: the task row and the events tell the same story (the state the row holds is the state
/// the last `task.state_changed` names), as `task show` and `events` do; the transition is there
/// whole (its new state, and its events, ending as they always ended) when its last write
/// committed, and the task is as it was before otherwise. A start that recovers the task afterwards
/// leaves the story whole.
#[cfg(feature = "crash-injection")]
#[test]
fn req_pers_003_a_killed_transition_leaves_its_state_and_its_events_together() {
    for row in ROWS {
        for point in row.points() {
            for phase in ["before", "after"] {
                let target = format!("{point}.{phase}");
                let dir = tempfile::tempdir().unwrap();
                let data = dir.path().join("data");
                let (from, to) = row.states();
                // The setup: a task in the state the transition starts from.
                let id = {
                    let p = Proc::start(&data, row.decisions(), 1_000);
                    let id = p.create(|_| {}).unwrap();
                    if row.setup_runs_a_step() {
                        p.step(id);
                    }
                    if matches!(row, Row::RevokeUnused) {
                        // The grant the verb revokes: issued with no crash point set, the
                        // request asked again once, and the task still waiting.
                        send(
                            &p.runtime,
                            &session(),
                            Request::GrantCapability {
                                task_id: id,
                                kind: another_grant(),
                            },
                        )
                        .unwrap();
                    }
                    if matches!(row, Row::CancelRunning) {
                        // Approved, and the next step killed once the action is recorded
                        // running: the action and its step stay open, as a kill leaves them.
                        send(
                            &p.runtime,
                            &session(),
                            Request::ApproveAction {
                                task_id: id,
                                note: None,
                                approval_id: None,
                                plan_version: None,
                            },
                        )
                        .unwrap();
                    }
                    id
                };
                if matches!(row, Row::CancelRunning) {
                    kill_child(
                        "store::one_write_tests::run_step_child",
                        &[
                            (CHILD_DIR, data.to_string_lossy().into_owned()),
                            (CHILD_TASK, id.to_string()),
                        ],
                        "running.after",
                    );
                }
                let (before, pending_before, asked_before) = {
                    let p = Proc::start(&data, vec![], 2_000);
                    let before = story(&p.store, id);
                    assert_eq!(before.row, from, "{row:?}: the state it starts from");
                    assert_eq!(before.told, before.row, "{row:?}: the setup's own story");
                    if row.ends_pending_work() {
                        assert!(
                            pending_work(&p.store, id, row.has_approval()),
                            "{row:?}: what the verb ends is pending before it"
                        );
                    }
                    if row.asks_again() {
                        assert!(
                            pending_work(&p.store, id, true),
                            "{row:?}: the action waits for its approval before the verb"
                        );
                    }
                    let pending = p.store.load_pending_approval(id).unwrap();
                    let asked = p.store.load_pending_question(id).unwrap();
                    (before, pending.map(|a| a.approval_id), asked.is_some())
                };
                kill_child(
                    "store::one_write_tests::one_write_child",
                    &[
                        (CHILD_ROW, format!("{row:?}")),
                        (CHILD_DIR, data.to_string_lossy().into_owned()),
                        (CHILD_TASK, id.to_string()),
                    ],
                    &target,
                );
                let p = Proc::start(&data, vec![], 9_000_000);
                let after = story(&p.store, id);
                // The same story, from the row and from the events (`task show` and `events`).
                assert_eq!(after.row, after.told, "{row:?} {target}: {after:?}");
                let shown = p.runtime.get_task(id).unwrap().task.state.name().to_owned();
                assert_eq!(shown, after.row, "{row:?} {target}: task show");
                let last = *row.points().last().unwrap();
                if row.ends_pending_work() {
                    // A verb that ends pending work is whole or not at all: with the task as it
                    // was, its approval or action is still pending and nothing of it is ended;
                    // with the task's new state, nothing is pending (handoff 019a-2).
                    let whole = *point == last && phase == "after";
                    assert_eq!(
                        pending_work(&p.store, id, row.has_approval()),
                        !whole,
                        "{row:?} {target}: the task is {} and pending work is {}",
                        after.row,
                        if whole { "left" } else { "gone" }
                    );
                }
                if row.asks_again() {
                    // The request asked again is one write (handoff 019a-3): at every point the
                    // action waits, with its approval and its step, and exactly one request is
                    // `pending`: the old one before the write, the new one after it, never none.
                    let whole = *point == last && phase == "after";
                    assert!(
                        pending_work(&p.store, id, true),
                        "{row:?} {target}: the action no longer waits"
                    );
                    let approvals = p.store.load_approvals(id).unwrap();
                    let pending: Vec<_> = approvals
                        .iter()
                        .filter(|a| a.status == mimlys_core::approval::ApprovalStatus::Pending)
                        .collect();
                    assert_eq!(pending.len(), 1, "{row:?} {target}: {approvals:?}");
                    let old = pending_before.expect("the request was pending before the verb");
                    assert_eq!(
                        pending[0].approval_id == old,
                        !whole,
                        "{row:?} {target}: the pending request is the {}",
                        if whole { "new one" } else { "old one" }
                    );
                    if whole {
                        let withdrawn = approvals.iter().find(|a| a.approval_id == old).unwrap();
                        assert_eq!(
                            withdrawn.status,
                            mimlys_core::approval::ApprovalStatus::Invalidated
                        );
                    }
                }
                if matches!(row, Row::CancelAsk) {
                    // The question is `pending` and answerable, or `withdrawn` with the task
                    // cancelled; never a cancelled task whose question still waits.
                    let whole = *point == last && phase == "after";
                    assert!(asked_before, "{row:?}: the question waits before the verb");
                    let questions = p.store.load_questions(id).unwrap();
                    assert_eq!(questions.len(), 1, "{row:?} {target}");
                    assert_eq!(
                        questions[0].status,
                        if whole {
                            mimlys_core::question::QuestionStatus::Withdrawn
                        } else {
                            mimlys_core::question::QuestionStatus::Pending
                        },
                        "{row:?} {target}"
                    );
                }
                if *point == last && phase == "after" {
                    // Whole: the new state, and the events of the transition in their order.
                    assert_eq!(after.row, to, "{row:?} {target}");
                    let names: Vec<&str> = after.events.iter().map(|(_, n)| n.as_str()).collect();
                    assert!(
                        names.ends_with(row.tail()),
                        "{row:?} {target}: {names:?} does not end with {:?}",
                        row.tail()
                    );
                } else {
                    // Not yet: the state it started from. An earlier write of a transition that
                    // has several may have committed its own record and event.
                    assert_eq!(after.row, from, "{row:?} {target}: {after:?}");
                    // What was there is there, and no change of state is told that did not happen.
                    assert_eq!(
                        after.events[..before.events.len()],
                        before.events[..],
                        "{row:?} {target}"
                    );
                    let new: Vec<&str> = after.events[before.events.len()..]
                        .iter()
                        .map(|(_, n)| n.as_str())
                        .collect();
                    assert!(
                        !new.contains(&"task.state_changed"),
                        "{row:?} {target}: a change of state no state shows: {new:?}"
                    );
                    if *point == last {
                        assert!(
                            !new.contains(&"step.finished") || *point != "step_outcome",
                            "{row:?} {target}: {new:?}"
                        );
                    }
                }
                // Positions follow one another: nothing was written out of order.
                for (i, (position, _)) in after.events.iter().enumerate() {
                    assert_eq!(*position, i as u64 + 1, "{row:?} {target}");
                }
                // What the person does next works on what the kill left (handoff 019a-3): the
                // task waits for the one pending request, and `approve` acts on it; it waits for
                // its pending question, and `answer` works; a cancelled task's withdrawn
                // question is not answerable.
                if row.asks_again() {
                    send(
                        &p.runtime,
                        &session(),
                        Request::ApproveAction {
                            task_id: id,
                            note: None,
                            approval_id: None,
                            plan_version: None,
                        },
                    )
                    .unwrap();
                    assert_eq!(
                        p.store.load_task(id).unwrap().unwrap().state.name(),
                        "running",
                        "{row:?} {target}: approve acted on the pending request"
                    );
                }
                if matches!(row, Row::CancelAsk) {
                    let whole = *point == last && phase == "after";
                    let answered = send(
                        &p.runtime,
                        &session(),
                        Request::AnswerQuestion {
                            task_id: id,
                            answer: "this one".into(),
                        },
                    );
                    assert_eq!(answered.is_ok(), !whole, "{row:?} {target}: answer");
                    if !whole {
                        assert_eq!(
                            p.store.load_task(id).unwrap().unwrap().state.name(),
                            "running",
                            "{row:?} {target}"
                        );
                    }
                }
                // The next start recovers what it must, and the story stays whole.
                p.recover(9_500_000);
                let recovered = story(&p.store, id);
                assert_eq!(recovered.row, recovered.told, "{row:?} {target}: recovered");
            }
        }
    }
}

/// The child that begins a step of a task, under `MIMLYS_CRASH_AT` (the setup of `CancelRunning`).
#[cfg(feature = "crash-injection")]
#[test]
fn run_step_child() {
    let Ok(data) = std::env::var(CHILD_DIR) else {
        return;
    };
    let id = TaskId::from_uuid(std::env::var(CHILD_TASK).unwrap().parse().unwrap());
    // Identifiers of its own: the verb that follows starts from 5 000 000.
    Proc::start(Path::new(&data), vec![], 4_000_000).step(id);
}

/// The child of the test above: runs the transition under `MIMLYS_CRASH_AT`.
#[cfg(feature = "crash-injection")]
#[test]
fn one_write_child() {
    let Ok(row) = std::env::var(CHILD_ROW) else {
        return;
    };
    let data = std::env::var(CHILD_DIR).unwrap();
    let id = TaskId::from_uuid(std::env::var(CHILD_TASK).unwrap().parse().unwrap());
    let row = *ROWS
        .iter()
        .find(|r| format!("{r:?}") == row)
        .expect("a row of the table");
    // The model is asked only by the rows that run a step in the child.
    let decisions = if row.setup_runs_a_step() {
        vec![]
    } else {
        row.decisions()
    };
    let p = Proc::start(Path::new(&data), decisions, 5_000_000);
    row.act(&p, id);
}

/// REQ-PERS-003 (handoff 019a, item 1): the order of events is as it was. Each row runs to its
/// end without a kill; the task's events are these names in this order, at positions 1, 2, 3 …:
/// the sequence of 0.15.0 (the lists are the ones that release wrote for the same scenarios, and
/// this test passes on its code as it does on this).
#[test]
fn req_pers_003_the_order_of_events_is_unchanged() {
    /// A task made, held no longer, and its first step begun.
    const BEGUN: [&str; 5] = [
        "task.created",
        "workspace.materialized",
        "workspace.snapshot",
        "task.state_changed",
        "step.started",
    ];
    let with = |rest: &[&'static str]| -> Vec<&'static str> {
        BEGUN.iter().chain(rest).copied().collect()
    };
    let waiting_for_approval = [
        "action.proposed",
        "decision.received",
        "approval.requested",
        "task.state_changed",
    ];
    let golden: [(Row, Vec<&str>); 11] = [
        (
            Row::StepEnd,
            with(&["decision.received", "step.finished", "task.state_changed"]),
        ),
        (
            Row::Ask,
            with(&[
                "decision.received",
                "question.asked",
                "step.finished",
                "task.state_changed",
            ]),
        ),
        (Row::ApprovalRequest, with(&waiting_for_approval)),
        (
            Row::Approve,
            with(
                &[
                    &waiting_for_approval[..],
                    &["approval.decided", "task.state_changed"],
                ]
                .concat(),
            ),
        ),
        (
            Row::Reject,
            with(
                &[
                    &waiting_for_approval[..],
                    &[
                        "approval.decided",
                        "action.finished",
                        "step.finished",
                        "task.state_changed",
                    ],
                ]
                .concat(),
            ),
        ),
        (
            Row::Answer,
            with(&[
                "decision.received",
                "question.asked",
                "step.finished",
                "task.state_changed",
                "question.answered",
                "task.state_changed",
            ]),
        ),
        (
            Row::Revoke,
            with(
                &[
                    &waiting_for_approval[..],
                    &[
                        "grant.revoked",
                        "approval.invalidated",
                        "action.finished",
                        "step.finished",
                        "task.state_changed",
                    ],
                ]
                .concat(),
            ),
        ),
        (
            Row::Cancel,
            with(
                &[
                    &waiting_for_approval[..],
                    &[
                        "approval.invalidated",
                        "action.finished",
                        "step.finished",
                        "task.state_changed",
                    ],
                ]
                .concat(),
            ),
        ),
        // Handoff 019a-3: the request asked again, and the cancel of a question.
        (
            Row::Grant,
            with(
                &[
                    &waiting_for_approval[..],
                    &["grant.issued", "approval.invalidated", "approval.requested"],
                ]
                .concat(),
            ),
        ),
        (
            Row::RevokeUnused,
            with(
                &[
                    &waiting_for_approval[..],
                    &[
                        "grant.issued",
                        "approval.invalidated",
                        "approval.requested",
                        "grant.revoked",
                        "approval.invalidated",
                        "approval.requested",
                    ],
                ]
                .concat(),
            ),
        ),
        (
            Row::CancelAsk,
            with(&[
                "decision.received",
                "question.asked",
                "step.finished",
                "task.state_changed",
                "question.withdrawn",
                "task.state_changed",
            ]),
        ),
    ];
    for (row, expected) in golden {
        let dir = tempfile::tempdir().unwrap();
        let data = dir.path().join("data");
        let p = Proc::start(&data, row.decisions(), 1_000);
        let id = p.create(|_| {}).unwrap();
        // The first step is the transition itself (the first three rows) or the setup of it.
        p.step(id);
        if matches!(row, Row::RevokeUnused) {
            // The grant that the verb revokes, issued first (it asks the request again once).
            send(
                &p.runtime,
                &session(),
                Request::GrantCapability {
                    task_id: id,
                    kind: another_grant(),
                },
            )
            .unwrap();
        }
        if row.setup_runs_a_step() {
            row.act(&p, id);
        }
        let told = story(&p.store, id);
        let names: Vec<&str> = told.events.iter().map(|(_, n)| n.as_str()).collect();
        assert_eq!(names, expected, "{row:?}");
        for (i, (position, _)) in told.events.iter().enumerate() {
            assert_eq!(*position, i as u64 + 1, "{row:?}");
        }
        assert_eq!(told.row, told.told, "{row:?}");
    }
}

/// REQ-PERS-003 (RFC 019 decision 2): a task exists with the snapshot it starts from, or it does
/// not exist. The process is killed at the write of the creation, before and after its commit, for
/// a copy and for a fork. After the reopening, no task is without its starting snapshot (`base` for
/// a copy, `fork` for a fork); before the commit there is no row of the task anywhere (none of its
/// workspace's state, grants, events or snapshot); after it, all of them, and the events in their
/// order.
#[cfg(feature = "crash-injection")]
#[test]
fn req_pers_003_a_killed_creation_is_whole_or_absent() {
    for fork in [false, true] {
        for phase in ["before", "after"] {
            let target = format!("create_task.{phase}");
            let dir = tempfile::tempdir().unwrap();
            let data = dir.path().join("data");
            let source = {
                let p = Proc::start(&data, vec![complete()], 1_000);
                let id = p.create(|_| {}).unwrap();
                if fork {
                    p.step(id);
                }
                id
            };
            kill_child(
                "store::one_write_tests::creation_child",
                &[
                    (CHILD_DIR, data.to_string_lossy().into_owned()),
                    (
                        CHILD_TASK,
                        if fork {
                            source.to_string()
                        } else {
                            String::new()
                        },
                    ),
                ],
                &target,
            );
            let store = crate::sqlite::open(&data).unwrap();
            let tasks = store.list_tasks().unwrap();
            let made: Vec<_> = tasks.iter().filter(|t| t.task_id != source).collect();
            // No task is without the snapshot it starts from.
            for task in &tasks {
                let snapshots = store.load_snapshots(task.task_id).unwrap();
                assert!(
                    snapshots
                        .iter()
                        .any(|s| matches!(s.reason, SnapshotReason::Base | SnapshotReason::Fork)),
                    "{target} fork={fork}: {} has no starting snapshot",
                    task.task_id
                );
                assert_eq!(
                    store.load_workspace_state(task.task_id).unwrap(),
                    Some(WorkspaceState::Active)
                );
            }
            if phase == "before" {
                assert!(
                    made.is_empty(),
                    "{target} fork={fork}: a task without its commit"
                );
                // Nothing of the creation's is anywhere: no event of a task that is not there.
                for event in store.events_since(0, None, 10_000).unwrap() {
                    assert!(
                        event.record.task_id.is_none_or(|t| t == source),
                        "{target} fork={fork}: an event of a task that does not exist"
                    );
                }
            } else {
                assert_eq!(made.len(), 1, "{target} fork={fork}");
                let id = made[0].task_id;
                let reason = if fork {
                    SnapshotReason::Fork
                } else {
                    SnapshotReason::Base
                };
                let snapshots = store.load_snapshots(id).unwrap();
                assert_eq!(snapshots.len(), 1);
                assert_eq!(snapshots[0].reason, reason);
                let names: Vec<String> = store
                    .events_since(0, Some(id), 100)
                    .unwrap()
                    .iter()
                    .map(|e| e.record.event.name().to_owned())
                    .collect();
                assert_eq!(
                    names,
                    [
                        "task.created",
                        "workspace.materialized",
                        "workspace.snapshot"
                    ]
                );
                assert!(!store.load_grants(id).unwrap().is_empty());
            }
        }
    }
}

/// The child of the test above: a creation under `MIMLYS_CRASH_AT`, a copy of the project or, with
/// `MIMLYS_ONE_WRITE_TASK`, a fork of that task.
#[cfg(feature = "crash-injection")]
#[test]
fn creation_child() {
    let Ok(data) = std::env::var(CHILD_DIR) else {
        return;
    };
    let source = std::env::var(CHILD_TASK).unwrap_or_default();
    let p = Proc::start(Path::new(&data), vec![], 5_000_000);
    let made = p.create(|r| {
        r.hold = true;
        if source.is_empty() {
            // Another project: the first task, still held, is not in the way of a copy.
            r.scope.root = "/home/u/other".into();
        } else {
            r.from_task = Some(TaskId::from_uuid(source.parse().unwrap()));
        }
    });
    // The creation is killed before this returns; a child that is not has made nothing it names.
    drop(made);
}

/// The child of the test below: the second step of the task, decided by another model, under
/// `MIMLYS_CRASH_AT`.
#[cfg(feature = "crash-injection")]
#[test]
fn model_changed_child() {
    let Ok(data) = std::env::var(CHILD_DIR) else {
        return;
    };
    let id = TaskId::from_uuid(std::env::var(CHILD_TASK).unwrap().parse().unwrap());
    Proc::start_on(
        Path::new(&data),
        vec![complete()],
        5_000_000,
        Some("model-b"),
    )
    .step(id);
}

/// REQ-MDL-010, REQ-PERS-003 (RFC 019 decision 4; handoff 019b, item 6): the step whose model is
/// another than the task last ran with records its model and `task.model_changed` **in one write**
/// (`step_model`). The process is killed at that write, before and after its commit: after the kill
/// the step's model and the event are together, or neither is there; never the model without the
/// event, which the next step would then take for the model the task already ran with, and never
/// the event without the model.
#[cfg(feature = "crash-injection")]
#[test]
fn req_pers_003_a_killed_model_change_leaves_the_steps_model_and_its_event_together() {
    for (phase, whole) in [("before", false), ("after", true)] {
        let dir = tempfile::tempdir().unwrap();
        let data = dir.path().join("data");
        // The setup: a task that ran a step on `model-a` and waits for an answer; answered, it runs.
        let id = {
            let p = Proc::start_on(&data, vec![ask()], 1_000, Some("model-a"));
            let id = p.create(|_| {}).unwrap();
            p.step(id);
            send(
                &p.runtime,
                &session(),
                Request::AnswerQuestion {
                    task_id: id,
                    answer: "this one".into(),
                },
            )
            .unwrap();
            id
        };
        kill_child(
            "store::one_write_tests::model_changed_child",
            &[
                (CHILD_DIR, data.to_string_lossy().into_owned()),
                (CHILD_TASK, id.to_string()),
            ],
            &format!("step_model.{phase}"),
        );
        let p = Proc::start(&data, vec![], 9_000_000);
        let steps = p.store.load_steps(id).unwrap();
        let second = steps.last().expect("the second step began");
        assert_eq!(steps.len(), 2, "{phase}: the step began before the kill");
        let events = p.store.events_since(0, Some(id), 10_000).unwrap();
        let told: Vec<&Event> = events
            .iter()
            .map(|e| &e.record.event)
            .filter(|e| matches!(e, Event::TaskModelChanged { .. }))
            .collect();
        // The model is recorded when the event is, and not otherwise.
        assert_eq!(
            second.model.as_deref(),
            whole.then_some("model-b"),
            "{phase}: the step's model"
        );
        assert_eq!(told.len(), usize::from(whole), "{phase}: the event");
        if whole {
            assert_eq!(
                told[0],
                &Event::TaskModelChanged {
                    backend: "default".into(),
                    was: "model-a".into(),
                    now: "model-b".into(),
                }
            );
        }
        // The first step never recorded the event of a change it did not make.
        assert_eq!(steps[0].model.as_deref(), Some("model-a"));
    }
}
