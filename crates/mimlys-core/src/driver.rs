//! The driver (RFC 014, Amendment 1, item 1; external design §4, "The driver and the follower";
//! REQ-SCHED-001, REQ-SCHED-002): the part of the runtime that runs the steps of the tasks it
//! owns, one at a time (LIM-X1), until a task waits or ends. A step is never run by a client: a
//! client that follows a task reads it, prints its events, prompts the user and sends the stop
//! signals as requests.
//!
//! The driver owns a task from the moment a request makes it `running` (a creation, a resume, an
//! approval, a rejection or an answer: [`Driver::handle`] sees the task in the reply) until a
//! step leaves it in another state. It has no executor and no clock of its own: the host runs
//! [`Driver::step_once`] in a loop, and says when it has nothing to do. In embedded mode the
//! host is the command, and the driver ends with it; the daemon (014c) is the host of the
//! driver that serves every client.

use crate::api::{Envelope, Line, Notice, Outcome, Reply, Request, Response};
use crate::clock::Instant;
use crate::event::{Actor, LineState as LineChange};
use crate::guard::Guarded;
use crate::ids::{RequestId, SystemIds, TaskId};
use crate::limits::LIM_X1_RUNNING_TASKS;
use crate::runtime::{Runtime, RuntimeError, Session};
use crate::step::StepOutcome;
use crate::task::{Task, TaskState};
use std::collections::{HashMap, VecDeque};
use std::sync::{Arc, Mutex};

/// What one turn of the driver did.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Turn {
    /// The driver owns no task that is running: the host waits for [`Driver::hand_over`].
    Idle,
    /// A step of the task was run.
    Ran {
        /// The task.
        task_id: TaskId,
        /// How the step ended.
        outcome: StepOutcome,
        /// The task's state after it.
        state: TaskState,
    },
    /// A request holds the task (a cancel, a grant, a revocation), so no step began: the host
    /// asks again when the request is done.
    Deferred(TaskId),
    /// The task was not `running` (a request moved it since it was handed over) or is gone: the
    /// driver let it go and ran nothing.
    Released(TaskId),
    /// The step failed, and the driver no longer owns the task: its error is kept for
    /// [`Driver::failure`].
    Failed(TaskId),
}

/// A task that no step runs: its step failed, and nothing has handed it over since. It is
/// `running` in the store; the next start's recovery finds it (external design §4, "A step that
/// fails answers every follower").
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Stalled {
    /// The task.
    pub task_id: TaskId,
    /// The failure of its step.
    pub error: RuntimeError,
}

/// What a daemon's stop took out of the line ([`Driver::drain_waiting`]).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Drained {
    /// The tasks that waited to be resumed, in order: they stay as they were.
    pub queued: Vec<TaskId>,
    /// The tasks that waited to be driven and were paused at once.
    pub paused: Vec<TaskId>,
}

/// The driver of the tasks one runtime owns.
pub struct Driver {
    runtime: Arc<Runtime>,
    /// The tasks in line, the next to step first.
    /// Lock: recovered. Push/pop of one id.
    owned: Mutex<VecDeque<TaskId>>,
    /// The errors of steps that failed. **Kept for the task until a decision hands it over again**
    /// (handoff 018b-8): every follower of the task is answered with it, those that wait and those
    /// that attach later, and none of them takes it away from the others.
    /// Lock: recovered. One insert, one remove and reads of one entry each; an entry that was not made is a task that is not reported stalled and is recovered by the next start, as for a task whose failure is not kept.
    failures: Mutex<HashMap<TaskId, RuntimeError>>,
    /// The tasks whose step failed and that nothing has handed over since: they are `running` in
    /// the store, and nothing runs them (handoff 018b-7). A follower is answered with the failure;
    /// a stop of the host does not wait for a pause that no step will take.
    /// Lock: recovered. One insert or remove.
    stalled: Mutex<std::collections::HashSet<TaskId>>,
    /// The daemon's line (external design §19.5): a resume that LIM-X1 does not allow yet waits
    /// here and starts when the task ahead leaves `running`. Embedded mode has none: a command
    /// drives one task, and a second `running` task is refused `conflict`, as it always was.
    /// Lock: ending. The line's state moves in several steps (who waits, who drives, since when):
    /// a panic between two of them leaves a line that is not whole, and nothing is read from it.
    line: Option<Mutex<LineState>>,
}

/// The line of a driver that has one.
#[derive(Default)]
struct LineState {
    /// The resumes that wait, the next to start first, as their clients sent them.
    waiting: VecDeque<Envelope>,
    /// When each task that waits joined the line (`task.line_changed` says how long it waited).
    joined: HashMap<TaskId, Instant>,
    /// Since when the driver has run each task it owns.
    since: HashMap<TaskId, Instant>,
    /// The tasks in `waiting` that are `running` in the store already (a task the start's
    /// recovery set running, handoff 018b-11): their turn **hands them to the driver**; it does
    /// not resume them, for there is nothing to resume.
    drives: std::collections::HashSet<TaskId>,
}

impl Driver {
    /// The driver of `runtime`'s tasks.
    #[must_use]
    pub fn new(runtime: Arc<Runtime>) -> Self {
        Self {
            runtime,
            owned: Mutex::new(VecDeque::new()),
            failures: Mutex::new(HashMap::new()),
            stalled: Mutex::new(std::collections::HashSet::new()),
            line: None,
        }
    }

    /// The driver of a daemon: as [`Driver::new`], and a resume that would exceed LIM-X1 waits
    /// in line instead of being refused, and says what it waits behind ([`Reply::Queued`]).
    #[must_use]
    pub fn with_line(runtime: Arc<Runtime>) -> Self {
        Self {
            line: Some(Mutex::new(LineState::default())),
            ..Self::new(runtime)
        }
    }

    fn line(&self) -> Option<std::sync::MutexGuard<'_, LineState>> {
        self.line.as_ref().map(|l| l.ending())
    }

    /// What the task would wait behind if it were resumed now: the task that runs, when LIM-X1
    /// is full and this task is not that one. `None` when it may start, and without a line.
    fn ahead_of(&self, task_id: TaskId) -> Option<Line> {
        self.line.as_ref()?;
        let running = self.runtime.running_tasks().ok()?;
        if running.len() < LIM_X1_RUNNING_TASKS || running.contains(&task_id) {
            return None;
        }
        let behind = *running.first()?;
        let running_since = self
            .line()?
            .since
            .get(&behind)
            .copied()
            .unwrap_or_else(|| self.runtime.now());
        Some(Line {
            behind,
            running_since,
        })
    }

    /// The line a task waits in, if it waits.
    #[must_use]
    pub fn queued(&self, task_id: TaskId) -> Option<Line> {
        let waits = self
            .line()?
            .waiting
            .iter()
            .any(|e| e.request.task_id() == Some(task_id));
        if waits {
            self.ahead_of(task_id).or_else(|| {
                // The task ahead has gone and the next turn of the driver starts this one.
                self.runtime.running_tasks().ok().and_then(|r| {
                    r.first().map(|behind| Line {
                        behind: *behind,
                        running_since: self.runtime.now(),
                    })
                })
            })
        } else {
            None
        }
    }

    /// Every task in line, the next to start first, with what it waits behind.
    #[must_use]
    pub fn waiting(&self) -> Vec<(TaskId, Line)> {
        let ids: Vec<TaskId> = self
            .line()
            .map(|l| {
                l.waiting
                    .iter()
                    .filter_map(|e| e.request.task_id())
                    .collect()
            })
            .unwrap_or_default();
        ids.into_iter()
            .filter_map(|id| self.queued(id).map(|line| (id, line)))
            .collect()
    }

    /// Empties the line, which then starts nothing (a daemon that stops).
    ///
    /// **The tasks that waited to be resumed** stay as they were, `created`, `paused` or `halted`,
    /// for the user to resume: they are `queued`, in order. **A task that waited to be driven** (a
    /// recovered task, a task a decision set running: `running` in the store, no step in flight)
    /// **is at its boundary** (handoff 018b-12, item 1): it is paused at once, as the loop pauses a
    /// task at the first boundary of a step, and listed as `paused`, so that the stop names it and a
    /// restart resumes it. A task whose pause could not be recorded stays `running` as it was, out
    /// of the line and of what LIM-X1 counts, and is not listed: the next start's recovery finds it.
    pub fn drain_waiting(&self, session: &Session) -> Drained {
        let (queued, driven): (Vec<TaskId>, Vec<TaskId>) = self
            .line()
            .map(|mut l| {
                let ids: Vec<TaskId> = l
                    .waiting
                    .drain(..)
                    .filter_map(|e| e.request.task_id())
                    .collect();
                let drives = std::mem::take(&mut l.drives);
                ids.into_iter().partition(|id| !drives.contains(id))
            })
            .unwrap_or_default();
        for task_id in &queued {
            self.end_wait(*task_id, LineChange::Left, Actor::Runtime);
        }
        let mut paused = Vec::new();
        for task_id in driven {
            let stop = Envelope {
                request_id: RequestId::new(&SystemIds),
                session: session.clone(),
                request: Request::StopAtBoundary { task_id },
            };
            if let Outcome::Failed(error) = self.runtime.handle(stop).outcome {
                tracing::warn!(%task_id, "a task that waited to be driven could not be paused by the stop: {error}");
                self.end_wait(task_id, LineChange::Left, session.actor());
                continue;
            }
            if self
                .pause_taken_from_line(task_id, session.actor())
                .is_some_and(|task| task.state == TaskState::Paused)
            {
                paused.push(task_id);
            }
        }
        Drained { queued, paused }
    }

    /// The pause of a task that waited to be driven, whose request is recorded and which is out of
    /// the line: its wait is over, and the pause is taken at once ([`Runtime::pause_at_boundary`]).
    /// A task that cannot be paused here is handed to the driver, whose first step takes the pause
    /// (`None`). Otherwise the task as it is.
    fn pause_taken_from_line(&self, task_id: TaskId, actor: Actor) -> Option<Task> {
        self.end_wait(task_id, LineChange::Left, actor);
        match self.runtime.pause_at_boundary(task_id) {
            Ok(task) => {
                if task.state != TaskState::Running {
                    self.runtime.clear_stepless(task_id);
                }
                Some(task)
            }
            Err(error) => {
                tracing::warn!(%task_id, "the pause of a task that waited to be driven is left to its step: {error}");
                self.hand_over(task_id);
                None
            }
        }
    }

    /// Records that `task_id`'s wait in the line is over (`task.line_changed`: it `started`, or
    /// `left` without starting), with how long it lasted. No event carries a request id: see
    /// [`Runtime::record_line_change`].
    fn end_wait(&self, task_id: TaskId, state: LineChange, actor: Actor) {
        let now = self.runtime.now();
        let waited_ms = self
            .line()
            .and_then(|mut l| l.joined.remove(&task_id))
            .map(|joined| u64::try_from(joined.millis_until(now)).unwrap_or(0));
        self.runtime
            .record_line_change(actor, task_id, state, None, waited_ms);
    }

    /// Records that `task_id` joined the line, behind the task `behind` (`task.line_changed`).
    fn begin_wait(&self, task_id: TaskId, behind: TaskId, actor: Actor) {
        if let Some(mut l) = self.line() {
            l.joined.insert(task_id, self.runtime.now());
        }
        self.runtime
            .record_line_change(actor, task_id, LineChange::Waiting, Some(behind), None);
    }

    /// The tasks the driver owns, running or about to run.
    #[must_use]
    pub fn owned_tasks(&self) -> Vec<TaskId> {
        self.owned().iter().copied().collect()
    }

    /// Starts the resumes in line that LIM-X1 now allows, in order.
    fn start_waiting(&self) {
        loop {
            let next = match self.line().and_then(|l| l.waiting.front().cloned()) {
                Some(next) => next,
                None => return,
            };
            let Some(task_id) = next.request.task_id() else {
                if let Some(mut l) = self.line() {
                    l.waiting.pop_front();
                }
                continue;
            };
            if self.ahead_of(task_id).is_some() {
                return;
            }
            let drives = self.line().is_some_and(|mut l| {
                l.waiting.pop_front();
                l.drives.remove(&task_id)
            });
            if drives {
                self.drive_in_turn(task_id);
                continue;
            }
            let request_id = next.request_id;
            let response = self.runtime.handle(next);
            match response.outcome {
                Outcome::Done(Reply::Task(task) | Reply::Noted(task))
                    if task.state == TaskState::Running =>
                {
                    self.end_wait(task_id, LineChange::Started, Actor::Runtime);
                    self.hand_over(task.task_id);
                }
                Outcome::Failed(error) => {
                    tracing::warn!(%task_id, %request_id, "a resume that waited in line was refused: {error}");
                    self.end_wait(task_id, LineChange::Left, Actor::Runtime);
                    self.failures().insert(task_id, error);
                }
                _ => {
                    self.end_wait(task_id, LineChange::Left, Actor::Runtime);
                }
            }
        }
    }

    /// The turn of a task that waited to be driven: it is handed to the driver if it is still
    /// `running` in the store, and let go if it is not (a cancel or a delete came meanwhile).
    fn drive_in_turn(&self, task_id: TaskId) {
        let running = matches!(
            self.runtime.persistence().load_task(task_id),
            Ok(Some(task)) if task.state == TaskState::Running
        );
        if running {
            self.end_wait(task_id, LineChange::Started, Actor::Runtime);
            self.hand_over(task_id);
        } else {
            self.end_wait(task_id, LineChange::Left, Actor::Runtime);
            self.runtime.clear_stepless(task_id);
        }
    }

    /// **A daemon drives every task its start's recovery set running** (handoff 018b-11; external
    /// design §19; `recovery.auto_resume`): `recovered` is the tasks the recovery found, in the
    /// order it found them. Each that is `running` in the store takes the place, or waits in line
    /// behind the task that has it, as a resumed task does; its step then runs. A task the recovery
    /// halted is left as the recovery left it.
    ///
    /// **The line's form for such a task:** it is `running` already, so there is nothing for the
    /// runtime to resume. It waits as an entry of the line like any other (its wait is recorded,
    /// `task.line_changed`; `daemon status` shows it queued), marked as one that is driven in its
    /// turn, and the runtime is told that no step runs it meanwhile ([`Runtime::mark_stepless`]),
    /// so that it holds no place. Neither the store nor the wire changes.
    ///
    /// Called once, at the daemon's start, before it serves any client.
    pub fn drive_recovered(&self, session: &crate::runtime::Session, recovered: &[TaskId]) {
        let running: Vec<TaskId> = recovered
            .iter()
            .copied()
            .filter(|id| {
                matches!(
                    self.runtime.persistence().load_task(*id),
                    Ok(Some(task)) if task.state == TaskState::Running
                )
            })
            .collect();
        // Every one is out of what LIM-X1 counts before the first is placed: the order of the
        // store's list must not decide which one a task waits behind.
        for task_id in &running {
            self.runtime.mark_stepless(*task_id);
        }
        for task_id in running {
            let Some(line) = self.ahead_of(task_id) else {
                self.hand_over(task_id);
                continue;
            };
            self.wait_to_be_driven(session, task_id, line.behind, Actor::Runtime);
        }
    }

    /// Puts a task that is `running` in the store, with no step to run it, in line behind `behind`,
    /// as an entry the line hands over in its turn (see [`Driver::drive_recovered`]). The caller has
    /// set it out of what LIM-X1 counts ([`Runtime::mark_stepless`]).
    fn wait_to_be_driven(&self, session: &Session, task_id: TaskId, behind: TaskId, actor: Actor) {
        let start = Envelope {
            request_id: RequestId::new(&SystemIds),
            session: session.clone(),
            request: Request::ResumeTask {
                task_id,
                extend: None,
            },
        };
        if let Some(mut l) = self.line() {
            l.waiting.push_back(start);
            l.drives.insert(task_id);
        }
        self.begin_wait(task_id, behind, actor);
    }

    /// **What the start found `running` and left as it is** (handoff 018b-12, item 3; the tasks of
    /// `RecoveryPass::left`: a record of theirs holds a word a newer release wrote) **holds no
    /// place.** No step runs it, and nothing here will: the release that wrote the word acts on it.
    /// Each that is `running` in the store is set out of what LIM-X1 counts, so that it does not
    /// hold the place for the daemon's life. Called once, at the daemon's start, before it serves
    /// any client.
    pub fn leave_as_is(&self, left: &[TaskId]) {
        let running = self.runtime.running_in_store().unwrap_or_default();
        for task_id in left.iter().filter(|id| running.contains(id)) {
            self.runtime.mark_stepless(*task_id);
        }
    }

    /// Takes a request that ends a task's wait in line out of the line: the client cancelled,
    /// paused or deleted the task, which then is not started.
    fn leave_line(&self, envelope: &Envelope) {
        if matches!(
            envelope.request,
            Request::CancelTask { .. } | Request::PauseTask { .. } | Request::DeleteTask { .. }
        ) && let (Some(task_id), Some(mut line)) = (envelope.request.task_id(), self.line())
        {
            // A task that waits to be driven is `running` already, with no step in flight: it is
            // at its boundary, and a pause takes it out of the line **after the pause is
            // recorded** ([`Driver::pause_in_line`]), not before. A cancel and a delete end it.
            if matches!(envelope.request, Request::PauseTask { .. })
                && line.drives.contains(&task_id)
            {
                return;
            }
            let before = line.waiting.len();
            line.waiting
                .retain(|e| e.request.task_id() != Some(task_id));
            line.drives.remove(&task_id);
            let left = line.waiting.len() < before;
            drop(line);
            if left {
                self.end_wait(task_id, LineChange::Left, envelope.session.actor());
            }
        }
    }

    /// The runtime it drives.
    #[must_use]
    pub fn runtime(&self) -> &Arc<Runtime> {
        &self.runtime
    }

    /// Handles a request, and takes over the task it made `running`: **a request that makes a
    /// task `running` hands the task to the driver.**
    pub fn handle(&self, envelope: Envelope) -> Response {
        self.handle_noticing(envelope, &|_| {})
    }

    /// As [`Driver::handle`], telling `notice` what the request says while it waits.
    pub fn handle_noticing(&self, envelope: Envelope, notice: &dyn Fn(Notice)) -> Response {
        self.leave_line(&envelope);
        if let Some(response) = self.queue_resume(&envelope) {
            return response;
        }
        if let Some(response) = self.queue_creation(&envelope, notice) {
            return response;
        }
        let pausing = self.waits_to_be_driven_and_paused_by(&envelope.request);
        let deciding = self.begin_decision(&envelope);
        let session = envelope.session.clone();
        let response = self.runtime.handle_noticing(envelope, notice);
        if let Some(task_id) = pausing
            && let Some(response) = self.pause_in_line(task_id, &session, &response)
        {
            return response;
        }
        if let Some((task_id, line)) = deciding {
            return self.place_decided(task_id, line, &session, response);
        }
        if let Outcome::Done(Reply::Task(task) | Reply::Noted(task)) = &response.outcome
            && task.state == TaskState::Running
        {
            self.hand_over(task.task_id);
        }
        response
    }

    /// The task a pause or a stop's pause names, when it waits in the line to be driven: it has no
    /// step in flight, so it is at its boundary (handoff 018b-12, item 1).
    fn waits_to_be_driven_and_paused_by(&self, request: &Request) -> Option<TaskId> {
        let (Request::PauseTask { task_id } | Request::StopAtBoundary { task_id }) = request else {
            return None;
        };
        self.line()?.drives.contains(task_id).then_some(*task_id)
    }

    /// **A pause of a task that waits to be driven is taken at once** (handoff 018b-12, item 1).
    /// The runtime has recorded the request (`pause_requested`); no step will come to take it, so the
    /// task leaves the line and is paused, `running` to `paused`, as the loop takes a pause at the
    /// first boundary of a step. The reply then says the task as it is: `paused`.
    ///
    /// `None` when the request was refused, or the line had handed the task over in the meantime
    /// (its first step takes the pause, as for any running task): the response is then the
    /// runtime's own.
    fn pause_in_line(
        &self,
        task_id: TaskId,
        session: &Session,
        response: &Response,
    ) -> Option<Response> {
        let Outcome::Done(Reply::Task(_) | Reply::Noted(_)) = &response.outcome else {
            return None;
        };
        let took = self.line().is_some_and(|mut l| {
            let before = l.waiting.len();
            l.waiting.retain(|e| e.request.task_id() != Some(task_id));
            l.drives.remove(&task_id) && l.waiting.len() < before
        });
        if !took {
            return None;
        }
        let task = self.pause_taken_from_line(task_id, session.actor())?;
        Some(Response {
            request_id: response.request_id,
            outcome: Outcome::Done(Reply::Task(Box::new(task))),
        })
    }

    /// A decision (an approval, a rejection, an answer, a grant or a revocation) that is about to
    /// set a task waiting for the user running, **while another task holds the place** (handoff
    /// 018b-12, item 2; REQ-SCHED-001): the task is set out of what LIM-X1 counts **before** the
    /// request is handled, so that the store never says two tasks run while the line is held, and
    /// the place it waits behind is returned. `None` when the place is free, in embedded mode, and
    /// for any other request: nothing then changes from what a decision always did.
    ///
    /// The caller serializes it with the other requests that start a task (a creation, a resume).
    fn begin_decision(&self, envelope: &Envelope) -> Option<(TaskId, Line)> {
        self.line.as_ref()?;
        let (Request::ApproveAction { task_id, .. }
        | Request::RejectAction { task_id, .. }
        | Request::AnswerQuestion { task_id, .. }
        | Request::GrantCapability { task_id, .. }
        | Request::RevokeCapability { task_id, .. }) = &envelope.request
        else {
            return None;
        };
        // Only a task waiting for the user can be set running by a decision.
        let waiting = matches!(
            self.runtime.persistence().load_task(*task_id),
            Ok(Some(task)) if matches!(task.state, TaskState::WaitingUser { .. })
        );
        if !waiting {
            return None;
        }
        let line = self.ahead_of(*task_id)?;
        self.runtime.mark_stepless(*task_id);
        Some((*task_id, line))
    }

    /// The end of [`Driver::begin_decision`]. The decision is recorded, as it always is. When it set
    /// the task `running`, the task waits in line behind the one that holds the place, in the form
    /// of a task that waits to be driven (it is `running` in the store, marked, an entry the line
    /// hands over in its turn), and a reply that is a task says so ([`Reply::Queued`]); a decision
    /// that left it elsewhere (a rejection that halts, a refusal) leaves nothing marked.
    fn place_decided(
        &self,
        task_id: TaskId,
        line: Line,
        session: &Session,
        response: Response,
    ) -> Response {
        let running = matches!(
            self.runtime.persistence().load_task(task_id),
            Ok(Some(task)) if task.state == TaskState::Running
        );
        let Outcome::Done(reply) = response.outcome.clone() else {
            self.runtime.clear_stepless(task_id);
            return response;
        };
        if !running {
            self.runtime.clear_stepless(task_id);
            return response;
        }
        self.wait_to_be_driven(session, task_id, line.behind, session.actor());
        match reply {
            Reply::Task(task) => Response {
                request_id: response.request_id,
                outcome: Outcome::Done(Reply::Queued { task, line }),
            },
            _ => response,
        }
    }

    /// What a task started now would wait behind: the task that runs, when LIM-X1 is full.
    fn ahead_of_new(&self) -> Option<Line> {
        self.line.as_ref()?;
        let running = self.runtime.running_tasks().ok()?;
        if running.len() < LIM_X1_RUNNING_TASKS {
            return None;
        }
        let behind = *running.first()?;
        let running_since = self
            .line()?
            .since
            .get(&behind)
            .copied()
            .unwrap_or_else(|| self.runtime.now());
        Some(Line {
            behind,
            running_since,
        })
    }

    /// A creation that starts its task (`hold` false), while LIM-X1 is full: the task is created
    /// held, so that the creation is recorded under the client's id as it always is, and its
    /// start waits in line under an id of its own. The answer says what it waits behind.
    fn queue_creation(&self, envelope: &Envelope, notice: &dyn Fn(Notice)) -> Option<Response> {
        let Request::CreateTask(create) = &envelope.request else {
            return None;
        };
        if create.hold {
            return None;
        }
        let line = self.ahead_of_new()?;
        let mut held = envelope.clone();
        if let Request::CreateTask(create) = &mut held.request {
            create.hold = true;
        }
        let response = self.runtime.handle_noticing(held, notice);
        let task = match &response.outcome {
            Outcome::Done(Reply::Task(task)) => task.clone(),
            _ => return Some(response),
        };
        let start = Envelope {
            request_id: RequestId::new(&SystemIds),
            session: envelope.session.clone(),
            request: Request::ResumeTask {
                task_id: task.task_id,
                extend: None,
            },
        };
        self.line()?.waiting.push_back(start);
        self.begin_wait(task.task_id, line.behind, envelope.session.actor());
        Some(Response {
            request_id: envelope.request_id,
            outcome: Outcome::Done(Reply::Queued { task, line }),
        })
    }

    /// A resume that LIM-X1 does not allow yet, of a task that can be resumed, waits in line: the
    /// answer says so and what it waits behind. Anything else is the runtime's to answer.
    fn queue_resume(&self, envelope: &Envelope) -> Option<Response> {
        let Request::ResumeTask { task_id, .. } = &envelope.request else {
            return None;
        };
        let line = self.ahead_of(*task_id)?;
        let task = self.runtime.persistence().load_task(*task_id).ok()??;
        if !matches!(
            task.state,
            TaskState::Created | TaskState::Paused | TaskState::Halted { .. }
        ) {
            return None;
        }
        // A resume the start check refuses (the backend or the profile is gone from the
        // configuration) does not wait for its turn to be refused: it is the runtime's to answer
        // now, and it does, as it does without a line.
        if self.runtime.ensure_startable(&task).is_err() {
            return None;
        }
        let mut waiting = self.line()?;
        // The same request sent again (after a broken connection) is the one that waits.
        let joins = !waiting
            .waiting
            .iter()
            .any(|e| e.request_id == envelope.request_id);
        if joins {
            waiting.waiting.push_back(envelope.clone());
        }
        drop(waiting);
        if joins {
            // A decision that sets the task going again ends what an earlier refusal of it left.
            self.failures().remove(task_id);
            self.begin_wait(*task_id, line.behind, envelope.session.actor());
        }
        Some(Response {
            request_id: envelope.request_id,
            outcome: Outcome::Done(Reply::Queued {
                task: Box::new(task),
                line,
            }),
        })
    }

    /// Takes the task over, if it is not owned already: **a decision handed the task over**, and
    /// what a failed step of it left (its failure, its stall) is over.
    ///
    /// **A task that waits in line to be driven is not handed over here** (a pause, a follower or a
    /// reply that shows it `running` would take it out of its turn): the line hands it over when
    /// its turn comes.
    pub fn hand_over(&self, task_id: TaskId) {
        if self.line().is_some_and(|l| l.drives.contains(&task_id)) {
            return;
        }
        if let Some(mut line) = self.line() {
            let now = self.runtime.now();
            line.since.entry(task_id).or_insert(now);
        }
        self.failures().remove(&task_id);
        self.stalled().remove(&task_id);
        self.runtime.clear_stepless(task_id);
        let mut owned = self.owned();
        if !owned.contains(&task_id) {
            owned.push_back(task_id);
        }
    }

    /// A follower of the task begins (handoff 018b-8): the driver takes the task if it is running,
    /// **unless a step of it failed and nothing has handed it over since.** Such a task is
    /// stalled: the follower is answered with the kept failure ([`Driver::failure`]), and no step
    /// of the task is run again for it, which would fail the same way and take the failure from
    /// the followers that wait.
    pub fn attach(&self, task_id: TaskId) {
        if !self.stalled().contains(&task_id) {
            self.hand_over(task_id);
        }
    }

    /// Whether the driver owns the task.
    #[must_use]
    pub fn owns(&self, task_id: TaskId) -> bool {
        self.owned().contains(&task_id)
    }

    /// The tasks the driver gave up on: their step failed (a turn [`Turn::Failed`]) and nothing has
    /// handed them over since, each with its failure. Each is `running` in the store with nothing
    /// to run it, so a stop that waits for running tasks to pause does not wait for these: no step
    /// will take the pause. What recovery finds at the next start is theirs. **A task that is no
    /// longer `running` in the store** (a cancel ended it, it was deleted) **is not named.**
    #[must_use]
    pub fn stalled_tasks(&self) -> Vec<Stalled> {
        let ids: Vec<TaskId> = self.stalled().iter().copied().collect();
        if ids.is_empty() {
            return Vec::new();
        }
        let running = self.runtime.running_in_store().unwrap_or_default();
        let failures = self.failures();
        let mut stalled: Vec<Stalled> = ids
            .into_iter()
            .filter(|id| running.contains(id))
            .filter_map(|task_id| {
                failures.get(&task_id).map(|error| Stalled {
                    task_id,
                    error: error.clone(),
                })
            })
            .collect();
        stalled.sort_by_key(|s| s.task_id.to_string());
        stalled
    }

    /// The error of the step that failed for this task, **kept** until a decision hands the task
    /// over again ([`Driver::hand_over`]): every follower of the task reads it, none takes it.
    #[must_use]
    pub fn failure(&self, task_id: TaskId) -> Option<RuntimeError> {
        self.failures().get(&task_id).cloned()
    }

    /// Runs one step of the task at the head of the line. A task that is no longer `running`
    /// (a step left it waiting, paused, halted or ended; another request moved it) is let go.
    pub async fn step_once(&self) -> Turn {
        let turn = self.step_owned().await;
        // A task that left `running` makes room for the next in line.
        self.start_waiting();
        turn
    }

    async fn step_owned(&self) -> Turn {
        self.start_waiting();
        let Some(task_id) = self.owned().pop_front() else {
            return Turn::Idle;
        };
        let turn = self.step_task(task_id).await;
        if !matches!(
            turn,
            Turn::Ran {
                state: TaskState::Running,
                ..
            } | Turn::Deferred(_)
        ) && let Some(mut line) = self.line()
        {
            line.since.remove(&task_id);
        }
        turn
    }

    async fn step_task(&self, task_id: TaskId) -> Turn {
        match self.runtime.run_step(task_id).await {
            Ok(view) => {
                if view.state == TaskState::Running {
                    // Behind the others, which then have their turn.
                    self.owned().push_back(task_id);
                }
                Turn::Ran {
                    task_id,
                    outcome: view.outcome,
                    state: view.state,
                }
            }
            // A request holds the task for a moment: it keeps its place.
            Err(RuntimeError::Conflict { .. }) => {
                self.owned().push_front(task_id);
                Turn::Deferred(task_id)
            }
            // Not running any more, or gone: nothing to step.
            Err(RuntimeError::State(_) | RuntimeError::NotFound { .. }) => Turn::Released(task_id),
            Err(error) => {
                self.failures().insert(task_id, error);
                self.stalled().insert(task_id);
                // `running` in the store, and no step runs it: it holds no place (LIM-X1), and
                // the next task in line starts (handoff 018b-11).
                self.runtime.mark_stepless(task_id);
                Turn::Failed(task_id)
            }
        }
    }

    fn owned(&self) -> std::sync::MutexGuard<'_, VecDeque<TaskId>> {
        self.owned.recovered()
    }

    fn failures(&self) -> std::sync::MutexGuard<'_, HashMap<TaskId, RuntimeError>> {
        self.failures.recovered()
    }

    fn stalled(&self) -> std::sync::MutexGuard<'_, std::collections::HashSet<TaskId>> {
        self.stalled.recovered()
    }
}
