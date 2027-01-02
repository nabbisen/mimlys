use crate::integrity;
use crate::recovery::{RecoveryContext, recover_all};

fn fake_workspaces() -> mimlys_core::spi::fake::FakeWorkspaces {
    mimlys_core::spi::fake::FakeWorkspaces::new(std::sync::Arc::new(
        mimlys_core::spi::fake::FakeToolProvider::new(vec![]),
    ))
}
use crate::sqlite::{
    HOLDER_FILE, LIM_O3_LOCK_WAIT_MS, open, open_database, open_through, open_unless,
};
use mimlys_core::action::{
    Action, ActionInput, EffectKind, EffectView, Execution, ExecutionMetrics, Proposal, Termination,
};
use mimlys_core::approval::{ApprovalRequest, Rendered, UserDecision};
use mimlys_core::clock::{Clock, FakeClock, Instant};
use mimlys_core::event::{Actor, ApprovalDecision, Event, EventRecord, RecoveryDisposition};
use mimlys_core::grant::{Grant, GrantKind};
use mimlys_core::hash::hash_bytes;
use mimlys_core::ids::{
    ActionId, ApprovalId, EventId, ExecutionId, GrantId, ObservationId, ScriptedIds, StepId, TaskId,
};
use mimlys_core::limits::LIM_T5_DEADLINE_MS;
use mimlys_core::observation::{Observation, ObservationStatus};
use mimlys_core::policy::Recovery;
use mimlys_core::spi::{Persistence, PersistenceError, PersistenceRead};
use mimlys_core::step::{Budgets, Step, StepOutcome};
use mimlys_core::task::{
    HaltReason, PendingItem, Task, TaskInput, TaskState, TaskVersions, WaitKind,
};
use serde_json::json;

pub(crate) struct Fx {
    pub(crate) ids: ScriptedIds,
    clock: FakeClock,
}

impl Fx {
    pub(crate) fn new() -> Self {
        Self {
            ids: ScriptedIds::default(),
            clock: FakeClock::default(),
        }
    }

    /// A source whose identifiers start at `start`, above those a stored fixture holds.
    pub(crate) fn starting_at(start: u64) -> Self {
        Self {
            ids: ScriptedIds::starting_at(start),
            clock: FakeClock::default(),
        }
    }

    pub(crate) fn now(&self) -> Instant {
        self.clock.now()
    }

    pub(crate) fn event(&self, task: &Task, event: Event) -> EventRecord {
        EventRecord {
            event_id: EventId::new(&self.ids),
            at: self.now(),
            actor: Actor::Runtime,
            task_id: Some(task.task_id),
            step_id: None,
            action_id: None,
            policy_hash: hash_bytes(b"policy"),
            request_id: None,
            event,
        }
    }

    pub(crate) fn task(&self) -> Task {
        Task::create(
            mimlys_core::task::TaskSpec {
                task_id: TaskId::new(&self.ids),
                goal: "fix the failing test".into(),
                deadline_ms: LIM_T5_DEADLINE_MS,
                budgets: Budgets::default(),
                profile: "workspace".into(),
                versions: TaskVersions {
                    policy_hash: hash_bytes(b"policy"),
                    decision_schema_version: 1,
                    event_schema_version: mimlys_core::event::EVENT_SCHEMA_VERSION,
                    action_schema_version: mimlys_core::action::ACTION_SCHEMA_VERSION,
                    tool_definition_hashes: Default::default(),
                    runtime_version: "0.0.0-test".into(),
                    backend: None,
                    tool_imports: Default::default(),
                },
                scope: mimlys_core::task::ScopeSpec {
                    root: "/project".into(),
                    include: vec![],
                },
                plan_first: false,
            },
            self.now(),
        )
        .unwrap()
    }

    fn grant(&self, task: &Task, tool: &str) -> Grant {
        Grant::issue(
            GrantId::new(&self.ids),
            task.task_id,
            GrantKind::Tool { name: tool.into() },
            Actor::Runtime,
            self.now(),
            None,
        )
    }

    pub(crate) fn action(
        &self,
        task: &Task,
        step: &Step,
        kind: EffectKind,
        approval_required: bool,
    ) -> Action {
        Action::propose(
            Proposal {
                action_id: ActionId::new(&self.ids),
                task_id: task.task_id,
                step_id: step.step_id,
                tool: "write_file".into(),
                arguments: json!({"path": "a.txt", "content": "x"}),
                grant_set_hash: hash_bytes(b"grants"),
                effect: EffectView {
                    kind,
                    reversible: kind != EffectKind::ExternalWrite,
                    idempotent: false,
                },
                approval_required,
                deadline_ms: 30_000,
            },
            self.now(),
        )
    }
}

/// The snapshot a created task starts from (REQ-PERS-003; RFC 019 decision 2): an empty tree, its
/// manifest written under the store's data directory, so that the integrity check finds it
/// (CONS-04). A task is created with it, or not at all.
pub(crate) fn base_of(
    store: &crate::sqlite::Store,
    fx: &Fx,
    task: &Task,
) -> mimlys_core::snapshot::SnapshotRecord {
    let files = crate::snapshots::SnapshotFiles::open(&store.data_dir).unwrap();
    let id = mimlys_core::ids::SnapshotId::new(&fx.ids);
    files.begin(id, &[]).unwrap();
    let manifest = mimlys_core::snapshot::Manifest::new(vec![]);
    let manifest_hash = files.put_manifest(id, &manifest).unwrap();
    files.finish(id).unwrap();
    mimlys_core::snapshot::SnapshotRecord {
        snapshot_id: id,
        task_id: task.task_id,
        reason: mimlys_core::snapshot::SnapshotReason::Base,
        manifest_hash,
        bytes: 0,
        files: 0,
        created_at: fx.now(),
        action_id: None,
        project_root: None,
    }
}

/// A task created whole: its row, its grants, the base snapshot of an empty tree and
/// `task.created`, in one write.
pub(crate) fn create(store: &crate::sqlite::Store, fx: &Fx, task: &Task, grants: &[Grant]) {
    let base = base_of(store, fx, task);
    store
        .create_task(
            task,
            grants,
            &base,
            &[],
            &[fx.event(
                task,
                Event::TaskCreated {
                    plan_first: false,
                    effort: None,
                },
            )],
        )
        .unwrap();
}

/// The eight lines of ED §16.2 for one action, stopping after `upto` lines (0 = create only).
/// Returns the task and action as they stand.
pub(crate) fn sequence(
    store: &crate::sqlite::Store,
    fx: &Fx,
    upto: usize,
    with_approval: bool,
) -> (Task, Option<Action>) {
    sequence_with(store, fx, upto, with_approval, false)
}

/// [`sequence`], with the approval carrying the hash of the task's real grant
/// set (`true`) instead of a made-up one, so that every state the sequence
/// passes through, an open approval included, is consistent (CONS-06).
pub(crate) fn sequence_with(
    store: &crate::sqlite::Store,
    fx: &Fx,
    upto: usize,
    with_approval: bool,
    real_grant_hash: bool,
) -> (Task, Option<Action>) {
    let task = fx.task();
    let grants = vec![fx.grant(&task, "write_file")];
    let grant_set_hash = if real_grant_hash {
        let mut set = mimlys_core::grant::GrantSet::new();
        for g in &grants {
            set.add(g.clone());
        }
        set.hash(fx.now())
    } else {
        hash_bytes(b"grants")
    };
    create(store, fx, &task, &grants);
    let task = task
        .transition(
            TaskInput::Resume {
                extend: None,
                ceiling: mimlys_core::task::ExtensionCeiling {
                    max_steps: 200,
                    max_deadline: task.deadline,
                },
            },
            fx.now(),
        )
        .unwrap();
    store
        .record_task_transition(
            &task,
            &[fx.event(
                &task,
                Event::TaskStateChanged {
                    from: mimlys_core::task::TaskStateWord::Created,
                    to: mimlys_core::task::TaskStateWord::Running,
                    reason: None,
                    rollback_failed: false,
                    halt_detail: None,
                },
            )],
        )
        .unwrap();
    if upto == 0 {
        return (task, None);
    }
    let mut step = Step::start(StepId::new(&fx.ids), task.task_id, 0, fx.now());
    store
        .record_step_started(&step, &fx.event(&task, Event::StepStarted))
        .unwrap();
    let action = fx.action(&task, &step, EffectKind::WorkspaceWrite, with_approval);
    step.action_id = Some(action.action_id);
    store
        .record_proposed(&step, &action, &fx.event(&task, Event::ActionProposed))
        .unwrap(); // 1
    if upto == 1 {
        return (task, Some(action));
    }
    let (task, action) = if with_approval {
        let action = action
            .transition(ActionInput::RequireApproval, fx.now())
            .unwrap();
        store
            .record_validation(
                &step,
                Some(&action),
                &fx.event(
                    &task,
                    Event::DecisionReceived {
                        hash: hash_bytes(b"d"),
                        transport: Default::default(),
                        text_chars: None,
                    },
                ),
            )
            .unwrap(); // 2
        if upto == 2 {
            return (task, Some(action));
        }
        let waiting = task
            .transition(
                TaskInput::NeedsUser(PendingItem::Approval {
                    action_id: action.action_id,
                }),
                fx.now(),
            )
            .unwrap();
        let mut approval = ApprovalRequest::new(
            ApprovalId::new(&fx.ids),
            task.task_id,
            action.action_id,
            action.content().action_hash().clone(),
            grant_set_hash.clone(),
            Rendered { lines: vec![] },
            None,
            fx.now(),
            None,
        );
        store
            .record_approval_request(
                &waiting,
                &action,
                std::slice::from_ref(&approval),
                &[fx.event(
                    &waiting,
                    Event::ApprovalRequested {
                        approval_id: approval.approval_id,
                    },
                )],
            )
            .unwrap(); // 3a
        if upto == 3 {
            return (waiting, Some(action));
        }
        approval
            .decide(
                UserDecision::Approve { note: None },
                Actor::Runtime,
                fx.now(),
            )
            .unwrap();
        let running_task = waiting
            .transition(TaskInput::UserDecided, fx.now())
            .unwrap();
        store
            .record_approval_decision(
                &running_task,
                &approval,
                &[fx.event(
                    &running_task,
                    Event::ApprovalDecided {
                        approval_id: approval.approval_id,
                        decision: ApprovalDecision::Approved,
                    },
                )],
            )
            .unwrap(); // 3b
        approval
            .consume(action.content().action_hash(), &grant_set_hash)
            .unwrap();
        store
            .record_approval_decision(
                &running_task,
                &approval,
                &[fx.event(
                    &running_task,
                    Event::ApprovalDecided {
                        approval_id: approval.approval_id,
                        decision: ApprovalDecision::Approved,
                    },
                )],
            )
            .unwrap();
        (running_task, action)
    } else {
        store
            .record_validation(
                &step,
                Some(&action),
                &fx.event(
                    &task,
                    Event::DecisionReceived {
                        hash: hash_bytes(b"d"),
                        transport: Default::default(),
                        text_chars: None,
                    },
                ),
            )
            .unwrap(); // 2
        if upto <= 3 {
            return (task, Some(action));
        }
        (task, action)
    };
    let action = action.transition(ActionInput::Authorize, fx.now()).unwrap();
    store
        .record_authorized(&action, None, &fx.event(&task, Event::ActionAuthorized))
        .unwrap(); // 4
    if upto == 4 {
        return (task, Some(action));
    }
    let action = action.transition(ActionInput::Start, fx.now()).unwrap();
    store
        .record_running(&action, &fx.event(&task, Event::ActionStarted))
        .unwrap(); // 5
    if upto == 5 {
        return (task, Some(action));
    }
    let execution = Execution {
        execution_id: ExecutionId::new(&fx.ids),
        action_id: action.action_id,
        attempt: 1,
        started_at: fx.now(),
        ended_at: fx.now(),
        termination: Termination::Exited { exit_code: 0 },
        snapshot_before: None,
        snapshot_after: None,
        stdout_blob: None,
        stderr_blob: None,
        metrics: ExecutionMetrics::default(),
    };
    let observation = Observation {
        observation_id: ObservationId::new(&fx.ids),
        action_id: action.action_id,
        tool: "write_file".into(),
        status: ObservationStatus::Succeeded,
        cause: None,
        rolled_back: false,
        payload: json!({"bytes_written": 1}),
        full_payload: None,
        stdout: String::new(),
        stderr: String::new(),
        notices: vec![],
        metrics: ExecutionMetrics::default(),
        created_at: fx.now(),
    };
    store
        .record_execution(
            &execution,
            &observation,
            &fx.event(
                &task,
                Event::ExecutionFinished {
                    attempt: 1,
                    termination: mimlys_core::action::TerminationWord::Exited,
                },
            ),
        )
        .unwrap(); // 6
    if upto == 6 {
        return (task, Some(action));
    }
    let action = action.transition(ActionInput::Succeed, fx.now()).unwrap();
    store
        .record_action_terminal(
            &action,
            &fx.event(
                &task,
                Event::ActionFinished {
                    status: mimlys_core::action::ActionStatusWord::Succeeded,
                    cause: None,
                },
            ),
        )
        .unwrap(); // 7
    if upto == 7 {
        return (task, Some(action));
    }
    step.finish(StepOutcome::Continued, fx.now());
    let mut task = task;
    task.counters.steps = 1;
    store
        .record_step_outcome(
            &step,
            &task,
            &[fx.event(
                &task,
                Event::StepFinished {
                    outcome: StepOutcome::Continued,
                },
            )],
        )
        .unwrap(); // 8
    (task, Some(action))
}

/// REQ-PERS-001 / LIM-P1 / REQ-SEC-008: WAL, synchronous FULL, schema version 1, owner-only files, lock refusal, reopen.
#[test]
fn req_pers_001_open_pragmas_permissions_lock() {
    let dir = tempfile::tempdir().unwrap();
    let data = dir.path().join("data");
    let store = open(&data).unwrap();
    assert_eq!(store.pragmas().unwrap(), ("wal".to_owned(), 2), "FULL is 2");
    assert_eq!(store.schema_version().unwrap(), 4);
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        assert_eq!(
            std::fs::metadata(&data).unwrap().permissions().mode() & 0o777,
            0o700
        );
        assert_eq!(
            std::fs::metadata(data.join("mimlys.db"))
                .unwrap()
                .permissions()
                .mode()
                & 0o777,
            0o600
        );
        assert_eq!(
            std::fs::metadata(data.join("blobs"))
                .unwrap()
                .permissions()
                .mode()
                & 0o777,
            0o700
        );
        // The lock file and the holder's record, and the journal SQLite keeps beside the database
        // (handoff 021f, item 10: the clause names each of them).
        for name in [
            "mimlys.lock",
            "mimlys.holder",
            "mimlys.db-wal",
            "mimlys.db-shm",
        ] {
            let path = data.join(name);
            if !path.exists() {
                // `-shm` and `-wal` are there while the database is open in WAL mode; a page
                // of the others is there always: one that is not there is a fault of the test.
                assert!(
                    name.ends_with("-shm") || name.ends_with("-wal"),
                    "{name} is not in the data directory"
                );
                continue;
            }
            assert_eq!(
                std::fs::metadata(&path).unwrap().permissions().mode() & 0o777,
                0o600,
                "{name} is owner-only"
            );
        }
    }
    let started = std::time::Instant::now();
    assert_eq!(
        open(&data).err(),
        Some(PersistenceError::Locked),
        "a second runtime is refused"
    );
    let waited = started.elapsed();
    assert!(waited >= std::time::Duration::from_millis(LIM_O3_LOCK_WAIT_MS - 50));
    // The refusal comes no later than LIM-O3 (REQ-PERS-001): the bound is loose (a busy machine
    // delays a thread), and is far under a wait that never ends.
    assert!(
        waited < std::time::Duration::from_millis(LIM_O3_LOCK_WAIT_MS * 5),
        "the refusal took {waited:?}"
    );
    drop(store);
    let reopened = open(&data).unwrap();
    assert_eq!(reopened.schema_version().unwrap(), 4);
}

/// REQ-PERS-002: a newer schema is refused naming both versions.
#[test]
fn req_pers_002_newer_schema_refused() {
    let dir = tempfile::tempdir().unwrap();
    let data = dir.path().join("data");
    {
        let store = open(&data).unwrap();
        store
            .with_conn(|c| {
                c.execute("UPDATE schema_version SET version = 99", [])
                    .unwrap()
            })
            .unwrap();
    }
    assert_eq!(
        open(&data).err(),
        Some(PersistenceError::NewerSchema {
            found: 99,
            supported: 4
        })
    );
    // The message names both versions (REQ-PERS-002).
    let said = open(&data).err().unwrap().to_string();
    assert!(said.contains("99") && said.contains('4'), "{said}");
}

/// External design §19.5 (a daemon does not wait for a store that a daemon holds): **a wait for
/// the lock is given up as soon as the caller says so**, and the caller is told each time what the
/// holder recorded of itself, or that there is no record. A caller that never says so waits the
/// whole time it gave. (`mutation: what give_up says ignored`)
#[test]
fn ed_19_5_a_wait_for_the_lock_is_given_up_when_the_caller_says_so() {
    let dir = tempfile::tempdir().unwrap();
    let data = dir.path().join("data");
    let store = open(&data).unwrap();
    let long = std::time::Duration::from_secs(60);
    let started = std::time::Instant::now();
    let mut seen = Vec::new();
    let given_up = open_unless(
        &data,
        long,
        &mut |holder| {
            seen.push(holder.map(|h| h.pid));
            // The third look says so: the earlier ones go on waiting.
            if seen.len() == 2 {
                std::fs::remove_file(data.join(HOLDER_FILE)).unwrap();
            }
            seen.len() == 3
        },
        &mut || panic!("the lock was never had"),
    );
    assert_eq!(given_up.err(), Some(PersistenceError::Locked));
    assert!(started.elapsed() < long);
    let own = Some(std::process::id());
    assert_eq!(seen, vec![own, own, None]);

    let wait = std::time::Duration::from_millis(100);
    let started = std::time::Instant::now();
    let mut looks = 0;
    let ran_out = open_unless(
        &data,
        wait,
        &mut |_| {
            looks += 1;
            false
        },
        &mut || panic!("the lock was never had"),
    );
    assert_eq!(ran_out.err(), Some(PersistenceError::Locked));
    assert!(started.elapsed() >= wait && looks > 1, "{looks}");
    drop(store);
}

/// External design §19.5 (handoff 018g-4, item 2): **a store can be given up while its handle still
/// lives.** From then its lock is free and its holder record gone, another opens it, and the first
/// handle neither reads nor writes; dropping it leaves the new holder's record alone.
/// (`mutation: release leaves the lock held`; `mutation: release leaves the record`;
/// `mutation: the database kept after release`; `mutation: a released store removes the record
/// when dropped`)
#[test]
fn ed_19_5_a_store_given_up_is_free_while_its_handle_lives() {
    let dir = tempfile::tempdir().unwrap();
    let data = dir.path().join("data");
    let record = data.join(HOLDER_FILE);
    let store = open(&data).unwrap();
    assert!(matches!(
        crate::lock_state(&data),
        crate::LockState::Held(Some(_))
    ));
    assert!(store.list_tasks().unwrap().is_empty());

    store.release().unwrap();
    assert_eq!(crate::lock_state(&data), crate::LockState::Free);
    assert!(!record.exists());
    assert!(store.list_tasks().is_err(), "nothing is read through it");
    assert!(store.schema_version().is_err());
    store.release().unwrap();

    let next = open(&data).unwrap();
    store.release().unwrap();
    assert!(
        matches!(crate::lock_state(&data), crate::LockState::Held(Some(_))),
        "a second release takes nothing from the next holder"
    );
    drop(store);
    assert!(record.exists(), "the next holder's record is left");
    assert!(next.list_tasks().unwrap().is_empty());
    drop(next);
    assert_eq!(crate::lock_state(&data), crate::LockState::Free);
}

/// What was there as a store's database had closed: whether the holder's record was, and who held
/// the lock.
type Seen = std::rc::Rc<std::cell::RefCell<Vec<(bool, crate::LockState)>>>;

/// Looks, each time a store ends on this thread, at what is there once its database has closed.
fn watch_the_close() -> Seen {
    let seen = Seen::default();
    let into = seen.clone();
    crate::sqlite::tests::look_after_the_close(move |data| {
        into.borrow_mut()
            .push((data.join(HOLDER_FILE).exists(), crate::lock_state(data)));
    });
    seen
}

/// External design §19.5 (handoff 018f-5, item 1): **a holder's record goes in the instant its lock
/// does**, whether the store is released or dropped. The database closes first (a WAL checkpoint
/// can make that long), and once it has, the record is still there and the lock still held; only
/// then the record goes, and then the lock. A store that is dropped does as one that is released;
/// a store that was released does not close, remove or unlock again. The test looks through a
/// hook that runs between the close and the removal (compiled in tests only), so it shows the
/// order and does not hold the close itself.
/// (`mutation: drop removes the record before the database closes`; `mutation: drop closes the
/// database after the lock is released`; `mutation: release removes the record before the database
/// closes`)
#[test]
fn ed_19_5_a_store_ends_by_closing_then_removing_its_record_then_unlocking() {
    for released in [false, true] {
        let dir = tempfile::tempdir().unwrap();
        let data = dir.path().join("data");
        let seen = watch_the_close();
        let store = open(&data).unwrap();
        assert!(data.join(HOLDER_FILE).exists());
        assert!(seen.borrow().is_empty(), "nothing has ended");
        if released {
            store.release_the_lock().unwrap();
            assert_eq!(seen.borrow().len(), 1, "closed by the release");
        }
        drop(store);
        let seen = seen.borrow();
        assert_eq!(seen.len(), 1, "closed once (released: {released})");
        let (record, lock) = &seen[0];
        assert!(record, "the record was there once the database had closed");
        assert!(
            matches!(lock, crate::LockState::Held(Some(_))),
            "the lock was held then: {lock:?}"
        );
        assert!(!data.join(HOLDER_FILE).exists());
        assert_eq!(crate::lock_state(&data), crate::LockState::Free);
    }
}

/// External design §19.5 (018f-5, item 1): **a store that is dropped leaves a new holder's record
/// alone**, as one that is released does (REQ-PERS-013): the record goes while the lock is still
/// the dropped store's, so a holder that takes the lock next records itself after. The order that
/// gives this is told by `ed_19_5_a_store_ends_by_closing_then_removing_its_record_then_unlocking`;
/// the instant between the removal and the unlock cannot be held from outside, so this test shows
/// the rule through a holder that waits for the lock.
#[test]
fn ed_19_5_a_store_dropped_leaves_the_next_holder_s_record() {
    let dir = tempfile::tempdir().unwrap();
    let data = dir.path().join("data");
    let first = open(&data).unwrap();
    let waiting = {
        let data = data.clone();
        std::thread::spawn(move || {
            open_unless(
                &data,
                std::time::Duration::from_secs(10),
                &mut |_| false,
                &mut || {},
            )
        })
    };
    std::thread::sleep(std::time::Duration::from_millis(100));
    drop(first);
    let next = waiting.join().unwrap().unwrap();
    let record = crate::reader::read_holder(&data).expect("the next holder's record");
    assert_eq!(record.pid, std::process::id());
    drop(next);
    assert!(!data.join(HOLDER_FILE).exists());
}

/// External design §19.5: **the holder is recorded before the database is touched**, after what
/// the caller does once the lock is its own, so that who holds the store is known while it opens
/// and migrates; and a database that is refused leaves no record. (`mutation: the holder recorded
/// after the database`; `mutation: the record left by a refused open`; `mutation: the caller's
/// step run after the record`)
#[test]
fn ed_19_5_the_holder_is_recorded_before_the_database_is_opened() {
    let dir = tempfile::tempdir().unwrap();
    let data = dir.path().join("data");
    let record = data.join(HOLDER_FILE);
    let wait = std::time::Duration::from_millis(100);
    let mut steps = Vec::new();
    let store = open_through(
        &data,
        wait,
        &mut |_| false,
        &mut || steps.push(("locked", record.exists())),
        |data| {
            assert!(record.exists(), "the record is there as the database opens");
            open_database(data)
        },
    )
    .unwrap();
    assert_eq!(steps, vec![("locked", false)]);
    drop(store);

    let refused = open_through(&data, wait, &mut |_| false, &mut || {}, |_| {
        Err(PersistenceError::NewerSchema {
            found: 99,
            supported: 4,
        })
    });
    assert!(matches!(refused, Err(PersistenceError::NewerSchema { .. })));
    assert!(!record.exists(), "no record of a holder that is gone");
}

/// REQ-PERS-003 / REQ-PERS-004: the eight lines are eight transactions, each durable across a reopen, in order.
#[test]
fn req_pers_003_004_eight_lines_are_eight_durable_transactions() {
    let dir = tempfile::tempdir().unwrap();
    let data = dir.path().join("data");
    let fx = Fx::new();
    for upto in 0..=8 {
        let data = data.join(format!("u{upto}"));
        let (task, action) = {
            let store = open(&data).unwrap();
            sequence(&store, &fx, upto, false)
        };
        let store = open(&data).unwrap();
        let loaded = store.load_task(task.task_id).unwrap().unwrap();
        assert_eq!(loaded.state, task.state, "upto {upto}");
        if let Some(action) = action {
            let actions = store.load_actions(task.task_id).unwrap();
            assert_eq!(actions.len(), 1);
            assert_eq!(actions[0].status, action.status, "upto {upto}");
        }
        let events = store.events_since(0, None, 100).unwrap();
        // create + start + (step_started + lines up to upto)
        let expected = 2 + if upto == 0 {
            0
        } else {
            1 + upto.min(8) - if upto >= 3 { 1 } else { 0 }
        };
        assert_eq!(
            events.len(),
            expected,
            "events after upto {upto}: {:?}",
            events
                .iter()
                .map(|e| e.record.event.name())
                .collect::<Vec<_>>()
        );
        assert!(events.windows(2).all(|w| w[0].position < w[1].position));
        integrity::check(&store, fx.now()).unwrap();
    }
    // Transaction count: every method is exactly one transaction.
    let data = data.join("count");
    let store = open(&data).unwrap();
    sequence(&store, &fx, 8, false);
    // create_task, task_transition, step_started, lines 1, 2, 4, 5, 6, 7, 8 (no approval) = 10 transactions
    assert_eq!(
        store.transactions.load(std::sync::atomic::Ordering::SeqCst),
        10
    );
}

/// REQ-PERS-004: the write ordering is enforced against the stored status.
#[test]
fn req_pers_004_ordering_violations_are_refused() {
    let dir = tempfile::tempdir().unwrap();
    let store = open(&dir.path().join("data")).unwrap();
    let fx = Fx::new();
    let (task, action) = sequence(&store, &fx, 1, false);
    let action = action.unwrap();
    let authorized = action
        .clone()
        .transition(ActionInput::Authorize, fx.now())
        .unwrap();
    let running = authorized.transition(ActionInput::Start, fx.now()).unwrap();
    // running before authorized
    assert!(matches!(
        store.record_running(&running, &fx.event(&task, Event::ActionStarted)),
        Err(PersistenceError::Ordering { .. })
    ));
    // execution before running
    let execution = Execution {
        execution_id: ExecutionId::new(&fx.ids),
        action_id: action.action_id,
        attempt: 1,
        started_at: fx.now(),
        ended_at: fx.now(),
        termination: Termination::Exited { exit_code: 0 },
        snapshot_before: None,
        snapshot_after: None,
        stdout_blob: None,
        stderr_blob: None,
        metrics: ExecutionMetrics::default(),
    };
    let observation = Observation {
        observation_id: ObservationId::new(&fx.ids),
        action_id: action.action_id,
        tool: "write_file".into(),
        status: ObservationStatus::Succeeded,
        cause: None,
        rolled_back: false,
        payload: json!({}),
        full_payload: None,
        stdout: String::new(),
        stderr: String::new(),
        notices: vec![],
        metrics: ExecutionMetrics::default(),
        created_at: fx.now(),
    };
    assert!(matches!(
        store.record_execution(
            &execution,
            &observation,
            &fx.event(&task, Event::ActionStarted)
        ),
        Err(PersistenceError::Ordering { .. })
    ));
    // a non-terminal status as terminal
    assert!(matches!(
        store.record_action_terminal(&authorized, &fx.event(&task, Event::ActionStarted)),
        Err(PersistenceError::Ordering { .. })
    ));
    // a refused write leaves no trace
    assert_eq!(
        store.load_actions(task.task_id).unwrap()[0].status,
        action.status
    );
}

/// REQ-PERS-005: a blob is on disk before its row, within the bound its caller names (LIM-S4 or
/// LIM-H4); orphans are detectable.
#[test]
fn req_pers_005_blobs() {
    let dir = tempfile::tempdir().unwrap();
    let data = dir.path().join("data");
    let store = open(&data).unwrap();
    let fx = Fx::new();
    let task = fx.task();
    let id = store.put_blob(task.task_id, b"hello", 1 << 20).unwrap();
    assert_eq!(store.get_blob(id).unwrap(), b"hello");
    assert!(data.join("blobs").join(id.to_string()).exists());
    // The bound is the caller's: exactly the bound is stored, one byte more is refused and
    // leaves neither a file nor a row.
    let bound = 4096;
    let at_bound = store
        .put_blob(task.task_id, &vec![7u8; bound], bound)
        .unwrap();
    assert_eq!(store.get_blob(at_bound).unwrap().len(), bound);
    let files_before = std::fs::read_dir(data.join("blobs")).unwrap().count();
    assert!(matches!(
        store.put_blob(task.task_id, &vec![0u8; bound + 1], bound),
        Err(PersistenceError::Storage { .. })
    ));
    assert_eq!(
        std::fs::read_dir(data.join("blobs")).unwrap().count(),
        files_before
    );
    assert_eq!(store.blob_bytes(task.task_id).unwrap(), 5 + bound as u64);
    std::fs::write(data.join("blobs").join("orphan"), b"x").unwrap();
    assert_eq!(store.orphan_blobs().unwrap(), vec!["orphan".to_owned()]);
    assert!(matches!(
        store.get_blob(mimlys_core::ids::BlobId::new(&fx.ids)),
        Err(PersistenceError::NotFound { .. })
    ));
}

/// REQ-PERS-006, REQ-TASK-008 (RFC 022 decision 20): CONS-08 refuses what no writer writes: a
/// running task whose step counter is over its budget. A consecutive counter (rejections,
/// failures, identical decisions) above its budget is not refused, in a running task or any
/// other: a store that release 0.17.1 wrote can hold one, and it must open.
#[test]
fn req_task_008_cons_08_keeps_what_every_writer_keeps() {
    let fx = Fx::new();
    let dir = tempfile::tempdir().unwrap();
    let store = open(&dir.path().join("data")).unwrap();
    let (task, _) = sequence(&store, &fx, 0, false);
    assert_eq!(task.state, mimlys_core::task::TaskState::Running);
    integrity::check(&store, fx.now()).unwrap();
    let set = |key: &str, value: u32| {
        store
            .with_conn(|c| {
                c.execute_batch(&format!(
                    "UPDATE tasks SET record = json_set(record, '$.counters.{key}', {value});"
                ))
                .unwrap()
            })
            .unwrap();
    };
    for key in [
        "consecutive_rejections",
        "consecutive_failures",
        "identical_decisions",
    ] {
        set(key, 99);
        integrity::check(&store, fx.now())
            .unwrap_or_else(|e| panic!("a running task with {key} above its budget: {e:?}"));
    }
    // The step counter over its budget, in a task that is running, is still refused.
    set("steps", 999);
    match integrity::check(&store, fx.now()) {
        Err(PersistenceError::Integrity { rule, .. }) => assert_eq!(rule, "CONS-08"),
        other => panic!("expected CONS-08, got {other:?}"),
    }
    // A halted task is exempt, as it was.
    store
        .with_conn(|c| {
            c.execute_batch(
                "UPDATE tasks SET record = json_set(record, '$.state', 'halted', '$.halt_reason', 'budget_steps');",
            )
            .unwrap()
        })
        .unwrap();
    integrity::check(&store, fx.now()).unwrap();
}

/// REQ-PERS-006: each consistency rule is detected and named.
#[test]
fn req_pers_006_integrity_rules() {
    let fx = Fx::new();
    let violate = |sql: &str| {
        let dir = tempfile::tempdir().unwrap();
        let store = open(&dir.path().join("data")).unwrap();
        sequence(&store, &fx, 8, true);
        integrity::check(&store, fx.now()).unwrap();
        store.with_conn(|c| c.execute_batch(sql).unwrap()).unwrap();
        match integrity::check(&store, fx.now()) {
            Err(PersistenceError::Integrity { rule, .. }) => rule,
            other => panic!("expected a violation, got {other:?}"),
        }
    };
    assert_eq!(
        violate("UPDATE tasks SET state = 'completed'; UPDATE steps SET outcome = NULL;"),
        "CONS-01"
    );
    assert_eq!(
        violate("UPDATE tasks SET state = 'completed'; UPDATE actions SET status = 'running';"),
        "CONS-02"
    );
    assert_eq!(
        violate("UPDATE approvals SET status = 'approved';"),
        "CONS-03"
    );
    assert_eq!(
        violate("UPDATE approvals SET action_hash = 'ffff';"),
        "CONS-05"
    );
    assert_eq!(
        violate(
            "UPDATE actions SET status = 'authorized'; UPDATE approvals SET status = 'approved';"
        ),
        "CONS-06"
    );
    assert_eq!(
        violate("UPDATE actions SET status = 'teleported';"),
        "CONS-07"
    );
    assert_eq!(
        violate("UPDATE tasks SET record = json_set(record, '$.counters.steps', 999);"),
        "CONS-08"
    );
    // CONS-03: an execution belongs to an action that was authorized.
    assert_eq!(
        violate("UPDATE actions SET status = 'proposed';"),
        "CONS-03"
    );
    // CONS-04: a rollback names a recorded snapshot.
    let rollback = "INSERT INTO events (event_id, at, name, task_id, record) VALUES \
        ('00000000-0000-0000-0000-0000000000e1', '2026-01-01T00:00:00+00:00', 'workspace.rollback', \
         (SELECT task_id FROM tasks LIMIT 1), '{\"snapshot_id\":\"00000000-0000-0000-0000-0000000000f1\"}');";
    assert_eq!(violate(rollback), "CONS-04");
    // A task whose workspace was deleted has no snapshots left: its rollbacks stay as events.
    let dir = tempfile::tempdir().unwrap();
    let store = open(&dir.path().join("data")).unwrap();
    sequence(&store, &fx, 8, true);
    store
        .with_conn(|c| {
            c.execute_batch(rollback).unwrap();
            c.execute_batch(
                "INSERT OR REPLACE INTO workspaces (task_id, state, changed_at) \
                 SELECT task_id, 'deleted', '2026-01-01T00:00:00+00:00' FROM tasks LIMIT 1;",
            )
            .unwrap();
        })
        .unwrap();
    integrity::check(&store, fx.now()).unwrap();
}

/// REQ-PERS-007 / REQ-PERS-008: recovery of a running task per effect, and expiry of waiting items.
/// INV-12 (external design §21.2): a restart never turns an unfinished
/// action into a success. A write that was running when the process ended is
/// `unknown` after recovery, never `succeeded`; nothing is left running; the
/// task is not resumed past it (no snapshot) and a second recovery changes
/// nothing.
#[test]
fn req_pers_007_008_recovery() {
    let fx = Fx::new();
    let ctx = |auto_resume: bool| RecoveryContext {
        ids: &fx.ids,
        now: fx.now(),
        policy_hash: hash_bytes(b"policy"),
        recovery: Recovery { auto_resume },
    };
    // Running with no action in flight: halted(recovered); with auto_resume: running.
    let dir = tempfile::tempdir().unwrap();
    let store = open(&dir.path().join("data")).unwrap();
    let (task, _) = sequence(&store, &fx, 0, false);
    let out = recover_all(&store, &ctx(false), &fake_workspaces()).unwrap();
    assert_eq!(out[0].disposition, RecoveryDisposition::Clean);
    assert_eq!(
        store.load_task(task.task_id).unwrap().unwrap().state,
        TaskState::Halted {
            halt_reason: HaltReason::Recovered,
            halt_detail: None,
        }
    );
    let dir = tempfile::tempdir().unwrap();
    let store = open(&dir.path().join("data")).unwrap();
    let (task, _) = sequence(&store, &fx, 0, false);
    recover_all(&store, &ctx(true), &fake_workspaces()).unwrap();
    assert_eq!(
        store.load_task(task.task_id).unwrap().unwrap().state,
        TaskState::Running
    );
    // A reversible write in flight: action unknown, task halted(recovered), no re-execution.
    let dir = tempfile::tempdir().unwrap();
    let store = open(&dir.path().join("data")).unwrap();
    let (task, action) = sequence(&store, &fx, 5, false);
    let out = recover_all(&store, &ctx(true), &fake_workspaces()).unwrap();
    assert_eq!(out[0].disposition, RecoveryDisposition::RolledBack);
    assert_eq!(
        store.load_task(task.task_id).unwrap().unwrap().state,
        TaskState::Halted {
            halt_reason: HaltReason::Recovered,
            halt_detail: None,
        },
        "no snapshot in M1, so no auto-resume"
    );
    assert_eq!(
        store.load_actions(task.task_id).unwrap()[0].status,
        mimlys_core::action::ActionStatus::Unknown
    );
    assert!(store.load_running_action(task.task_id).unwrap().is_none());
    let _ = action;
    // Idempotent: a second recovery finds nothing running.
    assert!(
        recover_all(&store, &ctx(true), &fake_workspaces())
            .unwrap()
            .is_empty()
    );
    integrity::check(&store, fx.now()).unwrap();
    // An expired approval halts the task.
    let dir = tempfile::tempdir().unwrap();
    let store = open(&dir.path().join("data")).unwrap();
    let (waiting, _) = sequence(&store, &fx, 3, true);
    assert!(matches!(
        waiting.state,
        TaskState::WaitingUser {
            wait_kind: WaitKind::Approval
        }
    ));
    let mut approval = store
        .load_pending_approval(waiting.task_id)
        .unwrap()
        .unwrap();
    approval.expires_at = Some(fx.now());
    store
        .record_approval_decision(
            &waiting,
            &approval,
            &[fx.event(
                &waiting,
                Event::ApprovalRequested {
                    approval_id: approval.approval_id,
                },
            )],
        )
        .unwrap();
    recover_all(&store, &ctx(false), &fake_workspaces()).unwrap();
    assert_eq!(
        store.load_task(waiting.task_id).unwrap().unwrap().state,
        TaskState::Halted {
            halt_reason: HaltReason::ApprovalExpired,
            halt_detail: None,
        }
    );
    assert!(
        store
            .load_pending_approval(waiting.task_id)
            .unwrap()
            .is_none()
    );
    let names: Vec<String> = store
        .events_since(0, Some(waiting.task_id), 100)
        .unwrap()
        .iter()
        .map(|e| e.record.event.name().to_owned())
        .collect();
    assert!(names.contains(&"approval.decided".to_owned()));
    assert_eq!(names.last().map(String::as_str), Some("task.state_changed"));
}

/// REQ-OBS-002 / REQ-PERS-012: events stream in order per task; versions are recorded on the task.
#[test]
fn req_obs_002_events_and_versions() {
    let dir = tempfile::tempdir().unwrap();
    let store = open(&dir.path().join("data")).unwrap();
    let fx = Fx::new();
    let (task, _) = sequence(&store, &fx, 8, false);
    let all = store.events_since(0, Some(task.task_id), 100).unwrap();
    let names: Vec<&str> = all.iter().map(|e| e.record.event.name()).collect();
    assert_eq!(
        names,
        [
            "task.created",
            "task.state_changed",
            "step.started",
            "action.proposed",
            "decision.received",
            "action.authorized",
            "action.started",
            "execution.finished",
            "action.finished",
            "step.finished"
        ]
    );
    let after = store
        .events_since(all[4].position, Some(task.task_id), 2)
        .unwrap();
    assert_eq!(after.len(), 2);
    assert_eq!(after[0].record.event.name(), "action.authorized");
    let summaries = store.list_tasks().unwrap();
    assert_eq!(summaries.len(), 1);
    assert_eq!(summaries[0].state, "running");
    let loaded = store.load_task(task.task_id).unwrap().unwrap();
    assert_eq!(loaded.versions.runtime_version, "0.0.0-test");
    assert_eq!(loaded.versions.decision_schema_version, 1);
    assert_eq!(store.load_steps(task.task_id).unwrap().len(), 1);
    assert_eq!(store.load_observations(task.task_id).unwrap().len(), 1);
    assert_eq!(store.load_grants(task.task_id).unwrap().len(), 1);
}

/// REQ-DEC-011: a plan version is immutable in the store: a new plan is a new row (the
/// latest version is the plan), and a version that exists is never replaced, so the
/// earlier version stays on record.
#[test]
fn req_dec_011_a_plan_version_is_never_replaced() {
    let dir = tempfile::tempdir().unwrap();
    let data = dir.path().join("data");
    let store = open(&data).unwrap();
    let fx = Fx::new();
    let (task, _) = sequence(&store, &fx, 0, false);
    let plan = |version: u32, steps: &[&str]| mimlys_core::task::PlanVersion {
        task_id: task.task_id,
        version,
        steps: steps.iter().map(|s| (*s).to_owned()).collect(),
        created_at: fx.now(),
    };
    let received = || {
        fx.event(
            &task,
            Event::DecisionReceived {
                hash: hash_bytes(b"plan"),
                transport: Default::default(),
                text_chars: None,
            },
        )
    };
    store.record_plan(&plan(1, &["read"]), &received()).unwrap();
    store
        .record_plan(&plan(2, &["read", "fix"]), &received())
        .unwrap();
    assert_eq!(store.load_plan(task.task_id).unwrap().unwrap().version, 2);
    let err = store
        .record_plan(&plan(1, &["rewritten"]), &received())
        .unwrap_err();
    assert!(matches!(err, PersistenceError::Storage { .. }), "{err:?}");
    assert_eq!(
        store.load_plan(task.task_id).unwrap(),
        Some(plan(2, &["read", "fix"])),
        "the failed rewrite changed nothing"
    );
    let conn = rusqlite::Connection::open(data.join("mimlys.db")).unwrap();
    let versions: Vec<(i64, String)> = conn
        .prepare("SELECT version, record FROM plan_versions ORDER BY version")
        .unwrap()
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))
        .unwrap()
        .map(Result::unwrap)
        .collect();
    assert_eq!(versions.len(), 2, "both versions are on record");
    assert!(versions[0].1.contains("\"read\"") && !versions[0].1.contains("rewritten"));
}

/// REQ-TEST-007: crash injection at every point, before and after the commit; the store recovers to a consistent state.
#[cfg(feature = "crash-injection")]
#[test]
fn req_test_007_crash_at_every_point_recovers() {
    let exe = std::env::current_exe().unwrap();
    for point in crate::crash::POINTS {
        // A blob has one more point, between its file and its row.
        let phases: &[&str] = if point == "blob" {
            &["file", "before", "after"]
        } else {
            &["before", "after"]
        };
        for &phase in phases {
            let dir = tempfile::tempdir().unwrap();
            let data = dir.path().join("data");
            let child = std::process::Command::new(&exe)
                .args([
                    // `--exact` takes the full path of the test.
                    "store::tests::crash_child_sequence",
                    "--exact",
                    "--nocapture",
                    "--test-threads=1",
                ])
                .env("MIMLYS_CRASH_AT", format!("{point}.{phase}"))
                .env("MIMLYS_CRASH_DIR", &data)
                .output()
                .unwrap();
            // The child ran its test and the process aborted at the point: a
            // child that found no test, or ran to its end, crashed nowhere.
            let stdout = String::from_utf8_lossy(&child.stdout);
            assert!(
                stdout.contains("running 1 test") && !stdout.contains("running 0 tests"),
                "the child ran its test at {point}.{phase}:\n{stdout}"
            );
            assert!(
                !child.status.success() && !stdout.contains("test result"),
                "the child crashed at {point}.{phase}: {:?}\n{stdout}",
                child.status
            );
            // Identifiers above those the child made: the recovery writes events
            // into the store the child left, which already holds the child's.
            let fx = Fx::starting_at(1_000_000);
            let store = open(&data).unwrap_or_else(|e| panic!("reopen after {point}.{phase}: {e}"));
            integrity::check(&store, fx.now())
                .unwrap_or_else(|e| panic!("integrity after {point}.{phase}: {e}"));
            let ctx = RecoveryContext {
                ids: &fx.ids,
                now: fx.now(),
                policy_hash: hash_bytes(b"policy"),
                recovery: Recovery { auto_resume: false },
            };
            recover_all(&store, &ctx, &fake_workspaces()).unwrap();
            // REQ-PERS-005: the next start removes the blob file a crash left without a row;
            // a blob whose row committed stays (it is the task's); nothing else is touched.
            let swept = crate::recovery::recover_blob_files(&store).unwrap();
            let file_without_row = point == "blob" && ["file", "before"].contains(&phase);
            assert_eq!(
                swept.removed.len(),
                usize::from(file_without_row),
                "the sweep after {point}.{phase}: {swept:?}"
            );
            assert!(swept.failed.is_empty(), "{point}.{phase}: {swept:?}");
            assert!(
                store.orphan_blobs().unwrap().is_empty(),
                "a blob file without a row is left after {point}.{phase}"
            );
            integrity::check(&store, fx.now()).unwrap();
            assert!(
                store.tasks_in_state("running").unwrap().is_empty(),
                "a task is still running after recovery at {point}.{phase}"
            );
            for summary in store.list_tasks().unwrap() {
                assert!(
                    store
                        .load_running_action(summary.task_id)
                        .unwrap()
                        .is_none(),
                    "{point}.{phase}"
                );
            }
        }
    }
}

/// The child of the crash test: runs the full sequence (with approval and a blob) under `MIMLYS_CRASH_AT`.
#[cfg(feature = "crash-injection")]
#[test]
fn crash_child_sequence() {
    let Ok(dir) = std::env::var("MIMLYS_CRASH_DIR") else {
        return;
    };
    let store = open(std::path::Path::new(&dir)).unwrap();
    let fx = Fx::new();
    let (task, _) = sequence_with(&store, &fx, 8, true, true);
    store.put_blob(task.task_id, b"out", 1 << 20).unwrap();
    // The questions (RFC 019 decision 1): asked, with the step that asked and the task's wait in
    // one write, then answered with the task's state in one write.
    {
        let asking = Step::start(StepId::new(&fx.ids), task.task_id, 9, fx.now());
        let mut question = mimlys_core::question::Question::ask(
            mimlys_core::ids::QuestionId::new(&fx.ids),
            task.task_id,
            asking.step_id,
            "which one?",
            fx.now(),
            None,
        );
        store
            .record_question(
                &asking,
                &task,
                &question,
                &[fx.event(&task, Event::StepStarted)],
            )
            .unwrap();
        question.answer("this", Actor::Runtime, fx.now()).unwrap();
        store
            .record_question_update(&task, &question, &[fx.event(&task, Event::StepStarted)])
            .unwrap();
    }
    // A step whose decision records another model than the last step's (handoff 019b, item 6):
    // the step's model and `task.model_changed` are one write.
    {
        let mut step = Step::start(StepId::new(&fx.ids), task.task_id, 10, fx.now());
        step.backend = Some("fake".into());
        step.model = Some("model-b".into());
        store
            .record_step_model(
                &step,
                &fx.event(
                    &task,
                    Event::TaskModelChanged {
                        backend: "fake".into(),
                        was: "model-a".into(),
                        now: "model-b".into(),
                    },
                ),
            )
            .unwrap();
    }
    // A person's verb that ends pending work (handoff 019a-2): a task that waits for an approval,
    // rejected: the decision, the action's end, the step's outcome and the task's new state are
    // one write.
    {
        let (waiting, action) = sequence_with(&store, &fx, 3, true, true);
        let action = action.unwrap();
        let mut approval = store
            .load_pending_approval(waiting.task_id)
            .unwrap()
            .unwrap();
        approval
            .decide(
                UserDecision::Reject {
                    note: None,
                    halt: false,
                },
                Actor::Runtime,
                fx.now(),
            )
            .unwrap();
        let running = waiting
            .transition(TaskInput::UserDecided, fx.now())
            .unwrap();
        let rejected = action
            .transition(
                ActionInput::Reject(mimlys_core::rejection::RejectionCode::ApprovalRejected),
                fx.now(),
            )
            .unwrap();
        let mut step = store.load_steps(waiting.task_id).unwrap().remove(0);
        step.finish(mimlys_core::step::StepOutcome::Rejected, fx.now());
        store
            .record_work_ended(
                &running,
                &[approval],
                &[rejected],
                &[step],
                &[fx.event(
                    &waiting,
                    Event::StepFinished {
                        outcome: mimlys_core::step::StepOutcome::Rejected,
                    },
                )],
            )
            .unwrap();
    }
    // M3 points: a snapshot (files first, then the row) and a deletion (rows first, then files).
    {
        let files = crate::snapshots::SnapshotFiles::open(std::path::Path::new(&dir)).unwrap();
        let content = b"snapshot content";
        let hash = hash_bytes(content);
        let manifest =
            mimlys_core::snapshot::Manifest::new(vec![mimlys_core::snapshot::Entry::File {
                path: "f".into(),
                executable: false,
                mode: None,
                size: content.len() as u64,
                hash: hash.clone(),
            }]);
        let id = mimlys_core::ids::SnapshotId::new(&fx.ids);
        files.begin(id, std::slice::from_ref(&hash)).unwrap();
        files.put_object(&hash, &content[..]).unwrap();
        let manifest_hash = files.put_manifest(id, &manifest).unwrap();
        let record = mimlys_core::snapshot::SnapshotRecord {
            snapshot_id: id,
            task_id: task.task_id,
            reason: mimlys_core::snapshot::SnapshotReason::Base,
            manifest_hash,
            bytes: content.len() as u64,
            files: 1,
            created_at: fx.now(),
            action_id: None,
            project_root: None,
        };
        store
            .record_snapshot(
                &record,
                &[(hash, content.len() as u64)],
                &fx.event(
                    &task,
                    Event::WorkspaceSnapshot {
                        snapshot_id: id,
                        reason: mimlys_core::snapshot::SnapshotReason::Base,
                    },
                ),
            )
            .unwrap();
        files.finish(id).unwrap();
        // The promotion point: a promotion recorded against that snapshot.
        store
            .record_promotion(
                &mimlys_core::snapshot::Promotion {
                    promotion_id: mimlys_core::ids::PromotionId::new(&fx.ids),
                    task_id: task.task_id,
                    backup_snapshot: id,
                    project_root: "/project".into(),
                    files: vec![],
                    applied_at: fx.now(),
                    reversed_at: None,
                    state: mimlys_core::snapshot::PromotionState::Applied,
                    after: vec![],
                    restored: true,
                    reason: None,
                },
                &fx.event(&task, Event::WorkspacePromotionStarted { files: vec![] }),
            )
            .unwrap();
        let other = fx.task();
        create(&store, &fx, &other, &[]);
        let rows = store
            .delete_task_data(
                other.task_id,
                false,
                &fx.event(&other, Event::TaskDeleted { audit: false }),
            )
            .unwrap();
        assert!(rows.snapshots.is_empty());
    }
    let paused = task.transition(TaskInput::PauseRequest, fx.now()).unwrap();
    store
        .record_task_transition(
            &paused,
            &[fx.event(
                &paused,
                Event::TaskStateChanged {
                    from: mimlys_core::task::TaskStateWord::Running,
                    to: mimlys_core::task::TaskStateWord::Running,
                    reason: None,
                    rollback_failed: false,
                    halt_detail: None,
                },
            )],
        )
        .unwrap();
}

mod snapshots_m3 {
    use super::*;
    use crate::snapshots::SnapshotFiles;
    use crate::sqlite::Store;
    use mimlys_core::ids::SnapshotId;
    use mimlys_core::snapshot::{Entry, Manifest, SnapshotReason, SnapshotRecord, WorkspaceState};

    fn snapshot_with(
        store: &Store,
        files: &SnapshotFiles,
        fx: &Fx,
        task: &Task,
        content: &[u8],
        reason: SnapshotReason,
    ) -> SnapshotRecord {
        let hash = hash_bytes(content);
        files.put_object(&hash, content).unwrap();
        let manifest = Manifest::new(vec![Entry::File {
            path: "f".into(),
            executable: false,
            mode: None,
            size: content.len() as u64,
            hash: hash.clone(),
        }]);
        let id = SnapshotId::new(&fx.ids);
        files.begin(id, std::slice::from_ref(&hash)).unwrap();
        let manifest_hash = files.put_manifest(id, &manifest).unwrap();
        let record = SnapshotRecord {
            snapshot_id: id,
            task_id: task.task_id,
            reason,
            manifest_hash,
            bytes: content.len() as u64,
            files: 1,
            created_at: fx.now(),
            action_id: None,
            project_root: None,
        };
        store
            .record_snapshot(
                &record,
                &[(hash, content.len() as u64)],
                &fx.event(
                    task,
                    Event::WorkspaceSnapshot {
                        snapshot_id: id,
                        reason,
                    },
                ),
            )
            .unwrap();
        files.finish(id).unwrap();
        record
    }

    /// REQ-WS-004 / REQ-PERS-009 / CONS-04: snapshot rows reference durable
    /// manifests; object counts follow the manifests; integrity checks both.
    #[test]
    fn req_pers_009_snapshot_rows_and_counts() {
        let dir = tempfile::tempdir().unwrap();
        let data = dir.path().join("data");
        let store = open(&data).unwrap();
        let files = SnapshotFiles::open(&data).unwrap();
        let fx = Fx::new();
        let (task, _) = sequence(&store, &fx, 0, false);
        let a = snapshot_with(&store, &files, &fx, &task, b"same", SnapshotReason::Base);
        let b = snapshot_with(&store, &files, &fx, &task, b"same", SnapshotReason::After);
        let c = snapshot_with(&store, &files, &fx, &task, b"other", SnapshotReason::After);
        // The creation's own base (REQ-PERS-003) and the three recorded here.
        assert_eq!(store.load_snapshots(task.task_id).unwrap().len(), 4);
        assert_eq!(
            store.load_snapshot(b.snapshot_id).unwrap().unwrap().reason,
            SnapshotReason::After
        );
        let refs = store
            .object_references(&[hash_bytes(b"same"), hash_bytes(b"other")])
            .unwrap();
        assert_eq!(refs[0].2, 2, "two manifests reference `same`");
        assert_eq!(refs[1].2, 1);
        integrity::check(&store, fx.now()).unwrap();
        store
            .record_workspace_state(task.task_id, WorkspaceState::Active, None)
            .unwrap();
        assert_eq!(
            store.load_workspace_state(task.task_id).unwrap(),
            Some(WorkspaceState::Active)
        );
        // A tampered manifest fails CONS-04.
        let path = data
            .join("snapshots/manifests")
            .join(format!("{}.json", a.snapshot_id));
        let original = std::fs::read(&path).unwrap();
        std::fs::write(&path, b"{\"entries\":[]}").unwrap();
        let err = integrity::check(&store, fx.now()).unwrap_err();
        assert!(err.to_string().contains("CONS-04"), "{err}");
        std::fs::write(&path, original).unwrap();
        integrity::check(&store, fx.now()).unwrap();
        // A wrong count fails CONS-04.
        let _ = store
            .with_conn(|conn| {
                conn.execute(
                    "UPDATE objects SET refs = 5 WHERE hash = ?1",
                    [hash_bytes(b"other").as_str()],
                )
                .map_err(|_| PersistenceError::Storage { detail: "x".into() })?;
                Ok::<(), PersistenceError>(())
            })
            .unwrap();
        assert!(
            integrity::check(&store, fx.now())
                .unwrap_err()
                .to_string()
                .contains("CONS-04")
        );
        let _ = c;
    }

    /// INV-08 (external design §21.2): the database references only
    /// materialized snapshots. A snapshot row is written after its manifest
    /// and objects are durable; the consistency check refuses a row whose
    /// manifest file is missing, and passes once the manifest is back.
    #[test]
    fn inv_08_a_snapshot_row_needs_its_materialized_manifest() {
        let dir = tempfile::tempdir().unwrap();
        let data = dir.path().join("data");
        let store = open(&data).unwrap();
        let files = SnapshotFiles::open(&data).unwrap();
        let fx = Fx::new();
        let (task, _) = sequence(&store, &fx, 0, false);
        let snap = snapshot_with(&store, &files, &fx, &task, b"content", SnapshotReason::Base);
        integrity::check(&store, fx.now()).unwrap();
        let manifest = data
            .join("snapshots/manifests")
            .join(format!("{}.json", snap.snapshot_id));
        assert!(manifest.is_file(), "the manifest was durable with the row");
        let saved = std::fs::read(&manifest).unwrap();
        let mut writable = std::fs::metadata(&manifest).unwrap().permissions();
        #[allow(clippy::permissions_set_readonly_false)]
        writable.set_readonly(false);
        std::fs::set_permissions(&manifest, writable).unwrap();
        std::fs::remove_file(&manifest).unwrap();
        let err = integrity::check(&store, fx.now()).unwrap_err();
        assert!(err.to_string().contains("CONS-04"), "{err}");
        assert!(
            err.to_string().contains("no manifest"),
            "the row references a snapshot that is not materialized: {err}"
        );
        std::fs::write(&manifest, saved).unwrap();
        integrity::check(&store, fx.now()).unwrap();
    }

    /// RFC 006 §6: deleting a task's data releases its objects in the same
    /// transaction; shared objects survive; `audit` removes the records.
    /// REQ-WS-009 (`deleted`): the workspace state reads `deleted` after `delete_task_data`, and the task record stays unless the audit is asked for.
    /// REQ-WS-012 (reference counts in the same transaction as the rows): the objects released by the deleted task's rows are returned, an object another task still references stays with its count, the blob rows and snapshot rows go, the integrity check passes, and `audit` removes the records.
    /// REQ-OBS-005: without `audit` the task and its record stay; with it the task and all
    /// its events are removed.
    /// REQ-PERS-010, REQ-PRIV-006 (external design §16.4), in the store: without
    /// `audit` the task record and its events stay and only the task's snapshots,
    /// blobs and unshared objects go; with `audit` the records go too.
    #[test]
    fn rfc_006_delete_task_data() {
        let dir = tempfile::tempdir().unwrap();
        let data = dir.path().join("data");
        let store = open(&data).unwrap();
        let files = SnapshotFiles::open(&data).unwrap();
        let fx = Fx::new();
        let (task, _) = sequence(&store, &fx, 0, false);
        snapshot_with(&store, &files, &fx, &task, b"shared", SnapshotReason::Base);
        snapshot_with(&store, &files, &fx, &task, b"mine", SnapshotReason::After);
        let other = fx.task();
        create(&store, &fx, &other, &[]);
        snapshot_with(&store, &files, &fx, &other, b"shared", SnapshotReason::Base);
        store.put_blob(task.task_id, b"blob", 1 << 20).unwrap();
        assert_eq!(store.blob_bytes(task.task_id).unwrap(), 4);
        let rows = store
            .delete_task_data(
                task.task_id,
                false,
                &fx.event(&task, Event::TaskDeleted { audit: false }),
            )
            .unwrap();
        assert_eq!(
            rows.objects_at_zero,
            vec![hash_bytes(b"mine")],
            "the shared object stays referenced by the other task"
        );
        // The creation's own base and the two recorded here.
        assert_eq!(rows.snapshots.len(), 3);
        assert_eq!(rows.blobs.len(), 1);
        assert!(store.load_snapshots(task.task_id).unwrap().is_empty());
        assert_eq!(
            store.load_workspace_state(task.task_id).unwrap(),
            Some(WorkspaceState::Deleted)
        );
        assert!(
            store.load_task(task.task_id).unwrap().is_some(),
            "the audit stays"
        );
        assert_eq!(
            store.object_references(&[hash_bytes(b"shared")]).unwrap()[0].2,
            1
        );
        for id in &rows.snapshots {
            files.remove_manifest(*id).unwrap();
        }
        for h in &rows.objects_at_zero {
            files.remove_object(h).unwrap();
        }
        integrity::check(&store, fx.now()).unwrap();
        store
            .delete_task_data(
                task.task_id,
                true,
                &fx.event(&task, Event::TaskDeleted { audit: true }),
            )
            .unwrap();
        assert!(
            store.load_task(task.task_id).unwrap().is_none(),
            "--audit removes the records"
        );
        assert!(
            store
                .events_since(0, Some(task.task_id), 100)
                .unwrap()
                .is_empty()
        );
        integrity::check(&store, fx.now()).unwrap();
    }
}

/// REQ-PERS-006 (handoff 009b): a store written by 0.8.0 (bundled SQLite of `rusqlite` 0.38, its
/// data in an uncheckpointed `-wal`) opens under the current `rusqlite`, migrates to the current schema version,
/// passes the integrity check, lists its tasks and recovers.
#[test]
fn req_pers_006_a_store_written_by_0_8_0_opens_checks_lists_and_recovers() {
    let fixture = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/v0_8_0");
    let dir = tempfile::tempdir().unwrap();
    let data = dir.path().join("data");
    std::fs::create_dir_all(&data).unwrap();
    for name in ["mimlys.db", "mimlys.db-wal"] {
        std::fs::copy(fixture.join(name), data.join(name)).unwrap();
    }
    assert!(
        std::fs::metadata(data.join("mimlys.db-wal")).unwrap().len() > 100_000,
        "the fixture's data is in its -wal"
    );
    let fx = Fx::new();
    let store = open(&data).unwrap();
    assert_eq!(
        store.schema_version().unwrap(),
        4,
        "a schema version 2 store is migrated"
    );
    assert_eq!(crate::SCHEMA_VERSION, 4);
    integrity::check(&store, fx.now()).unwrap();
    let mut tasks = store.list_tasks().unwrap();
    tasks.sort_by_key(|t| t.task_id.to_string());
    let ids: Vec<String> = tasks.iter().map(|t| t.task_id.to_string()).collect();
    assert_eq!(
        ids,
        [
            "00000000-0001-7000-8000-000000000001",
            "00000000-0015-7000-8000-000000000015"
        ]
    );
    for t in &tasks {
        assert_eq!(t.goal, "fix the failing test");
        assert_eq!(t.state, "running");
        assert!(store.load_task(t.task_id).unwrap().is_some());
    }
    // Recovery: the two tasks were running when the copy was taken. A restarted process
    // draws new identifiers; the scripted source starts above the ones in the fixture.
    let later_ids = ScriptedIds::starting_at(1_000_000);
    let ctx = RecoveryContext {
        ids: &later_ids,
        now: fx.now(),
        policy_hash: hash_bytes(b"policy"),
        recovery: Recovery { auto_resume: false },
    };
    let out = recover_all(&store, &ctx, &fake_workspaces()).unwrap();
    assert_eq!(out.len(), 2);
    for t in &tasks {
        assert_ne!(
            store.load_task(t.task_id).unwrap().unwrap().state,
            TaskState::Running,
            "a task that was running is not running after recovery"
        );
    }
    integrity::check(&store, fx.now()).unwrap();
}

/// REQ-PERS-006, REQ-PERS-009, REQ-SEC-012 (handoff 008c): a store written by 0.9.0
/// (`sha2` 0.10; its data in an uncheckpointed `-wal`, with two snapshot objects and a
/// manifest) opens, checks and lists under the current build, and its snapshot files
/// verify: the manifest against its recorded hash, every object against its name.
#[test]
fn req_pers_006_a_store_written_by_0_9_0_opens_and_verifies() {
    use mimlys_core::hash::Hash;
    use mimlys_core::ids::SnapshotId;
    use mimlys_core::snapshot::Entry;
    let fixture = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/v0_9_0");
    let dir = tempfile::tempdir().unwrap();
    let data = dir.path().join("data");
    for sub in ["snapshots/objects", "snapshots/manifests"] {
        std::fs::create_dir_all(data.join(sub)).unwrap();
        for entry in std::fs::read_dir(fixture.join(sub)).unwrap() {
            let entry = entry.unwrap();
            std::fs::copy(entry.path(), data.join(sub).join(entry.file_name())).unwrap();
        }
    }
    for name in ["mimlys.db", "mimlys.db-wal"] {
        std::fs::copy(fixture.join(name), data.join(name)).unwrap();
    }
    assert!(
        std::fs::metadata(data.join("mimlys.db-wal")).unwrap().len() > 100_000,
        "the fixture's data is in its -wal"
    );
    let fx = Fx::new();
    let store = open(&data).unwrap();
    assert_eq!(
        store.schema_version().unwrap(),
        4,
        "migrated from 2 on open"
    );
    integrity::check(&store, fx.now()).unwrap();
    let tasks = store.list_tasks().unwrap();
    assert_eq!(tasks.len(), 1);
    assert_eq!(
        tasks[0].task_id.to_string(),
        "00000000-0001-7000-8000-000000000001"
    );
    assert_eq!(tasks[0].state, "running");
    assert!(store.load_task(tasks[0].task_id).unwrap().is_some());

    // The snapshot files verify with the hashes 0.9.0 wrote.
    let files = crate::snapshots::SnapshotFiles::open(&data).unwrap();
    let snapshot: SnapshotId =
        serde_json::from_str("\"00000000-000a-7000-8000-00000000000a\"").unwrap();
    let recorded =
        Hash::from_hex("bb5b91bc5cc8279c564abd7db9c54827ecbe2f428913685d9d97531253e11dd8").unwrap();
    let manifest = files.read_manifest(snapshot, &recorded).unwrap();
    assert_eq!(manifest.hash(), recorded, "the manifest's canonical hash");
    let mut checked = 0;
    for entry in &manifest.entries {
        if let Entry::File { hash, size, .. } = entry {
            let mut bytes = Vec::new();
            std::io::Read::read_to_end(&mut files.open_object(hash).unwrap(), &mut bytes).unwrap();
            assert_eq!(bytes.len() as u64, *size);
            assert_eq!(&hash_bytes(&bytes), hash, "an object is named by its hash");
            // Writing the object into an empty directory hashes it again, streaming, and
            // accepts only its name; a wrong name is refused.
            let elsewhere = tempfile::tempdir().unwrap();
            let fresh = crate::snapshots::SnapshotFiles::open(elsewhere.path()).unwrap();
            fresh.put_object(hash, &bytes[..]).unwrap();
            assert!(fresh.has_object(hash));
            assert!(
                fresh
                    .put_object(&hash_bytes(b"another name"), &bytes[..])
                    .is_err()
            );
            checked += 1;
        }
    }
    assert_eq!(checked, 2);
    // The names are the ones 0.9.0 gave them.
    assert!(
        files.has_object(
            &Hash::from_hex("f3ea8f2a2e6215bd4b5c03ca09e9cfc6e81652ecc7349fb5e82165edd04b989b")
                .unwrap()
        )
    );
    assert!(
        files.has_object(
            &Hash::from_hex("9dc177c2fde29dea8e7c29f7ddf147b7c449c99d049c62f3aac0a5933ecf76a3")
                .unwrap()
        )
    );
}

/// REQ-MAIN-002, REQ-PERS-012 (handoff 004b): the tasks of a store written before the event and
/// action schema versions were recorded read with the values of their era. The stored records
/// are 0.9.0's fixture, whose `versions` hold neither value; its tasks were made by a test
/// helper and say `0.0.0-test`, which is no release and reads as the current schemas. The
/// release a record names is then rewritten in a copy of the database (the only thing changed),
/// and the same records read with that release's values.
#[test]
fn req_main_002_the_tasks_of_an_old_store_read_with_the_values_of_their_era() {
    let fixture = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/v0_9_0");
    let read = |release: Option<&str>| -> Vec<(u32, u32)> {
        let dir = tempfile::tempdir().unwrap();
        let data = dir.path().join("data");
        for sub in ["snapshots/objects", "snapshots/manifests"] {
            std::fs::create_dir_all(data.join(sub)).unwrap();
        }
        for name in ["mimlys.db", "mimlys.db-wal"] {
            std::fs::copy(fixture.join(name), data.join(name)).unwrap();
        }
        let raw = rusqlite::Connection::open(data.join("mimlys.db")).unwrap();
        let before: String = raw
            .query_row("SELECT record FROM tasks LIMIT 1", [], |r| r.get(0))
            .unwrap();
        assert!(
            !before.contains("event_schema_version") && !before.contains("action_schema_version"),
            "the fixture predates both versions"
        );
        if let Some(release) = release {
            raw.execute(
                "UPDATE tasks SET record = json_set(record, '$.versions.runtime_version', ?1)",
                [release],
            )
            .unwrap();
        }
        drop(raw);
        let store = open(&data).unwrap();
        store
            .list_tasks()
            .unwrap()
            .iter()
            .map(|t| {
                let task = store.load_task(t.task_id).unwrap().unwrap();
                (
                    task.versions.event_schema_version,
                    task.versions.action_schema_version,
                )
            })
            .collect()
    };
    let current = (
        mimlys_core::event::EVENT_SCHEMA_VERSION,
        mimlys_core::action::ACTION_SCHEMA_VERSION,
    );
    assert_eq!(read(None), [current], "a test build reads as the current");
    assert_eq!(read(Some("0.9.0")), [(2, 2)]);
    assert_eq!(read(Some("0.8.0")), [(1, 2)]);
    assert_eq!(read(Some("0.7.1")), [(1, 1)]);
}

/// REQ-PERS-005: the start removes a blob file that no row names, and only that: a file whose
/// row exists, a file of another name, a directory and a link are left as they are.
#[test]
fn req_pers_005_the_sweep_removes_only_a_blob_file_without_a_row() {
    let dir = tempfile::tempdir().unwrap();
    let data = dir.path().join("data");
    let store = open(&data).unwrap();
    let fx = Fx::new();
    let task = fx.task();
    let kept = store.put_blob(task.task_id, b"kept", 1 << 20).unwrap();
    let blobs = data.join("blobs");
    // What a crash between the file and its row leaves: a file named as a blob id.
    let lost = mimlys_core::ids::BlobId::new(&fx.ids).to_string();
    std::fs::write(blobs.join(&lost), b"lost").unwrap();
    // What is not this program's to remove.
    std::fs::write(blobs.join("notes.txt"), b"mine").unwrap();
    std::fs::create_dir(blobs.join("a-directory")).unwrap();
    let a_dir_named_as_a_blob = mimlys_core::ids::BlobId::new(&fx.ids).to_string();
    std::fs::create_dir(blobs.join(&a_dir_named_as_a_blob)).unwrap();
    let swept = crate::recovery::recover_blob_files(&store).unwrap();
    assert_eq!(swept.removed, vec![lost.clone()], "{swept:?}");
    assert!(swept.failed.is_empty(), "{swept:?}");
    assert!(!blobs.join(&lost).exists());
    assert_eq!(store.get_blob(kept).unwrap(), b"kept");
    assert!(blobs.join("notes.txt").is_file());
    assert!(blobs.join("a-directory").is_dir());
    assert!(blobs.join(&a_dir_named_as_a_blob).is_dir());
    // A link named as a blob id is not followed and not removed (REQ-PERS-005); its target is left.
    #[cfg(unix)]
    {
        let target = dir.path().join("outside.txt");
        std::fs::write(&target, b"outside").unwrap();
        let linked = mimlys_core::ids::BlobId::new(&fx.ids).to_string();
        std::os::unix::fs::symlink(&target, blobs.join(&linked)).unwrap();
        let swept = crate::recovery::recover_blob_files(&store).unwrap();
        assert!(swept.removed.is_empty(), "{swept:?}");
        assert!(blobs.join(&linked).symlink_metadata().unwrap().is_symlink());
        assert_eq!(std::fs::read(&target).unwrap(), b"outside");
    }
    // Again: nothing more to do.
    assert!(
        crate::recovery::recover_blob_files(&store)
            .unwrap()
            .removed
            .is_empty()
    );
}

/// REQ-PERS-003 (handoff 019a-2): a person's verb that ends pending work is one transaction: the
/// approval it decides, the action it ends, the step it finishes, the task's new state and the
/// events, in order. A write that cannot hold, because an action is not terminal or is not in a
/// status that can end, writes nothing, and the approval stays pending.
#[test]
fn req_pers_003_a_verb_that_ends_pending_work_is_one_transaction() {
    use std::sync::atomic::Ordering::SeqCst;
    let dir = tempfile::tempdir().unwrap();
    let store = crate::sqlite::open(&dir.path().join("data")).unwrap();
    let fx = Fx::new();
    let (waiting, action) = sequence_with(&store, &fx, 3, true, true);
    let action = action.unwrap();
    let mut approval = store
        .load_pending_approval(waiting.task_id)
        .unwrap()
        .unwrap();
    approval
        .decide(
            UserDecision::Reject {
                note: None,
                halt: false,
            },
            Actor::Runtime,
            fx.now(),
        )
        .unwrap();
    let running = waiting
        .transition(TaskInput::UserDecided, fx.now())
        .unwrap();
    let rejected = action
        .transition(
            ActionInput::Reject(mimlys_core::rejection::RejectionCode::ApprovalRejected),
            fx.now(),
        )
        .unwrap();
    let mut step = store.load_steps(waiting.task_id).unwrap().remove(0);
    step.finish(StepOutcome::Rejected, fx.now());
    let events = |names: &[&str]| {
        names
            .iter()
            .map(|n| match *n {
                "decided" => fx.event(
                    &waiting,
                    Event::ApprovalDecided {
                        approval_id: approval.approval_id,
                        decision: ApprovalDecision::Rejected,
                    },
                ),
                _ => fx.event(&waiting, Event::StepStarted),
            })
            .collect::<Vec<_>>()
    };
    let all = |store: &crate::sqlite::Store| {
        (
            store
                .events_since(0, Some(waiting.task_id), 1_000)
                .unwrap()
                .len(),
            store
                .load_pending_approval(waiting.task_id)
                .unwrap()
                .is_some(),
            store.load_task(waiting.task_id).unwrap().unwrap().state,
        )
    };
    let (events_before, _, state_before) = all(&store);

    // An action that is not terminal is refused, and nothing is written.
    let n = store.transactions.load(SeqCst);
    assert!(matches!(
        store.record_work_ended(
            &running,
            std::slice::from_ref(&approval),
            std::slice::from_ref(&action),
            std::slice::from_ref(&step),
            &events(&["decided"]),
        ),
        Err(PersistenceError::Ordering { .. })
    ));
    // An action the store does not hold is refused, and the one the store does hold is not ended
    // either: the write is whole or nothing.
    let mut stranger = rejected.clone();
    stranger.action_id = mimlys_core::ids::ActionId::new(&fx.ids);
    assert!(
        store
            .record_work_ended(
                &running,
                std::slice::from_ref(&approval),
                &[rejected.clone(), stranger],
                std::slice::from_ref(&step),
                &events(&["decided"]),
            )
            .is_err()
    );
    assert_eq!(store.transactions.load(SeqCst), n, "nothing was committed");
    let (events_now, pending, state) = all(&store);
    assert_eq!(
        (events_now, pending, state),
        (events_before, true, state_before)
    );
    assert_eq!(
        store.load_actions(waiting.task_id).unwrap()[0]
            .status
            .name(),
        "waiting_approval"
    );

    // The verb: one transaction, every record and event.
    store
        .record_work_ended(
            &running,
            std::slice::from_ref(&approval),
            &[rejected],
            &[step],
            &events(&["decided", "finished"]),
        )
        .unwrap();
    assert_eq!(store.transactions.load(SeqCst) - n, 1);
    let (events_now, pending, state) = all(&store);
    assert_eq!(events_now - events_before, 2);
    assert!(!pending);
    assert_eq!(state, running.state);
    assert_eq!(
        store.load_actions(waiting.task_id).unwrap()[0]
            .status
            .name(),
        "rejected"
    );
    assert!(
        store.load_steps(waiting.task_id).unwrap()[0]
            .outcome
            .is_some()
    );
}

/// REQ-PERS-003: every write that carries the task commits all the events it is given in one
/// transaction, and a creation commits the task, its grants, its starting snapshot, its
/// workspace's state and its events in one.
#[test]
fn req_pers_003_a_write_with_several_events_is_one_transaction() {
    use std::sync::atomic::Ordering::SeqCst;
    let dir = tempfile::tempdir().unwrap();
    let store = crate::sqlite::open(&dir.path().join("data")).unwrap();
    let fx = Fx::new();
    let transactions = || store.transactions.load(SeqCst);
    let events_of = |task: &mimlys_core::task::Task| {
        store
            .events_since(0, Some(task.task_id), 1_000)
            .unwrap()
            .len()
    };

    // The creation: one transaction for the task, its grants, the snapshot, the state, the events.
    let task = fx.task();
    let base = base_of(&store, &fx, &task);
    let grant = mimlys_core::grant::Grant::issue(
        mimlys_core::ids::GrantId::new(&fx.ids),
        task.task_id,
        GrantKind::Tool {
            name: "read_file".into(),
        },
        Actor::Runtime,
        fx.now(),
        None,
    );
    let n = transactions();
    store
        .create_task(
            &task,
            &[grant],
            &base,
            &[],
            &[
                fx.event(
                    &task,
                    Event::TaskCreated {
                        plan_first: false,
                        effort: None,
                    },
                ),
                fx.event(&task, Event::WorkspaceMaterialized),
                fx.event(
                    &task,
                    Event::WorkspaceSnapshot {
                        snapshot_id: base.snapshot_id,
                        reason: mimlys_core::snapshot::SnapshotReason::Base,
                    },
                ),
            ],
        )
        .unwrap();
    assert_eq!(transactions() - n, 1, "a creation");
    assert_eq!(events_of(&task), 3);
    assert_eq!(
        store.load_snapshots(task.task_id).unwrap(),
        std::slice::from_ref(&base)
    );
    assert_eq!(store.load_grants(task.task_id).unwrap().len(), 1);
    assert_eq!(
        store.load_workspace_state(task.task_id).unwrap(),
        Some(mimlys_core::snapshot::WorkspaceState::Active)
    );
    // A snapshot that is another task's is refused, and nothing of the creation is written.
    let other = fx.task();
    let strange = base_of(&store, &fx, &task);
    let n = transactions();
    assert!(matches!(
        store.create_task(&other, &[], &strange, &[], &[]),
        Err(PersistenceError::Ordering { .. })
    ));
    assert_eq!(
        (transactions(), store.load_task(other.task_id).unwrap()),
        (n, None)
    );

    // A task's transition with its two events.
    let running = task
        .transition(
            TaskInput::Resume {
                extend: None,
                ceiling: mimlys_core::task::ExtensionCeiling {
                    max_steps: 200,
                    max_deadline: task.deadline,
                },
            },
            fx.now(),
        )
        .unwrap();
    let before = (transactions(), events_of(&task));
    store
        .record_task_transition(
            &running,
            &[
                fx.event(&task, Event::TaskPauseRequested),
                fx.event(&task, Event::TaskPauseRequested),
            ],
        )
        .unwrap();
    assert_eq!(
        (transactions() - before.0, events_of(&task) - before.1),
        (1, 2)
    );

    // A step's end with the state's change.
    let mut step = Step::start(StepId::new(&fx.ids), task.task_id, 0, fx.now());
    store
        .record_step_started(&step, &fx.event(&task, Event::StepStarted))
        .unwrap();
    step.finish(StepOutcome::Continued, fx.now());
    let before = (transactions(), events_of(&task));
    store
        .record_step_outcome(
            &step,
            &running,
            &[
                fx.event(
                    &task,
                    Event::StepFinished {
                        outcome: StepOutcome::Continued,
                    },
                ),
                fx.event(&task, Event::StepStarted),
            ],
        )
        .unwrap();
    assert_eq!(
        (transactions() - before.0, events_of(&task) - before.1),
        (1, 2)
    );

    // A question: the question, the step that asked, the task's wait, three events.
    let asking = Step::start(StepId::new(&fx.ids), task.task_id, 1, fx.now());
    let mut question = mimlys_core::question::Question::ask(
        mimlys_core::ids::QuestionId::new(&fx.ids),
        task.task_id,
        asking.step_id,
        "which?",
        fx.now(),
        None,
    );
    let waiting = running
        .transition(
            TaskInput::NeedsUser(PendingItem::Question {
                question_id: question.question_id,
            }),
            fx.now(),
        )
        .unwrap();
    assert_eq!(
        waiting.state,
        TaskState::WaitingUser {
            wait_kind: WaitKind::Question
        }
    );
    let before = (transactions(), events_of(&task));
    store
        .record_question(
            &asking,
            &waiting,
            &question,
            &[
                fx.event(&task, Event::StepStarted),
                fx.event(&task, Event::StepStarted),
                fx.event(&task, Event::StepStarted),
            ],
        )
        .unwrap();
    assert_eq!(
        (transactions() - before.0, events_of(&task) - before.1),
        (1, 3)
    );
    assert_eq!(store.load_steps(task.task_id).unwrap().len(), 2);
    assert!(store.load_pending_question(task.task_id).unwrap().is_some());

    // The answer, with the state's change.
    question.answer("this", Actor::Runtime, fx.now()).unwrap();
    let back = waiting
        .transition(TaskInput::UserDecided, fx.now())
        .unwrap();
    let before = (transactions(), events_of(&task));
    store
        .record_question_update(
            &back,
            &question,
            &[
                fx.event(&task, Event::StepStarted),
                fx.event(&task, Event::StepStarted),
            ],
        )
        .unwrap();
    assert_eq!(
        (transactions() - before.0, events_of(&task) - before.1),
        (1, 2)
    );
    assert_eq!(
        store.load_task(task.task_id).unwrap().unwrap().state,
        TaskState::Running
    );

    // The approval's request and decision, each with the state's change.
    let action = fx.action(&back, &step, EffectKind::WorkspaceWrite, true);
    let waiting_action = action
        .clone()
        .transition(ActionInput::RequireApproval, fx.now())
        .unwrap();
    let mut approval = ApprovalRequest::new(
        mimlys_core::ids::ApprovalId::new(&fx.ids),
        task.task_id,
        action.action_id,
        action.content().action_hash().clone(),
        hash_bytes(b"grants"),
        Rendered { lines: vec![] },
        None,
        fx.now(),
        None,
    );
    store
        .record_proposed(&step, &action, &fx.event(&task, Event::ActionProposed))
        .unwrap();
    let waiting = back
        .transition(
            TaskInput::NeedsUser(PendingItem::Approval {
                action_id: action.action_id,
            }),
            fx.now(),
        )
        .unwrap();
    let before = (transactions(), events_of(&task));
    store
        .record_approval_request(
            &waiting,
            &waiting_action,
            std::slice::from_ref(&approval),
            &[
                fx.event(&task, Event::StepStarted),
                fx.event(&task, Event::StepStarted),
            ],
        )
        .unwrap();
    assert_eq!(
        (transactions() - before.0, events_of(&task) - before.1),
        (1, 2)
    );
    approval
        .decide(
            UserDecision::Approve { note: None },
            Actor::Runtime,
            fx.now(),
        )
        .unwrap();
    let running = waiting
        .transition(TaskInput::UserDecided, fx.now())
        .unwrap();
    let before = (transactions(), events_of(&task));
    store
        .record_approval_decision(
            &running,
            &approval,
            &[
                fx.event(
                    &task,
                    Event::ApprovalDecided {
                        approval_id: approval.approval_id,
                        decision: ApprovalDecision::Approved,
                    },
                ),
                fx.event(&task, Event::StepStarted),
            ],
        )
        .unwrap();
    assert_eq!(
        (transactions() - before.0, events_of(&task) - before.1),
        (1, 2)
    );
    assert_eq!(
        store.load_task(task.task_id).unwrap().unwrap().state,
        TaskState::Running
    );
}
