//! The `Persistence` implementation (external design §16.2; REQ-PERS-003,
//! REQ-PERS-004, REQ-PERS-005): every method is one immediate transaction
//! that writes the record, enforces the write ordering against the stored
//! status, appends the event, and returns after the commit. Blobs are
//! written and fsynced before their rows.

use crate::crash;
use crate::sqlite::{Store, connection, io, restrict_file, storage};
use mimlys_core::action::{Action, ActionStatus, Execution};
use mimlys_core::approval::ApprovalRequest;
use mimlys_core::event::EventRecord;
use mimlys_core::grant::Grant;
use mimlys_core::ids::{ActionId, BlobId, RequestId, SnapshotId, TaskId};
use mimlys_core::newer::{RawRecord, Read, RecordKind, Stored};
use mimlys_core::observation::Observation;
use mimlys_core::question::Question;
use mimlys_core::rejection::Detail;
use mimlys_core::snapshot::{Promotion, SnapshotRecord, WorkspaceState};
use mimlys_core::spi::DeletedRows;
use mimlys_core::spi::{
    Persistence, PersistenceError, PersistenceRead, PositionedEvent, TaskSummary,
};
use mimlys_core::step::Step;
use mimlys_core::task::{PlanVersion, Task};
use rusqlite::{Transaction, TransactionBehavior, params};
use serde::Serialize;
use std::io::Write;

/// The version of every record type written by this runtime (REQ-MAIN-002).
pub const RECORD_VERSION: u32 = 1;

fn json<T: Serialize>(value: &T) -> Result<String, PersistenceError> {
    serde_json::to_string(value).map_err(|_| PersistenceError::Storage {
        detail: "serialize".into(),
    })
}

/// Reads a record for the runtime and the writers: the typed value, or the refusal that names a
/// word a newer release wrote (REQ-MAIN-006), or the damage. A word that is not known is never
/// taken for one that is.
fn parse<T: Stored>(text: String) -> Result<T, PersistenceError> {
    mimlys_core::newer::parse_strict(&text)
}

/// The SQL that lists a task's records of one kind as `(key, record)` text, in the order the
/// typed loads give them.
fn raw_sql(kind: RecordKind) -> &'static str {
    match kind {
        RecordKind::Task => "SELECT CAST(task_id AS TEXT), record FROM tasks WHERE task_id = ?1",
        RecordKind::Step => {
            "SELECT CAST(step_id AS TEXT), record FROM steps WHERE task_id = ?1 ORDER BY idx"
        }
        RecordKind::Action => {
            "SELECT CAST(action_id AS TEXT), record FROM actions WHERE task_id = ?1 ORDER BY created_at, rowid"
        }
        RecordKind::Execution => {
            "SELECT CAST(e.execution_id AS TEXT), e.record FROM executions e JOIN actions a ON a.action_id = e.action_id WHERE a.task_id = ?1 ORDER BY e.rowid"
        }
        RecordKind::Observation => {
            "SELECT CAST(o.observation_id AS TEXT), o.record FROM observations o JOIN actions a ON a.action_id = o.action_id WHERE a.task_id = ?1 ORDER BY o.rowid"
        }
        RecordKind::Approval => {
            "SELECT CAST(approval_id AS TEXT), record FROM approvals WHERE task_id = ?1 ORDER BY rowid"
        }
        RecordKind::Question => {
            "SELECT CAST(question_id AS TEXT), record FROM questions WHERE task_id = ?1 ORDER BY rowid"
        }
        RecordKind::Grant => {
            "SELECT CAST(grant_id AS TEXT), record FROM grants WHERE task_id = ?1 ORDER BY rowid"
        }
        RecordKind::Plan => {
            "SELECT CAST(version AS TEXT), record FROM plan_versions WHERE task_id = ?1 ORDER BY version"
        }
        RecordKind::Event => {
            "SELECT CAST(position AS TEXT), record FROM events WHERE task_id = ?1 ORDER BY position"
        }
        RecordKind::Snapshot => {
            "SELECT CAST(snapshot_id AS TEXT), record FROM snapshots WHERE task_id = ?1 ORDER BY created_at, rowid"
        }
        RecordKind::Promotion => {
            "SELECT CAST(promotion_id AS TEXT), record FROM promotions WHERE task_id = ?1 ORDER BY applied_at, rowid"
        }
    }
}

impl Store {
    /// Runs `body` in one immediate transaction with the crash point around the commit.
    fn transaction<R>(
        &self,
        point: &'static str,
        body: impl FnOnce(&Transaction<'_>) -> Result<R, PersistenceError>,
    ) -> Result<R, PersistenceError> {
        let mut conn = connection(&self.conn);
        mimlys_core::debug_seam::panic_at_when_armed("store_lock");
        mimlys_core::debug_seam::panic_at_when_armed_kind("store_lock", point);
        mimlys_core::debug_seam::panic_at_when_armed_after_answer("store_lock", point);
        if mimlys_core::debug_seam::reached_when_armed("store_open_transaction") {
            // A test seam (debug builds): a panic that leaves a transaction open on the connection.
            let _ = conn.execute_batch("BEGIN");
            panic!("store_open_transaction: a panic with a transaction left open");
        }
        let tx = conn
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(storage("begin"))?;
        let result = body(&tx)?;
        crash::maybe(point, "before");
        tx.commit().map_err(storage("commit"))?;
        #[cfg(test)]
        self.transactions
            .fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        crash::maybe(point, "after");
        Ok(result)
    }

    /// The action an earlier recovery pass of a task found `recovering` marked `unknown`: the one
    /// whose `action.finished` event follows the task's last entry into `recovering` (§16.3). A
    /// recovery that ended after the mark is finished from it, not from "no action in flight".
    pub(crate) fn load_marked_by_recovery(
        &self,
        task_id: TaskId,
    ) -> Result<Option<Action>, PersistenceError> {
        self.query_one(
            "SELECT a.record FROM actions a WHERE a.task_id = ?1 AND a.status = 'unknown'
               AND EXISTS (SELECT 1 FROM events e WHERE e.action_id = a.action_id
                 AND e.name = 'action.finished'
                 AND e.position > (SELECT COALESCE(MAX(position), 0) FROM events
                   WHERE task_id = ?1 AND name = 'task.state_changed'
                     AND json_extract(record, '$.to') = 'recovering'))
             ORDER BY a.rowid DESC",
            &[&task_id.to_string()],
        )
    }

    /// Whether `task.recovered` was recorded since the task's last entry into `recovering`.
    pub(crate) fn recovered_recorded(&self, task_id: TaskId) -> Result<bool, PersistenceError> {
        let conn = connection(&self.conn);
        conn.query_row(
            "SELECT EXISTS (SELECT 1 FROM events WHERE task_id = ?1 AND name = 'task.recovered'
               AND position > (SELECT COALESCE(MAX(position), 0) FROM events
                 WHERE task_id = ?1 AND name = 'task.state_changed'
                   AND json_extract(record, '$.to') = 'recovering'))",
            [task_id.to_string()],
            |row| row.get::<_, bool>(0),
        )
        .map_err(storage("query"))
    }
}

/// The first event of a task that a request's change wrote: the task's events through `events_task`
/// (task, position), then the request's id in the record. No new index (external design §4).
pub(crate) const EVENT_OF_REQUEST_IN_TASK: &str = "SELECT position, record FROM events \
     WHERE task_id = ?1 AND json_extract(record, '$.request_id') = ?2 \
     ORDER BY position LIMIT 1";

/// The creation a request made: for each task, its first event (the minimum position, through
/// `events_task`) is its `task.created`, and carries the request's id. Bounded by the tasks the
/// store holds, which `create_task`'s own scan of them costs already; no new index. `CROSS JOIN`
/// fixes the order (the tasks outside, their events inside): left to itself the planner scans
/// every event.
pub(crate) const EVENT_OF_REQUEST_CREATING: &str = "SELECT e.position, e.record \
     FROM tasks t CROSS JOIN events e ON e.task_id = t.task_id \
      AND e.position = (SELECT MIN(position) FROM events WHERE task_id = t.task_id) \
     WHERE e.name = 'task.created' AND json_extract(e.record, '$.request_id') = ?1 \
     LIMIT 1";

fn append_event(tx: &Transaction<'_>, event: &EventRecord) -> Result<(), PersistenceError> {
    tx.execute(
        "INSERT INTO events (event_id, at, name, task_id, step_id, action_id, record) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
        params![
            event.event_id.to_string(),
            event.at.to_rfc3339(),
            event.event.name(),
            event.task_id.map(|t| t.to_string()),
            event.step_id.map(|s| s.to_string()),
            event.action_id.map(|a| a.to_string()),
            json(event)?,
        ],
    )
    .map_err(storage("insert_event"))?;
    Ok(())
}

/// The events of one write, in order.
fn append_events(tx: &Transaction<'_>, events: &[EventRecord]) -> Result<(), PersistenceError> {
    for event in events {
        append_event(tx, event)?;
    }
    Ok(())
}

/// A snapshot's row, with one reference counted for each object its manifest holds
/// (REQ-WS-004, REQ-PERS-009): the files are durable before this runs.
fn insert_snapshot(
    tx: &Transaction<'_>,
    snapshot: &SnapshotRecord,
    objects: &[(mimlys_core::hash::Hash, u64)],
) -> Result<(), PersistenceError> {
    tx.execute(
        "INSERT INTO snapshots (snapshot_id, task_id, reason, manifest_hash, bytes, files, created_at, action_id, record, record_version) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
        params![
            snapshot.snapshot_id.to_string(),
            snapshot.task_id.to_string(),
            snapshot.reason.name(),
            snapshot.manifest_hash.as_str(),
            snapshot.bytes as i64,
            snapshot.files as i64,
            snapshot.created_at.to_rfc3339(),
            snapshot.action_id.map(|a| a.to_string()),
            json(snapshot)?,
            RECORD_VERSION,
        ],
    )
    .map_err(storage("insert_snapshot"))?;
    for (hash, size) in objects {
        tx.execute(
            "INSERT INTO objects (hash, size, refs) VALUES (?1, ?2, 1) ON CONFLICT(hash) DO UPDATE SET refs = refs + 1",
            params![hash.as_str(), *size as i64],
        )
        .map_err(storage("upsert_object"))?;
    }
    Ok(())
}

/// The workspace's lifecycle state (REQ-WS-009), stamped with the event's time when there is one.
fn upsert_workspace_state(
    tx: &Transaction<'_>,
    task_id: TaskId,
    state: WorkspaceState,
    event: Option<&EventRecord>,
) -> Result<(), PersistenceError> {
    let at = event.map(|e| e.at.to_rfc3339()).unwrap_or_else(|| {
        mimlys_core::clock::Instant::from_unix_millis(0)
            .map(|i| i.to_rfc3339())
            .unwrap_or_default()
    });
    tx.execute(
        "INSERT INTO workspaces (task_id, state, changed_at) VALUES (?1, ?2, ?3) ON CONFLICT(task_id) DO UPDATE SET state = excluded.state, changed_at = excluded.changed_at",
        params![task_id.to_string(), state.name(), at],
    )
    .map_err(storage("upsert_workspace"))?;
    Ok(())
}

fn upsert_task(tx: &Transaction<'_>, task: &Task) -> Result<(), PersistenceError> {
    tx.execute(
        "INSERT INTO tasks (task_id, state, goal, created_at, updated_at, policy_hash, decision_schema_version, runtime_version, record, record_version)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)
         ON CONFLICT (task_id) DO UPDATE SET state = excluded.state, updated_at = excluded.updated_at, record = excluded.record",
        params![
            task.task_id.to_string(),
            task.state.name(),
            task.goal,
            task.created_at.to_rfc3339(),
            task.updated_at.to_rfc3339(),
            task.versions.policy_hash.as_str(),
            task.versions.decision_schema_version,
            task.versions.runtime_version,
            json(task)?,
            RECORD_VERSION,
        ],
    )
    .map_err(storage("upsert_task"))?;
    Ok(())
}

fn upsert_step(tx: &Transaction<'_>, step: &Step) -> Result<(), PersistenceError> {
    tx.execute(
        "INSERT INTO steps (step_id, task_id, idx, outcome, record, record_version, rejection_detail) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)
         ON CONFLICT (step_id) DO UPDATE SET outcome = excluded.outcome, record = excluded.record,
             rejection_detail = COALESCE(excluded.rejection_detail, steps.rejection_detail)",
        params![
            step.step_id.to_string(),
            step.task_id.to_string(),
            step.index,
            step.outcome.and_then(|o| serde_json::to_value(o).ok().and_then(|v| v.as_str().map(str::to_owned))),
            json(step)?,
            RECORD_VERSION,
            step.rejection_detail.as_ref().map(json).transpose()?,
        ],
    )
    .map_err(storage("upsert_step"))?;
    Ok(())
}

fn upsert_action(tx: &Transaction<'_>, action: &Action) -> Result<(), PersistenceError> {
    tx.execute(
        "INSERT INTO actions (action_id, task_id, step_id, status, approval_required, action_hash, created_at, record, record_version)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)
         ON CONFLICT (action_id) DO UPDATE SET status = excluded.status, record = excluded.record",
        params![
            action.action_id.to_string(),
            action.task_id.to_string(),
            action.step_id.to_string(),
            action.status.name(),
            action.content().approval_required() as i64,
            action.content().action_hash().as_str(),
            action.created_at.to_rfc3339(),
            json(action)?,
            RECORD_VERSION,
        ],
    )
    .map_err(storage("upsert_action"))?;
    Ok(())
}

/// Enforces the write ordering: the stored status must be one of `allowed` (REQ-PERS-004).
fn expect_status(
    tx: &Transaction<'_>,
    action_id: ActionId,
    allowed: &[&str],
    line: &str,
) -> Result<(), PersistenceError> {
    let stored: Option<String> = tx
        .query_row(
            "SELECT status FROM actions WHERE action_id = ?1",
            [action_id.to_string()],
            |r| r.get(0),
        )
        .ok();
    match stored {
        Some(s) if allowed.contains(&s.as_str()) => Ok(()),
        Some(s) => Err(PersistenceError::Ordering {
            detail: format!("{line} requires status in {allowed:?}, found {s}"),
        }),
        None => Err(PersistenceError::Ordering {
            detail: format!("{line} requires a recorded action"),
        }),
    }
}

fn upsert_approval(
    tx: &Transaction<'_>,
    approval: &ApprovalRequest,
) -> Result<(), PersistenceError> {
    tx.execute(
        "INSERT INTO approvals (approval_id, task_id, action_id, status, action_hash, grant_set_hash, record, record_version)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)
         ON CONFLICT (approval_id) DO UPDATE SET status = excluded.status, record = excluded.record",
        params![
            approval.approval_id.to_string(),
            approval.task_id.to_string(),
            approval.action_id.to_string(),
            status_name(&approval.status)?,
            approval.action_hash.as_str(),
            approval.grant_set_hash.as_str(),
            json(approval)?,
            RECORD_VERSION,
        ],
    )
    .map_err(storage("upsert_approval"))?;
    Ok(())
}

fn status_name<T: Serialize>(value: &T) -> Result<String, PersistenceError> {
    serde_json::to_value(value)
        .ok()
        .and_then(|v| v.as_str().map(str::to_owned))
        .ok_or(PersistenceError::Storage {
            detail: "status_name".into(),
        })
}

/// The reading half of the store, written once for both handles: the
/// writer's [`Store`] and the read-only handle of `reader` (REQ-PERS-013).
/// Each needs `conn` and `data_dir` fields.
macro_rules! persistence_read {
    ($t:ty) => {
        impl $t {
            fn query<T: Stored>(
                &self,
                sql: &str,
                params: &[&dyn rusqlite::ToSql],
            ) -> Result<Vec<T>, PersistenceError> {
                let conn = connection(&self.conn);
                let mut stmt = conn.prepare(sql).map_err(storage("prepare"))?;
                let rows = stmt
                    .query_map(params, |r| r.get::<_, String>(0))
                    .map_err(storage("query"))?;
                let mut out = Vec::new();
                for row in rows {
                    out.push(parse(row.map_err(storage("row"))?)?);
                }
                Ok(out)
            }

            fn query_one<T: Stored>(
                &self,
                sql: &str,
                params: &[&dyn rusqlite::ToSql],
            ) -> Result<Option<T>, PersistenceError> {
                Ok(self.query::<T>(sql, params)?.into_iter().next())
            }
        }

    impl PersistenceRead for $t {
        fn load_task(&self, task_id: TaskId) -> Result<Option<Task>, PersistenceError> {
            self.query_one(
                "SELECT record FROM tasks WHERE task_id = ?1",
                &[&task_id.to_string()],
            )
        }

        fn list_tasks(&self) -> Result<Vec<TaskSummary>, PersistenceError> {
            let conn = connection(&self.conn);
            let mut stmt = conn
                .prepare("SELECT task_id, goal, state, created_at, updated_at, record FROM tasks ORDER BY created_at DESC")
                .map_err(storage("prepare"))?;
            let rows = stmt
                .query_map([], |r| {
                    Ok((
                        r.get::<_, String>(0)?,
                        r.get::<_, String>(1)?,
                        r.get::<_, String>(2)?,
                        r.get::<_, String>(3)?,
                        r.get::<_, String>(4)?,
                        r.get::<_, String>(5)?,
                    ))
                })
                .map_err(storage("query"))?;
            let mut out = Vec::new();
            for row in rows {
                let (id, goal, state, created, updated, record) = row.map_err(storage("row"))?;
                // The words of the record that this release does not know, from the record
                // itself: a listing survives a record it cannot read (a damaged one shows as it
                // always did, by its columns) and a newer one is marked (REQ-MAIN-006).
                let unknown = match Read::<Task>::parse(&record) {
                    Ok(Read::Newer(newer)) => newer.words,
                    _ => Vec::new(),
                };
                out.push(TaskSummary {
                    unknown,
                    task_id: TaskId::from_uuid(id.parse().map_err(|_| PersistenceError::Storage {
                        detail: "uuid".into(),
                    })?),
                    goal,
                    state,
                    created_at: mimlys_core::clock::Instant::parse(&created).map_err(|_| {
                        PersistenceError::Storage {
                            detail: "instant".into(),
                        }
                    })?,
                    updated_at: mimlys_core::clock::Instant::parse(&updated).map_err(|_| {
                        PersistenceError::Storage {
                            detail: "instant".into(),
                        }
                    })?,
                });
            }
            Ok(out)
        }

        fn tasks_in_state(&self, state: &str) -> Result<Vec<TaskId>, PersistenceError> {
            let conn = connection(&self.conn);
            let mut stmt = conn
                .prepare("SELECT task_id FROM tasks WHERE state = ?1 ORDER BY created_at")
                .map_err(storage("prepare"))?;
            let rows = stmt
                .query_map([state], |r| r.get::<_, String>(0))
                .map_err(storage("query"))?;
            let mut out = Vec::new();
            for row in rows {
                let id = row.map_err(storage("row"))?;
                out.push(TaskId::from_uuid(id.parse().map_err(|_| {
                    PersistenceError::Storage {
                        detail: "uuid".into(),
                    }
                })?));
            }
            Ok(out)
        }

        fn load_grants(&self, task_id: TaskId) -> Result<Vec<Grant>, PersistenceError> {
            self.query(
                "SELECT record FROM grants WHERE task_id = ?1 ORDER BY rowid",
                &[&task_id.to_string()],
            )
        }

        fn load_steps(&self, task_id: TaskId) -> Result<Vec<Step>, PersistenceError> {
            let conn = connection(&self.conn);
            let mut stmt = conn
                .prepare("SELECT record, rejection_detail FROM steps WHERE task_id = ?1 ORDER BY idx")
                .map_err(storage("prepare"))?;
            let rows = stmt
                .query_map([task_id.to_string()], |r| {
                    Ok((r.get::<_, String>(0)?, r.get::<_, Option<String>>(1)?))
                })
                .map_err(storage("query"))?;
            let mut out = Vec::new();
            for row in rows {
                let (record, detail) = row.map_err(storage("row"))?;
                let mut step: Step = parse(record)?;
                // A step recorded before schema version 3 has no detail: the code's hint is its feedback.
                if let (Some(code), Some(text)) = (step.rejection, detail) {
                    step.rejection_detail = serde_json::from_str::<serde_json::Value>(&text)
                        .ok()
                        .and_then(|value| Detail::from_value(code, &value));
                }
                out.push(step);
            }
            Ok(out)
        }

        fn load_actions(&self, task_id: TaskId) -> Result<Vec<Action>, PersistenceError> {
            self.query(
                "SELECT record FROM actions WHERE task_id = ?1 ORDER BY created_at, rowid",
                &[&task_id.to_string()],
            )
        }

        fn load_running_action(&self, task_id: TaskId) -> Result<Option<Action>, PersistenceError> {
            self.query_one("SELECT record FROM actions WHERE task_id = ?1 AND status = 'running' ORDER BY rowid DESC", &[&task_id.to_string()])
        }

        fn load_observations(&self, task_id: TaskId) -> Result<Vec<Observation>, PersistenceError> {
            self.query(
                "SELECT o.record FROM observations o JOIN actions a ON a.action_id = o.action_id WHERE a.task_id = ?1 ORDER BY o.rowid",
                &[&task_id.to_string()],
            )
        }

        fn load_executions(&self, action_id: ActionId) -> Result<Vec<Execution>, PersistenceError> {
            self.query(
                "SELECT record FROM executions WHERE action_id = ?1 ORDER BY attempt",
                &[&action_id.to_string()],
            )
        }

        fn load_approvals(&self, task_id: TaskId) -> Result<Vec<ApprovalRequest>, PersistenceError> {
            self.query(
                "SELECT record FROM approvals WHERE task_id = ?1 ORDER BY rowid",
                &[&task_id.to_string()],
            )
        }

        fn load_pending_approval(
            &self,
            task_id: TaskId,
        ) -> Result<Option<ApprovalRequest>, PersistenceError> {
            self.query_one(
                "SELECT record FROM approvals WHERE task_id = ?1 AND status IN ('pending', 'approved') ORDER BY rowid DESC",
                &[&task_id.to_string()],
            )
        }

        fn load_pending_question(&self, task_id: TaskId) -> Result<Option<Question>, PersistenceError> {
            self.query_one("SELECT record FROM questions WHERE task_id = ?1 AND status = 'pending' ORDER BY rowid DESC", &[&task_id.to_string()])
        }

        fn load_questions(&self, task_id: TaskId) -> Result<Vec<Question>, PersistenceError> {
            self.query(
                "SELECT record FROM questions WHERE task_id = ?1 ORDER BY rowid",
                &[&task_id.to_string()],
            )
        }

        fn load_plan(&self, task_id: TaskId) -> Result<Option<PlanVersion>, PersistenceError> {
            self.query_one(
                "SELECT record FROM plan_versions WHERE task_id = ?1 ORDER BY version DESC",
                &[&task_id.to_string()],
            )
        }

        fn load_plans(&self, task_id: TaskId) -> Result<Vec<PlanVersion>, PersistenceError> {
            self.query(
                "SELECT record FROM plan_versions WHERE task_id = ?1 ORDER BY version",
                &[&task_id.to_string()],
            )
        }

        fn events_since(
            &self,
            position: u64,
            task_id: Option<TaskId>,
            limit: usize,
        ) -> Result<Vec<PositionedEvent>, PersistenceError> {
            let conn = connection(&self.conn);
            let mut stmt = conn
                .prepare("SELECT position, record FROM events WHERE position > ?1 AND (?2 IS NULL OR task_id = ?2) ORDER BY position LIMIT ?3")
                .map_err(storage("prepare"))?;
            let rows = stmt
                .query_map(
                    params![
                        position as i64,
                        task_id.map(|t| t.to_string()),
                        limit as i64
                    ],
                    |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?)),
                )
                .map_err(storage("query"))?;
            let mut out = Vec::new();
            for row in rows {
                let (position, record) = row.map_err(storage("row"))?;
                out.push(PositionedEvent {
                    position: position as u64,
                    record: parse(record)?,
                });
            }
            Ok(out)
        }

        fn event_of_request(
            &self,
            task_id: Option<TaskId>,
            request_id: RequestId,
        ) -> Result<Option<PositionedEvent>, PersistenceError> {
            let conn = connection(&self.conn);
            let (sql, task) = match task_id {
                Some(task) => (EVENT_OF_REQUEST_IN_TASK, Some(task.to_string())),
                None => (EVENT_OF_REQUEST_CREATING, None),
            };
            let mut stmt = conn.prepare(sql).map_err(storage("prepare"))?;
            let found = match &task {
                Some(task) => stmt.query_row(params![task, request_id.to_string()], |r| {
                    Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?))
                }),
                None => stmt.query_row(params![request_id.to_string()], |r| {
                    Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?))
                }),
            };
            match found {
                Ok((position, record)) => Ok(Some(PositionedEvent {
                    position: position as u64,
                    record: parse(record)?,
                })),
                Err(rusqlite::Error::QueryReturnedNoRows) => Ok(None),
                Err(e) => Err(storage("query")(e)),
            }
        }

        fn read_events_since(
            &self,
            position: u64,
            task_id: Option<TaskId>,
            limit: usize,
        ) -> Result<Vec<mimlys_core::spi::PositionedRead>, PersistenceError> {
            let conn = connection(&self.conn);
            let mut stmt = conn
                .prepare("SELECT position, record FROM events WHERE position > ?1 AND (?2 IS NULL OR task_id = ?2) ORDER BY position LIMIT ?3")
                .map_err(storage("prepare"))?;
            let rows = stmt
                .query_map(
                    params![
                        position as i64,
                        task_id.map(|t| t.to_string()),
                        limit as i64
                    ],
                    |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?)),
                )
                .map_err(storage("query"))?;
            let mut out = Vec::new();
            for row in rows {
                let (position, record) = row.map_err(storage("row"))?;
                out.push(mimlys_core::spi::PositionedRead {
                    position: position as u64,
                    record: Read::parse(&record)?,
                });
            }
            Ok(out)
        }

        fn raw_records(
            &self,
            kind: RecordKind,
            task_id: TaskId,
        ) -> Result<Vec<RawRecord>, PersistenceError> {
            let conn = connection(&self.conn);
            let mut stmt = conn.prepare(raw_sql(kind)).map_err(storage("prepare"))?;
            let rows = stmt
                .query_map([task_id.to_string()], |r| {
                    Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?))
                })
                .map_err(storage("query"))?;
            let mut out = Vec::new();
            for row in rows {
                let (key, text) = row.map_err(storage("row"))?;
                out.push(RawRecord { kind, key, text });
            }
            Ok(out)
        }

        fn metrics(
            &self,
            task_id: Option<TaskId>,
        ) -> Result<mimlys_core::spi::Metrics, PersistenceError> {
            crate::metrics::metrics(&self.conn, task_id)
        }

        fn load_snapshots(&self, task_id: TaskId) -> Result<Vec<SnapshotRecord>, PersistenceError> {
            self.query(
                "SELECT record FROM snapshots WHERE task_id = ?1 ORDER BY created_at, rowid",
                &[&task_id.to_string()],
            )
        }

        fn load_snapshot(
            &self,
            snapshot_id: SnapshotId,
        ) -> Result<Option<SnapshotRecord>, PersistenceError> {
            self.query_one(
                "SELECT record FROM snapshots WHERE snapshot_id = ?1",
                &[&snapshot_id.to_string()],
            )
        }

        fn load_workspace_state(
            &self,
            task_id: TaskId,
        ) -> Result<Option<WorkspaceState>, PersistenceError> {
            let conn = connection(&self.conn);
            let state: Option<String> = conn
                .query_row(
                    "SELECT state FROM workspaces WHERE task_id = ?1",
                    params![task_id.to_string()],
                    |r| r.get(0),
                )
                .ok();
            match state.as_deref() {
                None => Ok(None),
                Some("allocated") => Ok(Some(WorkspaceState::Allocated)),
                Some("active") => Ok(Some(WorkspaceState::Active)),
                Some("deleted") => Ok(Some(WorkspaceState::Deleted)),
                // A state a newer release wrote is no state of this one: it is named, never
                // read as "no workspace" (REQ-MAIN-006).
                Some(other) => Err(PersistenceError::NewerRecord {
                    record: "workspace".into(),
                    field: "state".into(),
                    word: other.to_owned(),
                }),
            }
        }

        fn load_promotions(&self, task_id: TaskId) -> Result<Vec<Promotion>, PersistenceError> {
            self.query(
                "SELECT record FROM promotions WHERE task_id = ?1 ORDER BY applied_at, rowid",
                &[&task_id.to_string()],
            )
        }

        fn promotions_applying(&self) -> Result<Vec<Promotion>, PersistenceError> {
            // A promotion a newer release wrote is not returned: the start leaves it as it is
            // (REQ-MAIN-006); only that release knows what restoring it means.
            let conn = connection(&self.conn);
            let mut stmt = conn
                .prepare("SELECT record FROM promotions WHERE state = 'applying' ORDER BY applied_at, rowid")
                .map_err(storage("prepare"))?;
            let rows = stmt
                .query_map([], |r| r.get::<_, String>(0))
                .map_err(storage("query"))?;
            let mut out = Vec::new();
            for row in rows {
                if let Read::Known(promotion) = Read::<Promotion>::parse(&row.map_err(storage("row"))?)? {
                    out.push(promotion);
                }
            }
            Ok(out)
        }

        fn object_references(
            &self,
            hashes: &[mimlys_core::hash::Hash],
        ) -> Result<Vec<(mimlys_core::hash::Hash, u64, u64)>, PersistenceError> {
            let conn = connection(&self.conn);
            let mut stmt = conn
                .prepare("SELECT size, refs FROM objects WHERE hash = ?1")
                .map_err(storage("prepare"))?;
            let mut out = Vec::new();
            for hash in hashes {
                if let Ok((size, refs)) = stmt.query_row(params![hash.as_str()], |r| {
                    Ok((r.get::<_, i64>(0)?, r.get::<_, i64>(1)?))
                }) {
                    out.push((hash.clone(), size as u64, refs as u64));
                }
            }
            Ok(out)
        }

        fn blob_bytes(&self, task_id: TaskId) -> Result<u64, PersistenceError> {
            let conn = connection(&self.conn);
            let total: i64 = conn
                .query_row(
                    "SELECT coalesce(sum(size), 0) FROM blobs WHERE task_id = ?1",
                    params![task_id.to_string()],
                    |r| r.get(0),
                )
                .map_err(storage("blob_bytes"))?;
            Ok(total as u64)
        }

        fn get_blob(&self, blob_id: BlobId) -> Result<Vec<u8>, PersistenceError> {
            let exists: i64 = {
                let conn = connection(&self.conn);
                conn.query_row(
                    "SELECT count(*) FROM blobs WHERE blob_id = ?1",
                    [blob_id.to_string()],
                    |r| r.get(0),
                )
                .map_err(storage("query"))?
            };
            if exists == 0 {
                return Err(PersistenceError::NotFound {
                    what: "blob".into(),
                });
            }
            std::fs::read(self.data_dir.join("blobs").join(blob_id.to_string()))
                .map_err(io("blob_read"))
        }
    }
    };
}

persistence_read!(Store);
persistence_read!(crate::reader::ReadStore);

impl Persistence for Store {
    fn release(&self) -> Result<(), PersistenceError> {
        self.release_the_lock()
    }

    fn create_task(
        &self,
        task: &Task,
        grants: &[Grant],
        snapshot: &SnapshotRecord,
        objects: &[(mimlys_core::hash::Hash, u64)],
        events: &[EventRecord],
    ) -> Result<(), PersistenceError> {
        if snapshot.task_id != task.task_id {
            return Err(PersistenceError::Ordering {
                detail: "a creation's snapshot is the task's own".into(),
            });
        }
        // One transaction, whole or absent (REQ-PERS-003): the task's row, its grants, the row of
        // the snapshot it starts from, the workspace's state and the events, in order.
        self.transaction("create_task", |tx| {
            upsert_task(tx, task)?;
            // A test seam (debug builds): a panic inside a write, after its first statement.
            mimlys_core::debug_seam::panic_at_when_armed("store_write");
            for grant in grants {
                insert_grant(tx, grant)?;
            }
            insert_snapshot(tx, snapshot, objects)?;
            upsert_workspace_state(tx, task.task_id, WorkspaceState::Active, None)?;
            append_events(tx, events)
        })
    }

    fn record_task_transition(
        &self,
        task: &Task,
        events: &[EventRecord],
    ) -> Result<(), PersistenceError> {
        self.transaction("task_transition", |tx| {
            upsert_task(tx, task)?;
            append_events(tx, events)
        })
    }

    fn record_step_started(
        &self,
        step: &Step,
        event: &EventRecord,
    ) -> Result<(), PersistenceError> {
        self.transaction("step_started", |tx| {
            upsert_step(tx, step)?;
            append_event(tx, event)
        })
    }

    fn record_step_model(&self, step: &Step, event: &EventRecord) -> Result<(), PersistenceError> {
        self.transaction("step_model", |tx| {
            upsert_step(tx, step)?;
            append_event(tx, event)
        })
    }

    fn record_proposed(
        &self,
        step: &Step,
        action: &Action,
        event: &EventRecord,
    ) -> Result<(), PersistenceError> {
        if action.status != ActionStatus::Proposed {
            return Err(PersistenceError::Ordering {
                detail: "proposed requires status proposed".into(),
            });
        }
        self.transaction("proposed", |tx| {
            upsert_step(tx, step)?;
            upsert_action(tx, action)?;
            append_event(tx, event)
        })
    }

    fn record_validation(
        &self,
        step: &Step,
        action: Option<&Action>,
        event: &EventRecord,
    ) -> Result<(), PersistenceError> {
        self.transaction("validation", |tx| {
            upsert_step(tx, step)?;
            if let Some(action) = action {
                expect_status(tx, action.action_id, &["proposed"], "validation")?;
                upsert_action(tx, action)?;
            }
            append_event(tx, event)
        })
    }

    fn record_approval_request(
        &self,
        task: &Task,
        action: &Action,
        approvals: &[ApprovalRequest],
        events: &[EventRecord],
    ) -> Result<(), PersistenceError> {
        self.transaction("approval_request", |tx| {
            expect_status(
                tx,
                action.action_id,
                &["proposed", "waiting_approval"],
                "approval_request",
            )?;
            upsert_action(tx, action)?;
            for approval in approvals {
                upsert_approval(tx, approval)?;
            }
            upsert_task(tx, task)?;
            append_events(tx, events)
        })
    }

    fn record_approval_decision(
        &self,
        task: &Task,
        approval: &ApprovalRequest,
        events: &[EventRecord],
    ) -> Result<(), PersistenceError> {
        self.transaction("approval_decision", |tx| {
            upsert_approval(tx, approval)?;
            upsert_task(tx, task)?;
            append_events(tx, events)
        })
    }

    fn record_authorized(
        &self,
        action: &Action,
        consumed: Option<&ApprovalRequest>,
        event: &EventRecord,
    ) -> Result<(), PersistenceError> {
        self.transaction("authorized", |tx| {
            expect_status(
                tx,
                action.action_id,
                &["proposed", "waiting_approval", "failed"],
                "authorized",
            )?;
            upsert_action(tx, action)?;
            if let Some(approval) = consumed {
                upsert_approval(tx, approval)?;
            }
            append_event(tx, event)
        })
    }

    fn record_running(&self, action: &Action, event: &EventRecord) -> Result<(), PersistenceError> {
        self.transaction("running", |tx| {
            expect_status(tx, action.action_id, &["authorized"], "running")?;
            upsert_action(tx, action)?;
            append_event(tx, event)
        })
    }

    fn record_execution(
        &self,
        execution: &Execution,
        observation: &Observation,
        event: &EventRecord,
    ) -> Result<(), PersistenceError> {
        self.transaction("execution", |tx| {
            expect_status(tx, execution.action_id, &["running"], "execution")?;
            tx.execute(
                "INSERT INTO executions (execution_id, action_id, attempt, termination, record, record_version) VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                params![
                    execution.execution_id.to_string(),
                    execution.action_id.to_string(),
                    execution.attempt,
                    serde_json::to_value(&execution.termination).ok().and_then(|v| v["termination"].as_str().map(str::to_owned)),
                    json(execution)?,
                    RECORD_VERSION,
                ],
            )
            .map_err(storage("insert_execution"))?;
            tx.execute(
                "INSERT INTO observations (observation_id, action_id, created_at, record, record_version) VALUES (?1, ?2, ?3, ?4, ?5)",
                params![
                    observation.observation_id.to_string(),
                    observation.action_id.to_string(),
                    observation.created_at.to_rfc3339(),
                    json(observation)?,
                    RECORD_VERSION,
                ],
            )
            .map_err(storage("insert_observation"))?;
            append_event(tx, event)
        })
    }

    fn record_not_started(
        &self,
        action: &Action,
        observation: &Observation,
        event: &EventRecord,
    ) -> Result<(), PersistenceError> {
        if action.status != ActionStatus::Cancelled {
            return Err(PersistenceError::Ordering {
                detail: "not_started requires the status cancelled".into(),
            });
        }
        self.transaction("not_started", |tx| {
            expect_status(tx, action.action_id, &["authorized", "running"], "not_started")?;
            upsert_action(tx, action)?;
            tx.execute(
                "INSERT INTO observations (observation_id, action_id, created_at, record, record_version) VALUES (?1, ?2, ?3, ?4, ?5)",
                params![
                    observation.observation_id.to_string(),
                    observation.action_id.to_string(),
                    observation.created_at.to_rfc3339(),
                    json(observation)?,
                    RECORD_VERSION,
                ],
            )
            .map_err(storage("insert_observation"))?;
            append_event(tx, event)
        })
    }

    fn record_action_terminal(
        &self,
        action: &Action,
        event: &EventRecord,
    ) -> Result<(), PersistenceError> {
        if !action.status.is_terminal() {
            return Err(PersistenceError::Ordering {
                detail: "action_terminal requires a terminal status".into(),
            });
        }
        self.transaction("action_terminal", |tx| {
            let allowed: &[&str] = match action.status {
                ActionStatus::Rejected { .. } => &["proposed", "waiting_approval"],
                ActionStatus::Cancelled => {
                    &["proposed", "waiting_approval", "authorized", "running"]
                }
                _ => &["running"],
            };
            expect_status(tx, action.action_id, allowed, "action_terminal")?;
            upsert_action(tx, action)?;
            append_event(tx, event)
        })
    }

    fn record_step_outcome(
        &self,
        step: &Step,
        task: &Task,
        events: &[EventRecord],
    ) -> Result<(), PersistenceError> {
        self.transaction("step_outcome", |tx| {
            upsert_step(tx, step)?;
            upsert_task(tx, task)?;
            append_events(tx, events)
        })
    }

    fn record_work_ended(
        &self,
        task: &Task,
        approvals: &[ApprovalRequest],
        actions: &[Action],
        steps: &[Step],
        events: &[EventRecord],
    ) -> Result<(), PersistenceError> {
        if actions.iter().any(|a| !a.status.is_terminal()) {
            return Err(PersistenceError::Ordering {
                detail: "work_ended requires a terminal status".into(),
            });
        }
        // One transaction (REQ-PERS-003; handoff 019a-2): what a person's verb decides, the
        // actions and steps it ends, the task's new state and every event, or none of them.
        self.transaction("work_ended", |tx| {
            for action in actions {
                let allowed: &[&str] = match action.status {
                    ActionStatus::Rejected { .. } => &["proposed", "waiting_approval"],
                    ActionStatus::Cancelled => {
                        &["proposed", "waiting_approval", "authorized", "running"]
                    }
                    _ => &["running"],
                };
                expect_status(tx, action.action_id, allowed, "work_ended")?;
            }
            for approval in approvals {
                upsert_approval(tx, approval)?;
            }
            for action in actions {
                upsert_action(tx, action)?;
            }
            for step in steps {
                upsert_step(tx, step)?;
            }
            upsert_task(tx, task)?;
            append_events(tx, events)
        })
    }

    fn record_question(
        &self,
        step: &Step,
        task: &Task,
        question: &Question,
        events: &[EventRecord],
    ) -> Result<(), PersistenceError> {
        self.transaction("question", |tx| {
            upsert_step(tx, step)?;
            upsert_question(tx, question)?;
            upsert_task(tx, task)?;
            append_events(tx, events)
        })
    }

    fn record_question_update(
        &self,
        task: &Task,
        question: &Question,
        events: &[EventRecord],
    ) -> Result<(), PersistenceError> {
        self.transaction("question_update", |tx| {
            upsert_question(tx, question)?;
            upsert_task(tx, task)?;
            append_events(tx, events)
        })
    }

    fn record_grant(&self, grant: &Grant, event: &EventRecord) -> Result<(), PersistenceError> {
        self.transaction("task_transition", |tx| {
            insert_grant(tx, grant)?;
            append_event(tx, event)
        })
    }

    fn record_grant_status(
        &self,
        grant: &Grant,
        event: &EventRecord,
    ) -> Result<(), PersistenceError> {
        self.transaction("task_transition", |tx| {
            tx.execute(
                "UPDATE grants SET status = ?2, record = ?3 WHERE grant_id = ?1",
                params![
                    grant.grant_id.to_string(),
                    status_name(&grant.status)?,
                    json(grant)?
                ],
            )
            .map_err(storage("update_grant"))?;
            append_event(tx, event)
        })
    }

    fn record_plan(&self, plan: &PlanVersion, event: &EventRecord) -> Result<(), PersistenceError> {
        self.transaction("task_transition", |tx| {
            tx.execute(
                "INSERT INTO plan_versions (task_id, version, record) VALUES (?1, ?2, ?3)",
                params![plan.task_id.to_string(), plan.version, json(plan)?],
            )
            .map_err(storage("insert_plan"))?;
            append_event(tx, event)
        })
    }

    fn record_plan_step(
        &self,
        step: &Step,
        task: &Task,
        plan: Option<&PlanVersion>,
        events: &[EventRecord],
    ) -> Result<(), PersistenceError> {
        self.transaction("task_transition", |tx| {
            if let Some(plan) = plan {
                tx.execute(
                    "INSERT INTO plan_versions (task_id, version, record) VALUES (?1, ?2, ?3)",
                    params![plan.task_id.to_string(), plan.version, json(plan)?],
                )
                .map_err(storage("insert_plan"))?;
            }
            upsert_step(tx, step)?;
            upsert_task(tx, task)?;
            for event in events {
                append_event(tx, event)?;
            }
            Ok(())
        })
    }

    fn put_blob(
        &self,
        task_id: TaskId,
        bytes: &[u8],
        max_bytes: usize,
    ) -> Result<BlobId, PersistenceError> {
        if bytes.len() > max_bytes {
            return Err(PersistenceError::Storage {
                detail: "blob_too_large".into(),
            });
        }
        let blob_id = BlobId::from_uuid(uuid_v7_for_blob());
        let path = self.data_dir.join("blobs").join(blob_id.to_string());
        {
            let mut file = std::fs::OpenOptions::new()
                .create_new(true)
                .write(true)
                .open(&path)
                .map_err(io("blob_create"))?;
            file.write_all(bytes).map_err(io("blob_write"))?;
            file.sync_all().map_err(io("blob_sync"))?;
        }
        restrict_file(&path)?;
        sync_dir(&self.data_dir.join("blobs"))?;
        crash::maybe("blob", "file");
        let created_at = mimlys_core::clock::Clock::now(&mimlys_core::clock::SystemClock);
        self.transaction("blob", |tx| {
            tx.execute(
                "INSERT INTO blobs (blob_id, task_id, size, created_at) VALUES (?1, ?2, ?3, ?4)",
                params![
                    blob_id.to_string(),
                    task_id.to_string(),
                    bytes.len() as i64,
                    created_at.to_rfc3339()
                ],
            )
            .map_err(storage("insert_blob"))?;
            Ok(())
        })?;
        Ok(blob_id)
    }

    fn record_snapshot(
        &self,
        snapshot: &SnapshotRecord,
        objects: &[(mimlys_core::hash::Hash, u64)],
        event: &EventRecord,
    ) -> Result<(), PersistenceError> {
        self.transaction("snapshot", |tx| {
            insert_snapshot(tx, snapshot, objects)?;
            append_event(tx, event)
        })
    }

    fn record_workspace_state(
        &self,
        task_id: TaskId,
        state: WorkspaceState,
        event: Option<&EventRecord>,
    ) -> Result<(), PersistenceError> {
        self.transaction("workspace_state", |tx| {
            upsert_workspace_state(tx, task_id, state, event)?;
            match event {
                Some(e) => append_event(tx, e),
                None => Ok(()),
            }
        })
    }

    fn record_promotion(
        &self,
        promotion: &Promotion,
        event: &EventRecord,
    ) -> Result<(), PersistenceError> {
        self.transaction("promotion", |tx| {
            tx.execute(
                "INSERT INTO promotions (promotion_id, task_id, backup_snapshot_id, applied_at, record, record_version, state) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7) ON CONFLICT(promotion_id) DO UPDATE SET record = excluded.record, state = excluded.state, applied_at = excluded.applied_at",
                params![
                    promotion.promotion_id.to_string(),
                    promotion.task_id.to_string(),
                    promotion.backup_snapshot.to_string(),
                    promotion.applied_at.to_rfc3339(),
                    json(promotion)?,
                    RECORD_VERSION,
                    promotion.state.name(),
                ],
            )
            .map_err(storage("upsert_promotion"))?;
            append_event(tx, event)
        })
    }

    fn delete_task_data(
        &self,
        task_id: TaskId,
        audit: bool,
        event: &EventRecord,
    ) -> Result<DeletedRows, PersistenceError> {
        let files = crate::snapshots::SnapshotFiles::open(&self.data_dir)?;
        let snapshots = self.load_snapshots(task_id)?;
        // The objects each manifest references, counted once per manifest (REQ-PERS-009).
        let mut releases: std::collections::BTreeMap<mimlys_core::hash::Hash, u64> =
            std::collections::BTreeMap::new();
        for s in &snapshots {
            if let Ok(manifest) = files.read_manifest(s.snapshot_id, &s.manifest_hash) {
                for hash in manifest.objects().keys() {
                    *releases.entry(hash.clone()).or_default() += 1;
                }
            }
        }
        let id = task_id.to_string();
        // The files this deletion is to remove are journaled, fsynced, before any row goes: a
        // crash or a failed removal is finished by the next start (handoff 006b).
        let planned = self.planned_deletion(task_id, &snapshots, &releases)?;
        files.begin_deletion(task_id, &planned)?;
        let committed = self.transaction("delete", |tx| {
            let mut out = DeletedRows::default();
            for s in &snapshots {
                out.snapshots.push(s.snapshot_id);
            }
            for (hash, n) in &releases {
                tx.execute(
                    "UPDATE objects SET refs = max(refs - ?2, 0) WHERE hash = ?1",
                    params![hash.as_str(), *n as i64],
                )
                .map_err(storage("release_object"))?;
                let refs: i64 = tx
                    .query_row("SELECT refs FROM objects WHERE hash = ?1", params![hash.as_str()], |r| r.get(0))
                    .map_err(storage("object_refs"))?;
                if refs == 0 {
                    tx.execute("DELETE FROM objects WHERE hash = ?1", params![hash.as_str()])
                        .map_err(storage("delete_object"))?;
                    out.objects_at_zero.push(hash.clone());
                }
            }
            tx.execute("DELETE FROM promotions WHERE task_id = ?1", params![id])
                .map_err(storage("delete_promotions"))?;
            tx.execute("DELETE FROM snapshots WHERE task_id = ?1", params![id])
                .map_err(storage("delete_snapshots"))?;
            let mut stmt = tx
                .prepare("SELECT blob_id FROM blobs WHERE task_id = ?1")
                .map_err(storage("prepare"))?;
            for row in stmt.query_map(params![id], |r| r.get::<_, String>(0)).map_err(storage("query"))? {
                if let Ok(uuid) = uuid::Uuid::parse_str(&row.map_err(storage("row"))?) {
                    out.blobs.push(BlobId::from_uuid(uuid));
                }
            }
            drop(stmt);
            tx.execute("DELETE FROM blobs WHERE task_id = ?1", params![id])
                .map_err(storage("delete_blobs"))?;
            if audit {
                for table in ["observations", "executions"] {
                    tx.execute(
                        &format!("DELETE FROM {table} WHERE action_id IN (SELECT action_id FROM actions WHERE task_id = ?1)"),
                        params![id],
                    )
                    .map_err(storage("delete_rows"))?;
                }
                for table in ["approvals", "questions", "actions", "steps", "grants", "plan_versions", "events", "workspaces"] {
                    tx.execute(&format!("DELETE FROM {table} WHERE task_id = ?1"), params![id])
                        .map_err(storage("delete_rows"))?;
                }
                tx.execute("DELETE FROM tasks WHERE task_id = ?1", params![id])
                    .map_err(storage("delete_task"))?;
            } else {
                tx.execute(
                    "INSERT INTO workspaces (task_id, state, changed_at) VALUES (?1, 'deleted', ?2) ON CONFLICT(task_id) DO UPDATE SET state = 'deleted', changed_at = excluded.changed_at",
                    params![id, event.at.to_rfc3339()],
                )
                .map_err(storage("upsert_workspace"))?;
                append_event(tx, event)?;
            }
            Ok(out)
        });
        match committed {
            Ok(out) => {
                debug_assert_eq!(out, planned, "the journal lists what the deletion released");
                Ok(out)
            }
            Err(e) => {
                // Nothing was committed: nothing is to be removed.
                files.finish_deletion(task_id)?;
                Err(e)
            }
        }
    }

    fn append_event(&self, event: &EventRecord) -> Result<(), PersistenceError> {
        self.transaction("event", |tx| append_event(tx, event))
    }
}

impl Store {
    /// What a deletion of the task releases, read before it commits: the snapshots, the objects
    /// whose last reference it holds, and the blobs.
    fn planned_deletion(
        &self,
        task_id: TaskId,
        snapshots: &[SnapshotRecord],
        releases: &std::collections::BTreeMap<mimlys_core::hash::Hash, u64>,
    ) -> Result<DeletedRows, PersistenceError> {
        let conn = connection(&self.conn);
        let mut out = DeletedRows {
            snapshots: snapshots.iter().map(|s| s.snapshot_id).collect(),
            ..DeletedRows::default()
        };
        for (hash, n) in releases {
            let refs: i64 = conn
                .query_row(
                    "SELECT refs FROM objects WHERE hash = ?1",
                    params![hash.as_str()],
                    |r| r.get(0),
                )
                .map_err(storage("object_refs"))?;
            if refs <= *n as i64 {
                out.objects_at_zero.push(hash.clone());
            }
        }
        let mut stmt = conn
            .prepare("SELECT blob_id FROM blobs WHERE task_id = ?1")
            .map_err(storage("prepare"))?;
        let rows = stmt
            .query_map(params![task_id.to_string()], |r| r.get::<_, String>(0))
            .map_err(storage("query"))?;
        for row in rows {
            if let Ok(uuid) = uuid::Uuid::parse_str(&row.map_err(storage("row"))?) {
                out.blobs.push(BlobId::from_uuid(uuid));
            }
        }
        Ok(out)
    }
}

fn insert_grant(tx: &Transaction<'_>, grant: &Grant) -> Result<(), PersistenceError> {
    tx.execute(
        "INSERT INTO grants (grant_id, task_id, status, record, record_version) VALUES (?1, ?2, ?3, ?4, ?5)",
        params![grant.grant_id.to_string(), grant.task_id.to_string(), status_name(&grant.status)?, json(grant)?, RECORD_VERSION],
    )
    .map_err(storage("insert_grant"))?;
    Ok(())
}

fn upsert_question(tx: &Transaction<'_>, question: &Question) -> Result<(), PersistenceError> {
    tx.execute(
        "INSERT INTO questions (question_id, task_id, status, record, record_version) VALUES (?1, ?2, ?3, ?4, ?5)
         ON CONFLICT (question_id) DO UPDATE SET status = excluded.status, record = excluded.record",
        params![question.question_id.to_string(), question.task_id.to_string(), status_name(&question.status)?, json(question)?, RECORD_VERSION],
    )
    .map_err(storage("upsert_question"))?;
    Ok(())
}

fn sync_dir(path: &std::path::Path) -> Result<(), PersistenceError> {
    #[cfg(unix)]
    {
        std::fs::File::open(path)
            .and_then(|d| d.sync_all())
            .map_err(io("dir_sync"))?;
    }
    #[cfg(not(unix))]
    {
        let _ = path;
    }
    Ok(())
}

/// Blob identifiers are the store's own: they never leave the host and are
/// not part of the task's deterministic record stream.
fn uuid_v7_for_blob() -> uuid::Uuid {
    uuid::Uuid::now_v7()
}

impl Store {
    /// Blob files without a row (a crash between file and row); the next start's
    /// `recovery::recover_blob_files` removes them (REQ-PERS-005).
    pub fn orphan_blobs(&self) -> Result<Vec<String>, PersistenceError> {
        let known: std::collections::HashSet<String> = {
            let conn = connection(&self.conn);
            let mut stmt = conn
                .prepare("SELECT blob_id FROM blobs")
                .map_err(storage("prepare"))?;
            let rows = stmt
                .query_map([], |r| r.get::<_, String>(0))
                .map_err(storage("query"))?;
            rows.filter_map(Result::ok).collect()
        };
        let mut orphans = Vec::new();
        for entry in std::fs::read_dir(self.data_dir.join("blobs")).map_err(io("blobs_dir"))? {
            let name = entry
                .map_err(io("blobs_dir"))?
                .file_name()
                .to_string_lossy()
                .into_owned();
            if !known.contains(&name) {
                orphans.push(name);
            }
        }
        orphans.sort();
        Ok(orphans)
    }
}

#[cfg(test)]
pub(crate) mod tests;

#[cfg(test)]
mod rejection_detail_tests;

#[cfg(test)]
mod promotion_state_tests;

#[cfg(test)]
mod deletion_journal_tests;

#[cfg(test)]
mod halts_tests;

#[cfg(test)]
mod line_metrics_tests;

#[cfg(test)]
mod newer_tests;

#[cfg(test)]
mod plan_first_tests;

#[cfg(test)]
mod request_tests;

#[cfg(test)]
mod one_write_tests;
